use crate::update_function::BmaExpressionNodeData::Terminal;
use crate::update_function::{
    AggregateFn, ArithOp, BmaExpressionNodeData, BmaUpdateFunction, InvalidBmaExpression, Literal,
    UnaryFn,
};
use crate::{BmaNetwork, BmaVariable};
use cancel_this::is_cancelled;
use rust_decimal::Decimal;
use rust_decimal::RoundingStrategy::MidpointAwayFromZero;
use std::cmp::{max, min};
use std::collections::{BTreeMap, BTreeSet};

/// A function table is a vector of tuples, where each tuple contains a variable valuation
/// and output value. Variable valuation is a mapping of variable IDs to their values. In theory,
/// a valid function table should contain all possible combinations of variable values that are
/// admissible in the associated BMA model (within their prescribed ranges). Also, the output
/// value should always be within the prescribed variable range for the associated variable.
///
/// Note that even though the function table only contains integers ("levels"), the actual
/// computation within the update function can involve decimal numbers.
pub type FunctionTable = Vec<(BTreeMap<u32, u32>, u32)>;

/// Why the evaluation of a BMA function failed.
///
/// Every variant names what it is about: the variable the evaluation needed, the value the
/// valuation lacked, the arithmetic that does not exist. An evaluation error is data, not a
/// string, so a caller can match on it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, thiserror::Error)]
#[non_exhaustive]
pub enum EvaluationError {
    /// The valuation holds no value for a variable the function references.
    #[error(
        "the valuation holds no value for the variable `{var_id}`, which the function references"
    )]
    MissingInput {
        /// The variable the valuation lacks.
        var_id: u32,
    },
    /// A division of the function divides by zero.
    #[error("the function divides by zero")]
    DivisionByZero,
    /// An intermediate result is too large for a decimal number (above roughly `7.9e28`).
    #[error("a result of the operator `{operator}` is too large")]
    Overflow {
        /// The operator or the aggregation whose result is too large.
        operator: String,
    },
    /// An aggregation of the function holds no arguments.
    #[error("the aggregation `{function}` requires at least one argument")]
    EmptyAggregation {
        /// The aggregation that holds no arguments.
        function: String,
    },
    /// The network holds no variable with this id.
    #[error("the network holds no variable with the id `{var_id}`")]
    UnknownVariable {
        /// The id that was named.
        var_id: u32,
    },
    /// The update function of a variable is a formula the format's parser refused.
    #[error(
        "the update function of the variable `{var_id}` is not an expression the format reads: {source}"
    )]
    InvalidFormula {
        /// The variable whose formula does not read.
        var_id: u32,
        /// What the parser refused and why.
        #[source]
        source: Box<InvalidBmaExpression>,
    },
    /// A variable has no update function and none was built for it.
    #[error("the variable `{var_id}` has no update function")]
    MissingUpdateFunction {
        /// The variable that has no update function.
        var_id: u32,
    },
    /// A constant variable holds a negative value.
    #[error("the constant value `{value}` is negative; a level is not negative")]
    NegativeConstant {
        /// The value the function holds.
        value: i32,
    },
    /// A constant variable holds a value that is not its level (nor zero).
    #[error("the constant value `{value}` does not match the variable level `{level}`")]
    ConstantMismatch {
        /// The value the function holds.
        value: u32,
        /// The level of the variable.
        level: u32,
    },
    /// The evaluation of a function stopped on an error of its own, with the function named.
    #[error("the evaluation of `{expression}` failed: {source}")]
    Evaluation {
        /// The function that was evaluated.
        expression: String,
        /// What stopped it.
        #[source]
        source: Box<EvaluationError>,
    },
    /// The operation was cancelled by a trigger of the [`cancel_this`] crate.
    #[error(transparent)]
    Cancelled(#[from] cancel_this::Cancelled),
}

