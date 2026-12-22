use crate::Decimal;
use crate::Severity;
use crate::{
    BmaLayoutContainer, BmaLayoutContainerError, BmaLayoutVariable, BmaLayoutVariableError,
    BmaModel, ContextualValidation,
};
use cancel_this::{Cancellable, is_cancelled};
use serde::{Deserialize, Serialize};
use serde_with::skip_serializing_none;
use std::collections::BTreeMap;
use thiserror::Error;

/// A layout describing positions and types of variables and containers.
/// Most fields are optional, as the layout contains mostly complementary information.
///
/// Set of variables here should be a subset of the variables in the model.
#[skip_serializing_none]
#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct BmaLayout {
    variables: Vec<BmaLayoutVariable>,
    containers: Vec<BmaLayoutContainer>,
    description: String,
    zoom_level: Option<Decimal>,
    pan: Option<(Decimal, Decimal)>,
}

impl BmaLayout {
    /// Find an instance of [`BmaLayoutVariable`] stored in this layout, if it exists.
    #[must_use]
    pub fn find_variable(&self, id: u32) -> Option<&BmaLayoutVariable> {
        self.variables.iter().find(|v| v.id() == id)
    }

    /// Find an instance of [`BmaLayoutContainer`] stored in this layout, if it exists.
    #[must_use]
    pub fn find_container(&self, id: u32) -> Option<&BmaLayoutContainer> {
        self.containers.iter().find(|v| v.id() == id)
    }

    /// The layout entries of the variables, in the order the file declares them.
    #[must_use]
    pub fn variables(&self) -> &[BmaLayoutVariable] {
        &self.variables
    }

    /// The containers of the layout, in the order the file declares them.
    #[must_use]
    pub fn containers(&self) -> &[BmaLayoutContainer] {
        &self.containers
    }

    /// The description of the layout.
    #[must_use]
    pub fn description(&self) -> &str {
        &self.description
    }

    /// The zoom level of the canvas, when the file carries one.
    #[must_use]
    pub fn zoom_level(&self) -> Option<Decimal> {
        self.zoom_level
    }

    /// The pan of the canvas, when the file carries one.
    #[must_use]
    pub fn pan(&self) -> Option<(Decimal, Decimal)> {
        self.pan
    }

    /// Sets the description of the layout.
    pub fn set_description(&mut self, description: impl Into<String>) {
        self.description = description.into();
    }

    /// Sets the zoom level of the canvas.
    pub fn set_zoom_level(&mut self, zoom_level: Option<Decimal>) {
        self.zoom_level = zoom_level;
    }

    /// Sets the pan of the canvas.
    pub fn set_pan(&mut self, pan: Option<(Decimal, Decimal)>) {
        self.pan = pan;
    }

    /// The variable entry with this id, mutably.
    ///
    /// This is the edit side of [`BmaLayout::find_variable`]: the entry changes in place,
    /// through the `set_*` methods of [`BmaLayoutVariable`].
    pub fn variable_mut(&mut self, id: u32) -> Option<&mut BmaLayoutVariable> {
        self.variables.iter_mut().find(|v| v.id() == id)
    }

    /// The container with this id, mutably.
    ///
    /// This is the edit side of [`BmaLayout::find_container`].
    pub fn container_mut(&mut self, id: u32) -> Option<&mut BmaLayoutContainer> {
        self.containers.iter_mut().find(|v| v.id() == id)
    }

    /// The variable entries of the layout, mutably.
    ///
    /// The raw edit side of the layout: entries can be added, removed and reordered. The
    /// invariants (unique ids, ids of variables the model holds) are what [`crate::Validation`]
    /// checks; an edit that breaks one is reported there, not silently accepted.
    pub fn variables_mut(&mut self) -> &mut Vec<BmaLayoutVariable> {
        &mut self.variables
    }

    /// The containers of the layout, mutably.
    ///
    /// The raw edit side of the layout; see [`BmaLayout::variables_mut`].
    pub fn containers_mut(&mut self) -> &mut Vec<BmaLayoutContainer> {
        &mut self.containers
    }

    /// The variable entries by their id. When several entries share an id, the map holds the
    /// first one, the same as [`BmaLayout::find_variable`].
    pub(crate) fn variables_by_id(&self) -> BTreeMap<u32, &BmaLayoutVariable> {
        // A later insertion replaces an earlier one, hence the reverse order.
        self.variables.iter().rev().map(|v| (v.id(), v)).collect()
    }

    /// Adds a variable entry to the layout.
    ///
    /// # Errors
    ///
    /// Returns [`BmaLayoutError::Variable`] wrapping
    /// [`BmaLayoutVariableError::IdNotUnique`] when the layout already holds an entry with
    /// the same id.
    pub fn add_variable(&mut self, variable: BmaLayoutVariable) -> Result<(), BmaLayoutError> {
        if self
            .variables
            .iter()
            .any(|existing| existing.id() == variable.id())
        {
            return Err(BmaLayoutError::Variable(
                BmaLayoutVariableError::IdNotUnique { id: variable.id() },
            ));
        }
        self.variables.push(variable);
        Ok(())
    }

