use crate::update_function::expression_enums::{AggregateFn, ArithOp, UnaryFn};
use crate::update_function::{BmaUpdateFunction, ParserError};
use std::collections::BTreeSet;

/// Parse the text of a BMA update function into an expression tree.
///
/// Arg `variable_id_hint` lists variable IDs with their names. A formula can reference a variable
/// by either of them, and the result always uses the IDs.
///
/// The parser reads the text once, from left to right. Unfinished groups are kept on an explicit
/// stack instead of the call stack, so a formula can nest groups to any depth.
pub fn parse_bma_formula(
    formula: &str,
    variable_id_hint: &[(u32, String)],
) -> Result<BmaUpdateFunction, ParserError> {
    let mut input = Input::new(formula);
    // The group that is being read, and the unfinished groups around it (the innermost is last).
    let mut group = Group::new(GroupKind::Formula, 0);
    let mut parents: Vec<Group> = Vec::new();

    while let Some(c) = input.peek_non_whitespace() {
        let position = input.position;
        if c == '-' && group.expects_operand() {
            input.position += 1;
            group.negation = Some(position);
        } else if let Ok(op) = ArithOp::try_from(c) {
            input.position += 1;
            group.push_operator(Operator { op, position })?;
        } else if c == ',' {
            input.position += 1;
            group.end_argument(position)?;
        } else if c == ')' {
            input.position += 1;
            let Some(parent) = parents.pop() else {
                let message = "Unexpected `)` (missing opening `(`)";
                return Err(ParserError::at(position, message));
            };
            let closed = std::mem::replace(&mut group, parent);
            group.push_operand(closed.finish(position)?);
        } else if c != '(' && !c.is_ascii_digit() && !is_name_start(c) {
            return Err(ParserError::at(position, format!("Unexpected `{c}`")));
        } else if group.value.is_some() {
            let message = format!("Expected an operator before `{c}`");
            return Err(ParserError::at(position, message));
        } else if c.is_ascii_digit() {
            group.push_operand(BmaUpdateFunction::mk_constant(input.read_number()?));
        } else {
            // A parenthesis without a name, a variable, or a function.
            let name = input.read_while(is_name_char);
            if name == "var" {
                let id = input.read_variable(variable_id_hint)?;
                group.push_operand(BmaUpdateFunction::mk_variable(id));
                continue;
            }
            let Some(kind) = GroupKind::from_name(&name) else {
                let message = format!("`{name}` is not a recognized function or variable");
                return Err(ParserError::at(position, message));
            };
            let name_end = input.position;
            input.expect('(', "Expected argument list, but opening `(` is missing")?;
            parents.push(std::mem::replace(&mut group, Group::new(kind, name_end)));
        }
    }

    if !parents.is_empty() {
        let message = "Input ended while expecting `)`";
        return Err(ParserError::at(input.position, message));
    }
    group.finish(input.position)
}

/// What the closing parenthesis of a [`Group`] turns its content into.
#[derive(Clone, Copy)]
enum GroupKind {
    /// The whole formula, which has no parentheses.
    Formula,
    Parentheses,
    Unary(UnaryFn),
    Aggregate(AggregateFn),
}

impl GroupKind {
    /// The kind of the group that follows `name`, which is empty for plain parentheses.
    fn from_name(name: &str) -> Option<GroupKind> {
        if name.is_empty() {
            return Some(GroupKind::Parentheses);
        }
        let unary = UnaryFn::try_from(name).map(GroupKind::Unary);
        let aggregate = || AggregateFn::try_from(name).map(GroupKind::Aggregate);
        unary.or_else(|()| aggregate()).ok()
    }
}

/// A binary operator and its position in the formula.
#[derive(Clone, Copy)]
struct Operator {
    op: ArithOp,
    position: usize,
}

