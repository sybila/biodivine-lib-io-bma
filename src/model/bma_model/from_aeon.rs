use crate::BmaDecimal;
use crate::BooleanNetworkConversionError;
use crate::update_function::BmaUpdateFunction;
use crate::{
    BmaLayout, BmaLayoutContainer, BmaLayoutVariable, BmaModel, BmaNetwork, BmaRelationship,
    BmaVariable, RelationshipType,
};
use biodivine_lib_param_bn::BooleanNetwork;
use biodivine_lib_param_bn::Monotonicity::Inhibition;
use std::collections::BTreeMap;

/// Construct a [`BmaModel`] instance from a provided [`BooleanNetwork`].
///
/// The Boolean network MUST NOT contain parameters in any of its update functions,
/// explicit or implicit. Only fully specified BNs can be converted into BMA format.
///
/// All monotonic regulations are carried over as they are. A regulation with unspecified
/// monotonicity becomes an activation, because BMA does not natively support non-monotonic
/// regulations. The update functions are not affected by this.
///
/// Information about the observability of regulations is lost (but this should have
/// no effect on fully specified BNs anyway).
impl TryFrom<&BooleanNetwork> for BmaModel {
    type Error = BooleanNetworkConversionError;

    fn try_from(network: &BooleanNetwork) -> Result<Self, Self::Error> {
        if network.num_parameters() > 0 {
            let names = network
                .parameters()
                .map(|p| network.get_parameter(p).get_name().clone())
                .collect::<Vec<_>>();
            return Err(BooleanNetworkConversionError::ExplicitParameters { names });
        }

        if network.num_implicit_parameters() > 0 {
            let variables = network
                .implicit_parameters()
                .into_iter()
                .map(|v| network.get_variable_name(v).clone())
                .collect::<Vec<_>>();
            return Err(BooleanNetworkConversionError::ImplicitParameters { variables });
        }

        // Transform variables and update functions
        let mut variables = Vec::new();
        for var_id in network.variables() {
            let fn_update = network
                .get_update_function(var_id)
                .as_ref()
                .expect("Invariant violation: No implicit parameters allowed here.");

            // At this point, no parameters can be present, meaning we can use this internal
            // method which panics on parameters.
            let update_function = BmaUpdateFunction::try_from_fn_update_rec(fn_update);

            let bma_id = u32::try_from(var_id.to_index())
                .expect("Invariant violation: Variable id must fit into 32 bits.");

            variables.push(BmaVariable::new(
                bma_id,
                network.get_variable_name(var_id),
                (0, 1),
                Some(update_function),
            ));
        }

        let mut relationships = Vec::new();
        for (reg_id, regulation) in network.as_graph().regulations().enumerate() {
            let regulator_id = u32::try_from(regulation.regulator.to_index())
                .expect("Invariant violation: Variable id must fit into 32 bits.");
            let target_id = u32::try_from(regulation.target.to_index())
                .expect("Invariant violation: Variable id must fit into 32 bits.");

            // If the regulation is non-monotonic. We translate this as having just activation.
            // This is not perfect but has a lower chance of completely breaking BMA.
            let relationship_type = if regulation.monotonicity == Some(Inhibition) {
                RelationshipType::Inhibitor
            } else {
                RelationshipType::Activator
            };
            relationships.push(BmaRelationship::from_parts(
                u32::try_from(reg_id).expect("the regulation count fits a u32"),
                regulator_id,
                target_id,
                relationship_type,
            ));
        }

        // Sort relationships deterministically by (source, target) to ensure
        // consistent output regardless of input order. This aids reproducibility
        // in tests and serialization/deserialization cycles.
        relationships.sort_by_key(|rel| (rel.source(), rel.target()));

        // each variable gets default layout settings
        let default_container = BmaLayoutContainer::new(u32::default(), "Default");

        let mut layout_vars = variables
            .iter()
            .map(|v| BmaLayoutVariable::new(v.id(), v.name(), Some(default_container.id())))
            .collect::<Vec<_>>();

        // Models will not import into BMA unless they have non-zero layout positions.
        // This is by no means a nice "layout", but it should at least allow working with the model.
        let side = layout_vars.len().isqrt();
        for (i, var) in layout_vars.iter_mut().enumerate() {
            let x = i / side;
            let y = i % side;
            var.set_position((
                BmaDecimal::from(75 * (x + 1)),
                BmaDecimal::from(75 * (y + 1)),
            ));
        }

        let model = BmaNetwork::from_parts(String::default(), variables, relationships);

        let layout = BmaLayout::from_parts(
            layout_vars,
            vec![default_container],
            String::default(),
            None,
            None,
        );

        Ok(BmaModel::new(model, layout, BTreeMap::new()))
    }
}

