use crate::serde::decimal::JsonDecimal;
use crate::serde::quote_num::QuoteNum;
use crate::{BmaLayoutVariable, VariableType};
use serde::{Deserialize, Serialize};

/// Structure to deserialize JSON info about variable's layout information.
///
/// We require ID and position to be present in the JSON.
/// If name and description are not provided, we set them to empty strings.
/// If type and angle are not provided, we set it to default values.
/// Container ID and cell coordinates are optional, and set to None if not provided.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub(crate) struct JsonLayoutVariable {
    #[serde(rename = "Id", alias = "id")]
    pub id: QuoteNum,
    #[serde(default, rename = "Name", alias = "name")]
    pub name: String,
    #[serde(default, rename = "Type", alias = "type")]
    pub r#type: VariableType,
    #[serde(default, rename = "PositionX", alias = "positionX")]
    pub position_x: JsonDecimal,
    #[serde(default, rename = "PositionY", alias = "positionY")]
    pub position_y: JsonDecimal,
    #[serde(default, rename = "Angle", alias = "angle")]
    pub angle: JsonDecimal,
    #[serde(default, rename = "Description", alias = "description")]
    pub description: String,
    #[serde(default, rename = "ContainerId", alias = "containerId")]
    pub container_id: Option<QuoteNum>,
    #[serde(default, rename = "CellX", alias = "cellX")]
    pub cell_x: Option<QuoteNum>,
    #[serde(default, rename = "CellY", alias = "cellY")]
    pub cell_y: Option<QuoteNum>,
}

impl From<JsonLayoutVariable> for BmaLayoutVariable {
    fn from(value: JsonLayoutVariable) -> Self {
        let cell = match (value.cell_x, value.cell_y) {
            (Some(x), Some(y)) => Some((x.into(), y.into())),
            _ => None,
        };

        BmaLayoutVariable {
            id: value.id.into(),
            container_id: value.container_id.map(std::convert::Into::into),
            r#type: value.r#type,
            name: value.name.clone(),
            description: value.description.clone(),
            position: (value.position_x.0, value.position_y.0),
            angle: value.angle.0,
            cell,
        }
    }
}

impl From<BmaLayoutVariable> for JsonLayoutVariable {
    fn from(value: BmaLayoutVariable) -> Self {
        let (cell_x, cell_y) = match value.cell {
            Some(cell) => (Some(cell.0.into()), Some(cell.1.into())),
            None => (None, None),
        };

        JsonLayoutVariable {
            id: value.id.into(),
            name: value.name,
            r#type: value.r#type,
            position_x: JsonDecimal(value.position.0),
            position_y: JsonDecimal(value.position.1),
            angle: JsonDecimal(value.angle),
            description: value.description.clone(),
            container_id: value.container_id.map(std::convert::Into::into),
            cell_x,
            cell_y,
        }
    }
}