impl BmaNetwork {
    /// Evaluate the BMA function expression assigned to the given variable. The result is a level
    /// within the allowed range of this variable (the value is truncated if it does not fit
    /// within this range) and the function performs all necessary normalization steps on
    /// the input levels. The `valuation` maps variable IDs to levels, and must contain every
    /// variable that the function uses.
    ///
    /// *The operation fails if any of the following happens:*
    ///  - The variable, or a variable in the valuation, does not exist in this network.
    ///  - The variable has no update function.
    ///  - The variable has an update function which is in the error state.
    ///  - The valuation does not contain all necessary values.
    ///  - Invalid arithmetic operation occurs (e.g., division by zero).
    ///
    /// See also: [`BmaNetwork::set_default_function`], [`BmaNetwork::populate_missing_functions`],
    /// [`BmaVariable::normalize_input_level`] and [`BmaUpdateFunction::evaluate_raw`].
    pub fn evaluate(
        &self,
        var_id: u32,
        valuation: &BTreeMap<u32, u32>,
    ) -> Result<u32, EvaluationError> {
        let target_var = self
            .find_variable(var_id)
            .ok_or(EvaluationError::UnknownVariable { var_id })?;

        let mut normalized_valuation = BTreeMap::new();
        for (source_id, level) in valuation {
            let source_var = self
                .find_variable(*source_id)
                .ok_or(EvaluationError::UnknownVariable { var_id: *source_id })?;
            let normalized_level = target_var.normalize_input_level(source_var, *level);
            normalized_valuation.insert(*source_id, normalized_level);
        }

        if let Some(formula) = target_var.formula() {
            let function = match formula {
                crate::model::bma_variable::Formula::Valid(function) => function,
                crate::model::bma_variable::Formula::Invalid(error) => {
                    return Err(EvaluationError::InvalidFormula {
                        var_id,
                        source: Box::new(error.clone()),
                    });
                }
            };
            let raw_result = function.evaluate_raw(&normalized_valuation)?;
            Ok(target_var.normalize_output_level(raw_result))
        } else {
            Err(EvaluationError::MissingUpdateFunction { var_id })
        }
    }

    /// Build a complete [`FunctionTable`] with all input-output combinations.
    ///
    /// If the update function is missing, the function computes a function table for the
    /// "default" update function (see [`BmaNetwork::build_default_update_function`]).
    ///
    /// The function can fail if the variable does not exist, its update function is in an
    /// error state, contains invalid variables, or performs division by zero.
    /// See also [`BmaNetwork::evaluate`] for possible error states.
    ///
    /// *[`FunctionTable`] will use inputs declared as regulators in
    /// [`BmaNetwork`], so the network has to be correctly configured.*
    ///
    /// For constant variables, the function table always contains exactly one row, and the
    /// output for that row is either the sole value in the variable's domain, or `0`.
    ///
    /// The size of the table grows exponentially with the number of regulators. The computation
    /// can be interrupted with the triggers of the [`cancel_this`] crate, for example with a
    /// timeout; the result is then [`EvaluationError::Cancelled`].
    pub fn build_function_table(&self, var_id: u32) -> Result<FunctionTable, EvaluationError> {
        let target_var = self
            .find_variable(var_id)
            .ok_or(EvaluationError::UnknownVariable { var_id })?;

        let function = match target_var.formula() {
            None => self.build_default_update_function(var_id),
            Some(crate::model::bma_variable::Formula::Valid(function)) => function.clone(),
            Some(crate::model::bma_variable::Formula::Invalid(error)) => {
                return Err(EvaluationError::InvalidFormula {
                    var_id,
                    source: Box::new(error.clone()),
                });
            }
        };

        // Regulators declared in the model, not what actually appears in function.
        let mut regulators_map = BTreeMap::new();
        for id in self.regulators(var_id, &None) {
            let var = self
                .find_variable(id)
                .ok_or(EvaluationError::UnknownVariable { var_id: id })?;
            regulators_map.insert(id, var);
        }

        if target_var.has_constant_range() {
            // For constant variables, the update function is built a bit differently, because
            // we technically allow them to be 0 even if that value is outside variable range.

            let const_level = target_var.min_level();
            let output = match function.as_constant() {
                Some(value) => {
                    let Ok(value) = u32::try_from(value) else {
                        return Err(EvaluationError::NegativeConstant { value });
                    };
                    if value == 0 || value == const_level {
                        value
                    } else {
                        return Err(EvaluationError::ConstantMismatch {
                            value,
                            level: const_level,
                        });
                    }
                }
                // I would consider this an invalid model, but BMA seems to think this is fine,
                // so we will accept this as valid, even though validation will report it as
                // an issue.
                _ => const_level,
            };

            Ok(vec![(BTreeMap::new(), output)])
        } else {
            target_var.build_function_table(&function, &regulators_map)
        }
    }
}

