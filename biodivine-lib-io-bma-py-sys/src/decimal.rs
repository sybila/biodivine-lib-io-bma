//! [`PyBmaDecimal`], the wrapper of the decimal number at the library's API boundary.

use biodivine_lib_io_bma::BmaDecimal;
use pyo3::prelude::*;
use pyo3::types::PyAny;

use crate::errors::Result;

/// A decimal number of the BMA library's API.
///
/// The mirror of `biodivine_lib_io_bma::BmaDecimal`. Build one with the constructor (from a
/// `float`), `from_str` or `from_f64`; read one with `to_f64` or its string form. Decimals
/// built with `from_str` hold exactly the number in the text.
#[pyclass(
    module = "biodivine_sys.io_bma",
    frozen,
    from_py_object,
    name = "BmaDecimal"
)]
#[derive(Debug, Clone, Copy)]
pub struct PyBmaDecimal {
    inner: BmaDecimal,
}

#[pymethods]
impl PyBmaDecimal {
    /// The decimal closest to the `float` `value`.
    ///
    /// Raises:
    ///     ValueError: if `value` is not finite, or its magnitude is too large for a decimal
    ///         (above roughly `7.9e28`).
    #[new]
    fn new(value: f64) -> Result<Self> {
        BmaDecimal::from_f64(value)
            .map(|inner| PyBmaDecimal { inner })
            .ok_or_else(|| {
                pyo3::exceptions::PyValueError::new_err(format!(
                    "{value} is not finite, or it is too large for a decimal"
                ))
            })
    }

    /// The decimal from its text, when the text is a decimal number.
    ///
    /// Raises:
    ///     ValueError: if `value` is not a decimal number.
    #[staticmethod]
    fn from_str(value: &str) -> Result<Self> {
        BmaDecimal::from_str(value)
            .map(|inner| PyBmaDecimal { inner })
            .ok_or_else(|| {
                pyo3::exceptions::PyValueError::new_err(format!(
                    "{value:?} is not a decimal number"
                ))
            })
    }

    /// The decimal closest to the `float` `value`.
    ///
    /// Returns:
    ///     BmaDecimal or None: `None` when `value` is not finite, or its magnitude is too large
    ///     for a decimal (above roughly `7.9e28`).
    #[staticmethod]
    fn from_f64(value: f64) -> Option<Self> {
        BmaDecimal::from_f64(value).map(|inner| PyBmaDecimal { inner })
    }

    /// The decimal as a `float` (lossy beyond the precision of the decimal).
    #[getter]
    // PyO3 forbids moving `self` out of the interpreter, so the lint's suggested signature is
    // not available here.
    #[allow(clippy::wrong_self_convention)]
    fn to_f64(&self) -> f64 {
        self.inner.to_f64()
    }

    /// The decimal as its exact written text.
    fn __str__(&self) -> String {
        self.inner.to_string()
    }

    fn __repr__(&self) -> String {
        format!("BmaDecimal({:?})", self.inner.to_string())
    }

    fn __eq__(&self, other: &Bound<'_, PyAny>) -> bool {
        other
            .extract::<PyBmaDecimal>()
            .is_ok_and(|other| self.inner == other.inner)
    }

    fn __hash__(&self) -> u64 {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let mut hasher = DefaultHasher::new();
        self.inner.hash(&mut hasher);
        hasher.finish()
    }
}

impl From<BmaDecimal> for PyBmaDecimal {
    fn from(inner: BmaDecimal) -> Self {
        PyBmaDecimal { inner }
    }
}

impl PyBmaDecimal {
    /// The wrapped Rust decimal.
    pub(crate) fn into_inner(self) -> BmaDecimal {
        self.inner
    }
}
