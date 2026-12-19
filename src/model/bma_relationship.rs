use crate::utils::is_unique_id;
use crate::{BmaNetwork, BmaVariable, ContextualValidation, ErrorReporter};
#[cfg(feature = "param-bn")]
use biodivine_lib_param_bn::Monotonicity;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use thiserror::Error;

/// A relationship of a given [`RelationshipType`] between two [`BmaVariable`] objects.
///
/// Expected invariants (checked during validation):
///  - Relationship `id` must be unique within the relationships of the
///    enclosing [`BmaNetwork`].
///  - Variables `from_variable` and `to_variable` must exist in
///    the enclosing [`BmaNetwork`].
///
/// Note that in theory, multiple relationships are allowed between the same pair of variables.
/// If they have the same type, it is equivalent to having a single relationship. If they
/// have different types, it is equivalent to having both an activator and an inhibitor at the
/// same time (i.e., a non-monotonic relationship).
///
#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct BmaRelationship {
    id: u32,
    source: u32,
    target: u32,
    relationship_type: RelationshipType, // Corresponds to "Type" in JSON/XML
}

impl BmaRelationship {
    /// Make a new [`RelationshipType::Activator`] relationship between two variables.
    #[must_use]
    pub fn new_activator(id: u32, from: u32, to: u32) -> Self {
        BmaRelationship {
            id,
            source: from,
            target: to,
            relationship_type: RelationshipType::Activator,
        }
    }

    /// Make a new [`RelationshipType::Inhibitor`] relationship between two variables.
    #[must_use]
    pub fn new_inhibitor(id: u32, from: u32, to: u32) -> Self {
        BmaRelationship {
            id,
            source: from,
            target: to,
            relationship_type: RelationshipType::Inhibitor,
        }
    }

    /// The identifier of the relationship.
    #[must_use]
    pub fn id(&self) -> u32 {
        self.id
    }

    /// The id of the regulating variable (the `from` end of the relationship).
    #[must_use]
    pub fn source(&self) -> u32 {
        self.source
    }

    /// The id of the regulated variable (the `to` end of the relationship).
    #[must_use]
    pub fn target(&self) -> u32 {
        self.target
    }

    /// The type of the relationship: its `Type` in the file formats.
    #[must_use]
    pub fn relationship_type(&self) -> RelationshipType {
        self.relationship_type.clone()
    }

    /// Sets the id of the regulating variable.
    pub fn set_source(&mut self, source: u32) {
        self.source = source;
    }

    /// Sets the id of the regulated variable.
    pub fn set_target(&mut self, target: u32) {
        self.target = target;
    }

    /// Sets the type of the relationship.
    pub fn set_relationship_type(&mut self, relationship_type: RelationshipType) {
        self.relationship_type = relationship_type;
    }

    /// A relationship with this id, between the variables `source` and `target`, of the given
    /// type. The endpoints are checked when the relationship joins a [`crate::BmaNetwork`]
    /// ([`crate::BmaNetwork::add_relationship`]) or is validated; the format allows a type the
    /// crate does not define ([`RelationshipType::Unknown`]), and a file read keeps it.
    #[must_use]
    pub fn new(id: u32, source: u32, target: u32, relationship_type: RelationshipType) -> Self {
        BmaRelationship {
            id,
            source,
            target,
            relationship_type,
        }
    }

    /// Builds the relationship from its parts, for the file readers and the crate's own tests.
    pub(crate) fn from_parts(
        id: u32,
        source: u32,
        target: u32,
        relationship_type: RelationshipType,
    ) -> Self {
        BmaRelationship {
            id,
            source,
            target,
            relationship_type,
        }
    }

    /// Find the regulator variable (`source`) in the enclosing [`BmaNetwork`], assuming
    /// the regulator variable exists.
    #[must_use]
    pub fn find_regulator_variable<'a>(&self, network: &'a BmaNetwork) -> Option<&'a BmaVariable> {
        network.find_variable(self.source)
    }

    /// Find the target variable (`target`) in the enclosing [`BmaNetwork`], assuming
    /// the target variable exists.
    #[must_use]
    pub fn find_target_variable<'a>(&self, network: &'a BmaNetwork) -> Option<&'a BmaVariable> {
        network.find_variable(self.target)
    }
}

