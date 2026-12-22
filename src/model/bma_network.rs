use crate::Severity;
use crate::model::bma_relationship::BmaRelationshipError;
use crate::model::bma_variable::Formula;
use crate::update_function::{BmaUpdateFunction, create_default_update_fn};
use crate::{
    BmaRelationship, BmaVariable, BmaVariableError, ContextualValidation, RelationshipType,
    Validation,
};
use cancel_this::{Cancellable, is_cancelled};
use serde::{Deserialize, Serialize};
use serde_with::skip_serializing_none;
use thiserror::Error;

/// Named model with several [`BmaVariable`] objects that are connected through various
/// [`BmaRelationship`] objects. The model name can be blank.
///
/// This is the main part of [`crate::BmaModel`], and it is always required.
#[skip_serializing_none]
#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct BmaNetwork {
    name: String,
    variables: Vec<BmaVariable>,
    relationships: Vec<BmaRelationship>,
}

impl BmaNetwork {
    /// Create a new [`BmaNetwork`] from the provided data.
    #[must_use]
    pub fn new(variables: Vec<BmaVariable>, relationships: Vec<BmaRelationship>) -> Self {
        BmaNetwork {
            name: String::default(),
            variables,
            relationships,
        }
    }

    /// The name of the network (may be blank).
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Sets the name of the network.
    pub fn set_name(&mut self, name: impl Into<String>) {
        self.name = name.into();
    }

    /// The variables of the network, in the order the file declares them.
    #[must_use]
    pub fn variables(&self) -> &[BmaVariable] {
        &self.variables
    }

    /// The variables of the network, mutably.
    ///
    /// The raw edit side of the network: variables can be added, removed and reordered. The
    /// invariants (unique ids, relationships between existing variables) are what [`Validation`]
    /// checks; prefer [`BmaNetwork::add_variable`] and [`BmaNetwork::remove_variable`], which
    /// check them as they go.
    pub fn variables_mut(&mut self) -> &mut Vec<BmaVariable> {
        &mut self.variables
    }

    /// The relationships of the network, in the order the file declares them.
    #[must_use]
    pub fn relationships(&self) -> &[BmaRelationship] {
        &self.relationships
    }

    /// The relationships of the network, mutably.
    ///
    /// The raw edit side of the network; see [`BmaNetwork::variables_mut`].
    pub fn relationships_mut(&mut self) -> &mut Vec<BmaRelationship> {
        &mut self.relationships
    }

    /// Adds a variable to the network.
    ///
    /// # Errors
    ///
    /// Returns [`BmaNetworkError::Variable`] wrapping
    ///  - [`BmaVariableError::IdNotUnique`] when the network already holds a variable with the
    ///    same id;
    ///  - [`BmaVariableError::RangeInvalid`] when the start of the range is above its end.
    pub fn add_variable(&mut self, variable: BmaVariable) -> Result<(), BmaNetworkError> {
        if self
            .variables
            .iter()
            .any(|existing| existing.id() == variable.id())
        {
            return Err(BmaNetworkError::Variable(BmaVariableError::IdNotUnique {
                id: variable.id(),
            }));
        }
        if variable.min_level() > variable.max_level() {
            return Err(BmaNetworkError::Variable(BmaVariableError::RangeInvalid {
                id: variable.id(),
                range: (variable.min_level(), variable.max_level()),
            }));
        }
        self.variables.push(variable);
        Ok(())
    }

    /// Removes and returns the variable with this id.
    ///
    /// # Errors
    ///
    /// Returns [`BmaNetworkError::UnknownVariable`] when the network holds no variable with
    /// the id. The relationships that touch the variable go with it: a relationship between
    /// variables the network does not hold is not a model the format reads back.
    ///
    /// When several variables share the id, only the first one is removed, and the relationships
    /// stay, because they can belong to the other variables.
    pub fn remove_variable(&mut self, id: u32) -> Result<BmaVariable, BmaNetworkError> {
        let position = self
            .variables
            .iter()
            .position(|variable| variable.id() == id)
            .ok_or(BmaNetworkError::UnknownVariable { id })?;
        let variable = self.variables.remove(position);
        if self.find_variable(id).is_none() {
            self.relationships
                .retain(|relationship| relationship.source() != id && relationship.target() != id);
        }
        Ok(variable)
    }

