//! The update functions of a BMA model: [`PyBmaUpdateFunction`], [`PyFormula`] and
//! [`PyInvalidExpression`].

use std::collections::BTreeMap;

use biodivine_lib_io_bma::Formula;
use biodivine_lib_io_bma::update_function::{BmaUpdateFunction, InvalidBmaExpression};
use pyo3::prelude::*;
use pyo3::types::{PyAny, PyDict};

use crate::decimal::PyBmaDecimal;
use crate::errors::{Result, evaluation_error_to_pyerr, invalid_expression_to_pyerr};

/// The data of a formula the BMA parser refused.
///
/// The mirror of `biodivine_lib_io_bma::update_function::InvalidBmaExpression`: the text the
/// parser refused, the position within it where the parser stopped, and what it expected there.
#[pyclass(
    module = "biodivine_sys.io_bma",
    frozen,
    from_py_object,
    name = "InvalidBmaExpression"
)]
#[derive(Debug, Clone)]
pub struct PyInvalidExpression {
    inner: InvalidBmaExpression,
}

#[pymethods]
impl PyInvalidExpression {
    /// The text the parser refused, as it was written.
    #[getter]
    fn expression(&self) -> &str {
        self.inner.expression_text()
    }

    /// The position within `expression` where the parser stopped.
    #[getter]
    fn position(&self) -> usize {
        self.inner.position()
    }

    /// What the parser expected at that position.
    #[getter]
    fn message(&self) -> &str {
        self.inner.message()
    }

    fn __str__(&self) -> String {
        self.inner.to_string()
    }

    fn __repr__(&self) -> String {
        format!("InvalidBmaExpression({:?})", self.inner.to_string())
    }

    fn __eq__(&self, other: &Bound<'_, PyAny>) -> bool {
        other
            .extract::<PyInvalidExpression>()
            .is_ok_and(|other| self.inner == other.inner)
    }

    fn __hash__(&self) -> u64 {
        crate::hash_value(&self.inner)
    }
}

impl From<InvalidBmaExpression> for PyInvalidExpression {
    fn from(inner: InvalidBmaExpression) -> Self {
        PyInvalidExpression { inner }
    }
}

/// The update formula of a variable, in either of the two states a read formula can be in:
/// parsed, or not.
///
/// The mirror of `biodivine_lib_io_bma::Formula`. A formula the parser cannot read is kept as
/// the text it was written as, together with the [`PyInvalidExpression`] that says why; a
/// formula built by hand is always valid.
#[pyclass(
    module = "biodivine_sys.io_bma",
    frozen,
    from_py_object,
    name = "Formula"
)]
#[derive(Debug, Clone)]
pub struct PyFormula {
    inner: Formula,
}

#[pymethods]
impl PyFormula {
    /// Whether the formula was parsed.
    #[getter]
    fn is_valid(&self) -> bool {
        self.inner.is_valid()
    }

    /// The formula as text: the parsed function printed with the library's own printer, or —
    /// for a refused formula — the text the format holds.
    #[getter]
    fn text(&self) -> String {
        match &self.inner {
            Formula::Valid(function) => function.to_string(),
            Formula::Invalid(invalid) => invalid.expression_text().to_owned(),
        }
    }

    /// The parsed function, or `None` when the formula was refused.
    #[getter]
    fn function(&self) -> Option<PyBmaUpdateFunction> {
        self.inner.as_valid().map(|function| PyBmaUpdateFunction {
            inner: function.clone(),
        })
    }

    /// The error that says why the formula was refused, or `None` when it was parsed.
    #[getter]
    fn error(&self) -> Option<PyInvalidExpression> {
        self.inner.as_invalid().map(|invalid| PyInvalidExpression {
            inner: invalid.clone(),
        })
    }

    fn __str__(&self) -> String {
        self.text()
    }

    fn __repr__(&self) -> String {
        if self.inner.is_valid() {
            format!("Formula(valid, {:?})", self.text())
        } else {
            format!("Formula(invalid, {:?})", self.text())
        }
    }

    fn __eq__(&self, other: &Bound<'_, PyAny>) -> bool {
        other
            .extract::<PyFormula>()
            .is_ok_and(|other| self.inner == other.inner)
    }

    fn __hash__(&self) -> u64 {
        crate::hash_value(&self.inner)
    }
}

impl From<Formula> for PyFormula {
    fn from(inner: Formula) -> Self {
        PyFormula { inner }
    }
}

