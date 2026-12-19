use crate::utils::is_unique_id;
use crate::{BmaLayout, ContextualValidation, ErrorReporter};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Layout information about a container.
///
/// Expected invariants (checked during validation):
///  - The `id` must be unique within the containers of this [`BmaLayout`].
///
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Hash)]
pub struct BmaLayoutContainer {
    pub id: u32,
    pub name: String,
    pub size: u32,
    pub position: (Decimal, Decimal),
}

impl Default for BmaLayoutContainer {
    fn default() -> Self {
        BmaLayoutContainer {
            id: 0,
            name: String::default(),
            size: 1,
            position: (Decimal::default(), Decimal::default()),
        }
    }
}

impl BmaLayoutContainer {
    /// Create a new container using the given `id` and `name`. Remaining values use
    /// default values (size = 1, position = (0,0)).
    #[must_use]
    pub fn new(id: u32, name: &str) -> Self {
        BmaLayoutContainer {
            id,
            name: name.to_string(),
            ..Default::default()
        }
    }
}

#[derive(Error, Debug, Clone, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum BmaLayoutContainerError {
    #[error("(Container: `{id}`) Id must be unique within `BmaLayout`")]
    IdNotUnique { id: u32 },
}

impl ContextualValidation<BmaLayout> for BmaLayoutContainer {
    type Error = BmaLayoutContainerError;

    fn validate_all<R: ErrorReporter<Self::Error>>(&self, context: &BmaLayout, reporter: &mut R) {
        // Ensure that the container id is unique within the enclosing BmaLayout.
        let Ok(is_unique) = is_unique_id(&context.containers, self, |x| x.id) else {
            // This is not a validation error; this violates the whole contract of the validation
            // mechanism and is therefore allowed to fail (instead of returning an error).
            panic!("Precondition violation: validated container is not part of the `BmaLayout`.")
        };

        if !is_unique {
            reporter.report(BmaLayoutContainerError::IdNotUnique { id: self.id });
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::{BmaLayout, BmaLayoutContainer, BmaLayoutContainerError, ContextualValidation};

    fn make_layout_for_container(container: &BmaLayoutContainer) -> BmaLayout {
        BmaLayout {
            containers: vec![container.clone()],
            ..Default::default()
        }
    }

    #[test]
    fn default_is_valid() {
        let container = BmaLayoutContainer::default();
        let layout = make_layout_for_container(&container);
        assert!(container.validate(&layout).is_ok());
    }

    #[test]
    fn blank_name() {
        let container = BmaLayoutContainer {
            name: String::new(),
            ..Default::default()
        };
        let layout = make_layout_for_container(&container);
        assert!(container.validate(&layout).is_ok());
    }

    #[test]
    fn unique_id() {
        let container = BmaLayoutContainer::default();
        let mut layout = make_layout_for_container(&container);
        layout.containers.push(container.clone());
        let issues = container.validate(&layout).unwrap_err();
        assert_eq!(issues, vec![BmaLayoutContainerError::IdNotUnique { id: 0 }]);
    }

    #[test]
    // The validate method panics with an explicit precondition message when the
    // element is not part of the enclosing structure; pinning the message keeps
    // the test failing if the failure changes shape.
    #[should_panic(expected = "validated container is not part of the `BmaLayout`")]
    fn missing_container() {
        let container = BmaLayoutContainer {
            name: String::new(),
            ..Default::default()
        };
        let mut layout = make_layout_for_container(&container);
        layout.containers.clear();
        container.validate(&layout).unwrap();
    }
}
