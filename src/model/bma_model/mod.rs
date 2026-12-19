pub(crate) mod xml_report;

// The `.aeon` conversions need `biodivine-lib-param-bn` (feature `param-bn`).
#[cfg(feature = "param-bn")]
pub(crate) mod from_aeon;
#[cfg(feature = "param-bn")]
pub(crate) mod into_aeon;

use crate::serde::json::JsonBmaModel;
use crate::serde::xml::XmlBmaModel;
use crate::{
    BmaLayout, BmaLayoutError, BmaNetwork, BmaNetworkError, ContextualValidation, ErrorReporter,
    Validation,
};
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
/// `BmaModel` instances can be created from JSON or XML versions of the BMA format.
/// You can use [`BmaModel::from_json_string`], [`BmaModel::from_xml_string`] to create a model
/// from a string. For serialization to JSON or XML, use custom methods
/// [`BmaModel::to_json_string`], [`BmaModel::to_json_string_pretty`], or
/// [`BmaModel::to_xml_string`].
#[skip_serializing_none]
#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq, Eq)]
pub struct BmaModel {
    /// Main data with variables and relationships.
    pub network: BmaNetwork,
    /// Layout information (variable positions, containers, ...).
    /// Layout can be empty, but it is recommended to provide it.
    pub layout: BmaLayout,
    /// Stores additional metadata like `biocheck_version` that is sometimes present in the XML.
    /// Metadata is usually empty.
    ///
    /// The map is ordered (`BTreeMap`), so iteration and serialization of the metadata are
    /// deterministic: reading a model, writing it and reading it again gives the same bytes.
    #[serde(flatten)]
    pub metadata: BTreeMap<String, String>,
}

impl BmaModel {
    /// Convert the `BmaModel` into a BMA compatible JSON string.
    pub fn to_json_string(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string(&JsonBmaModel::from(self.clone()))
    }

    /// Same as [`BmaModel::to_json_string`], but using a human-readable JSON formatting.
    pub fn to_json_string_pretty(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(&JsonBmaModel::from(self.clone()))
    }

    /// Create a new BMA model from a model string in the BMA JSON format.
    pub fn from_json_string(json_str: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str::<JsonBmaModel>(json_str).map(BmaModel::from)
    }

    /// Create a new BMA model from a model string in XML format.
    /// Internally, we use `serde_xml_rs` serialization into an intermediate `XmlBmaModel` structure.
    pub fn from_xml_string(xml_str: &str) -> Result<Self, serde_xml_rs::Error> {
        serde_xml_rs::from_str::<XmlBmaModel>(xml_str).map(BmaModel::from)
    }

    /// Convert the `BmaModel` into a BMA compatible XML string.
    pub fn to_xml_string(&self) -> Result<String, serde_xml_rs::Error> {
        serde_xml_rs::to_string(&XmlBmaModel::from(self.clone()))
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
        self.network.variables.iter().for_each(|v| {
            // just in case, lets check both `range_from` and `range_to`
            max_level = max(max_level, max(v.min_level(), v.max_level()));
        });
        max_level
    }

    /// The maximum level across all variables in the BMA model.
    #[deprecated(
        since = "0.2.0",
        note = "renamed `max_variable_level` (getters carry no `get_` prefix)"
    )]
    #[must_use]
    pub fn get_max_var_level(&self) -> u32 {
        self.max_variable_level()
    }
}

#[derive(Error, Debug, Clone, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum BmaModelError {
    #[error(transparent)]
    Network(#[from] BmaNetworkError),
    #[error(transparent)]
    Layout(#[from] BmaLayoutError),
}

impl Validation for BmaModel {
    type Error = BmaModelError;
    fn validate_all<R: ErrorReporter<Self::Error>>(&self, reporter: &mut R) {
        self.network.validate_all(&mut reporter.wrap());
        self.layout.validate_all(self, &mut reporter.wrap());
    }
}

#[cfg(test)]
mod tests {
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
    use rust_decimal::Decimal;
    use std::collections::{BTreeMap, HashSet};

    #[test]
    fn default_model_is_valid() {
        let model = BmaModel::default();
        assert!(model.validate().is_ok());
    }

    #[test]
    fn simple_model_is_valid() {
        let model = BmaModel {
            network: simple_network(),
            layout: simple_layout(),
            metadata: BTreeMap::default(),
        };
        model.validate().unwrap();
        assert!(!model.is_boolean());
        assert_eq!(model.max_variable_level(), 3);
    }

    #[test]
    fn complex_error_example() {
        let model = BmaModel {
            network: BmaNetwork {
                name: String::default(),
                variables: vec![
                    BmaVariable::new_boolean(2, "var_A", None),
                    BmaVariable::new(3, "var_A", (3, 2), None),
                ],
                relationships: vec![
                    BmaRelationship::new_activator(4, 2, 3),
                    BmaRelationship::new_inhibitor(5, 2, 3),
                    BmaRelationship::new_inhibitor(5, 3, 2),
                    BmaRelationship::new_inhibitor(6, 3, 4),
                ],
            },
            layout: BmaLayout {
                variables: vec![
                    BmaLayoutVariable::new(2, "var_A", Some(7)),
                    BmaLayoutVariable::new(3, "var_B", Some(4)),
                ],
                containers: vec![
                    BmaLayoutContainer::new(4, "comp1"),
                    BmaLayoutContainer::new(4, "comp2"),
                ],
                description: "Lorem ipsum".to_string(),
                zoom_level: Some(Decimal::from(10) / Decimal::from(3)),
                pan: None,
            },
            metadata: BTreeMap::default(),
        };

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

        let issues = model.validate().unwrap_err();
        assert_eq!(issues, expected);
    }

    #[test]
    #[allow(deprecated)]
    fn get_regulators_returns_source_variable_ids() {
        let mut network = BmaNetwork::default();
        network
            .variables
            .push(BmaVariable::new_boolean(1, "var_A", None));
        network
            .variables
            .push(BmaVariable::new_boolean(2, "var_B", None));
        network
            .variables
            .push(BmaVariable::new_boolean(3, "var_C", None));
        // Suppose variable 1 inhibits variable 2, and variable 3 activates variable 2
        network
            .relationships
            .push(BmaRelationship::new_inhibitor(10, 1, 2));
        network
            .relationships
            .push(BmaRelationship::new_activator(11, 3, 2));
        let model = BmaModel {
            network,
            layout: BmaLayout::default(),
            metadata: BTreeMap::default(),
        };

        let regulators: HashSet<u32> = model.network.regulators(2, &Some(Activator)).collect();
        assert_eq!(regulators, HashSet::from_iter(vec![3]));
        let regulators: HashSet<u32> = model.network.regulators(2, &Some(Inhibitor)).collect();
        assert_eq!(regulators, HashSet::from_iter(vec![1]));
        let regulators: HashSet<u32> = model.network.regulators(2, &None).collect();
        assert_eq!(regulators, HashSet::from_iter(vec![1, 3]));
    }

    /// Defect B6: the model metadata used to be a `HashMap`, so its iteration order —
    /// and the order in which the derived `Serialize` wrote the keys — was
    /// nondeterministic. The metadata is now a `BTreeMap`: iteration is sorted and
    /// serialization is deterministic, independent of how the entries were inserted.
    #[test]
    fn b6_metadata_iteration_and_serialization_are_deterministic() {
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
        let keys: Vec<&str> = model.metadata.keys().map(String::as_str).collect();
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
