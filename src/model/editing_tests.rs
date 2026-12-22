//! Tests of the methods that edit a model after it was read or built.

use crate::RelationshipType::{Activator, Inhibitor, Unknown};
use crate::model::tests::{simple_layout, simple_network};
use crate::update_function::{BmaUpdateFunction, InvalidBmaExpression};
use crate::{
    BmaLayout, BmaLayoutContainer, BmaLayoutContainerError, BmaLayoutError, BmaLayoutVariable,
    BmaLayoutVariableError, BmaModel, BmaNetwork, BmaNetworkError, BmaRelationship,
    BmaRelationshipError, BmaVariable, BmaVariableError, Decimal, Formula, VariableType,
};
use std::collections::BTreeMap;

#[test]
fn network_add_and_remove_variable() {
    let mut network = simple_network();
    let original = network.clone();

    let duplicate = BmaVariable::new_boolean(3, "duplicate", None);
    assert_eq!(
        network.add_variable(duplicate),
        Err(BmaNetworkError::Variable(BmaVariableError::IdNotUnique {
            id: 3
        }))
    );
    let inverted = BmaVariable::new(5, "inverted", (3, 1), None);
    assert_eq!(
        network.add_variable(inverted),
        Err(BmaNetworkError::Variable(BmaVariableError::RangeInvalid {
            id: 5,
            range: (3, 1)
        }))
    );
    assert_eq!(
        network.remove_variable(5),
        Err(BmaNetworkError::UnknownVariable { id: 5 })
    );
    // A refused edit changes nothing.
    assert_eq!(network, original);

    let constant = BmaVariable::new(5, "constant", (2, 2), None);
    assert_eq!(network.add_variable(constant.clone()), Ok(()));
    assert_eq!(network.variables().last(), Some(&constant));
    assert_eq!(network.remove_variable(5), Ok(constant));
    assert_eq!(network, original);

    // Variable 0 is a source of the relationship 0, which is removed with it.
    network.remove_variable(0).unwrap();
    let ids: Vec<u32> = network.variables().iter().map(BmaVariable::id).collect();
    assert_eq!(ids, vec![3]);
    let ids: Vec<u32> = network
        .relationships()
        .iter()
        .map(BmaRelationship::id)
        .collect();
    assert_eq!(ids, vec![1]);
}

#[test]
fn network_add_and_remove_relationship() {
    let mut network = simple_network();
    let original = network.clone();

    assert_eq!(
        network.add_relationship(BmaRelationship::new_activator(0, 3, 0)),
        Err(BmaNetworkError::Relationship(
            BmaRelationshipError::IdNotUnique { id: 0 }
        ))
    );
    assert_eq!(
        network.add_relationship(BmaRelationship::new_activator(7, 42, 0)),
        Err(BmaNetworkError::Relationship(
            BmaRelationshipError::RegulatorVariableNotFound {
                id: 7,
                from_variable: 42
            }
        ))
    );
    assert_eq!(
        network.add_relationship(BmaRelationship::new_activator(7, 0, 42)),
        Err(BmaNetworkError::Relationship(
            BmaRelationshipError::TargetVariableNotFound {
                id: 7,
                to_variable: 42
            }
        ))
    );
    assert_eq!(
        network.remove_relationship(7),
        Err(BmaNetworkError::UnknownRelationship { id: 7 })
    );
    assert_eq!(network, original);

    let relationship = BmaRelationship::new_activator(7, 3, 0);
    assert_eq!(network.add_relationship(relationship.clone()), Ok(()));
    assert_eq!(network.regulators(0, &None).collect::<Vec<_>>(), vec![3]);
    assert_eq!(network.remove_relationship(7), Ok(relationship));
    assert_eq!(network, original);
}

