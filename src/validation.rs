use cancel_this::Cancellable;
use std::error::Error;
use std::fmt::{Display, Formatter};

/// How serious a problem found by a validation is.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum Severity {
    /// The model is ambiguous, refers to something that does not exist, or has an update function
    /// that cannot be used.
    Error,
    /// The meaning of the model is clear, but it is probably not what the author intended. For
    /// example, an update function does not depend on one of the declared regulators.
    Warning,
}

impl Display for Severity {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Severity::Error => write!(f, "error"),
            Severity::Warning => write!(f, "warning"),
        }
    }
}

/// Validation of an object that depends on its context. For example, a variable is only valid
/// within a particular network, because its id must be unique there.
///
/// See also [`Validation`] for objects that can be validated on their own.
pub trait ContextualValidation<Context> {
    /// The type of a problem that the validation can find.
    type Error: Error;

    /// Check this object within the given `context`, and return all problems that were found, in a
    /// deterministic order. The list is empty when there are none.
    ///
    /// The result is an error only when a trigger of the [`cancel_this`] crate stops the
    /// validation, see [`Validation::validate`].
    fn validate(&self, context: &Context) -> Cancellable<Vec<Self::Error>>;
}

/// Validation of an object that does not depend on anything else, such as a whole model.
///
/// See also [`ContextualValidation`] for objects that need additional information.
pub trait Validation {
    /// The type of a problem that the validation can find.
    type Error: Error;

    /// Check this object, and return all problems that were found, in a deterministic order. The
    /// list is empty when there are none.
    ///
    /// Each problem has a [`Severity`], so a model with a non-empty list can still be usable. See
    /// for example [`BmaModelError::severity`](crate::BmaModelError::severity).
    ///
    /// The validation of an update function can take long when the variable has many regulators.
    /// It can be stopped with the triggers of the [`cancel_this`] crate, for example with a
    /// timeout. The result is an error only in this case; problems of the model are always in the
    /// list.
    fn validate(&self) -> Cancellable<Vec<Self::Error>>;
}

#[cfg(test)]
mod tests {
    use crate::Severity::{Error, Warning};
    use crate::{BmaModel, Severity, Validation};

    /// The code and the severity of every problem of a model given by its JSON sections.
    fn problems(
        variables: &str,
        relationships: &str,
        layout: &str,
    ) -> Vec<(&'static str, Severity)> {
        let json = format!(
            r#"{{"Model": {{"Variables": [{variables}], "Relationships": [{relationships}]}}, "Layout": {layout}}}"#
        );
        let model = BmaModel::from_json_string(&json).unwrap();
        let issues = model.validate().unwrap();
        issues.iter().map(|it| (it.code(), it.severity())).collect()
    }

    fn variable(id: u32, max: u32, formula: &str) -> String {
        format!(r#"{{"Id": {id}, "RangeFrom": 0, "RangeTo": {max}, "Formula": "{formula}"}}"#)
    }

    fn relationship(id: u32, from: u32, to: u32, kind: &str) -> String {
        format!(r#"{{"Id": {id}, "FromVariable": {from}, "ToVariable": {to}, "Type": "{kind}"}}"#)
    }

    #[test]
    fn network_problems_have_codes_and_severities() {
        let activator = relationship(1, 1, 2, "Activator");
        let two = |formula: &str| [variable(1, 1, ""), variable(2, 1, formula)].join(",");

        assert_eq!(problems(&two("var(1)"), &activator, "{}"), []);
        // The declared relationship does not match the function.
        for (formula, expected) in [
            ("1", ("regulator-unused", Warning)),
            ("1 - var(1)", ("regulator-monotonicity-mismatch", Warning)),
            ("var(1) + var(7)", ("function-variable-unknown", Error)),
            (
                "var(1) + var(2)",
                ("function-variable-not-regulator", Error),
            ),
            ("var(1) / 0", ("function-table-unavailable", Error)),
            ("var(1) +", ("function-invalid", Error)),
        ] {
            assert_eq!(problems(&two(formula), &activator, "{}"), [expected]);
        }
        // A variable with a single level.
        let constant = |formula: &str| [variable(1, 1, ""), variable(2, 0, formula)].join(",");
        assert_eq!(
            problems(&constant(""), &activator, "{}"),
            [("constant-with-regulators", Warning)]
        );
        assert_eq!(
            problems(&constant("3"), "", "{}"),
            [("constant-with-update-function", Error)]
        );
        // Relationships.
        for (relationship, expected) in [
            (
                relationship(1, 1, 7, "Activator"),
                "relationship-target-unknown",
            ),
            (
                relationship(1, 7, 7, "Activator"),
                "relationship-regulator-unknown",
            ),
        ] {
            assert!(problems(&two(""), &relationship, "{}").contains(&(expected, Error)));
        }
        let duplicate = [activator.clone(), activator].join(",");
        assert_eq!(
            problems(&two("var(1)"), &duplicate, "{}"),
            [("relationship-id-not-unique", Error); 2]
        );
        let unknown = relationship(1, 1, 2, "Other");
        assert!(
            problems(&two("var(1)"), &unknown, "{}")
                .contains(&("relationship-type-unknown", Error))
        );
    }

    #[test]
    fn layout_problems_have_codes_and_severities() {
        let variables = variable(1, 1, "");
        let entry = |id: u32, rest: &str| {
            format!(r#"{{"Id": {id}, "PositionX": 0, "PositionY": 0{rest}}}"#)
        };
        for (entries, expected) in [
            (entry(1, ""), vec![]),
            (
                entry(7, ""),
                vec![("layout-variable-not-in-network", Error)],
            ),
            (
                [entry(1, ""), entry(1, "")].join(","),
                vec![("layout-variable-id-not-unique", Error); 2],
            ),
            (
                entry(1, r#", "ContainerId": 7"#),
                vec![("layout-variable-container-unknown", Error)],
            ),
            (
                entry(1, r#", "Type": "Constant""#),
                vec![("layout-variable-type-mismatch", Warning)],
            ),
            (
                entry(1, r#", "Type": "Other""#),
                vec![("layout-variable-type-unknown", Warning)],
            ),
        ] {
            let layout = format!(r#"{{"Variables": [{entries}]}}"#);
            assert_eq!(problems(&variables, "", &layout), expected);
        }
    }
}