/// A group whose closing parenthesis was not read yet.
///
/// The operators have only two levels of precedence and associate to the left. At most one
/// operator of each level can therefore wait for its right-hand side, as in `a + b * `.
struct Group {
    kind: GroupKind,
    /// The position that errors about the whole group refer to.
    position: usize,
    /// The finished arguments of a function.
    arguments: Vec<BmaUpdateFunction>,
    /// The left-hand side of a `+` or `-`.
    sum: Option<(BmaUpdateFunction, Operator)>,
    /// The left-hand side of a `*` or `/`.
    product: Option<(BmaUpdateFunction, Operator)>,
    /// The position of a unary minus that waits for its operand.
    negation: Option<usize>,
    /// The last operand, combined with the `product` and the `negation` before it.
    value: Option<BmaUpdateFunction>,
}

impl Group {
    fn new(kind: GroupKind, position: usize) -> Group {
        Group {
            kind,
            position,
            arguments: Vec::new(),
            sum: None,
            product: None,
            negation: None,
            value: None,
        }
    }

    /// True if a `-` at this place is a unary minus. A unary minus cannot follow another one.
    fn expects_operand(&self) -> bool {
        self.value.is_none() && self.negation.is_none()
    }

    fn push_operand(&mut self, mut operand: BmaUpdateFunction) {
        if self.negation.take().is_some() {
            operand = BmaUpdateFunction::mk_unary(UnaryFn::Neg, &operand);
        }
        self.value = Some(apply(self.product.take(), operand));
    }

    fn push_operator(&mut self, operator: Operator) -> Result<(), ParserError> {
        let is_product = matches!(operator.op, ArithOp::Mult | ArithOp::Div);
        let left = if is_product {
            self.take_product()?
        } else {
            self.take_sum()?
        };
        let left = left.ok_or_else(|| missing_operand("left", operator))?;
        let level = if is_product {
            &mut self.product
        } else {
            &mut self.sum
        };
        *level = Some((left, operator));
        Ok(())
    }

    /// Handles a `,` at the given position.
    fn end_argument(&mut self, position: usize) -> Result<(), ParserError> {
        match self.kind {
            GroupKind::Formula => return Err(ParserError::at(position, "Unexpected `,`")),
            GroupKind::Parentheses => {
                let message = "Unclosed parenthesis (group closed by `,` before `)` was found)";
                return Err(ParserError::at(position, message));
            }
            GroupKind::Unary(_) | GroupKind::Aggregate(_) => {}
        }
        let argument = self.take_sum()?;
        let argument = argument.ok_or_else(|| ParserError::at(position, "Argument is empty"))?;
        self.arguments.push(argument);
        Ok(())
    }

    /// The value of the complete group, which ends at the given position.
    fn finish(mut self, end: usize) -> Result<BmaUpdateFunction, ParserError> {
        match self.take_sum()? {
            Some(last) => self.arguments.push(last),
            // There is a `,` just before the end, as in `min(1, 2,)`.
            None if !self.arguments.is_empty() => {
                return Err(ParserError::at(end, "Argument is empty"));
            }
            None => {}
        }
        match (self.kind, self.arguments.as_slice()) {
            (GroupKind::Formula | GroupKind::Parentheses, [value]) => Ok(value.clone()),
            (GroupKind::Formula | GroupKind::Parentheses, _) => {
                Err(ParserError::at(self.position, "Expression is empty"))
            }
            (GroupKind::Unary(op), [argument]) => Ok(BmaUpdateFunction::mk_unary(op, argument)),
            (GroupKind::Unary(op), arguments) => {
                let count = arguments.len();
                let message =
                    format!("Function `{op}` expects exactly one argument; found `{count}`");
                Err(ParserError::at(self.position, message))
            }
            (GroupKind::Aggregate(op), []) => {
                let message = format!("Function `{op}` expects at least one argument");
                Err(ParserError::at(self.position, message))
            }
            (GroupKind::Aggregate(op), arguments) => {
                Ok(BmaUpdateFunction::mk_aggregation(op, arguments))
            }
        }
    }

