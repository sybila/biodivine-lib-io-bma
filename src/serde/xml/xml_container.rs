use crate::BmaLayoutContainer;
use crate::serde::decimal::XmlDecimal;
use serde::{Deserialize, Serialize};

/// Structure to deserialize XML info about container.
///
/// All details must be provided, except for the name. If the name is missing,
/// we set it to an empty string.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub(crate) struct XmlContainer {
    #[serde(rename = "@Id", alias = "Id")]
    pub id: u32,
    #[serde(default, rename = "@Name", alias = "Name")]
    pub name: String,
    #[serde(rename = "PositionX")]
    pub position_x: XmlDecimal,
    #[serde(rename = "PositionY")]
    pub position_y: XmlDecimal,
    #[serde(rename = "Size")]
    pub size: u32,
}

impl From<BmaLayoutContainer> for XmlContainer {
    fn from(value: BmaLayoutContainer) -> Self {
        XmlContainer {
            id: value.id,
            name: value.name.clone(),
            position_x: XmlDecimal(value.position.0),
            position_y: XmlDecimal(value.position.1),
            size: value.size,
        }
    }
}

impl From<XmlContainer> for BmaLayoutContainer {
    fn from(value: XmlContainer) -> Self {
        BmaLayoutContainer {
            id: value.id,
            name: value.name.clone(),
            size: value.size,
            position: (value.position_x.0, value.position_y.0),
        }
    }
}