#[test]
fn network_direct_access() {
    let mut network = BmaNetwork::default();
    network.set_name("renamed");
    assert_eq!(network.name(), "renamed");
    // The direct access does not check anything; the validation does.
    let variable = BmaVariable::new_boolean(1, "a", None);
    network.variables_mut().push(variable.clone());
    network
        .relationships_mut()
        .push(BmaRelationship::new_activator(1, 42, 1));
    assert_eq!(network.variables(), &[variable]);
    assert_eq!(network.relationships().len(), 1);
}

#[test]
fn network_default_functions() {
    let mut network = simple_network();
    let custom = BmaUpdateFunction::mk_constant(1);
    network.variables_mut()[0].set_formula(Some(custom.clone()));

    // Only variable 0 has no function.
    network.populate_missing_functions();
    let formula = |network: &BmaNetwork, id: u32| {
        let variable = network.find_variable(id).unwrap();
        variable.formula().and_then(Formula::as_valid).cloned()
    };
    assert_eq!(formula(&network, 3), Some(custom.clone()));
    assert_eq!(
        formula(&network, 0),
        Some(network.build_default_update_function(0))
    );

    let previous = network.set_default_function(3);
    assert_eq!(previous, Some(Formula::Valid(custom)));
    assert_eq!(
        formula(&network, 3),
        Some(network.build_default_update_function(3))
    );
}

#[test]
fn variable_setters() {
    let mut variable = BmaVariable::new_boolean(1, "a", None);
    variable.set_name("b");
    assert_eq!(variable.name(), "b");

    assert_eq!(
        variable.set_range((3, 1)),
        Err(BmaVariableError::RangeInvalid {
            id: 1,
            range: (3, 1)
        })
    );
    assert!(variable.is_boolean());
    assert_eq!(variable.set_range((1, 3)), Ok(()));
    assert_eq!((variable.min_level(), variable.max_level()), (1, 3));

    assert_eq!(variable.formula_string(), "");
    variable.set_formula(Some(BmaUpdateFunction::mk_variable(1)));
    assert_eq!(variable.formula_string(), "var(1)");
    variable.set_formula(None);
    assert_eq!(variable.formula(), None);
}

#[test]
fn formula_states() {
    let function = BmaUpdateFunction::mk_constant(1);
    let valid = Formula::Valid(function.clone());
    assert!(valid.is_valid());
    assert_eq!(valid.as_valid(), Some(&function));
    assert_eq!(valid.as_invalid(), None);

    let error = BmaUpdateFunction::try_from("1 +").unwrap_err();
    let invalid = Formula::Invalid(error.clone());
    assert!(!invalid.is_valid());
    assert_eq!(invalid.as_valid(), None);
    assert_eq!(invalid.as_invalid(), Some(&error));

    let variable = BmaVariable::from_parts(1, "a".to_string(), (0, 1), Some(invalid));
    assert_eq!(variable.formula_string(), "1 +");

    let error = InvalidBmaExpression::new("a &", 2, "unexpected character");
    assert_eq!(error.expression_text(), "a &");
    assert_eq!(error.position(), 2);
    assert_eq!(error.message(), "unexpected character");
}

#[test]
fn relationship_setters() {
    let mut relationship = BmaRelationship::new_activator(1, 2, 3);
    relationship.set_source(4);
    relationship.set_target(5);
    relationship.set_relationship_type(Inhibitor);
    assert_eq!(relationship, BmaRelationship::new_inhibitor(1, 4, 5));
    assert_ne!(relationship, BmaRelationship::new(1, 4, 5, Activator));
    relationship.set_relationship_type(Unknown("other".to_string()));
    assert_eq!(
        relationship.relationship_type(),
        Unknown("other".to_string())
    );
}