    /// Takes everything read since the last `+`, `-` or `,`. The result is `None` if there is
    /// nothing, and an error if an operator still waits for its right-hand side.
    fn take_product(&mut self) -> Result<Option<BmaUpdateFunction>, ParserError> {
        if self.value.is_some() {
            return Ok(self.value.take());
        }
        if let Some(position) = self.negation {
            let message = "Expected expression after unary minus `-`";
            return Err(ParserError::at(position, message));
        }
        match self.product.as_ref().or(self.sum.as_ref()) {
            Some((_, operator)) => Err(missing_operand("right", *operator)),
            None => Ok(None),
        }
    }

    /// The same as [`Group::take_product`], but takes everything since the last `,`.
    fn take_sum(&mut self) -> Result<Option<BmaUpdateFunction>, ParserError> {
        let right = self.take_product()?;
        Ok(right.map(|right| apply(self.sum.take(), right)))
    }
}

/// Applies the operator that waits for its right-hand side, if there is one.
fn apply(
    waiting: Option<(BmaUpdateFunction, Operator)>,
    right: BmaUpdateFunction,
) -> BmaUpdateFunction {
    match waiting {
        Some((left, operator)) => BmaUpdateFunction::mk_arithmetic(operator.op, &left, &right),
        None => right,
    }
}

fn missing_operand(side: &str, operator: Operator) -> ParserError {
    let message = format!(
        "Found nothing at the {side}-hand-side of operator `{}`",
        operator.op
    );
    ParserError::at(operator.position, message)
}

/// The characters of a formula and the position of the next one to read.
struct Input {
    chars: Vec<char>,
    position: usize,
}

impl Input {
    fn new(formula: &str) -> Input {
        Input {
            chars: formula.chars().collect(),
            position: 0,
        }
    }

    /// Skips whitespace and returns the character after it, without reading it.
    fn peek_non_whitespace(&mut self) -> Option<char> {
        self.read_while(char::is_whitespace);
        self.chars.get(self.position).copied()
    }

    fn read_while(&mut self, accept: fn(char) -> bool) -> String {
        let rest = self.chars[self.position..].iter().copied();
        let text: Vec<char> = rest.take_while(|c| accept(*c)).collect();
        self.position += text.len();
        text.into_iter().collect()
    }

    /// Skips whitespace and reads the `expected` character; anything else is an error.
    fn expect(&mut self, expected: char, message: &str) -> Result<(), ParserError> {
        if self.peek_non_whitespace() != Some(expected) {
            return Err(ParserError::at(self.position, message));
        }
        self.position += 1;
        Ok(())
    }

    fn read_number(&mut self) -> Result<i32, ParserError> {
        let position = self.position;
        let number = self.read_while(|c| c.is_ascii_digit());
        number
            .parse::<i32>()
            .map_err(|e| ParserError::at(position, format!("Invalid number `{number}`: {e}")))
    }

    /// Reads the parentheses after `var`, which contain the ID or the name of a variable.
    fn read_variable(&mut self, variable_id_hint: &[(u32, String)]) -> Result<u32, ParserError> {
        let position = self.position;
        self.expect('(', "Expected `var` to be followed by `(`")?;
        self.peek_non_whitespace();
        let name = self.read_while(is_name_char);
        if name.is_empty() {
            let message = "No identifier found in `var` expression";
            return Err(ParserError::at(self.position, message));
        }
        self.expect(')', "Expected `var` to be closed by `)`")?;

        if let Ok(id) = name.parse::<u32>() {
            return Ok(id);
        }
        let matching = variable_id_hint.iter().filter(|(_, known)| *known == name);
        let ids: BTreeSet<u32> = matching.map(|(id, _)| *id).collect();
        match (ids.first(), ids.len()) {
            (Some(id), 1) => Ok(*id),
            (None, _) => {
                let message = format!("`{name}` is not a known regulator");
                Err(ParserError::at(position, message))
            }
            _ => {
                let message = format!("`{name}` resolves to multiple regulator IDs: `{ids:?}`");
                Err(ParserError::at(position, message))
            }
        }
    }
}