impl BmaVariable {
    /// Normalizes the input level of the given [`BmaVariable`] such that it is compatible
    /// with the range of this variable (see also the discussion in
    /// [`BmaUpdateFunction::evaluate_raw`]).
    #[must_use]
    pub fn normalize_input_level(&self, input: &BmaVariable, value: u32) -> Decimal {
        // input \in [a,b]
        // self \in [c,d]
        // (value-a)*(d-c)/(b-a)+c
        let value = i64::from(value);
        let (a, b) = (i64::from(input.min_level()), i64::from(input.max_level()));
        let (c, d) = (i64::from(self.min_level()), i64::from(self.max_level()));

        if a == b {
            // For constants, the value is always taken as is.
            return Decimal::from(value);
        }
        let numerator = (value - a) * (d - c);
        let denominator = b - a;
        (Decimal::from(numerator) / Decimal::from(denominator)) + Decimal::from(c)
    }

    /// Normalize the output level of this variable. This means (a) round the output correctly,
    /// (b) truncate it to the range of this variable.
    #[must_use]
    pub fn normalize_output_level(&self, value: Decimal) -> u32 {
        let (low, high) = (self.min_level(), self.max_level());
        // BMA seems to be using round half up / round half away from zero convention, which
        // is also implemented here. However, if you see any weird behavior in your results,
        // it may be good to make sure this is actually the correct rounding.
        let raw_result = value.round_dp_with_strategy(0, MidpointAwayFromZero);

        // Truncate before the conversion, because the value can be too large for an integer.
        // The `u32` conversion must succeed because the number now fits into the bounds
        // of the variable, which are defined as `u32` values.
        let trunc_result = max(min(raw_result, Decimal::from(high)), Decimal::from(low));
        u32::try_from(trunc_result).expect("Invariant violation: Result must fit into `u32`")
    }

    /// Internal version of [`BmaNetwork::build_function_table`] which assumes you already have
    /// some of the inputs pre-computed.
    pub(crate) fn build_function_table(
        &self,
        function: &BmaUpdateFunction,
        regulators_map: &BTreeMap<u32, &BmaVariable>,
    ) -> Result<FunctionTable, EvaluationError> {
        let regulators: Vec<_> = regulators_map.values().copied().collect();

        let nodes = function.as_data().post_order();
        let mut table = Vec::new();
        for valuation in generate_input_valuations(&regulators) {
            is_cancelled!()?;
            let mut normalized_valuation = BTreeMap::new();
            for (source_id, level) in &valuation {
                let source_var = regulators_map
                    .get(source_id)
                    .expect("Invariant violation: Invalid regulator");
                let normalized_level = self.normalize_input_level(source_var, *level);
                normalized_valuation.insert(*source_id, normalized_level);
            }

            let raw_result = match evaluate_post_order(&nodes, &normalized_valuation) {
                Ok(result) => result,
                Err(e) => {
                    return Err(EvaluationError::Evaluation {
                        expression: function.to_string(),
                        source: Box::new(e),
                    });
                }
            };

            table.push((valuation, self.normalize_output_level(raw_result)));
        }

        Ok(table)
    }
}

impl BmaUpdateFunction {
    /// Collect all variable IDs used in this BMA function expression, in increasing order.
    #[must_use]
    pub fn collect_variables(&self) -> BTreeSet<u32> {
        self.as_data()
            .post_order()
            .into_iter()
            .filter_map(|node| match node {
                Terminal(Literal::Var(var_id)) => Some(*var_id),
                _ => None,
            })
            .collect()
    }