impl ContextualValidation<BmaNetwork> for BmaRelationship {
    type Error = BmaRelationshipError;

    fn validate_all<R: ErrorReporter<Self::Error>>(&self, context: &BmaNetwork, reporter: &mut R) {
        // Ensure that regulator and target exist in the enclosing BmaNetwork.

        if self.find_regulator_variable(context).is_none() {
            reporter.report(BmaRelationshipError::RegulatorVariableNotFound {
                id: self.id(),
                from_variable: self.source,
            });
        }

        if self.find_target_variable(context).is_none() {
            reporter.report(BmaRelationshipError::TargetVariableNotFound {
                id: self.id,
                to_variable: self.target,
            });
        }

        // Ensure that the relationship id is unique within the enclosing BmaNetwork.

        let Ok(is_unique) = is_unique_id(context.relationships(), self, BmaRelationship::id) else {
            // This is not a validation error; this violates the whole contract of the validation
            // mechanism and is therefore allowed to fail (instead of returning an error).
            panic!(
                "Precondition violation: validated relationship is not part of the `BmaNetwork`."
            )
        };

        if !is_unique {
            reporter.report(BmaRelationshipError::IdNotUnique { id: self.id });
        }

        if let RelationshipType::Unknown(value) = &self.relationship_type {
            reporter.report(BmaRelationshipError::UnknownRelationshipType {
                id: self.id,
                value: value.clone(),
            });
        }
    }
}

/// Possible validation errors for [`BmaRelationship`].
#[derive(Error, Debug, Clone, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum BmaRelationshipError {
    #[error("(Relationship: `{id}`) Relationship id must be unique in the `BmaNetwork`")]
    IdNotUnique { id: u32 },
    #[error("(Relationship: `{id}`) Regulator (`{from_variable}`) not found in the `BmaNetwork`")]
    RegulatorVariableNotFound { id: u32, from_variable: u32 },
    #[error("(Relationship: `{id}`) Target (`{to_variable}`) not found in the `BmaNetwork`")]
    TargetVariableNotFound { id: u32, to_variable: u32 },
    #[error("(Relationship: `{id}`) Unknown relationship type `{value}`")]
    UnknownRelationshipType { id: u32, value: String },
}

/// The type of [`BmaRelationship`] between two variables in a [`BmaNetwork`].
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub enum RelationshipType {
    #[default]
    Activator,
    Inhibitor,
    Unknown(String),
}

/*
   For serialization, we need to override the default behavior, which in XML is to
   serialize/deserialize using tags, not string values.
*/

impl Serialize for RelationshipType {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        match self {
            RelationshipType::Activator => serializer.serialize_str("Activator"),
            RelationshipType::Inhibitor => serializer.serialize_str("Inhibitor"),
            RelationshipType::Unknown(s) => serializer.serialize_str(s),
        }
    }
}

impl<'de> Deserialize<'de> for RelationshipType {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let s: String = String::deserialize(deserializer)?;
        match s.to_lowercase().as_str() {
            "activator" => Ok(RelationshipType::Activator),
            "inhibitor" => Ok(RelationshipType::Inhibitor),
            _ => Ok(RelationshipType::Unknown(s)),
        }
    }
}

/// Conversion to the monotonicity of a `biodivine-lib-param-bn` regulation.
/// Available with the `param-bn` feature.
#[cfg(feature = "param-bn")]
impl TryFrom<RelationshipType> for Monotonicity {
    type Error = ();

    fn try_from(value: RelationshipType) -> Result<Self, Self::Error> {
        match value {
            RelationshipType::Activator => Ok(Monotonicity::Activation),
            RelationshipType::Inhibitor => Ok(Monotonicity::Inhibition),
            RelationshipType::Unknown(_value) => Err(()),
        }
    }
}

