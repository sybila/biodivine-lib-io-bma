use crate::BmaModel;
use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{Display, Formatter};

/// A part of a [`BmaModel`] that the BMA XML representation cannot preserve.
///
/// The list of these parts is what [`BmaModel::xml_expressiveness_issues`] computes.
///
/// The XML format keeps one `Name` per variable and has no description for a
/// variable, while the model keeps a name on both the network variable and its
/// layout entry, plus a description on the layout entry. The XML format also stores
/// the layout inside the network variables, so it holds exactly one layout entry
/// for each of them. Metadata is only
/// represented under the three keys `biocheck_version`, `created_date` and
/// `modified_date`.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
#[non_exhaustive]
pub enum XmlExpressivenessIssue {
    /// The network holds more than one variable with the same id, which a file that fails the
    /// validation can contain. The XML format has no separate layout entries, so the first layout
    /// entry of this id is written into each of these variables, and the layout that is read back
    /// repeats it.
    NetworkVariableDuplicate {
        /// The id that the variable shares with an earlier one.
        variable_id: u32,
    },
    /// The layout entry of a variable carries a description; the XML `<Variable>`
    /// element has no description, so the text is dropped.
    LayoutVariableDescription {
        /// The id of the affected variable.
        variable_id: u32,
        /// The description that the XML representation drops.
        description: String,
    },
    /// The layout entry of a variable has a name different from the network
    /// variable's name; the XML format stores exactly one name per variable and
    /// keeps the network one.
    LayoutVariableNameDiffers {
        /// The id of the affected variable.
        variable_id: u32,
        /// The name that survives the round trip (the network variable's name).
        kept_name: String,
        /// The layout name that the XML representation drops.
        dropped_name: String,
    },
    /// The layout entry describes a variable that the network does not hold, so there is no
    /// `<Variable>` element to store the entry in and the whole entry is dropped.
    LayoutVariableNotInNetwork {
        /// The id that the layout entry refers to.
        variable_id: u32,
    },
    /// The layout holds more than one entry with the same id. The XML format keeps the first
    /// one, and this entry is dropped.
    LayoutVariableDuplicate {
        /// The id that the layout entry shares with an earlier one.
        variable_id: u32,
    },
    /// A metadata key other than `biocheck_version`, `created_date` or
    /// `modified_date`; the XML format has no place for it, so it is dropped.
    MetadataKey {
        /// The key that the XML representation drops.
        key: String,
    },
}

impl Display for XmlExpressivenessIssue {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            XmlExpressivenessIssue::NetworkVariableDuplicate { variable_id } => write!(
                f,
                "the network holds several variables with the id {variable_id}; the XML format \
                 repeats the layout entry of this id for each of them"
            ),
            XmlExpressivenessIssue::LayoutVariableDescription {
                variable_id,
                description,
            } => write!(
                f,
                "the description of variable {variable_id} ({description:?}) has no place \
                 in the XML format and is dropped"
            ),
            XmlExpressivenessIssue::LayoutVariableNameDiffers {
                variable_id,
                kept_name,
                dropped_name,
            } => write!(
                f,
                "variable {variable_id} has the layout name {dropped_name:?} and the network \
                 name {kept_name:?}; the XML format keeps only the network name"
            ),
            XmlExpressivenessIssue::LayoutVariableNotInNetwork { variable_id } => write!(
                f,
                "the layout entry of variable {variable_id} is dropped, because the network \
                 holds no such variable"
            ),
            XmlExpressivenessIssue::LayoutVariableDuplicate { variable_id } => write!(
                f,
                "the layout holds several entries of variable {variable_id}; the XML format \
                 keeps only the first one"
            ),
            XmlExpressivenessIssue::MetadataKey { key } => {
                write!(
                    f,
                    "the metadata key {key:?} has no place in the XML format and is dropped"
                )
            }
        }
    }
}

impl BmaModel {
    /// The parts of this model that `to_xml_string` followed by `from_xml_string`
    /// cannot preserve, each with its value.
    ///
    /// The order is deterministic: the issues of the network variables come first, in the
    /// order of [`crate::BmaNetwork::variables`], then the issues of the layout variables, in
    /// the order of [`crate::BmaLayout::variables`], and the metadata keys last, in sorted order.
    ///
    /// Three changes are not reported:
    ///  - A variable without a layout entry gets a default one.
    ///  - The layout entries take the order of the network variables.
    ///  - XML does not preserve all white space in a text. Leading and trailing white space can
    ///    be removed, and a tab or a line break can become a different white space character.
    ///
    /// When the result is empty, the round trip changes nothing else. A text with a character
    /// that XML forbids is not an issue of this list: [`BmaModel::to_xml_string`] returns an
    /// error for it.
    #[must_use]
    pub fn xml_expressiveness_issues(&self) -> Vec<XmlExpressivenessIssue> {
        let mut issues = Vec::new();
        let mut names: BTreeMap<u32, &str> = BTreeMap::new();
        for variable in self.network().variables() {
            let variable_id = variable.id();
            match names.entry(variable_id) {
                Entry::Vacant(entry) => {
                    entry.insert(variable.name());
                }
                Entry::Occupied(_) => {
                    issues.push(XmlExpressivenessIssue::NetworkVariableDuplicate { variable_id });
                }
            }
        }
        let mut seen = BTreeSet::new();
        for layout_variable in self.layout().variables() {
            let variable_id = layout_variable.id();
            let Some(network_name) = names.get(&variable_id) else {
                issues.push(XmlExpressivenessIssue::LayoutVariableNotInNetwork { variable_id });
                continue;
            };
            if !seen.insert(variable_id) {
                issues.push(XmlExpressivenessIssue::LayoutVariableDuplicate { variable_id });
                continue;
            }
            if !layout_variable.description().is_empty() {
                issues.push(XmlExpressivenessIssue::LayoutVariableDescription {
                    variable_id,
                    description: layout_variable.description().to_owned(),
                });
            }
            if *network_name != layout_variable.name() {
                issues.push(XmlExpressivenessIssue::LayoutVariableNameDiffers {
                    variable_id,
                    kept_name: (*network_name).to_owned(),
                    dropped_name: layout_variable.name().to_owned(),
                });
            }
        }
        for key in self.metadata().keys() {
            if !matches!(
                key.as_str(),
                "biocheck_version" | "created_date" | "modified_date"
            ) {
                issues.push(XmlExpressivenessIssue::MetadataKey { key: key.clone() });
            }
        }
        issues
    }
}