    /// Raw evaluation function which returns the rational value of the function expression
    /// without truncation to the valid variable interval. The function expects the valuation
    /// to be in the "normalized" format (the level of each variable is adjusted to the
    /// level of the target variable). This normalized format is explained as follows
    /// (adapted from FAQ on the BMA website; see also [`BmaVariable::normalize_input_level`]):
    ///
    /// ```text
    /// BioModelAnalyzer is built to facilitate the usage of the default target function.
    /// What should happen if I have a variable X with range [0,1] activating a variable
    /// Y with range [0,2] (and no other influences)? In this case, it makes sense that
    /// the maximal value of X should lead to Y having maximal value as well. This means
    /// that the ranges of X and Y need to be adjusted when they affect each other. So
    /// BioModelAnalyzer does an automatic range conversion when X appears in the target
    /// function of Y (or vice versa). If you just use the default target functions this
    /// is not something you have to worry about. It essentially means that the entire
    /// range of Y will be possible in the example above (and similar cases). However,
    /// if you are building your own target functions this may lead to unexpected behaviour.
    ///
    /// The exact range conversion that BioModelAnalyzer applies is as follows. If a constant
    /// with range [n,n] appears in the target function of a variable with a different range,
    /// then no range conversion is applied. If a variable X with range [a,b] appears in the
    /// target function of a variable Y with range [c,d], then whenever X appears in the target
    /// function of Y it will be modified to (X-a)*(d-c)/(b-a)+c.
    /// ```
    ///
    /// The function returns an error if the `valuation` does not contain all required variables,
    /// if there is division by zero, if an intermediate result is too large, or if one of the
    /// aggregation operators has no arguments. Note that aggregation operations with no arguments
    /// should be caught as errors by the parser or constructor, but the user could make a custom
    /// function with no arguments.
    ///
    /// See also [`BmaNetwork::evaluate`].
    pub fn evaluate_raw(
        &self,
        valuation: &BTreeMap<u32, Decimal>,
    ) -> Result<Decimal, EvaluationError> {
        evaluate_post_order(&self.as_data().post_order(), valuation)
    }
}

/// Evaluates a function given as its nodes in post-order (see
/// [`BmaExpressionNodeData::post_order`]). To evaluate one function many times, compute the
/// list of its nodes only once.
fn evaluate_post_order(
    nodes: &[&BmaExpressionNodeData],
    valuation: &BTreeMap<u32, Decimal>,
) -> Result<Decimal, EvaluationError> {
    // The values of the arguments of a node are always the last values on the stack.
    let mut values: Vec<Decimal> = Vec::new();
    for node in nodes {
        let value = match node {
            Terminal(Literal::Const(value)) => Decimal::from(*value),
            Terminal(Literal::Var(var_id)) => valuation
                .get(var_id)
                .copied()
                .ok_or(EvaluationError::MissingInput { var_id: *var_id })?,
            BmaExpressionNodeData::Arithmetic(operator, _, _) => {
                let right = pop_value(&mut values);
                let left = pop_value(&mut values);
                let result = match operator {
                    ArithOp::Plus => left.checked_add(right),
                    ArithOp::Minus => left.checked_sub(right),
                    ArithOp::Mult => left.checked_mul(right),
                    ArithOp::Div if right.is_zero() => {
                        return Err(EvaluationError::DivisionByZero);
                    }
                    ArithOp::Div => left.checked_div(right),
                };
                result.ok_or_else(|| EvaluationError::Overflow {
                    operator: operator.to_string(),
                })?
            }
            BmaExpressionNodeData::Unary(function, _) => {
                let value = pop_value(&mut values);
                match function {
                    UnaryFn::Abs => value.abs(),
                    UnaryFn::Ceil => value.ceil(),
                    UnaryFn::Floor => value.floor(),
                    UnaryFn::Neg => -value,
                }
            }
            BmaExpressionNodeData::Aggregation(function, arguments) => {
                let first_argument = values.len() - arguments.len();
                let arguments = &values[first_argument..];
                let result = match function {
                    AggregateFn::Avg if arguments.is_empty() => None,
                    AggregateFn::Avg => {
                        let sum = arguments
                            .iter()
                            .try_fold(Decimal::ZERO, |sum, value| sum.checked_add(*value))
                            .ok_or_else(|| EvaluationError::Overflow {
                                operator: function.to_string(),
                            })?;
                        Some(sum / Decimal::from(arguments.len()))
                    }
                    AggregateFn::Max => arguments.iter().copied().max(),
                    AggregateFn::Min => arguments.iter().copied().min(),
                };
                values.truncate(first_argument);
                result.ok_or_else(|| EvaluationError::EmptyAggregation {
                    function: function.to_string(),
                })?
            }
        };
        values.push(value);
    }
    Ok(pop_value(&mut values))
}