/// True if a name can contain the character. The names in most XML models contain `-`.
fn is_name_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '-'
}

/// True if the name of a function can start with the character.
fn is_name_start(c: char) -> bool {
    c.is_alphabetic() || c == '_'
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

    /// A variable is referenced by its ID or its name, with whitespace anywhere around them.
    #[test]
    fn test_variable_references() {
        let vars = [(42, "x".to_string()), (7, "a-b".to_string())];
        for (input, id) in [
            ("var(x)", 42),
            (" var ( 42 ) ", 42),
            ("var(a-b)", 7),
            ("var(5)", 5),
        ] {
            let expected = BmaUpdateFunction::mk_variable(id);
            assert_eq!(parse_bma_formula(input, &vars), Ok(expected), "{input}");
        }
    }

    /// Every error reports the first problem in the text, with its position.
    #[test]
    fn test_errors() {
        let vars = [(1, "y".to_string()), (2, "y".to_string())];
        let left = "Found nothing at the left-hand-side of operator";
        let right = "Found nothing at the right-hand-side of operator";
        let negation = "Expected expression after unary minus `-`";
        let not_closed = "Input ended while expecting `)`";
        let not_opened = "Unexpected `)` (missing opening `(`)";
        let comma_in_group = "Unclosed parenthesis (group closed by `,` before `)` was found)";
        let empty_argument = "Argument is empty";
        let cases = [
            ("", 0, "Expression is empty"),
            ("1 + ()", 4, "Expression is empty"),
            ("5 + @", 4, "Unexpected `@`"),
            ("1 + 1 2 3", 6, "Expected an operator before `2`"),
            ("var(1) (2)", 7, "Expected an operator before `(`"),
            ("+ 1 + 1", 0, &format!("{left} `+`")),
            ("1 - + 1", 2, &format!("{right} `-`")),
            ("1 + 2 *", 6, &format!("{right} `*`")),
            ("1 + -", 4, negation),
            ("--1", 0, negation),
            ("(-)", 1, negation),
            ("3 + (5 * 2", 10, not_closed),
            ("max(", 4, not_closed),
            ("min(5, 3", 8, not_closed),
            ("1 + 2) - 3", 5, not_opened),
            ("1 + 2, 3", 5, "Unexpected `,`"),
            ("max(1 + (2 -, 3)", 12, comma_in_group),
            ("min(1, , 2)", 7, empty_argument),
            ("min(1, 2,)", 9, empty_argument),
            ("max(1 + avg(2,)", 14, empty_argument),
            ("max()", 3, "Function `max` expects at least one argument"),
            (
                "abs()",
                3,
                "Function `abs` expects exactly one argument; found `0`",
            ),
            (
                "abs(1, 2)",
                3,
                "Function `abs` expects exactly one argument; found `2`",
            ),
            (
                "max 1, 2",
                4,
                "Expected argument list, but opening `(` is missing",
            ),
            (
                "foo(1, 2)",
                0,
                "`foo` is not a recognized function or variable",
            ),
            ("var(z)", 3, "`z` is not a known regulator"),
            (
                "var(y)",
                3,
                "`y` resolves to multiple regulator IDs: `{1, 2}`",
            ),
            ("var()", 4, "No identifier found in `var` expression"),
            ("var x", 4, "Expected `var` to be followed by `(`"),
            ("var(x", 5, "Expected `var` to be closed by `)`"),
            (
                "12345678901234567890",
                0,
                "Invalid number `12345678901234567890`: number too large to fit in target type",
            ),
        ];
        for (input, position, message) in cases {
            let error = parse_bma_formula(input, &vars).unwrap_err();
            assert_eq!(
                (error.position, error.message.as_str()),
                (position, message),
                "{input}"
            );
        }
    }
}
