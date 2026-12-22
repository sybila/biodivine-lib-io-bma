use std::error::Error;

/// Validation of an object that depends on its context. For example, a variable is only valid
/// within a particular network, because its id must be unique there.
///
/// See also [`Validation`] for objects that can be validated on their own.
pub trait ContextualValidation<Context> {
    /// The type of a problem that the validation can find.
    type Error: Error;

    /// Check this object within the given `context`.
    ///
    /// # Errors
    ///
    /// Returns all problems that were found, not only the first one.
    fn validate(&self, context: &Context) -> Result<(), Vec<Self::Error>>;
}

/// Validation of an object that does not depend on anything else, such as a whole model.
///
/// See also [`ContextualValidation`] for objects that need additional information.
pub trait Validation {
    /// The type of a problem that the validation can find.
    type Error: Error;

    /// Check this object.
    ///
    /// # Errors
    ///
    /// Returns all problems that were found, not only the first one.
    fn validate(&self) -> Result<(), Vec<Self::Error>>;
}

/// The result of a validation that found the given `errors`.
pub(crate) fn validation_result<E>(errors: Vec<E>) -> Result<(), Vec<E>> {
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

/// Adds the errors of a validated part to the `errors` of the object that contains it.
pub(crate) fn extend_errors<Part: Into<E>, E>(errors: &mut Vec<E>, result: Result<(), Vec<Part>>) {
    if let Err(part_errors) = result {
        errors.extend(part_errors.into_iter().map(Into::into));
    }
}