/// Takes the value of an already evaluated node from the evaluation stack.
fn pop_value(values: &mut Vec<Decimal>) -> Decimal {
    values
        .pop()
        .expect("Invariant violation: A node is evaluated after its arguments.")
}

/// All combinations of the levels of the given variables, in lexicographic order (the level of
/// the last variable changes first). The combinations are generated one by one, because their
/// number grows exponentially with the number of variables.
fn generate_input_valuations(
    variables: &[&BmaVariable],
) -> impl Iterator<Item = BTreeMap<u32, u32>> {
    // A variable with an invalid (empty) range has no levels, so there are no combinations.
    let has_levels = variables.iter().all(|v| v.min_level() <= v.max_level());
    let first = has_levels.then(|| variables.iter().map(|v| (v.id(), v.min_level())).collect());
    std::iter::successors(first, |current: &BTreeMap<u32, u32>| {
        let mut next = current.clone();
        for variable in variables.iter().rev() {
            let level = current[&variable.id()];
            if level < variable.max_level() {
                next.insert(variable.id(), level + 1);
                return Some(next);
            }
            next.insert(variable.id(), variable.min_level());
        }
        None
    })
}

#[cfg(test)]
mod tests {
    use crate::update_function::expression_parser::parse_bma_formula;
    use crate::update_function::tests::{and_model, complex_model};
    use crate::update_function::{BmaUpdateFunction, EvaluationError, FunctionTable};
    use crate::{BmaNetwork, BmaRelationship, BmaVariable, Decimal, Validation};
    use std::collections::{BTreeMap, BTreeSet};

    /// Utility method for quickly building decimals.
    fn d(x: u32) -> Decimal {
        Decimal::from(x)
    }

    #[test]
    fn test_collect_variables() {
        let vars = vec![
            (1, "a".to_string()),
            (2, "b".to_string()),
            (3, "c".to_string()),
        ];

        // this one references all three variables by IDs
        let expression =
            parse_bma_formula("var(1) + (1 - min((var(2) + var(3)), 1))", &vars).unwrap();
        assert_eq!(expression.collect_variables(), BTreeSet::from([1, 2, 3]));

        // this one references all three variables by names
        let expression =
            parse_bma_formula("var(a) + (1 - min((var(b) + var(c)), 1))", &vars).unwrap();
        assert_eq!(expression.collect_variables(), BTreeSet::from([1, 2, 3]));

        // this one only references two variables
        let expression = parse_bma_formula("(1 - min((var(b) + var(c)), 1))", &vars).unwrap();
        assert_eq!(expression.collect_variables(), BTreeSet::from([2, 3]));
    }

    #[test]
    fn test_evaluate_terminal_str() {
        let vars = vec![(1, "x".to_string())];
        let expression = BmaUpdateFunction::parse_with_hint("var(x)", &vars).unwrap();
        let valuation = BTreeMap::from([(1, d(5))]);
        let result = expression.evaluate_raw(&valuation).unwrap();
        assert_eq!(result, d(5));
    }

    #[test]
    fn test_evaluate_terminal_int() {
        let expression = BmaUpdateFunction::try_from("7").unwrap();
        let valuation = BTreeMap::new();
        let result = expression.evaluate_raw(&valuation).unwrap();
        assert_eq!(result, d(7));
    }

