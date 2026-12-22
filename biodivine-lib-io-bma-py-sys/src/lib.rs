//! Thin PyO3 wrappers of the BMA model library.
//!
//! One Python class per public Rust item of `biodivine-lib-io-bma`, exposed through
//! [`register`], which the Python extension of the `biodivine-py` repository calls to build
//! its `biodivine_sys.io_bma` module. The wrappers mirror the library **without** its
//! `param-bn` feature: the conversions to `biodivine-lib-param-bn` are not reachable from
//! Python through this crate, and a gate of the repository's verify script asserts that
//! `biodivine-lib-param-bn` is absent from this crate's dependency graph.
//!
//! What the wrappers cover:
//!
//! - [`PyBmaModel`] — the model: the network, the layout and the metadata; reading from and
//!   writing to the JSON and XML file formats, evaluation of a variable's update function, and
//!   the report of what the XML format cannot express;
//! - [`PyBmaNetwork`], [`PyBmaVariable`], [`PyBmaRelationship`] — the network and its parts,
//!   with the editing methods that the library's own API carries;
//! - [`PyBmaLayout`], [`PyBmaLayoutVariable`], [`PyBmaLayoutContainer`] — the layout, read
//!   through the model;
//! - [`PyBmaUpdateFunction`], [`PyFormula`], [`PyInvalidExpression`] — the update functions:
//!   parsing, printing, evaluation, and the data of a formula the parser refused;
//! - [`PyBmaDecimal`] — the exact decimal number at the library's API boundary;
//! - the exception hierarchy of [`errors`]: `BmaError` and its four subclasses.
//!
//! The deprecated surface of the library (the reporter plumbing, `get_regulators`,
//! `get_max_var_level`) is deliberately not wrapped.
//!
//! The GIL is released around every read, write, parse and evaluation.
//!
//! # Example
//!
//! Read a model from its JSON text and write it back:
//!
//! ```
//! use biodivine_lib_io_bma_py_sys::register;
//! use pyo3::prelude::*;
//! use pyo3::types::PyModule;
//!
//! # fn main() -> PyResult<()> {
//! Python::attach(|py| {
//!     let module = PyModule::new(py, "io_bma_demo")?;
//!     register(&module)?;
//!     let model = module
//!         .getattr("BmaModel")?
//!         .call_method1(
//!             "from_json_string",
//!             (r#"{"Model":{"Name":"demo","Variables":[{"Name":"a","Id":1,"RangeFrom":0,"RangeTo":1,"Formula":"1"}],"Relationships":[]},"Layout":{}}"#,),
//!         )?;
//!     let text: String = model.call_method0("to_json_string")?.extract()?;
//!     assert!(text.contains("demo"));
//!     Ok(())
//! })
//! # }
//! ```

#![warn(missing_docs)]

pub mod errors;

mod decimal;
mod layout;
mod model;
mod update_function;

pub use decimal::PyBmaDecimal;
pub use layout::{PyBmaLayout, PyBmaLayoutContainer, PyBmaLayoutVariable};
pub use model::{PyBmaModel, PyBmaNetwork, PyBmaRelationship, PyBmaVariable};
pub use update_function::{PyBmaUpdateFunction, PyFormula, PyInvalidExpression};

use pyo3::prelude::*;
use pyo3::types::PyModule;
use std::hash::{DefaultHasher, Hash, Hasher};

/// The `__hash__` of the immutable classes: equal values have equal hashes.
fn hash_value(value: &impl Hash) -> u64 {
    let mut hasher = DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}

/// Registers every class, exception and function of the wrappers on `module`.
///
/// The extension of the `biodivine-py` repository calls this once per module; the module's
/// Python name is `biodivine_sys.io_bma`.
pub fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    // The version of the library the wrappers wrap, as every submodule of the extension reports.
    module.add("__version__", biodivine_lib_io_bma::VERSION)?;
    errors::register(module)?;
    module.add_class::<PyBmaModel>()?;
    module.add_class::<PyBmaNetwork>()?;
    module.add_class::<PyBmaVariable>()?;
    module.add_class::<PyBmaRelationship>()?;
    module.add_class::<PyBmaLayout>()?;
    module.add_class::<PyBmaLayoutVariable>()?;
    module.add_class::<PyBmaLayoutContainer>()?;
    module.add_class::<PyBmaUpdateFunction>()?;
    module.add_class::<PyFormula>()?;
    module.add_class::<PyInvalidExpression>()?;
    module.add_class::<PyBmaDecimal>()?;
    Ok(())
}
