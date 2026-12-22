//! Bad input raises structured errors: the exception class, the attributes the Rust error
//! carries, and the evaluation errors of a model read through the wrapper.

mod common;

use pyo3::prelude::*;
use pyo3::types::PyDict;

use biodivine_lib_io_bma_py_sys::errors::{
    BmaEditError, BmaError, BmaFormatError, EvaluationError, InvalidExpressionError,
};

/// A hand-written minimal model (see `test-inputs/README.md`): variable 1 divides by
/// variable 2, so evaluating it with variable 2 at level zero divides by zero.
const DIVISION_FIXTURE: &str = r#"{"Model":{"Name":"division","Variables":[{"Name":"a","Id":1,"RangeFrom":0,"RangeTo":1,"Formula":"1/var(2)"},{"Name":"b","Id":2,"RangeFrom":0,"RangeTo":1,"Formula":"1"}],"Relationships":[]},"Layout":{}}"#;

/// A hand-written minimal model (see `test-inputs/README.md`) whose formula the parser refuses.
const BROKEN_FORMULA_FIXTURE: &str = r#"{"Model":{"Name":"broken","Variables":[{"Name":"a","Id":1,"RangeFrom":0,"RangeTo":1,"Formula":"a &"}],"Relationships":[]},"Layout":{}}"#;

/// A bad JSON document raises `BmaFormatError` with `kind = "json"`, under the `BmaError` base.
#[test]
fn bad_json_raises_a_structured_format_error() {
    Python::attach(|py| {
        let io = common::bma_module(py).expect("the module registers");
        let err = io
            .getattr("BmaModel")
            .expect("the class")
            .call_method1("from_json_string", ("this is not a BMA document",))
            .expect_err("the bad JSON is refused");

        assert!(
            err.is_instance_of::<BmaError>(py),
            "the error derives from BmaError"
        );
        assert!(
            err.is_instance_of::<BmaFormatError>(py),
            "the error is the format error, got {err}"
        );
        let value = err.value(py);
        assert_eq!(
            value
                .getattr("kind")
                .expect("the kind attribute")
                .extract::<String>()
                .expect("a string"),
            "json"
        );
        assert!(
            !err.to_string().is_empty(),
            "the message says what is wrong and where"
        );
    });
}

/// A bad XML document raises `BmaFormatError` with `kind = "xml"`.
#[test]
fn bad_xml_raises_a_structured_format_error() {
    Python::attach(|py| {
        let io = common::bma_module(py).expect("the module registers");
        let err = io
            .getattr("BmaModel")
            .expect("the class")
            .call_method1("from_xml_string", ("<<<this is not XML",))
            .expect_err("the bad XML is refused");

        assert!(
            err.is_instance_of::<BmaFormatError>(py),
            "the error is the format error, got {err}"
        );
        let value = err.value(py);
        assert_eq!(
            value
                .getattr("kind")
                .expect("the kind attribute")
                .extract::<String>()
                .expect("a string"),
            "xml"
        );
    });
}

/// A formula the parser refuses raises `InvalidExpressionError` carrying the text, the
/// position and the message.
#[test]
fn a_refused_formula_raises_the_expression_error() {
    Python::attach(|py| {
        let io = common::bma_module(py).expect("the module registers");
        let err = io
            .getattr("BmaUpdateFunction")
            .expect("the class")
            .call_method1("parse", ("a &", py.None()))
            .expect_err("the broken formula is refused");

        assert!(
            err.is_instance_of::<InvalidExpressionError>(py),
            "the error is the expression error, got {err}"
        );
        let value = err.value(py);
        assert_eq!(
            value
                .getattr("expression")
                .expect("the expression attribute")
                .extract::<String>()
                .expect("a string"),
            "a &"
        );
        let _position: usize = value
            .getattr("position")
            .expect("the position attribute")
            .extract()
            .expect("an integer");
        assert!(
            !value
                .getattr("message")
                .expect("the message attribute")
                .extract::<String>()
                .expect("a string")
                .is_empty(),
            "the message says what was expected"
        );
    });
}

