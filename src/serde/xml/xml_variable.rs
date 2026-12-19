use crate::serde::decimal::XmlDecimal;
use crate::serde::xml::XmlBmaModel;
use crate::update_function::BmaUpdateFunction;
use crate::{BmaLayoutVariable, BmaVariable, VariableType};
use serde::{Deserialize, Serialize};

/// Structure to deserialize XML info about a variable. BMA XML format mixes
/// functional and layout information for variables (unlike JSON),
/// which makes this a bit messy.
///
/// All variables must have ID, range of possible values, and an update formula.
/// The formula can be empty string. If the name is missing, we set it to an empty string.
/// If the type is missing, we set it to the default value.
///
/// All other layout details are optional. If not provided, we set them to `None` here,
/// and some are set to default values later as needed.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub(crate) struct XmlVariable {
    // By default, ID and name are attributes, but they can be also present as child tags.
    #[serde(rename = "@Id", alias = "Id")]
    pub id: u32,
    #[serde(default, rename = "@Name", alias = "Name")]
    pub name: String,
    #[serde(rename = "RangeFrom")]
    pub range_from: u32,
    #[serde(rename = "RangeTo")]
    pub range_to: u32,
    #[serde(default, rename = "Formula", alias = "Function")]
    pub formula: String,

    #[serde(default, rename = "Type")]
    pub r#type: String,
    #[serde(default, rename = "PositionX")]
    pub position_x: XmlDecimal,
    #[serde(default, rename = "PositionY")]
    pub position_y: XmlDecimal,
    #[serde(default, rename = "Angle")]
    pub angle: XmlDecimal,
    #[serde(default, rename = "ContainerId")]
    pub container_id: Option<u32>,
    #[serde(default, rename = "CellX")]
    pub cell_x: Option<u32>,
    #[serde(default, rename = "CellY")]
    pub cell_y: Option<u32>,
}

impl From<BmaVariable> for XmlVariable {
    fn from(value: BmaVariable) -> Self {
        XmlVariable {
            id: value.id(),
            name: value.name().to_owned(),
            range_from: value.min_level(),
            range_to: value.max_level(),
            formula: value.formula_string(),
            r#type: String::default(),
            position_x: XmlDecimal::default(),
            position_y: XmlDecimal::default(),
            angle: XmlDecimal::default(),
            container_id: None,
            cell_x: None,
            cell_y: None,
        }
    }
}

impl From<(BmaVariable, BmaLayoutVariable)> for XmlVariable {
    fn from(value: (BmaVariable, BmaLayoutVariable)) -> Self {
        let (variable, layout) = value;
        let mut variable = XmlVariable::from(variable);
        variable.r#type = layout.variable_type().to_string();
        variable.position_x = XmlDecimal(layout.position().0.decimal());
        variable.position_y = XmlDecimal(layout.position().1.decimal());
        variable.angle = XmlDecimal(layout.angle().decimal());
        variable.container_id = layout.container_id();
        if let Some((x, y)) = layout.cell() {
            variable.cell_x = Some(x);
            variable.cell_y = Some(y);
        }
        variable
    }
}

impl From<(&XmlBmaModel, &XmlVariable)> for BmaVariable {
    fn from(value: (&XmlBmaModel, &XmlVariable)) -> Self {
        let (model, variable) = value;

        let variables = model.regulators(variable.id);

        let formula =
            BmaUpdateFunction::parse_optional_with_hint(variable.formula.as_str(), &variables).map(
                |parsed| match parsed {
                    Ok(function) => crate::model::bma_variable::Formula::Valid(function),
                    Err(error) => crate::model::bma_variable::Formula::Invalid(error),
                },
            );
        crate::model::bma_variable::BmaVariable::from_parts(
            variable.id,
            variable.name.clone(),
            (variable.range_from, variable.range_to),
            formula,
        )
    }
}

impl From<XmlVariable> for BmaLayoutVariable {
    fn from(value: XmlVariable) -> Self {
        // In XML, most data about variable layout is stored directly with variables.
        let cell = match (value.cell_x, value.cell_y) {
            (Some(x), Some(y)) => Some((x, y)),
            _ => None,
        };
        BmaLayoutVariable::from_parts(
            value.id,
            value.container_id,
            VariableType::from(value.r#type.as_str()),
            value.name.clone(),
            String::default(),
            (
                crate::BmaDecimal::from_decimal(value.position_x.0),
                crate::BmaDecimal::from_decimal(value.position_y.0),
            ),
            crate::BmaDecimal::from_decimal(value.angle.0),
            cell,
        )
    }
}