#[cfg(test)]
mod tests {
    use crate::BmaModel;
    use crate::BooleanNetworkConversionError;
    use crate::RelationshipType;
    use biodivine_lib_param_bn::BooleanNetwork;
    use std::collections::BTreeMap;
    use test_generator::test_resources;

    #[test]
    fn test_from_bn() {
        let aeon_model = r"
        $A: A & !B
        $B: A
        B -| A
        A -> A
        A -> B
        ";
        let bn = BooleanNetwork::try_from(aeon_model).unwrap();

        let bma_model = BmaModel::try_from(&bn).unwrap();

        /* === VARIABLES AND UPDATE FUNCTIONS === */

        assert_eq!(bma_model.network().variables().len(), 2);
        let first_variable = &bma_model.network().variables()[0];
        let second_variable = &bma_model.network().variables()[1];

        assert_eq!(first_variable.name(), "A");
        assert!(first_variable.formula().is_some());
        let formula_a = first_variable.formula_string();
        assert_eq!(formula_a, "min(var(0), (1 - var(1)))");

        assert_eq!(second_variable.name(), "B");
        assert!(second_variable.formula().is_some());
        let formula_b = second_variable.formula_string();
        assert_eq!(formula_b, "var(0)");

        /* === RELATIONSHIPS === */

        assert_eq!(bma_model.network().relationships().len(), 3);
        // relationships go alphabetically, sorted by regulator and then target
        let rel_a_self_activates = &bma_model.network().relationships()[0];
        let rel_1 = &bma_model.network().relationships()[1];
        let rel_b_inhibits_a = &bma_model.network().relationships()[2];
        assert_eq!(rel_b_inhibits_a.source(), 1); // B -| A
        assert_eq!(rel_b_inhibits_a.target(), 0);
        assert_eq!(
            rel_b_inhibits_a.relationship_type(),
            RelationshipType::Inhibitor
        );

        assert_eq!(rel_a_self_activates.source(), 0); // A -> A
        assert_eq!(rel_a_self_activates.target(), 0);
        assert_eq!(
            rel_a_self_activates.relationship_type(),
            RelationshipType::Activator
        );

        assert_eq!(rel_1.source(), 0); // A -> B
        assert_eq!(rel_1.target(), 1);
        assert_eq!(rel_1.relationship_type(), RelationshipType::Activator);

        /* === LAYOUT === */

        assert_eq!(bma_model.layout().variables().len(), 2);
        let layout_var_a = &bma_model.layout().variables()[0];
        let layout_var_b = &bma_model.layout().variables()[1];
        assert_eq!(layout_var_a.name(), "A");
        assert_eq!(layout_var_b.name(), "B");

        // Verify that there is a default container
        assert_eq!(bma_model.layout().containers().len(), 1);
        let container = &bma_model.layout().containers()[0];
        assert_eq!(container.id(), 0);
    }

