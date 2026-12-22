pub(crate) mod format_error;
pub(crate) mod xml_report;

use crate::serde::json::JsonBmaModel;
use crate::serde::xml::XmlBmaModel;
use crate::{BmaFormatError, Severity};
use crate::{
    BmaLayout, BmaLayoutError, BmaNetwork, BmaNetworkError, ContextualValidation, Validation,
};
use cancel_this::Cancellable;
use serde::{Deserialize, Serialize};
use serde_with::skip_serializing_none;
use std::cmp::max;
use std::collections::BTreeMap;
use thiserror::Error;

/// Main structure with all the important parts of a BMA model.
/// We distinguish between three parts tracked in the BMA format:
/// - the functional part with all the variables and relationships ([`BmaNetwork`])
/// - the optional layout with positions of variables and containers ([`BmaLayout`])
/// - the additional optional data like a version and so on (`metadata`)
///
/// To read a model, use [`BmaModel::from_json_string`] or [`BmaModel::from_xml_string`]. To write
/// it, use [`BmaModel::to_json_string`], [`BmaModel::to_json_string_pretty`], or
/// [`BmaModel::to_xml_string`].
#[skip_serializing_none]
#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq, Eq)]
pub struct BmaModel {
    /// Main data with variables and relationships.
    network: BmaNetwork,
    /// Layout information (variable positions, containers, ...).
    /// Layout can be empty, but it is recommended to provide it.
    layout: BmaLayout,
    /// Stores additional metadata like `biocheck_version` that is sometimes present in the XML.
    /// Metadata is usually empty.
    ///
    /// The map is ordered (`BTreeMap`), so iteration and serialization of the metadata are
    /// deterministic: reading a model, writing it and reading it again gives the same bytes.
    #[serde(flatten)]
    metadata: BTreeMap<String, String>,
}

impl BmaModel {
    /// The network of the model: its variables and relationships.
    #[must_use]
    pub fn network(&self) -> &BmaNetwork {
        &self.network
    }

    /// The network of the model, mutably.
    pub fn network_mut(&mut self) -> &mut BmaNetwork {
        &mut self.network
    }

    /// Replaces the network of the model.
    pub fn set_network(&mut self, network: BmaNetwork) {
        self.network = network;
    }

    /// The layout of the model.
    #[must_use]
    pub fn layout(&self) -> &BmaLayout {
        &self.layout
    }

    /// The layout of the model, mutably.
    pub fn layout_mut(&mut self) -> &mut BmaLayout {
        &mut self.layout
    }

    /// Replaces the layout of the model.
    pub fn set_layout(&mut self, layout: BmaLayout) {
        self.layout = layout;
    }

    /// The metadata of the model, sorted by key.
    #[must_use]
    pub fn metadata(&self) -> &BTreeMap<String, String> {
        &self.metadata
    }

    /// The metadata of the model, mutably.
    pub fn metadata_mut(&mut self) -> &mut BTreeMap<String, String> {
        &mut self.metadata
    }

    /// Replaces the metadata of the model.
    pub fn set_metadata(&mut self, metadata: BTreeMap<String, String>) {
        self.metadata = metadata;
    }

    /// Convert the `BmaModel` into a BMA compatible JSON string.
    ///
    /// The JSON format has no place for the metadata of the model, or for the zoom level and the
    /// pan of its layout, so these are not written. A model that was read from JSON has none of
    /// them, so writing and reading it again gives an equal model.
    pub fn to_json_string(&self) -> Result<String, BmaFormatError> {
        serde_json::to_string(&JsonBmaModel::from(self.clone()))
            .map_err(|error| BmaFormatError::from_json_error(&error))
    }

    /// Same as [`BmaModel::to_json_string`], but using a human-readable JSON formatting.
    pub fn to_json_string_pretty(&self) -> Result<String, BmaFormatError> {
        serde_json::to_string_pretty(&JsonBmaModel::from(self.clone()))
            .map_err(|error| BmaFormatError::from_json_error(&error))
    }

