use crate::serde::decimal::XmlDecimal;
use crate::serde::xml::{XmlBmaModel, XmlContainers};
use crate::utils::clone_into_vec;
use crate::{BmaDecimal, BmaLayout};
use serde::{Deserialize, Serialize};

/// Structure to deserialize XML info about layout. This includes only a few
/// metadata items like zoom level and pan position. Info about variables and
/// containers is stored directly in the model object of BMA XML (as weird as it is...).
///
/// The zoom and pan values can be missing in the XML, and a missing value stays missing in the
/// model. When only one of the two pan coordinates is present, the other one is zero.
#[derive(Serialize, Deserialize, Debug, Clone, Default)]
pub(crate) struct XmlLayout {
    #[serde(default, rename = "Columns")]
    pub columns: u32,
    #[serde(default, rename = "Rows")]
    pub rows: u32,
    #[serde(default, rename = "ZoomLevel", skip_serializing_if = "Option::is_none")]
    pub zoom_level: Option<XmlDecimal>,
    #[serde(default, rename = "PanX", skip_serializing_if = "Option::is_none")]
    pub pan_x: Option<XmlDecimal>,
    #[serde(default, rename = "PanY", skip_serializing_if = "Option::is_none")]
    pub pan_y: Option<XmlDecimal>,
}

impl From<BmaLayout> for XmlLayout {
    fn from(value: BmaLayout) -> Self {
        // As far as I can tell, `columns` and `rows` are no longer used...
        XmlLayout {
            columns: 1,
            rows: 1,
            zoom_level: value.zoom_level().map(|zoom| XmlDecimal(zoom.decimal())),
            pan_x: value.pan().map(|(x, _)| XmlDecimal(x.decimal())),
            pan_y: value.pan().map(|(_, y)| XmlDecimal(y.decimal())),
        }
    }
}

/*
   There is no conversion for `XmlLayout` to `BmaLayout`. Instead, this is built into the
   `XmlModel` conversion, since that's where most of the data stored in `BmaLayout` really is.
*/

impl From<&XmlBmaModel> for BmaLayout {
    fn from(value: &XmlBmaModel) -> Self {
        let decimal = |value: &XmlDecimal| BmaDecimal::from_decimal(value.0);
        let layout = value.layout.as_ref();
        let zoom_level = layout.and_then(|l| l.zoom_level.as_ref()).map(decimal);
        let pan_x = layout.and_then(|l| l.pan_x.as_ref()).map(decimal);
        let pan_y = layout.and_then(|l| l.pan_y.as_ref()).map(decimal);
        let pan = (pan_x.is_some() || pan_y.is_some())
            .then(|| (pan_x.unwrap_or_default(), pan_y.unwrap_or_default()));
        let empty = XmlContainers::default();
        BmaLayout::from_parts(
            clone_into_vec(&value.variables.variable),
            clone_into_vec(&value.containers.as_ref().unwrap_or(&empty).container),
            value.description.clone(),
            zoom_level,
            pan,
        )
    }
}
