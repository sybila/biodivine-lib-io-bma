//! Rust library for working with models in BMA format.
//!
//! # The two file formats, and the XML layout asymmetry
//!
//! A BMA model exists in two file formats: JSON (`.json`) and XML (`.xml`). Both hold the same
//! model — the network (variables and their formulas, the relationships) — but they hold the
//! *layout* differently. The JSON format keeps the layout in its own `Layout` section with one
//! entry per variable; the XML format stores the layout of a variable **inside** the variable
//! element, so every XML `<Variable>` carries layout data (position, angle, type, container,
//! cell) and "no layout entry" is not representable in it.
//!
//! The consequence, recorded here because it is a round-trip property a user can observe:
//! `from_xml_string ∘ to_xml_string` fabricates a default layout entry (position (0, 0), angle
//! 0, type `Default`, no container) for a variable that had no layout entry in the model that
//! was written. Reading a JSON model and writing it as XML, then reading the XML back, gives a
//! model whose layout holds an entry per variable, in the order of the network variables; the
//! network part is always equal. [`BmaModel::xml_expressiveness_issues`] reports the parts of a
//! model that the XML format cannot express (for example a description of a layout variable, a
//! layout name that differs from the network name, or metadata keys XML does not know). When the
//! result is empty, no data is lost, apart from some white space at the ends of a text. Writing
//! a text with a character that XML forbids (most control characters) is an error.
//!
//! The JSON format has no place for the metadata of a model, or for the zoom level and the pan
//! of its layout. A model that was read from JSON has none of these, so reading, writing and
//! reading a JSON file again gives an equal model. A model that was read from XML or built in
//! code loses them when it is written as JSON.
#![warn(clippy::pedantic)]
// On top of the pedantic configuration, we do turn off these checks.
#![allow(clippy::missing_errors_doc)]
#![allow(clippy::missing_panics_doc)]

/// The version of this crate. The Python bindings report it as `__version__`.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub(crate) mod decimal;
/// Main `BmaModel` structure and its utilities.
mod model;
/// Internal module that implements serialization via dedicated types for XML and JSON.
pub(crate) mod serde;

/// Structures and utilities for parsing/evaluating update functions.
pub mod update_function;

pub use crate::decimal::BmaDecimal;
#[cfg(feature = "param-bn")]
pub use crate::model::bma_model::conversion_error::BooleanNetworkConversionError;
pub use crate::model::bma_model::format_error::BmaFormatError;
pub use crate::model::bma_model::xml_report::XmlExpressivenessIssue;
pub use crate::model::bma_model::{BmaModel, BmaModelError};
pub use crate::model::bma_network::{BmaNetwork, BmaNetworkError};
pub use crate::model::bma_relationship::{BmaRelationship, BmaRelationshipError, RelationshipType};
pub use crate::model::bma_variable::{BmaVariable, BmaVariableError, Formula, RegulatorErrorType};
pub use crate::model::layout::bma_layout::{BmaLayout, BmaLayoutError};
pub use crate::model::layout::bma_layout_container::{BmaLayoutContainer, BmaLayoutContainerError};
pub use crate::model::layout::bma_layout_variable::{
    BmaLayoutVariable, BmaLayoutVariableError, VariableType,
};

mod validation;
pub use validation::{ContextualValidation, ErrorReporter, Validation};

// The reporter plumbing is an implementation detail of `validate`: an external user validates
// with `validate` and matches on the errors it returns. The types stay nameable (removing them
// would break code that implements a custom reporter), but deprecated since 0.2.0.
#[deprecated(
    since = "0.2.0",
    note = "the reporters are an implementation detail of `Validation::validate`; use `validate` and match on its errors"
)]
pub use validation::ReporterWrapper;
#[deprecated(
    since = "0.2.0",
    note = "the reporters are an implementation detail of `Validation::validate`; use `validate` and match on its errors"
)]
pub use validation::VecReporter;

pub(crate) mod utils;
