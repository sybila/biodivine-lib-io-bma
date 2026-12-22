use crate::Decimal;
use crate::Severity;
use crate::utils::is_unique_id;
use crate::{BmaModel, ContextualValidation};
use cancel_this::Cancellable;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_with::skip_serializing_none;
use std::fmt::{Display, Formatter};
use thiserror::Error;

/// Additional layout information regarding a [`crate::BmaVariable`].
///
/// Expected invariants (checked during validation):
///  - The `id` must be unique within the layout variable IDs, and it must correspond to the
///    `id` of one [`crate::BmaVariable`] in the same model.
///  - If `container_id` is set, it must refer to an existing [`crate::BmaLayoutContainer`].
///
/// Note that variable `name` is also stored in [`crate::BmaVariable`]. Typically, these values
/// are the same, but this is not a verified invariant (i.e., in theory, you could use one name
/// for the variable, and another name for its layout counterpart).
#[skip_serializing_none]
#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct BmaLayoutVariable {
    id: u32,
    container_id: Option<u32>,
    r#type: VariableType,
    name: String,
    description: String,
    position: (Decimal, Decimal),
    angle: Decimal,
    cell: Option<(u32, u32)>,
}

impl BmaLayoutVariable {
    /// Create a layout variable for a [`crate::BmaVariable`] referenced by the given `id`
    /// and `name`, with an optional `container_id`.
    ///
    /// Remaining values are set to default.
    #[must_use]
    pub fn new(id: u32, name: &str, container_id: Option<u32>) -> Self {
        BmaLayoutVariable {
            id,
            container_id,
            name: name.to_string(),
            ..Default::default()
        }
    }

    /// The id of the [`crate::BmaVariable`] this layout entry describes.
    #[must_use]
    pub fn id(&self) -> u32 {
        self.id
    }

    /// The container this entry sits in, when it sits in one.
    #[must_use]
    pub fn container_id(&self) -> Option<u32> {
        self.container_id
    }

    /// The type of the variable (`Default`, `Constant`, `MembraneReceptor`, …).
    #[must_use]
    pub fn variable_type(&self) -> &VariableType {
        &self.r#type
    }

    /// The name of the variable, as the layout writes it.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The description of the variable, when the layout carries one.
    #[must_use]
    pub fn description(&self) -> &str {
        &self.description
    }

    /// The position of the variable on the canvas.
    #[must_use]
    pub fn position(&self) -> (Decimal, Decimal) {
        self.position
    }

    /// The rotation angle of the variable.
    #[must_use]
    pub fn angle(&self) -> Decimal {
        self.angle
    }

    /// The grid cell the variable sits in, when the layout carries one.
    #[must_use]
    pub fn cell(&self) -> Option<(u32, u32)> {
        self.cell
    }

    /// Sets the container of the entry.
    pub fn set_container_id(&mut self, container_id: Option<u32>) {
        self.container_id = container_id;
    }

    /// Sets the type of the variable.
    pub fn set_variable_type(&mut self, r#type: VariableType) {
        self.r#type = r#type;
    }

    /// Sets the name of the variable.
    pub fn set_name(&mut self, name: impl Into<String>) {
        self.name = name.into();
    }

    /// Sets the description of the variable.
    pub fn set_description(&mut self, description: impl Into<String>) {
        self.description = description.into();
    }

    /// Sets the position of the variable on the canvas.
    pub fn set_position(&mut self, position: (Decimal, Decimal)) {
        self.position = position;
    }

    /// Sets the rotation angle of the variable.
    pub fn set_angle(&mut self, angle: Decimal) {
        self.angle = angle;
    }

    /// Sets the grid cell of the variable.
    pub fn set_cell(&mut self, cell: Option<(u32, u32)>) {
        self.cell = cell;
    }

    /// Builds the entry from its parts.
    #[allow(clippy::too_many_arguments)]
    #[must_use]
    pub fn from_parts(
        id: u32,
        container_id: Option<u32>,
        r#type: VariableType,
        name: String,
        description: String,
        position: (Decimal, Decimal),
        angle: Decimal,
        cell: Option<(u32, u32)>,
    ) -> Self {
        BmaLayoutVariable {
            id,
            container_id,
            r#type,
            name,
            description,
            position,
            angle,
            cell,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub enum VariableType {
    #[default]
    Default,
    Constant,
    MembraneReceptor,
    Unknown(String),
}

impl From<&str> for VariableType {
    fn from(value: &str) -> Self {
        match value {
            "Default" | "" => VariableType::Default,
            "Constant" => VariableType::Constant,
            "MembraneReceptor" => VariableType::MembraneReceptor,
            value => VariableType::Unknown(value.to_string()),
        }
    }
}

impl Display for VariableType {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            VariableType::Default => f.write_str("Default"),
            VariableType::Constant => write!(f, "Constant"),
            VariableType::MembraneReceptor => write!(f, "MembraneReceptor"),
            VariableType::Unknown(value) => write!(f, "{value}"),
        }
    }
}

impl Serialize for VariableType {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(&self.to_string())
    }
}

