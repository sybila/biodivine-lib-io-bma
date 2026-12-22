//! Update functions of BMA variables: parsing, printing, inspection and evaluation.
//!
//! [`BmaUpdateFunction`] is a parsed function. It is a tree of [`BmaExpressionNodeData`] nodes,
//! made of the operators [`ArithOp`], [`UnaryFn`] and [`AggregateFn`], and of the [`Literal`]
//! values. A text that is not a function gives an [`InvalidBmaExpression`], and an evaluation
//! that fails gives an [`EvaluationError`].
//!
//! The functions of a model are usually evaluated through
//! [`BmaNetwork::evaluate`](crate::BmaNetwork::evaluate), which also adjusts the levels to the
//! ranges of the variables, or
//! [`BmaNetwork::build_function_table`](crate::BmaNetwork::build_function_table), which returns a
//! [`FunctionTable`].
//!
//! # Example
//!
//! The example parses a function that refers to one variable by its name and to another by its
//! id, lists its variables, and computes its value without any adjustment to a range.
//!
//! ```
//! use biodivine_lib_io_bma::BmaDecimal;
//! use biodivine_lib_io_bma::update_function::BmaUpdateFunction;
//! use std::collections::{BTreeMap, BTreeSet};
//!
//! let names = [(1, "A".to_string()), (2, "B".to_string())];
//! let function = BmaUpdateFunction::parse_with_hint("avg(var(A), var(2)) + 1", &names)?;
//!
//! assert_eq!(function.collect_variables(), BTreeSet::from([1, 2]));
//! assert_eq!(function.to_string(), "(avg(var(1), var(2)) + 1)");
//!
//! let levels = BTreeMap::from([(1, BmaDecimal::from(1)), (2, BmaDecimal::from(2))]);
//! assert_eq!(function.evaluate_raw(&levels)?.to_f64(), 2.5);
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

mod bma_update_function;
mod expression_enums;
mod expression_node_data;

mod bma_expression_error;
mod bma_update_function_evaluation;
mod expression_default_builder;
mod expression_parser;
mod expression_token;

pub use bma_update_function::BmaUpdateFunction;
pub use expression_enums::{AggregateFn, ArithOp, Literal, UnaryFn};
pub use expression_node_data::BmaExpressionNodeData;

pub use bma_expression_error::InvalidBmaExpression;
pub(crate) use bma_expression_error::ParserError;
pub(crate) use expression_default_builder::create_default_update_fn;

pub use bma_update_function_evaluation::{EvaluationError, FunctionTable};

#[cfg(test)]
mod deep_formula_tests;

#[cfg(test)]
mod tests {
    use crate::update_function::BmaUpdateFunction;
    use crate::{BmaLayout, BmaModel, BmaNetwork, BmaRelationship, BmaVariable};
    use std::collections::BTreeMap;

    /// Build a model with two variables, each having update function "a * b" (boolean AND on {0,1}).
    pub fn and_model() -> BmaModel {
        let expression = BmaUpdateFunction::try_from("var(1) * var(2)").unwrap();

        BmaModel::new(
            BmaNetwork::from_parts(
                String::new(),
                vec![
                    BmaVariable::new(1, "a", (0, 1), Some(expression.clone())),
                    BmaVariable::new(2, "b", (0, 1), Some(expression)),
                ],
                vec![
                    BmaRelationship::new_activator(100, 1, 1),
                    BmaRelationship::new_activator(101, 2, 1),
                    BmaRelationship::new_activator(102, 1, 2),
                    BmaRelationship::new_activator(103, 2, 2),
                ],
            ),
            BmaLayout::default(),
            BTreeMap::default(),
        )
    }

    /// Build a model with three variables, the first having a complex update function.
    pub fn complex_model() -> BmaModel {
        let expression =
            BmaUpdateFunction::try_from("var(1) + (1 - min((var(2) + var(3)), 1))").unwrap();

        BmaModel::new(
            BmaNetwork::from_parts(
                String::new(),
                vec![
                    BmaVariable::new(1, "a", (0, 1), Some(expression)),
                    BmaVariable::new(2, "b", (0, 1), None),
                    BmaVariable::new(3, "c", (0, 1), None),
                ],
                vec![
                    BmaRelationship::new_activator(100, 1, 1),
                    BmaRelationship::new_activator(101, 2, 1),
                    BmaRelationship::new_activator(102, 3, 1),
                ],
            ),
            BmaLayout::default(),
            BTreeMap::default(),
        )
    }
}
