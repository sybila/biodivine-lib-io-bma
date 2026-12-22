pub(crate) mod bma_model;
pub(crate) mod bma_network;
pub(crate) mod bma_relationship;
pub(crate) mod bma_variable;
pub(crate) mod layout;

#[cfg(test)]
mod editing_tests;

#[cfg(test)]
mod broken_model_tests;

#[cfg(test)]
mod tests {
    use crate::Decimal;
    use crate::{
        BmaLayout, BmaLayoutContainer, BmaLayoutVariable, BmaNetwork, BmaRelationship, BmaVariable,
    };

    pub fn simple_network() -> BmaNetwork {
        BmaNetwork::from_parts(
            "Some network".to_string(),
            vec![
                BmaVariable::new_boolean(3, "var_B", None),
                BmaVariable::new(0, "var_A", (1, 3), None),
            ],
            vec![
                BmaRelationship::new_activator(0, 0, 3),
                BmaRelationship::new_inhibitor(1, 3, 3),
            ],
        )
    }

    pub fn simple_layout() -> BmaLayout {
        BmaLayout::from_parts(
            vec![
                BmaLayoutVariable::new(0, "l_var_A", None),
                BmaLayoutVariable::new(3, "l_var_B", Some(13)),
            ],
            vec![BmaLayoutContainer::new(13, "Test container")],
            "Lorem ipsum".to_string(),
            Some(Decimal::from(3)),
            Some((Decimal::from(3), Decimal::from(10))),
        )
    }
}