impl<'de> Deserialize<'de> for VariableType {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let values = String::deserialize(deserializer)?;
        Ok(VariableType::from(values.as_str()))
    }
}

/// Possible validation errors for [`BmaLayoutVariable`].
#[derive(Error, Debug, Clone, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum BmaLayoutVariableError {
    #[error("(Layout var.: `{id}`) Id must be unique within `BmaLayout`")]
    IdNotUnique { id: u32 },
    #[error("(Layout var.: `{id}`) Variable not found in `BmaNetwork`")]
    VariableNotFound { id: u32 },
    #[error("(Layout var.: `{id}`) Container not found in `BmaLayout` with id `{container_id}`")]
    ContainerNotFound { id: u32, container_id: u32 },
    #[error("(Layout var.: `{id}`) Unknown variable type `{value}`")]
    UnknownVariableType { id: u32, value: String },
    #[error("(Layout var.: `{id}`) Variable type `{type}` is invalid: {message}")]
    InvalidVariableType {
        id: u32,
        r#type: VariableType,
        message: String,
    },
}

impl BmaLayoutVariableError {
    /// A stable identifier of the kind of this problem, such as `layout-variable-id-not-unique`. Programs can match on it
    /// instead of the message.
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            BmaLayoutVariableError::IdNotUnique { .. } => "layout-variable-id-not-unique",
            BmaLayoutVariableError::VariableNotFound { .. } => "layout-variable-not-in-network",
            BmaLayoutVariableError::ContainerNotFound { .. } => "layout-variable-container-unknown",
            BmaLayoutVariableError::UnknownVariableType { .. } => "layout-variable-type-unknown",
            BmaLayoutVariableError::InvalidVariableType { .. } => "layout-variable-type-mismatch",
        }
    }

    /// How serious this problem is.
    #[must_use]
    pub fn severity(&self) -> Severity {
        match self {
            BmaLayoutVariableError::UnknownVariableType { .. }
            | BmaLayoutVariableError::InvalidVariableType { .. } => Severity::Warning,
            BmaLayoutVariableError::IdNotUnique { .. }
            | BmaLayoutVariableError::VariableNotFound { .. }
            | BmaLayoutVariableError::ContainerNotFound { .. } => Severity::Error,
        }
    }
}

impl ContextualValidation<BmaModel> for BmaLayoutVariable {
    type Error = BmaLayoutVariableError;

