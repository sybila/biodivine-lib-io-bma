//! The Python exception hierarchy of the wrappers, and the mapping from the Rust errors.
//!
//! | Rust | Python | carries |
//! | --- | --- | --- |
//! | `BmaFormatError` | `BmaFormatError` | `kind`: `"json"` or `"xml"`, the format that failed |
//! | `EvaluationError` | `EvaluationError` | `kind`: a stable kebab-case code naming the failure, plus `var_id`, `function`, `expression`, `value` and `level` where the variant holds them |
//! | `InvalidBmaExpression` | `InvalidExpressionError` | `expression`, `position` and `message` of the formula the parser refused |
//! | every other typed error (`BmaNetworkError`, `BmaVariableError`, `BmaLayoutError`, `BmaModelError`) | `BmaEditError` | the message of the Rust error |
//!
//! Every class derives from `BmaError`, which derives from `Exception`: a caller that wants all
//! failures of the library catches `BmaError`; a caller that wants one kind catches that class.

use pyo3::create_exception;
use pyo3::exceptions::PyException;
use pyo3::prelude::*;
use pyo3::types::PyModule;

create_exception!(
    biodivine_sys.io_bma,
    BmaError,
    PyException,
    "Base class of every error the BMA bindings raise."
);
create_exception!(
    biodivine_sys.io_bma,
    BmaFormatError,
    BmaError,
    "A BMA document could not be read or written. The exception carries `kind`: `\"json\"` or \
     `\"xml\"`, the file format that failed."
);
create_exception!(
    biodivine_sys.io_bma,
    EvaluationError,
    BmaError,
    "The evaluation of an update function failed. The exception carries `kind`: a stable \
     kebab-case code (`\"missing-input\"`, `\"division-by-zero\"`, `\"overflow\"`, `\"empty-aggregation\"`, \
     `\"unknown-variable\"`, `\"invalid-formula\"`, `\"missing-update-function\"`, \
     `\"negative-constant\"`, `\"constant-mismatch\"`, `\"evaluation\"`), and the data of the \
     failure: `var_id`, `function`, `expression`, `value` and `level`, each `None` when the \
     kind does not carry it."
);
create_exception!(
    biodivine_sys.io_bma,
    InvalidExpressionError,
    BmaError,
    "An update function formula could not be parsed. The exception carries `expression` (the \
     text the parser refused), `position` (where in it the parser stopped) and `message` (what \
     it expected there)."
);
create_exception!(
    biodivine_sys.io_bma,
    BmaEditError,
    BmaError,
    "An editing or validation operation failed: a name was rejected, a variable or \
     relationship id was not found, or a model was edited into an invalid state. The message is \
     the Rust error's own."
);

/// Builds the `BmaFormatError` exception for a Rust format error, with the format that failed
/// as its `kind` attribute.
pub(crate) fn format_error_to_pyerr(
    py: Python<'_>,
    error: &biodivine_lib_io_bma::BmaFormatError,
) -> PyErr {
    let kind = match error {
        biodivine_lib_io_bma::BmaFormatError::Json { .. } => "json",
        biodivine_lib_io_bma::BmaFormatError::Xml { .. } => "xml",
        // The enum is `#[non_exhaustive]`; the message still says what happened.
        _ => "unknown",
    };
    let err = BmaFormatError::new_err(error.to_string());
    // `PyErr::value` is always present for an exception built from a class.
    let value = err.value(py);
    let _ = value.setattr("kind", kind);
    err
}

/// Builds the `EvaluationError` exception for a Rust evaluation error, with the kind of the
/// failure and whatever data the variant carries.
pub(crate) fn evaluation_error_to_pyerr(
    py: Python<'_>,
    error: &biodivine_lib_io_bma::update_function::EvaluationError,
) -> PyErr {
    use biodivine_lib_io_bma::update_function::EvaluationError as RustEvaluationError;

    if let RustEvaluationError::Cancelled(cancelled) = error {
        return cancelled.clone().into();
    }

    let (kind, var_id, function, expression, value, level) = match error {
        RustEvaluationError::MissingInput { var_id } => {
            ("missing-input", Some(*var_id), None, None, None, None)
        }
        RustEvaluationError::DivisionByZero => ("division-by-zero", None, None, None, None, None),
        RustEvaluationError::Overflow { operator } => {
            ("overflow", None, Some(operator.clone()), None, None, None)
        }
        RustEvaluationError::EmptyAggregation { function } => (
            "empty-aggregation",
            None,
            Some(function.clone()),
            None,
            None,
            None,
        ),
        RustEvaluationError::UnknownVariable { var_id } => {
            ("unknown-variable", Some(*var_id), None, None, None, None)
        }
        RustEvaluationError::InvalidFormula { var_id, source } => (
            "invalid-formula",
            Some(*var_id),
            None,
            Some(source.expression_text().to_owned()),
            None,
            None,
        ),
        RustEvaluationError::MissingUpdateFunction { var_id } => (
            "missing-update-function",
            Some(*var_id),
            None,
            None,
            None,
            None,
        ),
        RustEvaluationError::NegativeConstant { value } => (
            "negative-constant",
            None,
            None,
            None,
            Some(i64::from(*value)),
            None,
        ),
        RustEvaluationError::ConstantMismatch { value, level } => (
            "constant-mismatch",
            None,
            None,
            None,
            Some(i64::from(*value)),
            Some(*level),
        ),
        RustEvaluationError::Evaluation {
            expression,
            source: _,
        } => (
            "evaluation",
            None,
            None,
            Some(expression.clone()),
            None,
            None,
        ),
        // The enum is `#[non_exhaustive]`; a future variant still raises with its message.
        _ => ("unknown", None, None, None, None, None),
    };
    let err = EvaluationError::new_err(error.to_string());
    let value_obj = err.value(py);
    let _ = value_obj.setattr("kind", kind);
    let _ = value_obj.setattr("var_id", var_id);
    let _ = value_obj.setattr("function", function);
    let _ = value_obj.setattr("expression", expression);
    let _ = value_obj.setattr("value", value);
    let _ = value_obj.setattr("level", level);
    err
}

/// Builds the `InvalidExpressionError` exception for a formula the parser refused.
pub(crate) fn invalid_expression_to_pyerr(
    py: Python<'_>,
    error: &biodivine_lib_io_bma::update_function::InvalidBmaExpression,
) -> PyErr {
    let err = InvalidExpressionError::new_err(error.to_string());
    let value = err.value(py);
    let _ = value.setattr("expression", error.expression_text());
    let _ = value.setattr(
        "position",
        u64::try_from(error.position()).unwrap_or(u64::MAX),
    );
    let _ = value.setattr("message", error.message());
    err
}

/// Builds the `BmaEditError` exception for any of the editing and validation errors.
pub(crate) fn edit_error_to_pyerr(error: impl std::fmt::Display) -> PyErr {
    BmaEditError::new_err(error.to_string())
}

/// Adds every exception class of the hierarchy to `module`, under its Python name.
pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    let py = module.py();
    module.add("BmaError", py.get_type::<BmaError>())?;
    module.add("BmaFormatError", py.get_type::<BmaFormatError>())?;
    module.add("EvaluationError", py.get_type::<EvaluationError>())?;
    module.add(
        "InvalidExpressionError",
        py.get_type::<InvalidExpressionError>(),
    )?;
    module.add("BmaEditError", py.get_type::<BmaEditError>())?;
    Ok(())
}

/// The result type the wrappers of this module return.
pub(crate) type Result<T> = std::result::Result<T, PyErr>;