#[cfg(test)]
mod tests {
    use crate::model::tests::{simple_layout, simple_network};
    use crate::{
        BmaLayout, BmaLayoutVariable, BmaModel, BmaNetwork, BmaVariable, XmlExpressivenessIssue,
    };
    use std::collections::BTreeMap;

    #[test]
    fn issues_are_reported_for_every_kind_of_loss() {
        let mut model = BmaModel::new(simple_network(), simple_layout(), BTreeMap::default());
        // `simple_network`/`simple_layout` pair variables 0 and 3; give variable 0 a
        // layout description and a layout name that differs from its network name.
        let entry = model.layout_mut().variable_mut(0).expect("the entry");
        entry.set_description("a description");
        entry.set_name("other_name");
        model
            .metadata_mut()
            .insert("extra".to_string(), "1".to_string());
        model
            .metadata_mut()
            .insert("created_date".to_string(), "2020".to_string());

        let issues = model.xml_expressiveness_issues();
        assert_eq!(
            issues,
            vec![
                XmlExpressivenessIssue::LayoutVariableDescription {
                    variable_id: 0,
                    description: "a description".to_string(),
                },
                XmlExpressivenessIssue::LayoutVariableNameDiffers {
                    variable_id: 0,
                    kept_name: "var_A".to_string(),
                    dropped_name: "other_name".to_string(),
                },
                // The fixture's layout names the second variable "l_var_B" while
                // the network calls it "var_B" — another reported difference.
                XmlExpressivenessIssue::LayoutVariableNameDiffers {
                    variable_id: 3,
                    kept_name: "var_B".to_string(),
                    dropped_name: "l_var_B".to_string(),
                },
                // `created_date` is one of the three XML knows; `extra` is not.
                XmlExpressivenessIssue::MetadataKey {
                    key: "extra".to_string()
                },
            ]
        );
        for (issue, expected) in issues
            .iter()
            .zip(["a description", "var_A", "var_B", "extra"])
        {
            assert!(issue.to_string().contains(expected), "{issue}");
        }
    }

    #[test]
    fn dropped_layout_entries_are_reported() {
        let mut model = BmaModel::new(simple_network(), simple_layout(), BTreeMap::default());
        for entry in model.layout_mut().variables_mut() {
            let name = if entry.id() == 0 { "var_A" } else { "var_B" };
            entry.set_name(name);
            entry.set_description("");
        }
        assert_eq!(model.xml_expressiveness_issues(), Vec::new());
        let mut expected = model.clone();

        // The validated `add_variable` refuses a duplicate, but a file can contain one.
        let entries = model.layout_mut().variables_mut();
        entries.push(BmaLayoutVariable::new(0, "second entry", None));
        entries.push(BmaLayoutVariable::new(77, "unknown", None));
        let issues = model.xml_expressiveness_issues();
        assert_eq!(
            issues,
            vec![
                XmlExpressivenessIssue::LayoutVariableDuplicate { variable_id: 0 },
                XmlExpressivenessIssue::LayoutVariableNotInNetwork { variable_id: 77 },
            ]
        );
        assert!(issues[0].to_string().contains("variable 0"));
        assert!(issues[1].to_string().contains("variable 77"));

        // Apart from the two entries, only the order changes to the one of the network.
        expected.layout_mut().variables_mut().reverse();
        let xml = model.to_xml_string().unwrap();
        assert_eq!(BmaModel::from_xml_string(&xml).unwrap(), expected);
    }

    #[test]
    fn duplicate_network_variables_are_reported() {
        let network = BmaNetwork::new(
            vec![
                BmaVariable::new_boolean(1, "a", None),
                BmaVariable::new_boolean(1, "b", None),
            ],
            Vec::new(),
        );
        // The entry has the name of one of the two variables, whichever the report looks at.
        for name in ["a", "b"] {
            let mut layout = BmaLayout::default();
            layout
                .variables_mut()
                .push(BmaLayoutVariable::new(1, name, None));
            let model = BmaModel::new(network.clone(), layout, BTreeMap::default());
            let issues = model.xml_expressiveness_issues();
            assert_eq!(
                issues[0],
                XmlExpressivenessIssue::NetworkVariableDuplicate { variable_id: 1 }
            );
            assert!(issues[0].to_string().contains("the id 1"));

            let xml = model.to_xml_string().unwrap();
            let back = BmaModel::from_xml_string(&xml).unwrap();
            assert_eq!(back.network(), model.network());
            assert_eq!(back.layout().variables().len(), 2);
        }
    }

    #[test]
    fn clean_model_reports_nothing() {
        let model = BmaModel::new(simple_network(), BmaLayout::default(), BTreeMap::default());
        assert_eq!(
            model.xml_expressiveness_issues(),
            Vec::<XmlExpressivenessIssue>::new()
        );
    }
}