    #[test]
    fn test_evaluate_arithmetic_plus() {
        let expression = BmaUpdateFunction::try_from("2 + 3").unwrap();
        let result = expression.evaluate_raw(&BTreeMap::default()).unwrap();
        assert_eq!(result, d(5));
    }

    #[test]
    fn test_evaluate_arithmetic_mult() {
        let vars = vec![(1, "x".to_string())];
        let expression = BmaUpdateFunction::parse_with_hint("4 * var(x)", &vars).unwrap();
        let valuation = BTreeMap::from([(1, d(2))]);
        let result = expression.evaluate_raw(&valuation).unwrap();
        assert_eq!(result, d(8));
    }

    #[test]
    fn test_evaluate_unary_abs() {
        let expression = BmaUpdateFunction::try_from("abs(5 - 10)").unwrap();
        let result = expression.evaluate_raw(&BTreeMap::default()).unwrap();
        assert_eq!(result, d(5));
    }

    #[test]
    fn test_evaluate_aggregation_avg() {
        let expression = BmaUpdateFunction::try_from("avg(1, 2, 3)").unwrap();
        let result = expression.evaluate_raw(&BTreeMap::default()).unwrap();
        assert_eq!(result, d(2));
    }

    #[test]
    fn test_evaluate_aggregation_max() {
        let expression = BmaUpdateFunction::try_from("max(1, 4, 3)").unwrap();
        let result = expression.evaluate_raw(&BTreeMap::default()).unwrap();
        assert_eq!(result, d(4));
    }

    #[test]
    fn test_evaluate_aggregation_min() {
        let expression = BmaUpdateFunction::try_from("min(1, 2 - 4, 3)").unwrap();
        let result = expression.evaluate_raw(&BTreeMap::default()).unwrap();
        assert_eq!(result, Decimal::from(-2));
    }

    #[test]
    fn test_build_fn_table_binary_and() {
        let model = and_model();

        let result_table = model.network().build_function_table(1).unwrap();
        let expected_table = prepare_truth_table(&[1, 2], &[0, 0, 0, 1]);

        assert_eq!(result_table, expected_table);
    }

    #[test]
    fn test_build_fn_table_ternary() {
        let model = complex_model();

        let expected_table = prepare_truth_table(&[1, 2, 3], &[1, 0, 0, 0, 1, 1, 1, 1]);
        let result_table = model.network().build_function_table(1).unwrap();

        assert_eq!(result_table, expected_table);
    }

    /// A simple wrapper to easily put together a boolean `FunctionTable` (a truth table).
    /// This is meant to be used for testing purposes.
    ///
    /// You provide a vector of N variable IDs (will be sorted, so ideally sort beforehand
    /// already) and a vector of 2^N function values (0 or 1).
    /// The table starts with zero valuation at index 0, and going up to the ones valuation,
    /// last variable updates first. For instance, in binary case, valuations are generated in
    /// the order: 00, 01, 10, 11.
    fn prepare_truth_table(var_ids: &[u32], fn_values: &[u32]) -> FunctionTable {
        let mut function_table = Vec::new();
        let mut var_ids = var_ids.to_vec();
        var_ids.sort_unstable();
        let num_vars = var_ids.len();
        let num_rows = 1 << num_vars; // 2^N
        assert_eq!(
            fn_values.len(),
            num_rows,
            "Function values length does not match the number of rows."
        );

        for (i, fn_value) in fn_values.iter().enumerate().take(num_rows) {
            let mut valuation = BTreeMap::new();
            for (j, var_id) in var_ids.iter().rev().enumerate().take(num_vars) {
                let value = (i >> j) & 1;
                valuation.insert(*var_id, u32::try_from(value).unwrap());
            }
            function_table.push((valuation, *fn_value));
        }
        function_table
    }