/// A model whose formula does not read: reading keeps the broken formula, and evaluating it
/// raises `EvaluationError` with `kind = "invalid-formula"` and the variable it names.
#[test]
fn an_invalid_formula_survives_reading_and_raises_on_evaluation() {
    Python::attach(|py| {
        let io = common::bma_module(py).expect("the module registers");
        let model = io
            .getattr("BmaModel")
            .expect("the class")
            .call_method1("from_json_string", (BROKEN_FORMULA_FIXTURE,))
            .expect("the model reads: a broken formula is part of what the file says");

        // The formula is kept as the text it was written as, with its error.
        let variable = model
            .getattr("network")
            .expect("the network")
            .getattr("variables")
            .expect("the variables")
            .get_item(0)
            .expect("the first variable");
        let formula = variable.getattr("formula").expect("the formula");
        assert!(
            !formula
                .getattr("is_valid")
                .expect("is_valid")
                .extract::<bool>()
                .expect("a boolean"),
            "the broken formula is kept as invalid"
        );
        let error = formula.getattr("error").expect("the error");
        assert!(
            error
                .getattr("position")
                .expect("the position")
                .extract::<usize>()
                .is_ok(),
            "the error carries the position"
        );

        let err = model
            .call_method1("evaluate", (1u32, PyDict::new(py)))
            .expect_err("the evaluation of a broken formula is refused");
        assert!(
            err.is_instance_of::<EvaluationError>(py),
            "the error is the evaluation error, got {err}"
        );
        let value = err.value(py);
        assert_eq!(
            value
                .getattr("kind")
                .expect("the kind attribute")
                .extract::<String>()
                .expect("a string"),
            "invalid-formula"
        );
        assert_eq!(
            value
                .getattr("var_id")
                .expect("the var_id attribute")
                .extract::<u32>()
                .expect("an integer"),
            1
        );
    });
}

/// Evaluation against a valuation that lacks a variable raises `EvaluationError` with
/// `kind = "missing-input"` and the variable it names.
#[test]
fn a_missing_valuation_entry_raises_the_evaluation_error() {
    Python::attach(|py| {
        let io = common::bma_module(py).expect("the module registers");
        let model = io
            .getattr("BmaModel")
            .expect("the class")
            .call_method1("from_json_string", (DIVISION_FIXTURE,))
            .expect("the fixture reads");

        // The division by zero is refused with its own kind.
        let valuation = PyDict::new(py);
        valuation.set_item(2u32, 0u32).expect("the entry sets");
        let err = model
            .call_method1("evaluate", (1u32, valuation))
            .expect_err("the division by zero is refused");
        assert!(err.is_instance_of::<EvaluationError>(py));
        let value = err.value(py);
        assert_eq!(
            value
                .getattr("kind")
                .expect("the kind attribute")
                .extract::<String>()
                .expect("a string"),
            "division-by-zero"
        );

        // The empty valuation lacks the variable the formula references.
        let err = model
            .call_method1("evaluate", (1u32, PyDict::new(py)))
            .expect_err("the empty valuation is refused");
        let value = err.value(py);
        assert_eq!(
            value
                .getattr("kind")
                .expect("the kind attribute")
                .extract::<String>()
                .expect("a string"),
            "missing-input"
        );
        assert_eq!(
            value
                .getattr("var_id")
                .expect("the var_id attribute")
                .extract::<u32>()
                .expect("an integer"),
            2
        );
    });
}

/// An editing error raises `BmaEditError`: a relationship whose target is no variable.
#[test]
fn an_editing_error_raises_the_edit_error() {
    Python::attach(|py| {
        let io = common::bma_module(py).expect("the module registers");
        let model = io
            .getattr("BmaModel")
            .expect("the class")
            .call_method1("from_json_string", (DIVISION_FIXTURE,))
            .expect("the fixture reads");
        let network = model.getattr("network").expect("the network");
        let relationship = io
            .getattr("BmaRelationship")
            .expect("the class")
            .call_method1("new_activator", (99u32, 2u32, 77u32))
            .expect("the relationship builds");
        let err = network
            .call_method1("add_relationship", (relationship,))
            .expect_err("the target is no variable of the network");
        assert!(
            err.is_instance_of::<BmaEditError>(py),
            "the error is the edit error, got {err}"
        );
    });
}
