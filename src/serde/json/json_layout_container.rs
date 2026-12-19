use crate::BmaLayoutContainer;
use crate::serde::decimal::JsonDecimal;
use crate::serde::quote_num::QuoteNum;
use serde::{Deserialize, Serialize};

/// Structure to deserialize JSON info about layout container.
///
/// All details must be provided, except for the name.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub(crate) struct JsonLayoutContainer {
    #[serde(rename = "Id", alias = "id")]
    pub id: QuoteNum,
    #[serde(default, rename = "Name", alias = "name")]
    pub name: String,
    #[serde(rename = "Size", alias = "size")]
    pub size: QuoteNum,
    #[serde(rename = "PositionX", alias = "positionX")]
    pub position_x: JsonDecimal,
    #[serde(rename = "PositionY", alias = "positionY")]
    pub position_y: JsonDecimal,
}

impl From<BmaLayoutContainer> for JsonLayoutContainer {
    fn from(value: BmaLayoutContainer) -> Self {
        JsonLayoutContainer {
            id: value.id.into(),
            name: value.name.clone(),
            size: value.size.into(),
            position_x: JsonDecimal(value.position.0),
            position_y: JsonDecimal(value.position.1),
        }
    }
}

impl From<JsonLayoutContainer> for BmaLayoutContainer {
    fn from(value: JsonLayoutContainer) -> Self {
        BmaLayoutContainer {
            id: value.id.into(),
            name: value.name.clone(),
            size: value.size.into(),
            position: (value.position_x.0, value.position_y.0),
        }
    }
}
