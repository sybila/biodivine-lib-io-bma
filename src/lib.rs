//! Rust library for working with models in the [BMA format](https://biomodelanalyzer.org/).
//!
//! BMA describes a biological system as a network of discrete variables. Each variable has a
//! range of levels, and an update function that computes its next level from the levels of its
//! regulators. This library reads and writes such models as JSON and XML, checks
//! them for problems, edits them, and evaluates their update functions.
//!
//! # Example
//!
//! The example reads a model in which a Boolean variable `A` activates a variable `B` with the
//! levels 0 to 2. It checks the model and gives both variables the default update function of
//! BMA. Then it computes the level of `B` when `A` is active, and writes the model as XML.
//!
//! ```
//! use biodivine_lib_io_bma::{BmaModel, Validation};
//! use std::collections::BTreeMap;
//!
//! let json = r#"{
//!     "Model": {
//!         "Name": "Activation",
//!         "Variables": [
//!             { "Id": 1, "Name": "A", "RangeFrom": 0, "RangeTo": 1, "Formula": "" },
//!             { "Id": 2, "Name": "B", "RangeFrom": 0, "RangeTo": 2, "Formula": "" }
//!         ],
//!         "Relationships": [
//!             { "Id": 1, "FromVariable": 1, "ToVariable": 2, "Type": "Activator" }
//!         ]
//!     }
//! }"#;
//!
//! let mut model = BmaModel::from_json_string(json)?;
//! assert!(model.validate().is_ok());
//!
//! model.network_mut().populate_missing_functions();
//!
//! // The level 1 is the maximum of `A`, so it is scaled to the maximum of `B`.
//! let level = model.network().evaluate(2, &BTreeMap::from([(1, 1)]))?;
//! assert_eq!(level, 2);
//!
//! let xml = model.to_xml_string()?;
//! assert_eq!(BmaModel::from_xml_string(&xml)?.network(), model.network());
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
//!
//! # Where to find what
//!
//!  - **Reading and writing:** [`BmaModel`] has the methods for both file formats, and
//!    [`BmaFormatError`] describes a file that cannot be read. The formats do not hold exactly
//!    the same data: [`BmaModel::to_json_string`] and [`BmaModel::to_xml_string`] say what each
//!    of them loses, and [`BmaModel::xml_expressiveness_issues`] lists the losses of one model.
//!  - **The network:** [`BmaNetwork`] holds each [`BmaVariable`] and [`BmaRelationship`], and has
//!    methods to add, remove and find them.
//!  - **The layout:** [`BmaLayout`] holds the positions and descriptions that BMA uses to draw the
//!    model, as [`BmaLayoutVariable`] and [`BmaLayoutContainer`] entries. The coordinates are exact
//!    [`BmaDecimal`] numbers.
//!  - **Update functions:** The [`update_function`] module has the parsed form of a function,
//!    [`BmaUpdateFunction`](update_function::BmaUpdateFunction). [`BmaNetwork::evaluate`] computes
//!    one level, and [`BmaNetwork::build_function_table`] the levels for all inputs. A function
//!    that cannot be parsed does not prevent reading the model; it is kept as
//!    [`Formula::Invalid`].
//!  - **Validation:** Reading a file does not check that the model makes sense. The
//!    [`Validation`] trait does, and it reports all problems as a list of [`BmaModelError`].
//!
//! Conversions to other model formats are the responsibility of
//! [`biodivine-lib-io-logical`](https://github.com/sybila/biodivine-lib-io-logical).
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

pub mod update_function;

pub use crate::decimal::BmaDecimal;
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