    fn validate(&self, context: &BmaModel) -> Cancellable<Vec<Self::Error>> {
        let mut errors = Vec::new();
        if let Some(bma_var) = context.network().find_variable(self.id) {
            // Ensure that constant variables have the correct type.
            let is_const = self.r#type == VariableType::Constant;
            let bma_is_const = bma_var.has_constant_range();
            if is_const && !bma_is_const {
                errors.push(BmaLayoutVariableError::InvalidVariableType {
                    id: self.id,
                    r#type: self.r#type.clone(),
                    message: format!(
                        "Variable declared as constant, but has range `{:?}`",
                        bma_var.range()
                    ),
                });
            }
            if bma_is_const && !is_const {
                errors.push(BmaLayoutVariableError::InvalidVariableType {
                    id: self.id,
                    r#type: self.r#type.clone(),
                    message: format!(
                        "Variable has range {:?}, but is not declared as constant",
                        bma_var.range()
                    ),
                });
            }
        } else {
            // Ensure corresponding variable exists.
            errors.push(BmaLayoutVariableError::VariableNotFound { id: self.id });
        }

        if let Some(container_id) = self.container_id
            && context.layout().find_container(container_id).is_none()
        {
            errors.push(BmaLayoutVariableError::ContainerNotFound {
                id: self.id,
                container_id,
            });
        }

        // Ensure the item has a unique ID.
        let Ok(is_unique) = is_unique_id(context.layout().variables(), self, BmaLayoutVariable::id)
        else {
            // This is not a validation error; this violates the whole contract of the validation
            // mechanism and is therefore allowed to fail (instead of returning an error).
            panic!("Precondition violation: validated variable is not part of the `BmaLayout`.")
        };

        if !is_unique {
            errors.push(BmaLayoutVariableError::IdNotUnique { id: self.id });
        }

        if let VariableType::Unknown(value) = &self.r#type {
            errors.push(BmaLayoutVariableError::UnknownVariableType {
                id: self.id,
                value: value.clone(),
            });
        }
        Ok(errors)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BmaLayout, BmaNetwork, BmaVariable};
    use std::collections::BTreeMap;

    fn make_model_for_variable(l_var: &BmaLayoutVariable) -> BmaModel {
        let n_var = BmaVariable::new(l_var.id(), l_var.name(), (0, 1), None);
        let network = BmaNetwork::new(vec![n_var], vec![]);
        let layout =
            BmaLayout::from_parts(vec![l_var.clone()], Vec::new(), String::new(), None, None);

        BmaModel::new(network, layout, BTreeMap::default())
    }

    #[test]
    fn default_variable_is_valid() {
        let l_var = BmaLayoutVariable::default();
        let model = make_model_for_variable(&l_var);
        assert_eq!(l_var.validate(&model).unwrap(), vec![]);
    }

    #[test]
    fn blank_name() {
        let l_var = BmaLayoutVariable::default();
        let model = make_model_for_variable(&l_var);
        assert_eq!(l_var.validate(&model).unwrap(), vec![]);
    }

    #[test]
    fn blank_description() {
        let l_var = BmaLayoutVariable::default();
        let model = make_model_for_variable(&l_var);
        assert_eq!(l_var.validate(&model).unwrap(), vec![]);
    }

    #[test]
    // The validate method panics with an explicit precondition message when the
    // element is not part of the enclosing structure; pinning the message keeps
    // the test failing if the failure changes shape.
    #[should_panic(expected = "validated variable is not part of the `BmaLayout`")]
    fn undefined_variable() {
        let l_var = BmaLayoutVariable::new(5, "", None);
        let model = make_model_for_variable(&l_var);
        // Here, validation should actually panic, because we are validating a variable
        // which does not belong to the model (the model holds the entry with id 5).
        let other = BmaLayoutVariable::new(3, "", None);
        let _ = other.validate(&model).unwrap();
    }

    #[test]
    fn unknown_variable() {
        let l_var = BmaLayoutVariable::new(5, "", None);
        let mut model = make_model_for_variable(&l_var);
        model.network_mut().variables_mut().clear();
        let issues = l_var.validate(&model).unwrap();
        assert_eq!(
            issues,
            vec![BmaLayoutVariableError::VariableNotFound { id: 5 }]
        );
    }

    #[test]
    fn unknown_container() {
        let l_var = BmaLayoutVariable::new(0, "", Some(5));
        let model = make_model_for_variable(&l_var);
        let issues = l_var.validate(&model).unwrap();
        assert_eq!(
            issues,
            vec![BmaLayoutVariableError::ContainerNotFound {
                id: 0,
                container_id: 5
            }]
        );
    }

    #[test]
    fn unique_id() {
        let l_var = BmaLayoutVariable::new(5, "", None);
        let mut model = make_model_for_variable(&l_var);
        model.layout_mut().variables_mut().push(l_var.clone());
        let issues = l_var.validate(&model).unwrap();
        assert_eq!(issues, vec![BmaLayoutVariableError::IdNotUnique { id: 5 }]);
    }

    #[test]
    fn non_constant_variable_declaration() {
        let mut l_var = BmaLayoutVariable::new(5, "", None);
        l_var.set_variable_type(VariableType::Constant);
        let mut model = make_model_for_variable(&l_var);
        model.network_mut().variables_mut()[0]
            .set_range((0, 4))
            .unwrap();
        let issues = l_var.validate(&model).unwrap();
        assert_eq!(
            issues,
            vec![BmaLayoutVariableError::InvalidVariableType {
                id: 5,
                r#type: VariableType::Constant,
                message: "Variable declared as constant, but has range `(0, 4)`".to_string(),
            }]
        );
    }

    #[test]
    fn constant_variable_non_declaration() {
        let mut l_var = BmaLayoutVariable::new(5, "", None);
        l_var.set_variable_type(VariableType::MembraneReceptor);
        let mut model = make_model_for_variable(&l_var);
        model.network_mut().variables_mut()[0]
            .set_range((4, 4))
            .unwrap();
        let issues = l_var.validate(&model).unwrap();
        assert_eq!(
            issues,
            vec![BmaLayoutVariableError::InvalidVariableType {
                id: 5,
                r#type: VariableType::MembraneReceptor,
                message: "Variable has range (4, 4), but is not declared as constant".to_string(),
            }]
        );
    }
}
