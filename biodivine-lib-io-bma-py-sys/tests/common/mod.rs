//! Shared test helpers: the registered module every test drives.

#![allow(dead_code)]

use biodivine_lib_io_bma_py_sys::register;
use pyo3::prelude::*;
use pyo3::types::PyModule;

/// The wrapper module, registered under its Python name, ready to drive.
pub fn bma_module(py: Python<'_>) -> PyResult<Bound<'_, PyModule>> {
    let module = PyModule::new(py, "biodivine_sys.io_bma")?;
    register(&module)?;
    Ok(module)
}

/// The repository's own model directories (tracked data, not an external corpus).
pub fn models_dir(name: &str) -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../models")
        .join(name)
}