    /// Adds a relationship to the network.
    ///
    /// # Errors
    ///
    /// Returns [`BmaNetworkError::Relationship`] when the relationship's id is already taken
    /// or its source or target is not a variable of the network.
    pub fn add_relationship(
        &mut self,
        relationship: BmaRelationship,
    ) -> Result<(), BmaNetworkError> {
        if self
            .relationships
            .iter()
            .any(|existing| existing.id() == relationship.id())
        {
            return Err(BmaNetworkError::Relationship(
                BmaRelationshipError::IdNotUnique {
                    id: relationship.id(),
                },
            ));
        }
        if self.find_variable(relationship.source()).is_none() {
            return Err(BmaNetworkError::Relationship(
                BmaRelationshipError::RegulatorVariableNotFound {
                    id: relationship.id(),
                    from_variable: relationship.source(),
                },
            ));
        }
        if self.find_variable(relationship.target()).is_none() {
            return Err(BmaNetworkError::Relationship(
                BmaRelationshipError::TargetVariableNotFound {
                    id: relationship.id(),
                    to_variable: relationship.target(),
                },
            ));
        }
        self.relationships.push(relationship);
        Ok(())
    }

    /// Removes and returns the relationship with this id.
    ///
    /// # Errors
    ///
    /// Returns [`BmaNetworkError::UnknownRelationship`] when the network holds no
    /// relationship with the id.
    pub fn remove_relationship(&mut self, id: u32) -> Result<BmaRelationship, BmaNetworkError> {
        let position = self
            .relationships
            .iter()
            .position(|relationship| relationship.id() == id)
            .ok_or(BmaNetworkError::UnknownRelationship { id })?;
        Ok(self.relationships.remove(position))
    }

    /// Builds the network from its parts. Nothing is checked; see [`Validation`].
    #[must_use]
    pub fn from_parts(
        name: String,
        variables: Vec<BmaVariable>,
        relationships: Vec<BmaRelationship>,
    ) -> Self {
        BmaNetwork {
            name,
            variables,
            relationships,
        }
    }

    /// Find the [`BmaVariable`] with this id, if the network holds it.
    #[must_use]
    pub fn find_variable(&self, id: u32) -> Option<&BmaVariable> {
        self.variables.iter().find(|v| v.id() == id)
    }

    /// The variables that regulate `target_var`, optionally filtered by regulator type, in
    /// increasing id order and each once (a pair of variables may carry more than one
    /// relationship).
    ///
    /// If network validation passed successfully, you can assume that there is no
    /// [`RelationshipType::Unknown`] (i.e. every relationship is either an activator,
    /// or an inhibitor).
    pub fn regulators(
        &self,
        target_var: u32,
        relationship: &Option<RelationshipType>,
    ) -> impl Iterator<Item = u32> {
        let regulators: std::collections::BTreeSet<u32> = self
            .relationships
            .iter()
            .filter(|r| r.target() == target_var)
            .filter(|r| {
                relationship
                    .as_ref()
                    .is_none_or(|x| *x == r.relationship_type())
            })
            .map(BmaRelationship::source)
            .collect();
        regulators.into_iter()
    }
}

/// Utility methods for dealing with default functions.
impl BmaNetwork {
    /// Build the default update function which is used by BMA if no other function is provided.
    #[must_use]
    pub fn build_default_update_function(&self, var_id: u32) -> BmaUpdateFunction {
        create_default_update_fn(self, var_id)
    }

    /// Modify this BMA model such that the given variable uses the default update function.
    ///
    /// Returns the previous update function.
    ///
    /// See also [`BmaNetwork::build_default_update_function`].
    ///
    /// # Panics
    ///
    /// Panics if the given `var_id` does not reference a network variable.
    pub fn set_default_function(&mut self, var_id: u32) -> Option<Formula> {
        let update = self.build_default_update_function(var_id);
        let variable = self
            .variables
            .iter_mut()
            .find(|v| v.id() == var_id)
            .expect("Precondition violated: No variable with given id.");
        variable.replace_formula(Formula::Valid(update))
    }

