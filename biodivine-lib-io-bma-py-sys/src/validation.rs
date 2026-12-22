//! The problems found by the validation of a network or a model, as Python dictionaries.

use biodivine_lib_io_bma::{
    BmaLayoutContainerError, BmaLayoutError, BmaLayoutVariableError, BmaModelError,
    BmaNetworkError, BmaRelationshipError, BmaVariableError,
};
use pyo3::prelude::*;
use pyo3::types::PyDict;

/// One dictionary for every problem; `BmaModel.validate` documents the keys.
pub(crate) fn problems_to_dicts<'py, E: Into<BmaModelError>>(
    py: Python<'py>,
    problems: Vec<E>,
) -> PyResult<Vec<Bound<'py, PyDict>>> {
    let to_dict = |problem: BmaModelError| {
        let entry = PyDict::new(py);
        entry.set_item("code", problem.code())?;
        entry.set_item("severity", problem.severity().to_string())?;
        entry.set_item("message", problem.to_string())?;
        if let Some((key, id)) = affected_object(&problem) {
            entry.set_item(key, id)?;
        }
        Ok(entry)
    };
    problems
        .into_iter()
        .map(|problem| to_dict(problem.into()))
        .collect()
}

/// The identifier of the object that the problem is about, with the key that says what it is.
fn affected_object(problem: &BmaModelError) -> Option<(&'static str, u32)> {
    match problem {
        BmaModelError::Network(BmaNetworkError::Variable(
            BmaVariableError::IdNotUnique { id }
            | BmaVariableError::RangeInvalid { id, .. }
            | BmaVariableError::ConstantWithUpdateFunction { id, .. }
            | BmaVariableError::ConstantWithRegulators { id, .. }
            | BmaVariableError::UpdateFunctionExpressionInvalid { id, .. }
            | BmaVariableError::UpdateFunctionRegulatorInvalid { id, .. }
            | BmaVariableError::CannotBuildFunctionTable { id, .. },
        ))
        | BmaModelError::Layout(BmaLayoutError::Variable(
            BmaLayoutVariableError::IdNotUnique { id }
            | BmaLayoutVariableError::VariableNotFound { id }
            | BmaLayoutVariableError::ContainerNotFound { id, .. }
            | BmaLayoutVariableError::UnknownVariableType { id, .. }
            | BmaLayoutVariableError::InvalidVariableType { id, .. },
        )) => Some(("variable_id", *id)),
        BmaModelError::Network(BmaNetworkError::Relationship(
            BmaRelationshipError::IdNotUnique { id }
            | BmaRelationshipError::RegulatorVariableNotFound { id, .. }
            | BmaRelationshipError::TargetVariableNotFound { id, .. }
            | BmaRelationshipError::UnknownRelationshipType { id, .. },
        )) => Some(("relationship_id", *id)),
        BmaModelError::Layout(BmaLayoutError::Container(
            BmaLayoutContainerError::IdNotUnique { id },
        )) => Some(("container_id", *id)),
        // The enums are `#[non_exhaustive]`; a future variant is reported without an identifier.
        _ => None,
    }
}
