use crate::Decimal;
use crate::Severity;
use crate::utils::is_unique_id;
use crate::{BmaLayout, ContextualValidation};
use cancel_this::Cancellable;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Layout information about a container.
///
/// Expected invariants (checked during validation):
///  - The `id` must be unique within the containers of this [`BmaLayout`].
///
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Hash)]
pub struct BmaLayoutContainer {
    id: u32,
    name: String,
    size: u32,
    position: (Decimal, Decimal),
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

    /// The identifier of the container.
    #[must_use]
    pub fn id(&self) -> u32 {
        self.id
    }

    /// The name of the container.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The size of the container (its grid extent).
    #[must_use]
    pub fn size(&self) -> u32 {
        self.size
    }

    /// The position of the container on the canvas.
    #[must_use]
    pub fn position(&self) -> (Decimal, Decimal) {
        self.position
    }

    /// Sets the name of the container.
    pub fn set_name(&mut self, name: impl Into<String>) {
        self.name = name.into();
    }

    /// Sets the size of the container.
    pub fn set_size(&mut self, size: u32) {
        self.size = size;
    }

    /// Sets the position of the container on the canvas.
    pub fn set_position(&mut self, position: (Decimal, Decimal)) {
        self.position = position;
    }

    /// Builds the container from its parts.
    #[must_use]
    pub fn from_parts(id: u32, name: String, size: u32, position: (Decimal, Decimal)) -> Self {
        BmaLayoutContainer {
            id,
            name,
            size,
            position,
        }
    }
}

/// Possible validation errors for [`BmaLayoutContainer`].
#[derive(Error, Debug, Clone, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum BmaLayoutContainerError {
    #[error("(Container: `{id}`) Id must be unique within `BmaLayout`")]
    IdNotUnique { id: u32 },
}

impl BmaLayoutContainerError {
    /// A stable identifier of the kind of this problem, such as `layout-container-id-not-unique`. Programs can match on it
    /// instead of the message.
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            BmaLayoutContainerError::IdNotUnique { .. } => "layout-container-id-not-unique",
        }
    }

    /// How serious this problem is.
    #[must_use]
    pub fn severity(&self) -> Severity {
        Severity::Error
    }
}

impl ContextualValidation<BmaLayout> for BmaLayoutContainer {
    type Error = BmaLayoutContainerError;

    fn validate(&self, context: &BmaLayout) -> Cancellable<Vec<Self::Error>> {
        let mut errors = Vec::new();
        // Ensure that the container id is unique within the enclosing BmaLayout.
        let Ok(is_unique) = is_unique_id(context.containers(), self, BmaLayoutContainer::id) else {
            // This is not a validation error; this violates the whole contract of the validation
            // mechanism and is therefore allowed to fail (instead of returning an error).
            panic!("Precondition violation: validated container is not part of the `BmaLayout`.")
        };

        if !is_unique {
            errors.push(BmaLayoutContainerError::IdNotUnique { id: self.id });
        }
        Ok(errors)
    }
}

#[cfg(test)]
mod tests {
    use crate::{BmaLayout, BmaLayoutContainer, BmaLayoutContainerError, ContextualValidation};

    fn make_layout_for_container(container: &BmaLayoutContainer) -> BmaLayout {
        BmaLayout::from_parts(
            Vec::new(),
            vec![container.clone()],
            String::new(),
            None,
            None,
        )
    }

    #[test]
    fn default_is_valid() {
        let container = BmaLayoutContainer::default();
        let layout = make_layout_for_container(&container);
        assert_eq!(container.validate(&layout).unwrap(), vec![]);
    }

    #[test]
    fn blank_name() {
        let container = BmaLayoutContainer {
            name: String::new(),
            ..Default::default()
        };
        let layout = make_layout_for_container(&container);
        assert_eq!(container.validate(&layout).unwrap(), vec![]);
    }

    #[test]
    fn unique_id() {
        let container = BmaLayoutContainer::default();
        let mut layout = make_layout_for_container(&container);
        layout.containers_mut().push(container.clone());
        let issues = container.validate(&layout).unwrap();
        assert_eq!(issues, vec![BmaLayoutContainerError::IdNotUnique { id: 0 }]);
    }

    #[test]
    // The validate method panics with an explicit precondition message when the
    // element is not part of the enclosing structure; pinning the message keeps
    // the test failing if the failure changes shape.
    #[should_panic(expected = "validated container is not part of the `BmaLayout`")]
    fn missing_container() {
        let container = BmaLayoutContainer::default();
        let mut layout = make_layout_for_container(&container);
        layout.containers_mut().clear();
        assert_eq!(container.validate(&layout).unwrap(), vec![]);
    }
}