    #[test]
    fn evaluation_errors_of_a_function() {
        use crate::update_function::{AggregateFn, BmaExpressionNodeData};

        let evaluate = |text: &str| {
            let function = BmaUpdateFunction::try_from(text).unwrap();
            function.evaluate_raw(&BTreeMap::from([(1, d(0))]))
        };
        assert_eq!(evaluate("1 / var(1)"), Err(EvaluationError::DivisionByZero));
        assert_eq!(
            evaluate("1 + var(2)"),
            Err(EvaluationError::MissingInput { var_id: 2 })
        );
        // The error of the left-most argument is reported.
        assert_eq!(
            evaluate("min(1, var(3), 1 / 0)"),
            Err(EvaluationError::MissingInput { var_id: 3 })
        );
        for function in [AggregateFn::Min, AggregateFn::Max, AggregateFn::Avg] {
            let empty = BmaExpressionNodeData::Aggregation(function, Vec::new());
            assert_eq!(
                BmaUpdateFunction::from(empty).evaluate_raw(&BTreeMap::new()),
                Err(EvaluationError::EmptyAggregation {
                    function: function.to_string()
                })
            );
        }
    }

    #[test]
    fn overflow_is_an_error() {
        // About 7.92e28, just below the largest decimal.
        let large = "(2000000000 * 2000000000 * 1980000000 * 10)";
        for (text, operator) in [
            (format!("{large} + {large}"), "+"),
            (format!("0 - {large} - {large}"), "-"),
            (format!("{large} * 2"), "*"),
            (format!("{large} / (1 / 2)"), "/"),
            (format!("avg({large}, {large})"), "avg"),
        ] {
            let function = BmaUpdateFunction::try_from(text.as_str()).unwrap();
            let expected = EvaluationError::Overflow {
                operator: operator.to_string(),
            };
            assert_eq!(
                function.evaluate_raw(&BTreeMap::new()),
                Err(expected.clone()),
                "{text}"
            );
            let variable = BmaVariable::new_boolean(1, "a", Some(function));
            let network = BmaNetwork::new(vec![variable], Vec::new());
            assert_eq!(network.evaluate(1, &BTreeMap::new()), Err(expected));
        }

        // A large result that is still a decimal is truncated to the range of the variable.
        for (text, expected) in [(large.to_string(), 3), (format!("0 - {large}"), 1)] {
            let function = BmaUpdateFunction::try_from(text.as_str()).unwrap();
            let variable = BmaVariable::new(1, "a", (1, 3), Some(function));
            let network = BmaNetwork::new(vec![variable], Vec::new());
            assert_eq!(network.evaluate(1, &BTreeMap::new()), Ok(expected));
        }
    }

    #[test]
    fn order_of_arguments_is_kept() {
        for (text, expected) in [
            ("7 - 2", 5),
            ("(7 - 2) - (3 - 1)", 3),
            ("12 / 3 / 2", 2),
            ("avg(1, 2 + 1, 5) - min(4, 2) + max(1, 6 / 2)", 4),
            ("ceil(3 / 2) + floor(3 / 2) + abs(1 - 4)", 6),
        ] {
            let function = BmaUpdateFunction::try_from(text).unwrap();
            assert_eq!(function.evaluate_raw(&BTreeMap::new()), Ok(d(expected)));
        }
    }