    /// Create a new BMA model from a model string in the BMA JSON format.
    pub fn from_json_string(json_str: &str) -> Result<Self, BmaFormatError> {
        serde_json::from_str::<JsonBmaModel>(json_str)
            .map(BmaModel::from)
            .map_err(|error| BmaFormatError::from_json_error(&error))
    }

    /// Create a new BMA model from a model string in XML format.
    /// Internally, we use `serde_xml_rs` serialization into an intermediate `XmlBmaModel` structure.
    pub fn from_xml_string(xml_str: &str) -> Result<Self, BmaFormatError> {
        serde_xml_rs::from_str::<XmlBmaModel>(xml_str)
            .map(BmaModel::from)
            .map_err(|error| BmaFormatError::from_xml_error(&error))
    }

    /// Convert the `BmaModel` into a BMA compatible XML string.
    ///
    /// The XML format stores the layout of a variable inside the variable itself, so it holds
    /// exactly one layout entry for each variable. A variable without a layout entry therefore has
    /// a default one when the text is read back.
    ///
    /// The parts of the model that the XML format cannot express are not written. See
    /// [`BmaModel::xml_expressiveness_issues`] for their list.
    ///
    /// XML forbids most control characters, even when they are escaped. The result is an error
    /// when a text of the model (such as a name) contains one.
    pub fn to_xml_string(&self) -> Result<String, BmaFormatError> {
        let xml = serde_xml_rs::to_string(&XmlBmaModel::from(self.clone()))
            .map_err(|error| BmaFormatError::from_xml_error(&error))?;
        // The library writes such a character unchanged, and the result cannot be read.
        match xml.chars().find(|c| !is_xml_character(*c)) {
            Some(forbidden) => Err(BmaFormatError::from_forbidden_xml_character(forbidden)),
            None => Ok(xml),
        }
    }

    /// Create a new BMA model with a given network, layout, and metadata.
    /// This is just a constructor wrapper, it does not check the validity of the model.
    #[must_use]
    pub fn new(network: BmaNetwork, layout: BmaLayout, metadata: BTreeMap<String, String>) -> Self {
        BmaModel {
            network,
            layout,
            metadata,
        }
    }

    /// Check if all variables in the model are Boolean (max level is 1).
    #[must_use]
    pub fn is_boolean(&self) -> bool {
        self.max_variable_level() <= 1
    }

    /// The maximum level across all variables in the BMA model.
    #[must_use]
    pub fn max_variable_level(&self) -> u32 {
        let mut max_level = 0;
        self.network().variables().iter().for_each(|v| {
            // just in case, lets check both `range_from` and `range_to`
            max_level = max(max_level, max(v.min_level(), v.max_level()));
        });
        max_level
    }
}

/// True for the characters that an XML 1.0 document may contain.
fn is_xml_character(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\r' | ' '..='\u{FFFD}' | '\u{10000}'..)
}

/// A problem that the validation of a [`BmaModel`] found.
///
/// The variants hold the data of the problem. [`BmaModelError::code`] identifies its kind, and
/// [`BmaModelError::severity`] says how serious it is:
///
/// | Code | Severity | Problem |
/// | --- | --- | --- |
/// | `variable-id-not-unique` | error | several variables have the same id |
/// | `variable-range-invalid` | error | the range of a variable ends before it starts |
/// | `constant-with-regulators` | warning | a variable with a single level has regulators |
/// | `constant-with-update-function` | error | a variable with a single level has a function that is not that level or zero |
/// | `function-invalid` | error | the update function cannot be parsed |
/// | `function-variable-unknown` | error | the function uses a variable that does not exist |
/// | `function-variable-not-regulator` | error | the function uses a variable that is not declared as a regulator |
/// | `function-table-unavailable` | error | the function cannot be evaluated for some levels |
/// | `regulator-unused` | warning | the function does not depend on a declared regulator |
/// | `regulator-monotonicity-mismatch` | warning | a regulator has a different effect than its relationships declare |
/// | `relationship-id-not-unique` | error | several relationships have the same id |
/// | `relationship-regulator-unknown` | error | the regulator of a relationship does not exist |
/// | `relationship-target-unknown` | error | the target of a relationship does not exist |
/// | `relationship-type-unknown` | error | a relationship is neither an activator nor an inhibitor |
/// | `layout-variable-id-not-unique` | error | several layout entries have the same id |
/// | `layout-variable-not-in-network` | error | a layout entry describes a variable that does not exist |
/// | `layout-variable-container-unknown` | error | a layout entry is in a container that does not exist |
/// | `layout-variable-type-unknown` | warning | a layout entry has a type that BMA does not define |
/// | `layout-variable-type-mismatch` | warning | only one of the layout type and the range says that a variable is constant |
/// | `layout-container-id-not-unique` | error | several containers have the same id |
#[derive(Error, Debug, Clone, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum BmaModelError {
    #[error(transparent)]
    Network(#[from] BmaNetworkError),
    #[error(transparent)]
    Layout(#[from] BmaLayoutError),
}

impl BmaModelError {
    /// A stable identifier of the kind of this problem, such as `variable-range-invalid`. Programs can match on it
    /// instead of the message.
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            BmaModelError::Network(error) => error.code(),
            BmaModelError::Layout(error) => error.code(),
        }
    }

    /// How serious this problem is.
    #[must_use]
    pub fn severity(&self) -> Severity {
        match self {
            BmaModelError::Network(error) => error.severity(),
            BmaModelError::Layout(error) => error.severity(),
        }
    }
}