#[test]
fn layout_add_and_remove_variable() {
    let mut layout = simple_layout();
    let original = layout.clone();
    assert_eq!(
        layout.add_variable(BmaLayoutVariable::new(3, "duplicate", None)),
        Err(BmaLayoutError::Variable(
            BmaLayoutVariableError::IdNotUnique { id: 3 }
        ))
    );
    assert_eq!(
        layout.remove_variable(5),
        Err(BmaLayoutError::UnknownVariable { id: 5 })
    );
    assert_eq!(layout, original);

    let entry = BmaLayoutVariable::new(5, "new", None);
    assert_eq!(layout.add_variable(entry.clone()), Ok(()));
    assert_eq!(layout.find_variable(5), Some(&entry));
    assert_eq!(layout.remove_variable(5), Ok(entry));
    assert_eq!(layout, original);
}

#[test]
fn layout_add_and_remove_container() {
    let mut layout = simple_layout();
    let original = layout.clone();
    assert_eq!(
        layout.add_container(BmaLayoutContainer::new(13, "duplicate")),
        Err(BmaLayoutError::Container(
            BmaLayoutContainerError::IdNotUnique { id: 13 }
        ))
    );
    assert_eq!(
        layout.remove_container(5),
        Err(BmaLayoutError::UnknownContainer { id: 5 })
    );
    assert_eq!(layout, original);

    let container = BmaLayoutContainer::new(5, "new");
    assert_eq!(layout.add_container(container.clone()), Ok(()));
    assert_eq!(layout.find_container(5), Some(&container));
    assert_eq!(layout.remove_container(5), Ok(container));
    assert_eq!(layout, original);
}

#[test]
fn layout_setters() {
    let mut layout = simple_layout();
    layout.set_description("text");
    assert_eq!(layout.description(), "text");
    layout.set_zoom_level(Some(Decimal::from(2)));
    assert_eq!(layout.zoom_level(), Some(Decimal::from(2)));
    let pan = (Decimal::from(3), Decimal::from(4));
    layout.set_pan(Some(pan));
    assert_eq!(layout.pan(), Some(pan));

    let container = layout.container_mut(13).unwrap();
    container.set_name("renamed");
    container.set_size(4);
    container.set_position(pan);
    assert_eq!(
        layout.containers(),
        &[BmaLayoutContainer::from_parts(
            13,
            "renamed".to_string(),
            4,
            pan
        )]
    );
    assert_eq!(layout.container_mut(5), None);

    let entry = layout.variable_mut(0).unwrap();
    entry.set_container_id(Some(13));
    entry.set_variable_type(VariableType::Constant);
    entry.set_name("renamed");
    entry.set_description("text");
    entry.set_position(pan);
    entry.set_angle(Decimal::from(90));
    entry.set_cell(Some((1, 2)));
    assert_eq!(
        layout.find_variable(0),
        Some(&BmaLayoutVariable::from_parts(
            0,
            Some(13),
            VariableType::Constant,
            "renamed".to_string(),
            "text".to_string(),
            pan,
            Decimal::from(90),
            Some((1, 2)),
        ))
    );
    assert_eq!(layout.variable_mut(5), None);
}

#[test]
fn model_setters() {
    let mut model = BmaModel::default();
    let metadata = BTreeMap::from([("key".to_string(), "value".to_string())]);
    model.set_network(simple_network());
    model.set_layout(simple_layout());
    model.set_metadata(metadata.clone());
    assert_eq!(
        model,
        BmaModel::new(simple_network(), simple_layout(), metadata)
    );
    *model.layout_mut() = BmaLayout::default();
    assert_eq!(model.layout(), &BmaLayout::default());
}

/// Removing one of two variables with the same id repairs the network, so the relationships of the
/// other variable must stay.
#[test]
fn network_remove_variable_with_a_duplicate_id() {
    let variable = |name: &str| BmaVariable::new_boolean(1, name, None);
    let relationship = BmaRelationship::new_activator(1, 1, 1);
    let mut network = BmaNetwork::new(
        vec![variable("a"), variable("b")],
        vec![relationship.clone()],
    );
    assert_eq!(network.remove_variable(1), Ok(variable("a")));
    assert_eq!(network.relationships(), [relationship]);
    assert_eq!(network.remove_variable(1), Ok(variable("b")));
    assert_eq!(network.relationships(), []);
}