    /// Add default update functions for all variables where the update function is missing.
    pub fn populate_missing_functions(&mut self) {
        let missing_var_ids = self
            .variables
            .iter()
            .filter(|v| v.formula().is_none())
            .map(BmaVariable::id)
            .collect::<Vec<_>>();
        for id in missing_var_ids {
            let _ = self.set_default_function(id); // throw away the old function
        }
    }
}

/// Possible validation errors for [`BmaNetwork`].
#[derive(Error, Debug, Clone, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum BmaNetworkError {
    #[error(transparent)]
    Variable(#[from] BmaVariableError),
    #[error(transparent)]
    Relationship(#[from] BmaRelationshipError),
    /// The network holds no variable with this id.
    #[error("the network holds no variable with the id `{id}`")]
    UnknownVariable {
        /// The id that was named.
        id: u32,
    },
    /// The network holds no relationship with this id.
    #[error("the network holds no relationship with the id `{id}`")]
    UnknownRelationship {
        /// The id that was named.
        id: u32,
    },
}

impl BmaNetworkError {
    /// A stable identifier of the kind of this problem, such as `variable-range-invalid`. Programs can match on it
    /// instead of the message.
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            BmaNetworkError::Variable(error) => error.code(),
            BmaNetworkError::Relationship(error) => error.code(),
            BmaNetworkError::UnknownVariable { .. } => "network-variable-unknown",
            BmaNetworkError::UnknownRelationship { .. } => "network-relationship-unknown",
        }
    }

    /// How serious this problem is.
    #[must_use]
    pub fn severity(&self) -> Severity {
        match self {
            BmaNetworkError::Variable(error) => error.severity(),
            BmaNetworkError::Relationship(error) => error.severity(),
            BmaNetworkError::UnknownVariable { .. }
            | BmaNetworkError::UnknownRelationship { .. } => Severity::Error,
        }
    }
}

impl Validation for BmaNetwork {
    type Error = BmaNetworkError;

    fn validate(&self) -> Cancellable<Vec<Self::Error>> {
        let mut errors = Vec::new();
        // Check all variables.
        for var in &self.variables {
            is_cancelled!()?;
            errors.extend(var.validate(self)?.into_iter().map(Into::into));
        }

        // Check all relationships.
        for relationship in &self.relationships {
            is_cancelled!()?;
            errors.extend(relationship.validate(self)?.into_iter().map(Into::into));
        }
        Ok(errors)
    }
}

#[cfg(test)]
mod tests {
    use crate::model::tests::simple_network;
    use crate::{BmaNetwork, BmaRelationship, BmaVariable, RelationshipType, Validation};
    use RelationshipType::{Activator, Inhibitor};

    #[test]
    fn default_network_is_valid() {
        let network = BmaNetwork::default();
        assert_eq!(network.validate().unwrap(), vec![]);
    }

    #[test]
    fn simple_network_is_valid() {
        let network = simple_network();
        assert_eq!(network.validate().unwrap(), vec![]);
    }

    /// The regulators iterate in a deterministic (increasing id) order, each once,
    /// filtered by type.
    #[test]
    fn regulators_are_deterministic_and_sorted() {
        let network = BmaNetwork {
            name: String::new(),
            variables: vec![
                BmaVariable::new_boolean(1, "a", None),
                BmaVariable::new_boolean(2, "b", None),
                BmaVariable::new_boolean(3, "c", None),
            ],
            relationships: vec![
                BmaRelationship::new_activator(10, 3, 1),
                BmaRelationship::new_inhibitor(11, 2, 1),
                BmaRelationship::new_activator(12, 3, 1),
            ],
        };
        let all: Vec<u32> = network.regulators(1, &None).collect();
        assert_eq!(all, [2, 3]);
        let activators: Vec<u32> = network.regulators(1, &Some(Activator)).collect();
        assert_eq!(activators, [3]);
        let inhibitors: Vec<u32> = network.regulators(1, &Some(Inhibitor)).collect();
        assert_eq!(inhibitors, [2]);
    }
}