impl Validation for BmaModel {
    type Error = BmaModelError;
    fn validate(&self) -> Cancellable<Vec<Self::Error>> {
        let mut errors = Vec::new();
        errors.extend(self.network.validate()?.into_iter().map(Into::into));
        errors.extend(self.layout.validate(self)?.into_iter().map(Into::into));
        Ok(errors)
    }
}

#[cfg(test)]
mod tests {
    use crate::Decimal;
    use crate::model::bma_variable::RegulatorErrorType::UnusedRelationship;
    use crate::model::tests::{simple_layout, simple_network};
    use crate::{
        BmaLayout, BmaLayoutContainer, BmaLayoutContainerError, BmaLayoutError, BmaLayoutVariable,
        BmaLayoutVariableError, BmaModel, BmaModelError, BmaNetwork, BmaNetworkError,
        BmaRelationship, BmaRelationshipError, BmaVariable, BmaVariableError, RelationshipType,
        Validation,
    };
    use BmaLayoutError::Container;
    use BmaModelError::{Layout, Network};
    use BmaNetworkError::{Relationship, Variable};
    use BmaRelationshipError::{IdNotUnique, TargetVariableNotFound};
    use BmaVariableError::{RangeInvalid, UpdateFunctionRegulatorInvalid};
    use RelationshipType::{Activator, Inhibitor};
    use std::collections::BTreeMap;

    #[test]
    fn default_model_is_valid() {
        let model = BmaModel::default();
        assert_eq!(model.validate().unwrap(), vec![]);
    }

    #[test]
    fn simple_model_is_valid() {
        let model = BmaModel {
            network: simple_network(),
            layout: simple_layout(),
            metadata: BTreeMap::default(),
        };
        assert_eq!(model.validate().unwrap(), vec![]);
        assert!(!model.is_boolean());
        assert_eq!(model.max_variable_level(), 3);
    }