/// Conversion from the monotonicity of a `biodivine-lib-param-bn` regulation.
/// Available with the `param-bn` feature.
#[cfg(feature = "param-bn")]
impl From<Monotonicity> for RelationshipType {
    fn from(val: Monotonicity) -> Self {
        match val {
            Monotonicity::Activation => RelationshipType::Activator,
            Monotonicity::Inhibition => RelationshipType::Inhibitor,
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::model::bma_relationship::BmaRelationshipError;
    use crate::{BmaNetwork, BmaRelationship, BmaVariable, ContextualValidation};

    #[test]
    fn variable_getters() {
        let v1 = BmaVariable::new_boolean(0, "v1", None);
        let v2 = BmaVariable::new_boolean(1, "v2", None);
        let r1 = BmaRelationship::new_activator(0, 0, 1);
        let r2 = BmaRelationship::new_activator(0, 1, 2);

        let network = BmaNetwork::new(vec![v1.clone(), v2.clone()], vec![r1.clone(), r2.clone()]);

        assert_eq!(r1.find_regulator_variable(&network), Some(&v1));
        assert_eq!(r1.find_target_variable(&network), Some(&v2));
        assert_eq!(r2.find_regulator_variable(&network), Some(&v2));
        assert_eq!(r2.find_target_variable(&network), None);
    }

    #[test]
    #[cfg(feature = "param-bn")]
    fn relationship_conversions() {
        use crate::RelationshipType;
        use biodivine_lib_param_bn::Monotonicity;
        assert_eq!(
            Monotonicity::try_from(RelationshipType::Activator).unwrap(),
            Monotonicity::Activation
        );
        assert_eq!(
            Monotonicity::try_from(RelationshipType::Inhibitor).unwrap(),
            Monotonicity::Inhibition
        );
        assert_eq!(
            RelationshipType::from(Monotonicity::Activation),
            RelationshipType::Activator
        );
        assert_eq!(
            RelationshipType::from(Monotonicity::Inhibition),
            RelationshipType::Inhibitor
        );
    }

    #[test]
    fn relationship_serialization() {
        let relationship = BmaRelationship::new_inhibitor(5, 3, 6);
        let serialized = serde_json::to_string(&relationship).unwrap();
        // The field names of this derive are the Rust field names; the file formats go
        // through the JSON/XML layer, whose wire names (`From`, `To`, `Type`) are unchanged.
        assert_eq!(
            serialized,
            r#"{"id":5,"source":3,"target":6,"relationship_type":"Inhibitor"}"#
        );
        let deserialized: BmaRelationship = serde_json::from_str(&serialized).unwrap();
        assert_eq!(relationship, deserialized);
    }

    #[test]
    // The validate method panics with an explicit precondition message when the
    // element is not part of the enclosing structure; pinning the message keeps
    // the test failing if the failure changes shape.
    #[should_panic(expected = "validated relationship is not part of the `BmaNetwork`")]
    fn cannot_validate_when_not_in_network() {
        let relationship = BmaRelationship::default();
        let network = BmaNetwork::default();
        relationship.validate(&network).unwrap();
    }

    #[test]
    fn default_relationship_is_valid() {
        let v = BmaVariable::default();
        let r = BmaRelationship::default();
        let network = BmaNetwork::new(vec![v], vec![r.clone()]);
        assert!(r.validate(&network).is_ok());
    }

    #[test]
    fn unknown_regulator_variable() {
        let v = BmaVariable::default();
        let r = BmaRelationship::new_activator(0, 1, 0);
        let network = BmaNetwork::new(vec![v], vec![r.clone()]);

        let issues = r.validate(&network).unwrap_err();
        assert_eq!(
            issues,
            vec![BmaRelationshipError::RegulatorVariableNotFound {
                id: 0,
                from_variable: 1,
            }]
        );
    }

    #[test]
    fn unknown_target_variable() {
        let v = BmaVariable::default();
        let r = BmaRelationship::new_activator(0, 0, 1);
        let network = BmaNetwork::new(vec![v], vec![r.clone()]);

        let issues = r.validate(&network).unwrap_err();
        assert_eq!(
            issues,
            vec![BmaRelationshipError::TargetVariableNotFound {
                id: 0,
                to_variable: 1,
            }]
        );
    }

    #[test]
    fn duplicate_ids() {
        let v = BmaVariable::default();
        let r = BmaRelationship::default();
        let network = BmaNetwork::new(vec![v], vec![r.clone(), r.clone()]);

        let issues = r.validate(&network).unwrap_err();
        assert_eq!(issues, vec![BmaRelationshipError::IdNotUnique { id: 0 }]);
    }
}
