use crate::update_function::expression_enums::{ArithOp, Literal};
use crate::update_function::expression_token::{BmaToken, BmaTokenData, try_tokenize_bma_formula};
use crate::update_function::{BmaUpdateFunction, ParserError};
use BmaTokenData::{Aggregate, Atomic, Binary, TokenList, Unary};

/// The deepest group nesting (parentheses or function argument lists) a formula may
/// have. The tokenizer and the parser are recursive descent, so their stack use grows
/// with this depth; beyond the limit the formula is refused with a diagnostic instead
/// of risking a stack overflow, which in Rust aborts the whole process and cannot be
/// caught. (Defect B3, the `.bnet`/param-bn D19 class.)
///
/// The limit is far above anything a hand-written BMA formula reaches — the deepest
/// formula among the repository's 52 models nests 7 levels — and far below what the
/// library's own multi-valued-to-Boolean conversion produces for the large corpus
/// models (the deepest there nests 10,194 levels), so those models still parse.
pub(crate) const MAX_FORMULA_NESTING_DEPTH: usize = 20_000;

/// A formula that nests groups at most this deeply and is at most this long is parsed
/// on the caller's stack. Measured on a debug build with the default 2 MiB thread
/// stack, the recursion overflows somewhere between 200 and 300 nesting levels; 128
/// leaves a factor of about two. The length limit covers the other recursive shape —
/// a long chain of binary operators recurses once per operator.
const INLINE_NESTING_LIMIT: usize = 128;
const INLINE_LENGTH_LIMIT: usize = 4096;

/// Stack size of the dedicated thread that parses formulas too deep or too long for
/// the caller's stack. Stack memory is reserved, not committed, so the cost of the
/// reservation is address space only. 512 MiB covers the 20,000-level limit with a
/// wide margin even for debug builds (measured ~7 KiB of stack per nesting level).
const DEEP_PARSE_STACK_SIZE: usize = 512 * 1024 * 1024;