    #[test]
    fn complex_error_example() {
        let model = BmaModel::new(
            BmaNetwork::from_parts(
                String::default(),
                vec![
                    BmaVariable::new_boolean(2, "var_A", None),
                    BmaVariable::new(3, "var_A", (3, 2), None),
                ],
                vec![
                    BmaRelationship::new_activator(4, 2, 3),
                    BmaRelationship::new_inhibitor(5, 2, 3),
                    BmaRelationship::new_inhibitor(5, 3, 2),
                    BmaRelationship::new_inhibitor(6, 3, 4),
                ],
            ),
            BmaLayout::from_parts(
                vec![
                    BmaLayoutVariable::new(2, "var_A", Some(7)),
                    BmaLayoutVariable::new(3, "var_B", Some(4)),
                ],
                vec![
                    BmaLayoutContainer::new(4, "comp1"),
                    BmaLayoutContainer::new(4, "comp2"),
                ],
                "Lorem ipsum".to_string(),
                Some(Decimal::from(3)),
                None,
            ),
            BTreeMap::default(),
        );

        let expected = vec![
            Network(Variable(UpdateFunctionRegulatorInvalid {
                id: 2,
                regulator: 3,
                expression: "(0 - avg(var(3)))".to_string(),
                source: UnusedRelationship,
            })),
            Network(Variable(RangeInvalid {
                id: 3,
                range: (3, 2),
            })),
            Network(Variable(UpdateFunctionRegulatorInvalid {
                id: 3,
                regulator: 2,
                expression: "(avg(var(2)) - avg(var(2)))".to_string(),
                source: UnusedRelationship,
            })),
            Network(Relationship(IdNotUnique { id: 5 })),
            Network(Relationship(IdNotUnique { id: 5 })),
            Network(Relationship(TargetVariableNotFound {
                id: 6,
                to_variable: 4,
            })),
            Layout(BmaLayoutError::Variable(
                BmaLayoutVariableError::ContainerNotFound {
                    id: 2,
                    container_id: 7,
                },
            )),
            Layout(Container(BmaLayoutContainerError::IdNotUnique { id: 4 })),
            Layout(Container(BmaLayoutContainerError::IdNotUnique { id: 4 })),
        ];

        let issues = model.validate().unwrap();
        assert_eq!(issues, expected);
    }

    #[test]
    fn regulators_returns_source_variable_ids() {
        let mut network = BmaNetwork::default();
        network
            .add_variable(BmaVariable::new_boolean(1, "var_A", None))
            .unwrap();
        network
            .add_variable(BmaVariable::new_boolean(2, "var_B", None))
            .unwrap();
        network
            .add_variable(BmaVariable::new_boolean(3, "var_C", None))
            .unwrap();
        // Suppose variable 1 inhibits variable 2, and variable 3 activates variable 2
        network
            .add_relationship(BmaRelationship::new_inhibitor(10, 1, 2))
            .unwrap();
        network
            .add_relationship(BmaRelationship::new_activator(11, 3, 2))
            .unwrap();
        let model = BmaModel::new(network, BmaLayout::default(), BTreeMap::default());

        let regulators: Vec<u32> = model.network.regulators(2, &Some(Activator)).collect();
        assert_eq!(regulators, vec![3]);
        let regulators: Vec<u32> = model.network.regulators(2, &Some(Inhibitor)).collect();
        assert_eq!(regulators, vec![1]);
        let regulators: Vec<u32> = model.network.regulators(2, &None).collect();
        assert_eq!(regulators, vec![1, 3]);
    }

    /// The metadata is iterated and serialized in sorted order, independent of the order in which
    /// the entries were inserted.
    #[test]
    fn metadata_iteration_and_serialization_are_deterministic() {
        let mut metadata = BTreeMap::new();
        // Insert in a non-sorted order; the map must sort regardless.
        for (key, value) in [
            ("zebra", "2"),
            ("biocheck_version", "3"),
            ("alpha", "1"),
            ("middle", "4"),
        ] {
            metadata.insert(key.to_string(), value.to_string());
        }
        let model = BmaModel {
            network: simple_network(),
            layout: simple_layout(),
            metadata,
        };

        // Iteration is in sorted key order ...
        let keys: Vec<&str> = model.metadata().keys().map(String::as_str).collect();
        assert_eq!(keys, vec!["alpha", "biocheck_version", "middle", "zebra"]);

        // ... and the derived serialization writes the keys in that same order,
        // so writing a model twice (or from two identically-filled models) gives
        // the same bytes.
        let first = serde_json::to_string(&model).unwrap();
        let second = serde_json::to_string(&model).unwrap();
        assert_eq!(first, second);

        let positions = ["alpha", "biocheck_version", "middle", "zebra"]
            .iter()
            .map(|key| first.find(format!("\"{key}\"").as_str()).unwrap())
            .collect::<Vec<_>>();
        assert!(
            positions.windows(2).all(|w| w[0] < w[1]),
            "metadata keys are not in sorted order in the output: {first}"
        );
    }
}