    #[test]
    fn evaluation_errors_of_a_network() {
        use crate::Formula;
        use crate::update_function::EvaluationError as E;

        let function = |text: &str| Some(BmaUpdateFunction::try_from(text).unwrap());
        let invalid = BmaUpdateFunction::try_from("1 +").unwrap_err();
        let network = BmaNetwork::new(
            vec![
                BmaVariable::new_boolean(1, "missing", None),
                BmaVariable::from_parts(
                    2,
                    "invalid".to_string(),
                    (0, 1),
                    Some(Formula::Invalid(invalid.clone())),
                ),
                BmaVariable::new_boolean(3, "division", function("1 / 0")),
                BmaVariable::new(4, "negative", (2, 2), function("0 - 1")),
                BmaVariable::new(
                    5,
                    "negative_constant",
                    (2, 2),
                    Some(BmaUpdateFunction::mk_constant(-1)),
                ),
                BmaVariable::new(6, "mismatch", (2, 2), function("1")),
                BmaVariable::new_boolean(7, "orphan", None),
            ],
            vec![BmaRelationship::new_activator(1, 42, 7)],
        );
        let no_input = BTreeMap::new();

        assert_eq!(
            network.evaluate(42, &no_input),
            Err(E::UnknownVariable { var_id: 42 })
        );
        assert_eq!(
            network.evaluate(3, &BTreeMap::from([(42, 1)])),
            Err(E::UnknownVariable { var_id: 42 })
        );
        assert_eq!(
            network.evaluate(1, &no_input),
            Err(E::MissingUpdateFunction { var_id: 1 })
        );
        assert_eq!(network.evaluate(3, &no_input), Err(E::DivisionByZero));
        let invalid_formula = E::InvalidFormula {
            var_id: 2,
            source: Box::new(invalid),
        };
        assert_eq!(network.evaluate(2, &no_input), Err(invalid_formula.clone()));

        assert_eq!(network.build_function_table(2), Err(invalid_formula));
        assert_eq!(
            network.build_function_table(42),
            Err(E::UnknownVariable { var_id: 42 })
        );
        assert_eq!(
            network.build_function_table(7),
            Err(E::UnknownVariable { var_id: 42 })
        );
        assert_eq!(
            network.build_function_table(3),
            Err(E::Evaluation {
                expression: "(1 / 0)".to_string(),
                source: Box::new(E::DivisionByZero)
            })
        );
        // A constant variable takes its only level when the function is not a literal.
        assert_eq!(
            network.build_function_table(4),
            Ok(vec![(BTreeMap::new(), 2)])
        );
        assert_eq!(
            network.build_function_table(5),
            Err(E::NegativeConstant { value: -1 })
        );
        assert_eq!(
            network.build_function_table(6),
            Err(E::ConstantMismatch { value: 1, level: 2 })
        );
    }

    /// A network where the variable `0` has `regulators` regulators with four levels each.
    fn network_with_regulators(regulators: u32) -> BmaNetwork {
        let mut variables = vec![BmaVariable::new(0, "target", (0, 3), None)];
        let mut relationships = Vec::new();
        for id in 1..=regulators {
            variables.push(BmaVariable::new(id, &format!("v{id}"), (0, 3), None));
            relationships.push(BmaRelationship::new_activator(id, id, 0));
        }
        BmaNetwork::new(variables, relationships)
    }

    #[test]
    fn function_tables_can_be_cancelled() {
        let network = network_with_regulators(3);
        assert_eq!(network.build_function_table(0).unwrap().len(), 64);

        // This table has 4^20 rows, so the test only ends if the timeout works.
        let large = network_with_regulators(20);
        let timeout = std::time::Duration::from_millis(20);
        let result = cancel_this::on_timeout(timeout, || large.build_function_table(0));
        assert!(matches!(result, Err(EvaluationError::Cancelled(_))));
    }

    /// A cancellation is not a problem of the model, so a validation never reports it.
    #[test]
    fn validation_ignores_cancellation() {
        let network = network_with_regulators(2);
        let trigger = cancel_this::CancelAtomic::new();
        trigger.cancel();
        let problems: Result<_, cancel_this::Cancelled> =
            cancel_this::on_atomic(trigger, || Ok(network.validate()));
        assert_eq!(problems.unwrap(), network.validate());
    }

    #[test]
    fn input_valuations_cover_all_levels_in_order() {
        let a = BmaVariable::new(1, "a", (0, 1), None);
        let b = BmaVariable::new(2, "b", (2, 4), None);
        let levels = |variables: &[&BmaVariable]| -> Vec<Vec<u32>> {
            let valuations = super::generate_input_valuations(variables);
            valuations.map(|v| v.into_values().collect()).collect()
        };
        let expected = [[0, 2], [0, 3], [0, 4], [1, 2], [1, 3], [1, 4]];
        assert_eq!(levels(&[&a, &b]), expected);
        // The only combination of no variables is the empty one.
        assert_eq!(levels(&[]), [Vec::<u32>::new()]);
        let invalid = BmaVariable::new(3, "c", (1, 0), None);
        assert_eq!(levels(&[&a, &invalid]), Vec::<Vec<u32>>::new());
    }
}