/// The deepest group nesting in `formula`, computed with an iterative scan.
fn max_nesting_depth(formula: &str) -> usize {
    let mut depth = 0usize;
    let mut max_depth = 0usize;
    for c in formula.chars() {
        match c {
            '(' => {
                depth += 1;
                max_depth = max_depth.max(depth);
            }
            ')' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    max_depth
}

/// Tokenize and parse on the current stack.
fn parse_inline(
    formula: &str,
    variable_id_hint: &[(u32, String)],
) -> Result<BmaUpdateFunction, ParserError> {
    let tokens = try_tokenize_bma_formula(formula, variable_id_hint)?;
    parse_bma_fn_tokens(&tokens)
}

// TODO: This should probably be a method
/// Parse an BMA update function formula string representation into an actual expression tree.
/// Basically a wrapper for tokenize+parse (used often for testing/debug purposes).
///
/// Arg `variables` is a map of variable IDs to their names. It is necessary because there are
/// some weird format differences between different variants, and a variable can be referenced
/// by either its ID or its name. We convert everything to IDs for easier processing.
///
/// Formulas that nest groups deeper than [`MAX_FORMULA_NESTING_DEPTH`] are an error
/// (defect B3). Formulas that are deep or long but within the limit are parsed on a
/// dedicated thread with a large stack, because the recursive tokenizer and parser
/// would otherwise overflow the caller's stack — a stack overflow aborts the process
/// and cannot be caught.
pub fn parse_bma_formula(
    formula: &str,
    variable_id_hint: &[(u32, String)],
) -> Result<BmaUpdateFunction, ParserError> {
    let depth = max_nesting_depth(formula);
    if depth > MAX_FORMULA_NESTING_DEPTH {
        return Err(ParserError::at(
            0,
            format!(
                "The formula nests groups {depth} levels deep, above the maximum of \
                 {MAX_FORMULA_NESTING_DEPTH}; the parser is recursive descent and refuses \
                 deeper formulas to avoid a stack overflow."
            ),
        ));
    }
    if depth <= INLINE_NESTING_LIMIT && formula.len() <= INLINE_LENGTH_LIMIT {
        return parse_inline(formula, variable_id_hint);
    }

    // Deep or long formula: parse on a thread with a large stack.
    let owned_formula = formula.to_string();
    let owned_hint = variable_id_hint.to_vec();
    let handle = std::thread::Builder::new()
        .stack_size(DEEP_PARSE_STACK_SIZE)
        .spawn(move || parse_inline(&owned_formula, &owned_hint))
        .map_err(|e| {
            ParserError::at(
                0,
                format!(
                    "The formula nests groups {depth} levels deep and must be parsed on a \
                     separate thread with a {DEEP_PARSE_STACK_SIZE}-byte stack, but that \
                     thread could not be started: {e}"
                ),
            )
        })?;
    match handle.join() {
        Ok(result) => result,
        Err(_) => Err(ParserError::at(
            0,
            "The thread parsing the deeply nested formula failed (a panic or a stack \
             overflow on it is not recoverable); the formula is too deep or too large."
                .to_string(),
        )),
    }
}

/// A utility function that allows us to properly handle empty token list errors.
fn before_or_empty<F: Fn(&[BmaToken]) -> Result<BmaUpdateFunction, ParserError>>(
    op: F,
    split_at: usize,
    tokens: &[BmaToken],
) -> Result<BmaUpdateFunction, ParserError> {
    let slice = &tokens[..split_at];
    if slice.is_empty() {
        let message = format!(
            "Found nothing at the left-hand-side of operator `{}`",
            tokens[split_at]
        );
        Err(ParserError::at(tokens[split_at].position, message))
    } else {
        op(slice)
    }
}

fn after_or_empty<F: Fn(&[BmaToken]) -> Result<BmaUpdateFunction, ParserError>>(
    op: F,
    split_at: usize,
    tokens: &[BmaToken],
) -> Result<BmaUpdateFunction, ParserError> {
    let slice = &tokens[(split_at + 1)..];
    if slice.is_empty() {
        let message = format!(
            "Found nothing at the right-hand-side of operator `{}`",
            tokens[split_at]
        );
        Err(ParserError::at(tokens[split_at].position, message))
    } else {
        op(slice)
    }
}

/// Parse `tokens` of BMA update fn formula into an abstract syntax tree using recursive steps.
pub fn parse_bma_fn_tokens(tokens: &[BmaToken]) -> Result<BmaUpdateFunction, ParserError> {
    if tokens.is_empty() {
        Err(ParserError::at(0, "Expression is empty".to_string()))
    } else {
        parse_1_add_sub(tokens)
    }
}

/// Recursive parsing step 1: extract `-` and `+` operators.
fn parse_1_add_sub(tokens: &[BmaToken]) -> Result<BmaUpdateFunction, ParserError> {
    let split_at = tokens.iter().rposition(|t| {
        matches!(t.data, Binary(ArithOp::Plus)) || matches!(t.data, Binary(ArithOp::Minus))
    });
    if let Some(split_at) = split_at {
        let Binary(op) = &tokens[split_at].data else {
            unreachable!("Parser invariant: split token must be binary.")
        };
        Ok(BmaUpdateFunction::mk_arithmetic(
            *op,
            &before_or_empty(parse_1_add_sub, split_at, tokens)?,
            &after_or_empty(parse_2_div_mul, split_at, tokens)?,
        ))
    } else {
        parse_2_div_mul(tokens)
    }
}

/// Recursive parsing step 2: extract `/` and `*` operators.
fn parse_2_div_mul(tokens: &[BmaToken]) -> Result<BmaUpdateFunction, ParserError> {
    let split_at = tokens.iter().rposition(|t| {
        matches!(t.data, Binary(ArithOp::Div)) || matches!(t.data, Binary(ArithOp::Mult))
    });
    if let Some(split_at) = split_at {
        let Binary(op) = &tokens[split_at].data else {
            unreachable!("Parser invariant: split token must be binary.")
        };
        Ok(BmaUpdateFunction::mk_arithmetic(
            *op,
            &before_or_empty(parse_2_div_mul, split_at, tokens)?,
            &after_or_empty(parse_3_others, split_at, tokens)?,
        ))
    } else {
        parse_3_others(tokens)
    }
}

/// Recursive parsing step 5: extract literals and recursively solve sub-formulae in parentheses
/// and in functions.
fn parse_3_others(tokens: &[BmaToken]) -> Result<BmaUpdateFunction, ParserError> {
    match tokens.len() {
        0 => unreachable!("Parser invariant: Empty tokens are resolved."),
        // This should be named (var/function) or a parenthesis group, anything
        // else does not make sense.
        1 => match &tokens[0].data {
            Binary(_) => unreachable!("Parser invariant: Binary operators are resolved."),
            Atomic(Literal::Var(id)) => Ok(BmaUpdateFunction::mk_variable(*id)),
            Atomic(Literal::Const(num)) => Ok(BmaUpdateFunction::mk_constant(*num)),
            Aggregate(op, arguments) => {
                let mut arg_expressions = Vec::new();
                for inner in arguments {
                    let TokenList(inner_tokens) = &inner.data else {
                        unreachable!("Tokenizer invariant: Function arguments are token lists.")
                    };

                    arg_expressions.push(parse_bma_fn_tokens(inner_tokens)?);
                }
                Ok(BmaUpdateFunction::mk_aggregation(*op, &arg_expressions))
            }
            Unary(op, argument) => {
                let TokenList(inner_tokens) = &argument.data else {
                    unreachable!("Tokenizer invariant: Function arguments are token lists.")
                };
                let arg_expression = parse_bma_fn_tokens(inner_tokens)?;
                Ok(BmaUpdateFunction::mk_unary(*op, &arg_expression))
            }
            // recursively solve sub-formulae in parentheses
            TokenList(inner_tokens) => parse_bma_fn_tokens(inner_tokens),
        },
        _ => {
            let token_str = tokens.iter().map(ToString::to_string).collect::<Vec<_>>();
            let token_str = token_str.join(" ");
            Err(ParserError::at(
                tokens[1].position,
                format!(
                    "Unexpected: `{token_str}`. Expecting atomic proposition, function call, or parenthesis group"
                ),
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::update_function::{AggregateFn, ArithOp, BmaUpdateFunction, UnaryFn};

    #[test]
    fn test_parse_simple_addition() {
        let input = "3 + 5";
        let result = parse_bma_formula(input, &[]);
        let expected = BmaUpdateFunction::mk_arithmetic(
            ArithOp::Plus,
            &BmaUpdateFunction::mk_constant(3),
            &BmaUpdateFunction::mk_constant(5),
        );
        assert_eq!(result, Ok(expected));
    }

    #[test]
    fn test_parse_simple_subtraction() {
        let input = "10 - 7";
        let result = parse_bma_formula(input, &[]);
        let expected = BmaUpdateFunction::mk_arithmetic(
            ArithOp::Minus,
            &BmaUpdateFunction::mk_constant(10),
            &BmaUpdateFunction::mk_constant(7),
        );
        assert_eq!(result, Ok(expected));
    }

    #[test]
    fn test_parse_multiplication_and_division() {
        let input = "8 * 4 / 2";
        let result = parse_bma_formula(input, &[]);
        let expected = BmaUpdateFunction::mk_arithmetic(
            ArithOp::Div,
            &BmaUpdateFunction::mk_arithmetic(
                ArithOp::Mult,
                &BmaUpdateFunction::mk_constant(8),
                &BmaUpdateFunction::mk_constant(4),
            ),
            &BmaUpdateFunction::mk_constant(2),
        );
        assert_eq!(result, Ok(expected));
    }

    #[test]
    fn test_parse_nested_arithmetic() {
        let input = "3 + (5 * 2)";
        let result = parse_bma_formula(input, &[]);
        let expected = BmaUpdateFunction::mk_arithmetic(
            ArithOp::Plus,
            &BmaUpdateFunction::mk_constant(3),
            &BmaUpdateFunction::mk_arithmetic(
                ArithOp::Mult,
                &BmaUpdateFunction::mk_constant(5),
                &BmaUpdateFunction::mk_constant(2),
            ),
        );
        assert_eq!(result, Ok(expected));
    }

    #[test]
    fn test_parse_abs_function() {
        let input = "abs(5)";
        let result = parse_bma_formula(input, &[]);
        let expected =
            BmaUpdateFunction::mk_unary(UnaryFn::Abs, &BmaUpdateFunction::mk_constant(5));
        assert_eq!(result, Ok(expected));
    }

    #[test]
    fn test_parse_aggregate_min() {
        let input = "min(3, 5, 5 + var(a))";
        let vars = vec![(42, "a".to_string())];
        let result = parse_bma_formula(input, &vars);
        let expected = BmaUpdateFunction::mk_aggregation(
            AggregateFn::Min,
            &[
                BmaUpdateFunction::mk_constant(3),
                BmaUpdateFunction::mk_constant(5),
                BmaUpdateFunction::mk_arithmetic(
                    ArithOp::Plus,
                    &BmaUpdateFunction::mk_constant(5),
                    &BmaUpdateFunction::mk_variable(42),
                ),
            ],
        );
        assert_eq!(result, Ok(expected));
    }

    #[test]
    fn test_parse_unmatched_parentheses() {
        let input = "3 + (5 * 2";
        let result = parse_bma_formula(input, &[]).unwrap_err();
        assert_eq!(result.message.as_str(), "Input ended while expecting `)`");
    }

    #[test]
    fn test_parse_invalid_token() {
        let input = "5 + @";
        let result = parse_bma_formula(input, &[]).unwrap_err();
        assert_eq!(result.message.as_str(), "Unexpected `@`");
    }

    #[test]
    fn test_parse_function_with_multiple_arguments() {
        let input = "max(3, 5, 10)";
        let result = parse_bma_formula(input, &[]);
        let expected = BmaUpdateFunction::mk_aggregation(
            AggregateFn::Max,
            &[
                BmaUpdateFunction::mk_constant(3),
                BmaUpdateFunction::mk_constant(5),
                BmaUpdateFunction::mk_constant(10),
            ],
        );
        assert_eq!(result, Ok(expected));
    }

    #[test]
    fn test_parse_empty_formula() {
        let input = "";
        let result = parse_bma_formula(input, &[]).unwrap_err();
        assert_eq!(result.message.as_str(), "Expression is empty");
    }

    #[test]
    fn test_parse_left_associative_division() {
        let input = "8 / 4 / 2";
        let result = parse_bma_formula(input, &[]).unwrap();
        let expected = BmaUpdateFunction::mk_arithmetic(
            ArithOp::Div,
            &BmaUpdateFunction::mk_arithmetic(
                ArithOp::Div,
                &BmaUpdateFunction::mk_constant(8),
                &BmaUpdateFunction::mk_constant(4),
            ),
            &BmaUpdateFunction::mk_constant(2),
        );
        assert_eq!(result, expected);
    }

    #[test]
    fn test_parse_add_sub_left_associative() {
        let input = "1 - 2 + 3";
        let result = parse_bma_formula(input, &[]).unwrap();
        let expected = BmaUpdateFunction::mk_arithmetic(
            ArithOp::Plus,
            &BmaUpdateFunction::mk_arithmetic(
                ArithOp::Minus,
                &BmaUpdateFunction::mk_constant(1),
                &BmaUpdateFunction::mk_constant(2),
            ),
            &BmaUpdateFunction::mk_constant(3),
        );
        assert_eq!(result, expected);
    }

    #[test]
    fn test_parse_sub_chain_left_associative() {
        let input = "1 - 2 - 3";
        let result = parse_bma_formula(input, &[]).unwrap();
        let expected = BmaUpdateFunction::mk_arithmetic(
            ArithOp::Minus,
            &BmaUpdateFunction::mk_arithmetic(
                ArithOp::Minus,
                &BmaUpdateFunction::mk_constant(1),
                &BmaUpdateFunction::mk_constant(2),
            ),
            &BmaUpdateFunction::mk_constant(3),
        );
        assert_eq!(result, expected);
    }

    #[test]
    fn test_parse_priority() {
        let input = "1 - 2 * 3";
        let result = parse_bma_formula(input, &[]).unwrap();
        let expected = BmaUpdateFunction::mk_arithmetic(
            ArithOp::Minus,
            &BmaUpdateFunction::mk_constant(1),
            &BmaUpdateFunction::mk_arithmetic(
                ArithOp::Mult,
                &BmaUpdateFunction::mk_constant(2),
                &BmaUpdateFunction::mk_constant(3),
            ),
        );
        assert_eq!(result, expected);

        let input = "1 + 2 / 3";
        let result = parse_bma_formula(input, &[]).unwrap();
        let expected = BmaUpdateFunction::mk_arithmetic(
            ArithOp::Plus,
            &BmaUpdateFunction::mk_constant(1),
            &BmaUpdateFunction::mk_arithmetic(
                ArithOp::Div,
                &BmaUpdateFunction::mk_constant(2),
                &BmaUpdateFunction::mk_constant(3),
            ),
        );
        assert_eq!(result, expected);
    }

    #[test]
    fn test_unexpected_tokens() {
        let input = "1 + 1 2 3";
        let result = parse_bma_formula(input, &[]).unwrap_err();
        assert_eq!(
            result.message,
            "Unexpected: `1 2 3`. Expecting atomic proposition, function call, or parenthesis group"
        );
    }

    #[test]
    fn test_empty_sub_expression() {
        let input = "1 - + 1";
        let result = parse_bma_formula(input, &[]).unwrap_err();
        assert_eq!(
            result.message,
            "Found nothing at the right-hand-side of operator `-`"
        );

        let input = "+ 1 + 1";
        let result = parse_bma_formula(input, &[]).unwrap_err();
        assert_eq!(
            result.message,
            "Found nothing at the left-hand-side of operator `+`"
        );
    }

    #[test]
    fn test_unary_minus_simple_constant() {
        // Test simple negative constant: -5
        let input = "-5";
        let result = parse_bma_formula(input, &[]);
        let expected =
            BmaUpdateFunction::mk_unary(UnaryFn::Neg, &BmaUpdateFunction::mk_constant(5));
        assert_eq!(result, Ok(expected));
    }

    #[test]
    fn test_unary_minus_in_expression() {
        // Test negative constant in arithmetic expression: 3 + -5
        let input = "3 + -5";
        let result = parse_bma_formula(input, &[]);
        let expected = BmaUpdateFunction::mk_arithmetic(
            ArithOp::Plus,
            &BmaUpdateFunction::mk_constant(3),
            &BmaUpdateFunction::mk_unary(UnaryFn::Neg, &BmaUpdateFunction::mk_constant(5)),
        );
        assert_eq!(result, Ok(expected));

        // Test precedence: -5 * 3 should be (-5) * 3, not -(5 * 3)
        let input = "-5 * 3";
        let result = parse_bma_formula(input, &[]);
        let expected = BmaUpdateFunction::mk_arithmetic(
            ArithOp::Mult,
            &BmaUpdateFunction::mk_unary(UnaryFn::Neg, &BmaUpdateFunction::mk_constant(5)),
            &BmaUpdateFunction::mk_constant(3),
        );
        assert_eq!(result, Ok(expected));
    }

    #[test]
    fn test_unary_minus_in_function_call() {
        // Test negative constant as function argument: abs(-10)
        let input = "abs(-10)";
        let result = parse_bma_formula(input, &[]);
        let expected = BmaUpdateFunction::mk_unary(
            UnaryFn::Abs,
            &BmaUpdateFunction::mk_unary(UnaryFn::Neg, &BmaUpdateFunction::mk_constant(10)),
        );
        assert_eq!(result, Ok(expected));

        // Test negative constant in parenthesized expression: (-5)
        let input = "(-5)";
        let result = parse_bma_formula(input, &[]);
        let expected =
            BmaUpdateFunction::mk_unary(UnaryFn::Neg, &BmaUpdateFunction::mk_constant(5));
        assert_eq!(result, Ok(expected));
    }

    #[test]
    fn test_unary_minus_with_variable() {
        // Test unary minus with variable: -var(42)
        let vars = vec![(42u32, "x".to_string())];
        let input = "-var(42)";
        let result = parse_bma_formula(input, &vars);
        let expected =
            BmaUpdateFunction::mk_unary(UnaryFn::Neg, &BmaUpdateFunction::mk_variable(42));
        assert_eq!(result, Ok(expected));

        // Test unary minus with variable in expression: 5 + -var(42)
        let input = "5 + -var(42)";
        let result = parse_bma_formula(input, &vars);
        let expected = BmaUpdateFunction::mk_arithmetic(
            ArithOp::Plus,
            &BmaUpdateFunction::mk_constant(5),
            &BmaUpdateFunction::mk_unary(UnaryFn::Neg, &BmaUpdateFunction::mk_variable(42)),
        );
        assert_eq!(result, Ok(expected));
    }

    #[test]
    fn test_unary_minus_after_binary_operator() {
        // Test unary minus after binary minus: 3 - -5
        let input = "3 - -5";
        let result = parse_bma_formula(input, &[]);
        let expected = BmaUpdateFunction::mk_arithmetic(
            ArithOp::Minus,
            &BmaUpdateFunction::mk_constant(3),
            &BmaUpdateFunction::mk_unary(UnaryFn::Neg, &BmaUpdateFunction::mk_constant(5)),
        );
        assert_eq!(result, Ok(expected));

        // Test unary minus after multiplication: 2 * -3
        let input = "2 * -3";
        let result = parse_bma_formula(input, &[]);
        let expected = BmaUpdateFunction::mk_arithmetic(
            ArithOp::Mult,
            &BmaUpdateFunction::mk_constant(2),
            &BmaUpdateFunction::mk_unary(UnaryFn::Neg, &BmaUpdateFunction::mk_constant(3)),
        );
        assert_eq!(result, Ok(expected));

        // Test unary minus after division: 10 / -2
        let input = "10 / -2";
        let result = parse_bma_formula(input, &[]);
        let expected = BmaUpdateFunction::mk_arithmetic(
            ArithOp::Div,
            &BmaUpdateFunction::mk_constant(10),
            &BmaUpdateFunction::mk_unary(UnaryFn::Neg, &BmaUpdateFunction::mk_constant(2)),
        );
        assert_eq!(result, Ok(expected));
    }

    #[test]
    fn test_unary_minus_in_aggregate_functions() {
        // Test unary minus in aggregate function arguments: max(-1, -2, 3)
        let input = "max(-1, -2, 3)";
        let result = parse_bma_formula(input, &[]);
        let expected = BmaUpdateFunction::mk_aggregation(
            AggregateFn::Max,
            &[
                BmaUpdateFunction::mk_unary(UnaryFn::Neg, &BmaUpdateFunction::mk_constant(1)),
                BmaUpdateFunction::mk_unary(UnaryFn::Neg, &BmaUpdateFunction::mk_constant(2)),
                BmaUpdateFunction::mk_constant(3),
            ],
        );
        assert_eq!(result, Ok(expected));

        // Test unary minus in min function: min(5, -3)
        let input = "min(5, -3)";
        let result = parse_bma_formula(input, &[]);
        let expected = BmaUpdateFunction::mk_aggregation(
            AggregateFn::Min,
            &[
                BmaUpdateFunction::mk_constant(5),
                BmaUpdateFunction::mk_unary(UnaryFn::Neg, &BmaUpdateFunction::mk_constant(3)),
            ],
        );
        assert_eq!(result, Ok(expected));
    }

    #[test]
    fn test_unary_minus_before_function_call() {
        // Test unary minus before aggregate function: -max(1, 2)
        let input = "-max(1, 2)";
        let result = parse_bma_formula(input, &[]);
        let expected = BmaUpdateFunction::mk_unary(
            UnaryFn::Neg,
            &BmaUpdateFunction::mk_aggregation(
                AggregateFn::Max,
                &[
                    BmaUpdateFunction::mk_constant(1),
                    BmaUpdateFunction::mk_constant(2),
                ],
            ),
        );
        assert_eq!(result, Ok(expected));

        // Test unary minus before unary function: -abs(5)
        let input = "-abs(5)";
        let result = parse_bma_formula(input, &[]);
        let expected = BmaUpdateFunction::mk_unary(
            UnaryFn::Neg,
            &BmaUpdateFunction::mk_unary(UnaryFn::Abs, &BmaUpdateFunction::mk_constant(5)),
        );
        assert_eq!(result, Ok(expected));
    }

    #[test]
    fn test_unary_minus_with_complex_expressions() {
        // Test unary minus with parenthesized expression: -(3 + 2)
        let input = "-(3 + 2)";
        let result = parse_bma_formula(input, &[]);
        let expected = BmaUpdateFunction::mk_unary(
            UnaryFn::Neg,
            &BmaUpdateFunction::mk_arithmetic(
                ArithOp::Plus,
                &BmaUpdateFunction::mk_constant(3),
                &BmaUpdateFunction::mk_constant(2),
            ),
        );
        assert_eq!(result, Ok(expected));

        // Test a complex expression with multiple unary minuses: 3 + -5 - -2
        let input = "3 + -5 - -2";
        let result = parse_bma_formula(input, &[]);
        let expected = BmaUpdateFunction::mk_arithmetic(
            ArithOp::Minus,
            &BmaUpdateFunction::mk_arithmetic(
                ArithOp::Plus,
                &BmaUpdateFunction::mk_constant(3),
                &BmaUpdateFunction::mk_unary(UnaryFn::Neg, &BmaUpdateFunction::mk_constant(5)),
            ),
            &BmaUpdateFunction::mk_unary(UnaryFn::Neg, &BmaUpdateFunction::mk_constant(2)),
        );
        assert_eq!(result, Ok(expected));
    }
}
