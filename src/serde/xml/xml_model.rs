use crate::serde::xml::{XmlContainers, XmlLayout, XmlRelationships, XmlVariable, XmlVariables};
use crate::utils::clone_into_vec;
use crate::{BmaLayout, BmaModel, BmaNetwork};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// An intermediate structure purely for deserializing XML BMA models.
///
/// We require only the functional parts of the model - variables and relationships.
/// Additional important strings (id, name, description) are set to empty if not provided.
/// Layout information and containers are optional.
/// We also parse some additional metadata items often present, but that is optional as well.
///
/// This structure is intended purely to simplify serialization. The serialized instances may
/// contain semantically invalid data, such as incorrectly formatted update functions, or
/// variables not matching in layout and model. The full correctness of the model is checked
/// by the final `BmaModel` struct.
#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(rename = "Model")]
pub(crate) struct XmlBmaModel {
    // Attributes must come before elements
    #[serde(default, rename = "@Id", alias = "Id")]
    pub id: String,
    #[serde(default, rename = "@Name", alias = "Name", alias = "@ModelName")]
    pub name: String,
    #[serde(default, rename = "@BioCheckVersion", alias = "BioCheckVersion")]
    pub biocheck_version: Option<String>,

    #[serde(default, rename = "Variables")]
    pub variables: XmlVariables,
    #[serde(default, rename = "Relationships")]
    pub relationships: XmlRelationships,

    #[serde(default, rename = "Description")]
    pub description: String,
    #[serde(default, rename = "Layout")]
    pub layout: Option<XmlLayout>,
    #[serde(default, rename = "Containers")]
    pub containers: Option<XmlContainers>,

    #[serde(default, rename = "CreatedDate")]
    pub created_date: Option<String>,
    #[serde(default, rename = "ModifiedDate")]
    pub modified_date: Option<String>,
}

impl XmlBmaModel {
    /// Collect all regulators of a specific variable.
    pub fn regulators(&self, variable: u32) -> Vec<(u32, String)> {
        self.relationships
            .relationship
            .iter()
            .filter(|r| r.to_variable_id == variable)
            .map(|r| r.from_variable_id)
            .filter_map(|id| {
                self.variables
                    .variable
                    .iter()
                    .find(|v| v.id == id)
                    .map(|v| (id, v.name.clone()))
            })
            .collect()
    }
}

impl From<BmaModel> for XmlBmaModel {
    fn from(model: BmaModel) -> Self {
        // The XML format stores the functional and the layout information of a
        // variable together, so the export has to merge the two lists. A variable
        // without a layout entry keeps the default layout values (defect B5: the
        // export used to drop every layout entry — type, position, container, cell —
        // because it converted the network variables alone).
        let variables = model
            .network()
            .variables()
            .iter()
            .map(
                |variable| match model.layout().find_variable(variable.id()) {
                    Some(layout_variable) => {
                        XmlVariable::from((variable.clone(), layout_variable.clone()))
                    }
                    None => XmlVariable::from(variable.clone()),
                },
            )
            .collect();
        XmlBmaModel {
            variables: XmlVariables {
                variable: variables,
            },
            relationships: XmlRelationships {
                relationship: clone_into_vec(model.network().relationships()),
            },
            id: String::new(),
            name: model.network().name().to_owned(),
            description: model.layout().description().to_owned(),
            // The `Layout` element carries the zoom level and the pan position, which
            // the JSON format does not model at all. Writing it unconditionally turned
            // "no zoom/pan" into "zoom 0, pan (0, 0)" on the way back (defect B5), so
            // it is written only when the model actually has one of the two.
            layout: (model.layout().zoom_level().is_some() || model.layout().pan().is_some())
                .then(|| model.layout().clone().into()),
            containers: Some(XmlContainers {
                container: clone_into_vec(model.layout().containers()),
            }),
            biocheck_version: model.metadata().get("biocheck_version").cloned(),
            created_date: model.metadata().get("created_date").cloned(),
            modified_date: model.metadata().get("modified_date").cloned(),
        }
    }
}

impl From<XmlBmaModel> for BmaModel {
    fn from(value: XmlBmaModel) -> Self {
        let network = BmaNetwork::from_parts(
            value.name.clone(),
            value
                .variables
                .variable
                .iter()
                .map(|v| (&value, v).into())
                .collect::<Vec<_>>(),
            clone_into_vec(&value.relationships.relationship),
        );

        let layout = BmaLayout::from(&value);

        // Metadata can be constructed from various XML fields
        let mut metadata = BTreeMap::new();
        if let Some(biocheck_version) = &value.biocheck_version {
            metadata.insert("biocheck_version".to_string(), biocheck_version.clone());
        }
        if let Some(created_date) = &value.created_date {
            metadata.insert("created_date".to_string(), created_date.clone());
        }
        if let Some(modified_date) = &value.modified_date {
            metadata.insert("modified_date".to_string(), modified_date.clone());
        }

        BmaModel::from_parts(network, layout, metadata)
    }
}