    /// Removes and returns the variable entry with this id.
    ///
    /// # Errors
    ///
    /// Returns [`BmaLayoutError::UnknownVariable`] when the layout holds no entry with the id.
    pub fn remove_variable(&mut self, id: u32) -> Result<BmaLayoutVariable, BmaLayoutError> {
        let position = self
            .variables
            .iter()
            .position(|existing| existing.id() == id)
            .ok_or(BmaLayoutError::UnknownVariable { id })?;
        Ok(self.variables.remove(position))
    }

    /// Adds a container to the layout.
    ///
    /// # Errors
    ///
    /// Returns [`BmaLayoutError::Container`] wrapping
    /// [`BmaLayoutContainerError::IdNotUnique`] when the layout already holds a container with
    /// the same id.
    pub fn add_container(&mut self, container: BmaLayoutContainer) -> Result<(), BmaLayoutError> {
        if self
            .containers
            .iter()
            .any(|existing| existing.id() == container.id())
        {
            return Err(BmaLayoutError::Container(
                BmaLayoutContainerError::IdNotUnique { id: container.id() },
            ));
        }
        self.containers.push(container);
        Ok(())
    }

    /// Removes and returns the container with this id.
    ///
    /// # Errors
    ///
    /// Returns [`BmaLayoutError::UnknownContainer`] when the layout holds no container with
    /// the id.
    pub fn remove_container(&mut self, id: u32) -> Result<BmaLayoutContainer, BmaLayoutError> {
        let position = self
            .containers
            .iter()
            .position(|existing| existing.id() == id)
            .ok_or(BmaLayoutError::UnknownContainer { id })?;
        Ok(self.containers.remove(position))
    }

    /// Builds the layout from its parts. Nothing is checked; see [`crate::Validation`].
    #[must_use]
    pub fn from_parts(
        variables: Vec<BmaLayoutVariable>,
        containers: Vec<BmaLayoutContainer>,
        description: String,
        zoom_level: Option<Decimal>,
        pan: Option<(Decimal, Decimal)>,
    ) -> Self {
        BmaLayout {
            variables,
            containers,
            description,
            zoom_level,
            pan,
        }
    }
}

/// Possible validation errors for [`BmaLayout`].
#[derive(Error, Debug, Clone, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum BmaLayoutError {
    #[error(transparent)]
    Variable(#[from] BmaLayoutVariableError),
    #[error(transparent)]
    Container(#[from] BmaLayoutContainerError),
    /// The layout holds no variable entry with this id.
    #[error("the layout holds no variable entry with the id `{id}`")]
    UnknownVariable {
        /// The id that was named.
        id: u32,
    },
    /// The layout holds no container with this id.
    #[error("the layout holds no container with the id `{id}`")]
    UnknownContainer {
        /// The id that was named.
        id: u32,
    },
}

impl BmaLayoutError {
    /// A stable identifier of the kind of this problem, such as `layout-variable-id-not-unique`. Programs can match on it
    /// instead of the message.
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            BmaLayoutError::Variable(error) => error.code(),
            BmaLayoutError::Container(error) => error.code(),
            BmaLayoutError::UnknownVariable { .. } => "layout-variable-unknown",
            BmaLayoutError::UnknownContainer { .. } => "layout-container-unknown",
        }
    }

    /// How serious this problem is.
    #[must_use]
    pub fn severity(&self) -> Severity {
        match self {
            BmaLayoutError::Variable(error) => error.severity(),
            BmaLayoutError::Container(error) => error.severity(),
            BmaLayoutError::UnknownVariable { .. } | BmaLayoutError::UnknownContainer { .. } => {
                Severity::Error
            }
        }
    }
}

impl ContextualValidation<BmaModel> for BmaLayout {
    type Error = BmaLayoutError;

    fn validate(&self, context: &BmaModel) -> Cancellable<Vec<Self::Error>> {
        let mut errors = Vec::new();
        for var in &self.variables {
            is_cancelled!()?;
            errors.extend(var.validate(context)?.into_iter().map(Into::into));
        }

        for container in &self.containers {
            is_cancelled!()?;
            errors.extend(container.validate(self)?.into_iter().map(Into::into));
        }
        Ok(errors)
    }
}

#[cfg(test)]
mod tests {
    use crate::model::tests::{simple_layout, simple_network};
    use crate::{BmaLayout, BmaModel, BmaNetwork, ContextualValidation};
    use std::collections::BTreeMap;

    #[test]
    fn default_layout_is_valid() {
        let layout = BmaLayout::default();
        let model = BmaModel::new(BmaNetwork::default(), layout.clone(), BTreeMap::default());
        assert_eq!(layout.validate(&model).unwrap(), vec![]);
    }

    #[test]
    fn simple_layout_is_valid() {
        let network = simple_network();
        let layout = simple_layout();
        let model = BmaModel::new(network, layout.clone(), BTreeMap::default());
        assert_eq!(layout.validate(&model).unwrap(), vec![]);
    }

    #[test]
    fn description_empty() {
        let layout = BmaLayout::default();
        let model = BmaModel::new(simple_network(), layout.clone(), BTreeMap::default());
        assert_eq!(layout.validate(&model).unwrap(), vec![]);
    }
}