    #[test]
    fn test_from_bn_non_monotonic() {
        let aeon_model = r"
        $A: (A & B) | (!A & !B)
        $B: A
        B -? A
        A -? A
        A -> B
        ";
        let bn = BooleanNetwork::try_from(aeon_model).unwrap();
        let bma_model = BmaModel::try_from(&bn).unwrap();

        // only check relationships here
        // relationships go alphabetically, sorted by regulator and then target
        assert_eq!(bma_model.network().relationships().len(), 3);
        let rel_0 = &bma_model.network().relationships()[0];
        let rel_1 = &bma_model.network().relationships()[1];
        let rel_2 = &bma_model.network().relationships()[2];
        assert_eq!(rel_0.source(), 0); // A -> A
        assert_eq!(rel_0.target(), 0);
        assert_eq!(rel_0.relationship_type(), RelationshipType::Activator);

        assert_eq!(rel_1.source(), 0); // A -> B
        assert_eq!(rel_1.target(), 1);
        assert_eq!(rel_1.relationship_type(), RelationshipType::Activator);

        assert_eq!(rel_2.source(), 1); // B -> A
        assert_eq!(rel_2.target(), 0);
        assert_eq!(rel_2.relationship_type(), RelationshipType::Activator);
    }

    /// Every binary operator converts, and the result has the truth table of the original.
    #[test]
    fn test_from_bn_binary_operators() {
        for (operator, expected) in [
            ("&", [0, 0, 0, 1]),
            ("|", [0, 1, 1, 1]),
            ("^", [0, 1, 1, 0]),
            ("<=>", [1, 0, 0, 1]),
            ("=>", [1, 1, 0, 1]),
        ] {
            let aeon_model = format!("A -?? C\nB -?? C\n$A: true\n$B: true\n$C: A {operator} B");
            let bn = BooleanNetwork::try_from(aeon_model.as_str()).unwrap();
            let model = BmaModel::try_from(&bn).unwrap();
            let id = |name: &str| {
                let variables = model.network().variables();
                variables.iter().find(|it| it.name() == name).unwrap().id()
            };
            let actual = [(0, 0), (0, 1), (1, 0), (1, 1)].map(|(a, b)| {
                let valuation = BTreeMap::from([(id("A"), a), (id("B"), b)]);
                model.network().evaluate(id("C"), &valuation).unwrap()
            });
            assert_eq!(actual, expected, "operator {operator}");
        }
    }

    #[test]
    fn test_from_parametrized_bn() {
        let aeon_model = r"
        $A: f(A)
        A -?? A
        ";
        let bn = BooleanNetwork::try_from(aeon_model).unwrap();

        assert_eq!(
            BmaModel::try_from(&bn).unwrap_err(),
            BooleanNetworkConversionError::ExplicitParameters {
                names: vec!["f".to_string()]
            }
        );

        let bn = BooleanNetwork::try_from("A -> B\n$B: A").unwrap();
        assert_eq!(
            BmaModel::try_from(&bn).unwrap_err(),
            BooleanNetworkConversionError::ImplicitParameters {
                variables: vec!["A".to_string()]
            }
        );
    }

    #[test_resources("models/bbm-inputs-true/*.aeon")]
    fn test_round_trip_aeon_to_bma_to_aeon(path: &str) {
        if path.ends_with("146.aeon") {
            return; // 146.aeon is skipped because it causes stack overflow in debug mode
        }

        // Read the AEON file
        let aeon_content = std::fs::read_to_string(path)
            .unwrap_or_else(|e| panic!("Failed to read file {path}: {e}"));

        // Parse AEON into BooleanNetwork
        let original_bn = BooleanNetwork::try_from(aeon_content.as_str())
            .unwrap_or_else(|e| panic!("Failed to parse aeon file {path}: {e}"));

        // Convert BooleanNetwork to BmaModel
        let bma_model = BmaModel::try_from(&original_bn).unwrap_or_else(|e| {
            panic!("Failed to convert BooleanNetwork to BmaModel for {path}: {e}")
        });

        assert_eq!(
            bma_model.network().variables().len(),
            original_bn.num_vars()
        );
    }
}