/// An update function of the BMA arithmetic: the parsed formula tree.
///
/// The mirror of `biodivine_lib_io_bma::update_function::BmaUpdateFunction`. Parse one from its
/// text with its `parse` method, build the two trivial ones with `mk_constant` and
/// `mk_variable`, print one with its string form, and evaluate one against a valuation of
/// levels. The tree itself is
/// inspection-free through the string form; the constructors for the remaining node kinds take
/// the library's own enums, which the string form covers.
#[pyclass(
    module = "biodivine_sys.io_bma",
    frozen,
    from_py_object,
    name = "BmaUpdateFunction"
)]
#[derive(Debug, Clone)]
pub struct PyBmaUpdateFunction {
    pub(crate) inner: BmaUpdateFunction,
}

/// A valuation of the arguments of [`PyBmaUpdateFunction::evaluate`]: variable id to level.
fn valuation_from_dict(
    valuation: &Bound<'_, PyDict>,
) -> Result<BTreeMap<u32, biodivine_lib_io_bma::BmaDecimal>> {
    use biodivine_lib_io_bma::BmaDecimal;

    let mut out = BTreeMap::new();
    for (key, value) in valuation.iter() {
        let id = key.extract::<u32>()?;
        // A level is an integer or an exact decimal here; the network-level evaluation is the
        // one that normalises ranges.
        let level = if let Ok(level) = value.extract::<u32>() {
            BmaDecimal::from(level)
        } else {
            value.extract::<PyBmaDecimal>()?.into_inner()
        };
        out.insert(id, level);
    }
    Ok(out)
}

#[pymethods]
impl PyBmaUpdateFunction {
    /// Parse an update function from its text.
    ///
    /// `variable_id_hint` maps variable ids to their names, because a formula may reference a
    /// variable by either; `None` (or an empty mapping) allows only id references. A name
    /// shared by several variables cannot be used.
    ///
    /// Raises:
    ///     InvalidExpressionError: if the text is not a formula the grammar reads.
    #[staticmethod]
    fn parse(
        py: Python<'_>,
        expression: String,
        variable_id_hint: Option<BTreeMap<u32, String>>,
    ) -> Result<Self> {
        let hint: Vec<(u32, String)> = variable_id_hint.unwrap_or_default().into_iter().collect();
        let result =
            py.detach(move || BmaUpdateFunction::parse_with_hint(&expression, hint.as_slice()));
        match result {
            Ok(function) => Ok(PyBmaUpdateFunction { inner: function }),
            Err(error) => Err(invalid_expression_to_pyerr(py, &error)),
        }
    }

    /// The constant function with the value `value`.
    #[staticmethod]
    fn mk_constant(value: i32) -> Self {
        PyBmaUpdateFunction {
            inner: BmaUpdateFunction::mk_constant(value),
        }
    }

    /// The function that reads the level of the variable `var_id`.
    #[staticmethod]
    fn mk_variable(var_id: u32) -> Self {
        PyBmaUpdateFunction {
            inner: BmaUpdateFunction::mk_variable(var_id),
        }
    }

    /// The integer value of the function when it is a single constant, otherwise `None`. A
    /// function such as `1 - 1` is not a single constant.
    #[getter]
    fn as_constant(&self) -> Option<i32> {
        self.inner.as_constant()
    }

    /// The identifiers of the variables the function reads, in increasing order.
    fn collect_variables(&self) -> Vec<u32> {
        self.inner.collect_variables().into_iter().collect()
    }

    /// Evaluate the function against a valuation of levels, without the range normalisation
    /// the network applies. The valuation maps variable ids to levels (integers) or to
    /// [`BmaDecimal`](crate::PyBmaDecimal) values.
    ///
    /// Raises:
    ///     EvaluationError: if the valuation lacks a variable, an arithmetic operation does
    ///         not exist, or the function holds a constant that contradicts its variable.
    fn evaluate(&self, py: Python<'_>, valuation: &Bound<'_, PyDict>) -> Result<PyBmaDecimal> {
        let table = valuation_from_dict(valuation)?;
        let function = self.inner.clone();
        let result = py.detach(move || function.evaluate_raw(&table));
        result
            .map(PyBmaDecimal::from)
            .map_err(|error| evaluation_error_to_pyerr(py, &error))
    }

    /// The formula as text, with the library's own printer.
    fn __str__(&self) -> String {
        self.inner.to_string()
    }

    fn __repr__(&self) -> String {
        format!("BmaUpdateFunction({:?})", self.inner.to_string())
    }

    fn __eq__(&self, other: &Bound<'_, PyAny>) -> bool {
        other
            .extract::<PyBmaUpdateFunction>()
            .is_ok_and(|other| self.inner == other.inner)
    }

    fn __hash__(&self) -> u64 {
        crate::hash_value(&self.inner)
    }
}

impl From<BmaUpdateFunction> for PyBmaUpdateFunction {
    fn from(inner: BmaUpdateFunction) -> Self {
        PyBmaUpdateFunction { inner }
    }
}
