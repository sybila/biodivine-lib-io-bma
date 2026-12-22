//! The model classes: [`PyBmaModel`], [`PyBmaNetwork`], [`PyBmaVariable`] and
//! [`PyBmaRelationship`].

use std::collections::{BTreeMap, HashMap};

use biodivine_lib_io_bma::update_function::FunctionTable;
use biodivine_lib_io_bma::{
    BmaModel, BmaNetwork, BmaNetworkError, BmaRelationship, BmaVariable, RelationshipType,
    Validation,
};
use pyo3::prelude::*;
use pyo3::types::{PyAny, PyDict};

use crate::errors::{
    Result, edit_error_to_pyerr, evaluation_error_to_pyerr, format_error_to_pyerr,
};
use crate::layout::PyBmaLayout;
use crate::update_function::{PyBmaUpdateFunction, PyFormula};
use crate::validation::problems_to_dicts;

/// One relationship between two variables of a [`BmaNetwork`].
///
/// The mirror of `biodivine_lib_io_bma::BmaRelationship`. The type is `"Activator"`,
/// `"Inhibitor"`, or any other text the file holds (`Unknown`).
#[pyclass(
    module = "biodivine_sys.io_bma",
    frozen,
    from_py_object,
    name = "BmaRelationship"
)]
#[derive(Debug, Clone)]
pub struct PyBmaRelationship {
    pub(crate) inner: BmaRelationship,
}

#[pymethods]
impl PyBmaRelationship {
    /// A new relationship with the given type text.
    ///
    /// The type is `"Activator"`, `"Inhibitor"`, or any other text, which the library keeps as
    /// an unknown type.
    #[new]
    fn new(id: u32, source: u32, target: u32, relationship_type: &str) -> Self {
        PyBmaRelationship {
            inner: BmaRelationship::new(
                id,
                source,
                target,
                relationship_type_from_str(relationship_type),
            ),
        }
    }

    /// A new activator relationship.
    #[staticmethod]
    fn new_activator(id: u32, source: u32, target: u32) -> Self {
        PyBmaRelationship {
            inner: BmaRelationship::new_activator(id, source, target),
        }
    }

    /// A new inhibitor relationship.
    #[staticmethod]
    fn new_inhibitor(id: u32, source: u32, target: u32) -> Self {
        PyBmaRelationship {
            inner: BmaRelationship::new_inhibitor(id, source, target),
        }
    }

    /// The identifier of the relationship.
    #[getter]
    fn id(&self) -> u32 {
        self.inner.id()
    }

    /// The identifier of the variable the relationship starts at.
    #[getter]
    fn source(&self) -> u32 {
        self.inner.source()
    }

    /// The identifier of the variable the relationship ends at.
    #[getter]
    fn target(&self) -> u32 {
        self.inner.target()
    }

    /// The type of the relationship as text.
    #[getter]
    fn relationship_type(&self) -> String {
        relationship_type_to_str(&self.inner.relationship_type())
    }

    fn __str__(&self) -> String {
        format!(
            "BmaRelationship(id={}, source={}, target={}, type={})",
            self.inner.id(),
            self.inner.source(),
            self.inner.target(),
            relationship_type_to_str(&self.inner.relationship_type()),
        )
    }

    fn __repr__(&self) -> String {
        self.__str__()
    }

    fn __eq__(&self, other: &Bound<'_, PyAny>) -> bool {
        other
            .extract::<PyBmaRelationship>()
            .is_ok_and(|other| self.inner == other.inner)
    }

    fn __hash__(&self) -> u64 {
        crate::hash_value(&self.inner)
    }
}

/// The library's relationship type as text.
fn relationship_type_to_str(relationship_type: &RelationshipType) -> String {
    match relationship_type {
        RelationshipType::Activator => "Activator".to_owned(),
        RelationshipType::Inhibitor => "Inhibitor".to_owned(),
        RelationshipType::Unknown(text) => text.clone(),
    }
}

/// The library's relationship type from its text: the two known spellings, or unknown text.
fn relationship_type_from_str(text: &str) -> RelationshipType {
    match text {
        "Activator" => RelationshipType::Activator,
        "Inhibitor" => RelationshipType::Inhibitor,
        other => RelationshipType::Unknown(other.to_owned()),
    }
}

impl From<BmaRelationship> for PyBmaRelationship {
    fn from(inner: BmaRelationship) -> Self {
        PyBmaRelationship { inner }
    }
}

/// One variable of a [`BmaNetwork`].
///
/// The mirror of `biodivine_lib_io_bma::BmaVariable`: an identifier, a name, a range of levels
/// and an optional update [`Formula`](crate::PyFormula).
#[pyclass(
    module = "biodivine_sys.io_bma",
    frozen,
    from_py_object,
    name = "BmaVariable"
)]
#[derive(Debug, Clone)]
pub struct PyBmaVariable {
    pub(crate) inner: BmaVariable,
}

#[pymethods]
impl PyBmaVariable {
    /// A new variable with the name, the range of levels `(min_level, max_level)` and an
    /// optional update function.
    #[new]
    fn new(
        id: u32,
        name: &str,
        min_level: u32,
        max_level: u32,
        formula: Option<PyBmaUpdateFunction>,
    ) -> Self {
        PyBmaVariable {
            inner: BmaVariable::new(
                id,
                name,
                (min_level, max_level),
                formula.map(|function| function.inner.clone()),
            ),
        }
    }

    /// A new *Boolean* variable with the range `(0, 1)` and an optional update function.
    #[staticmethod]
    fn new_boolean(id: u32, name: &str, formula: Option<PyBmaUpdateFunction>) -> Self {
        PyBmaVariable {
            inner: BmaVariable::new_boolean(
                id,
                name,
                formula.map(|function| function.inner.clone()),
            ),
        }
    }

    /// The identifier of the variable.
    #[getter]
    fn id(&self) -> u32 {
        self.inner.id()
    }

    /// The name of the variable.
    #[getter]
    fn name(&self) -> &str {
        self.inner.name()
    }

    /// The `(min, max)` range of levels the variable takes.
    #[getter]
    fn range(&self) -> (u32, u32) {
        self.inner.range()
    }

    /// The minimum level of the range.
    #[getter]
    fn min_level(&self) -> u32 {
        self.inner.min_level()
    }

    /// The maximum level of the range.
    #[getter]
    fn max_level(&self) -> u32 {
        self.inner.max_level()
    }

    /// Whether the variable is Boolean (the range `(0, 1)`).
    #[getter]
    fn is_boolean(&self) -> bool {
        self.inner.is_boolean()
    }

    /// Whether the variable holds a single constant level.
    #[getter]
    fn has_constant_range(&self) -> bool {
        self.inner.has_constant_range()
    }

    /// The update formula of the variable, or `None` when it has none.
    #[getter]
    fn formula(&self) -> Option<PyFormula> {
        self.inner
            .formula()
            .map(|formula| PyFormula::from(formula.clone()))
    }

    /// The update formula as text, or the empty string when the variable has none.
    #[getter]
    fn formula_string(&self) -> String {
        self.inner.formula_string()
    }

    fn __str__(&self) -> String {
        format!(
            "BmaVariable(id={}, name={:?})",
            self.inner.id(),
            self.inner.name()
        )
    }

    fn __repr__(&self) -> String {
        self.__str__()
    }

    fn __eq__(&self, other: &Bound<'_, PyAny>) -> bool {
        other
            .extract::<PyBmaVariable>()
            .is_ok_and(|other| self.inner == other.inner)
    }

    fn __hash__(&self) -> u64 {
        crate::hash_value(&self.inner)
    }
}

impl From<BmaVariable> for PyBmaVariable {
    fn from(inner: BmaVariable) -> Self {
        PyBmaVariable { inner }
    }
}

/// The network of a [`BmaModel`]: its variables and relationships.
///
/// The mirror of `biodivine_lib_io_bma::BmaNetwork`. The iteration order is the order the
/// model holds (and the file declares); nothing iterates a hash container. The editing methods
/// change the network the wrapper holds; a network obtained from a getter is a copy, so an
/// edit reaches the model only when the network is passed to `BmaModel.set_network`. A network
/// compares by value and can be edited, so it is not hashable.
#[pyclass(module = "biodivine_sys.io_bma", from_py_object, name = "BmaNetwork")]
#[derive(Debug, Clone)]
pub struct PyBmaNetwork {
    pub(crate) inner: BmaNetwork,
}

#[pymethods]
impl PyBmaNetwork {
    /// A new network from its variables and relationships, in the order given.
    #[new]
    fn new(variables: Vec<PyBmaVariable>, relationships: Vec<PyBmaRelationship>) -> Self {
        PyBmaNetwork {
            inner: BmaNetwork::new(
                variables.into_iter().map(|v| v.inner).collect(),
                relationships.into_iter().map(|r| r.inner).collect(),
            ),
        }
    }

    /// The name of the network (may be blank).
    #[getter]
    fn name(&self) -> &str {
        self.inner.name()
    }

    /// The variables, in the order the network holds them.
    #[getter]
    fn variables(&self) -> Vec<PyBmaVariable> {
        self.inner
            .variables()
            .iter()
            .cloned()
            .map(PyBmaVariable::from)
            .collect()
    }

    /// The relationships, in the order the network holds them.
    #[getter]
    fn relationships(&self) -> Vec<PyBmaRelationship> {
        self.inner
            .relationships()
            .iter()
            .cloned()
            .map(PyBmaRelationship::from)
            .collect()
    }

    /// The variable with the identifier `id`, or `None`.
    fn find_variable(&self, id: u32) -> Option<PyBmaVariable> {
        self.inner
            .find_variable(id)
            .cloned()
            .map(PyBmaVariable::from)
    }

    /// The identifiers of the variables that regulate the variable `target_var`, in
    /// increasing order. `relationship` selects one type (`"Activator"`,
    /// `"Inhibitor"` or other text), or `None` for every type.
    fn regulators(&self, target_var: u32, relationship: Option<&str>) -> Vec<u32> {
        let selected = relationship.map(relationship_type_from_str);
        self.inner
            .regulators(target_var, &selected)
            .collect::<Vec<_>>()
    }

    /// Set the name of the network.
    fn set_name(&mut self, name: &str) {
        self.inner.set_name(name);
    }

    /// Add a variable to the network.
    ///
    /// Raises:
    ///     BmaEditError: if the identifier is already taken or the range is invalid.
    fn add_variable(&mut self, variable: PyBmaVariable) -> Result<()> {
        self.inner
            .add_variable(variable.inner)
            .map_err(edit_error_to_pyerr)
    }

    /// Remove and return the variable with the identifier `id`.
    ///
    /// Raises:
    ///     BmaEditError: if the network holds no variable with the identifier.
    fn remove_variable(&mut self, id: u32) -> Result<PyBmaVariable> {
        self.inner
            .remove_variable(id)
            .map(PyBmaVariable::from)
            .map_err(edit_error_to_pyerr)
    }

    /// Add a relationship to the network.
    ///
    /// Raises:
    ///     BmaEditError: if the identifier is already taken, or a source or target is not a
    ///         variable of the network.
    fn add_relationship(&mut self, relationship: PyBmaRelationship) -> Result<()> {
        self.inner
            .add_relationship(relationship.inner)
            .map_err(edit_error_to_pyerr)
    }

    /// Remove and return the relationship with the identifier `id`.
    ///
    /// Raises:
    ///     BmaEditError: if the network holds no relationship with the identifier.
    fn remove_relationship(&mut self, id: u32) -> Result<PyBmaRelationship> {
        self.inner
            .remove_relationship(id)
            .map(PyBmaRelationship::from)
            .map_err(edit_error_to_pyerr)
    }

    /// The update function that BMA uses for the variable `var_id` when the model gives none:
    /// the average level of the activators minus the average level of the inhibitors.
    ///
    /// Raises:
    ///     BmaEditError: if the network holds no variable with the identifier.
    fn build_default_update_function(&self, var_id: u32) -> Result<PyBmaUpdateFunction> {
        self.check_variable(var_id)?;
        Ok(self.inner.build_default_update_function(var_id).into())
    }

    /// Replace the update function of the variable `var_id` with the default one, and return
    /// the previous formula, or `None` when there was none.
    ///
    /// Raises:
    ///     BmaEditError: if the network holds no variable with the identifier.
    fn set_default_function(&mut self, var_id: u32) -> Result<Option<PyFormula>> {
        self.check_variable(var_id)?;
        Ok(self.inner.set_default_function(var_id).map(PyFormula::from))
    }

    /// Set the default update function for every variable that has no formula.
    fn populate_missing_functions(&mut self) {
        self.inner.populate_missing_functions();
    }

    /// Evaluate the update function of the variable `var_id`, the same as `BmaModel.evaluate`.
    ///
    /// Raises:
    ///     EvaluationError: if the evaluation fails; the exception carries `kind`.
    fn evaluate(&self, py: Python<'_>, var_id: u32, valuation: BTreeMap<u32, u32>) -> Result<u32> {
        self.inner
            .evaluate(var_id, &valuation)
            .map_err(|error| evaluation_error_to_pyerr(py, &error))
    }

    /// The output level of the variable `var_id` for every combination of the levels of its
    /// regulators, as a list of pairs: a dictionary of the regulator levels, and the output. A
    /// variable without a formula uses the default update function.
    ///
    /// The size of the table grows exponentially with the number of regulators. Other threads
    /// can run during the computation, and Ctrl+C interrupts it.
    ///
    /// Raises:
    ///     EvaluationError: if the evaluation fails; the exception carries `kind`.
    ///     KeyboardInterrupt: if a signal handler raised an exception of any type.
    fn build_function_table(&self, py: Python<'_>, var_id: u32) -> Result<FunctionTable> {
        py.detach(|| cancel_this::on_python(|| self.inner.build_function_table(var_id)))
            .map_err(|error| evaluation_error_to_pyerr(py, &error))
    }

    /// Check the network, and return every problem that was found, in the same form as
    /// `BmaModel.validate`.
    ///
    /// Raises:
    ///     KeyboardInterrupt: if a signal handler raised an exception of any type.
    fn validate<'py>(&self, py: Python<'py>) -> PyResult<Vec<Bound<'py, PyDict>>> {
        let problems = py.detach(|| cancel_this::on_python(|| self.inner.validate()))?;
        problems_to_dicts(py, problems)
    }

    fn __str__(&self) -> String {
        format!(
            "BmaNetwork(name={:?}, variables={}, relationships={})",
            self.inner.name(),
            self.inner.variables().len(),
            self.inner.relationships().len(),
        )
    }

    fn __repr__(&self) -> String {
        self.__str__()
    }

    fn __eq__(&self, other: &Bound<'_, PyAny>) -> bool {
        other
            .extract::<PyBmaNetwork>()
            .is_ok_and(|other| self.inner == other.inner)
    }
}

impl PyBmaNetwork {
    /// An error when the network holds no variable with the identifier `id`.
    fn check_variable(&self, id: u32) -> Result<()> {
        match self.inner.find_variable(id) {
            Some(_) => Ok(()),
            None => Err(edit_error_to_pyerr(BmaNetworkError::UnknownVariable { id })),
        }
    }
}

impl From<BmaNetwork> for PyBmaNetwork {
    fn from(inner: BmaNetwork) -> Self {
        PyBmaNetwork { inner }
    }
}

/// A BMA model: the network, the layout and the metadata of a Boolean or multi-valued model.
///
/// The mirror of `biodivine_lib_io_bma::BmaModel`. `from_json_string` and `from_xml_string`
/// read; `to_json_string`, `to_json_string_pretty` and `to_xml_string` write; the metadata is a
/// deterministic ordered mapping.
#[pyclass(module = "biodivine_sys.io_bma", from_py_object, name = "BmaModel")]
#[derive(Debug, Clone)]
pub struct PyBmaModel {
    pub(crate) inner: BmaModel,
}

#[pymethods]
impl PyBmaModel {
    /// A new model from its parts.
    #[new]
    fn new(
        network: PyBmaNetwork,
        layout: PyBmaLayout,
        metadata: Option<HashMap<String, String>>,
    ) -> Self {
        PyBmaModel {
            inner: BmaModel::new(
                network.inner,
                layout.into_inner(),
                metadata
                    .map(|m| m.into_iter().collect())
                    .unwrap_or_default(),
            ),
        }
    }

    /// Read a model from its JSON text.
    ///
    /// Raises:
    ///     BmaFormatError: if the text is not a BMA document; the exception carries `kind`.
    #[staticmethod]
    fn from_json_string(py: Python<'_>, json: &str) -> Result<Self> {
        let model =
            BmaModel::from_json_string(json).map_err(|error| format_error_to_pyerr(py, &error))?;
        Ok(PyBmaModel { inner: model })
    }

    /// Read a model from its XML text.
    ///
    /// Raises:
    ///     BmaFormatError: if the text is not a BMA document; the exception carries `kind`.
    #[staticmethod]
    fn from_xml_string(py: Python<'_>, xml: &str) -> Result<Self> {
        let model =
            BmaModel::from_xml_string(xml).map_err(|error| format_error_to_pyerr(py, &error))?;
        Ok(PyBmaModel { inner: model })
    }

    /// Write the model as JSON text.
    ///
    /// Raises:
    ///     BmaFormatError: if the model cannot be written; the exception carries `kind`.
    fn to_json_string(&self, py: Python<'_>) -> Result<String> {
        self.inner
            .to_json_string()
            .map_err(|error| format_error_to_pyerr(py, &error))
    }

    /// Write the model as pretty JSON text.
    ///
    /// Raises:
    ///     BmaFormatError: if the model cannot be written; the exception carries `kind`.
    fn to_json_string_pretty(&self, py: Python<'_>) -> Result<String> {
        self.inner
            .to_json_string_pretty()
            .map_err(|error| format_error_to_pyerr(py, &error))
    }

    /// Write the model as XML text.
    ///
    /// Raises:
    ///     BmaFormatError: if the model cannot be written, for example because a name contains a
    ///         control character that XML forbids; the exception carries `kind`.
    fn to_xml_string(&self, py: Python<'_>) -> Result<String> {
        self.inner
            .to_xml_string()
            .map_err(|error| format_error_to_pyerr(py, &error))
    }

    /// The parts of the model the XML format cannot express, as a list of dictionaries:
    /// `kind` (a stable kebab-case code), `message` (the library's own description), and the
    /// data of the issue (`variable_id`, `description`, `kept_name`, `dropped_name` or `key`,
    /// each present when the kind holds it). An empty list means that the XML round trip loses no
    /// data; it still adds a default layout entry to every variable that has none, orders the
    /// entries by the variables of the network, and can change white space in a text.
    fn xml_expressiveness_issues<'py>(
        &self,
        py: Python<'py>,
    ) -> PyResult<Vec<pyo3::Bound<'py, PyDict>>> {
        use biodivine_lib_io_bma::XmlExpressivenessIssue;

        let mut out = Vec::new();
        for issue in self.inner.xml_expressiveness_issues() {
            let entry = PyDict::new(py);
            match &issue {
                XmlExpressivenessIssue::NetworkVariableDuplicate { variable_id } => {
                    entry.set_item("kind", "network-variable-duplicate")?;
                    entry.set_item("variable_id", *variable_id)?;
                }
                XmlExpressivenessIssue::LayoutVariableDescription {
                    variable_id,
                    description,
                } => {
                    entry.set_item("kind", "layout-variable-description")?;
                    entry.set_item("variable_id", *variable_id)?;
                    entry.set_item("description", description)?;
                }
                XmlExpressivenessIssue::LayoutVariableNameDiffers {
                    variable_id,
                    kept_name,
                    dropped_name,
                } => {
                    entry.set_item("kind", "layout-variable-name-differs")?;
                    entry.set_item("variable_id", *variable_id)?;
                    entry.set_item("kept_name", kept_name)?;
                    entry.set_item("dropped_name", dropped_name)?;
                }
                XmlExpressivenessIssue::LayoutVariableNotInNetwork { variable_id } => {
                    entry.set_item("kind", "layout-variable-not-in-network")?;
                    entry.set_item("variable_id", *variable_id)?;
                }
                XmlExpressivenessIssue::LayoutVariableDuplicate { variable_id } => {
                    entry.set_item("kind", "layout-variable-duplicate")?;
                    entry.set_item("variable_id", *variable_id)?;
                }
                XmlExpressivenessIssue::MetadataKey { key } => {
                    entry.set_item("kind", "metadata-key")?;
                    entry.set_item("key", key)?;
                }
                // The enum is `#[non_exhaustive]`; a future variant is still reported.
                _ => {
                    entry.set_item("kind", "unknown")?;
                }
            }
            entry.set_item("message", issue.to_string())?;
            out.push(entry);
        }
        Ok(out)
    }

    /// The network of the model.
    #[getter]
    fn network(&self) -> PyBmaNetwork {
        PyBmaNetwork {
            inner: self.inner.network().clone(),
        }
    }

    /// Replace the network of the model.
    fn set_network(&mut self, network: PyBmaNetwork) {
        self.inner.set_network(network.inner);
    }

    /// The layout of the model.
    #[getter]
    fn layout(&self) -> PyBmaLayout {
        PyBmaLayout {
            inner: self.inner.layout().clone(),
        }
    }

    /// Replace the layout of the model.
    fn set_layout(&mut self, layout: PyBmaLayout) {
        self.inner.set_layout(layout.into_inner());
    }

    /// The metadata of the model, in its deterministic order.
    #[getter]
    fn metadata<'py>(&self, py: Python<'py>) -> PyResult<pyo3::Bound<'py, PyDict>> {
        let dict = PyDict::new(py);
        for (key, value) in self.inner.metadata() {
            dict.set_item(key, value)?;
        }
        Ok(dict)
    }

    /// Replace the metadata of the model.
    fn set_metadata(&mut self, metadata: HashMap<String, String>) {
        self.inner.set_metadata(metadata.into_iter().collect());
    }

    /// Whether every variable of the model is Boolean.
    #[getter]
    fn is_boolean(&self) -> bool {
        self.inner.is_boolean()
    }

    /// The highest level any variable of the model takes.
    #[getter]
    fn max_variable_level(&self) -> u32 {
        self.inner.max_variable_level()
    }

    /// Evaluate the update function of the variable `var_id` under a valuation of levels:
    /// the result is a level within the variable's range, with the range normalisation the
    /// library applies on the inputs and the output.
    ///
    /// Raises:
    ///     EvaluationError: if the variable or a valuation entry names an unknown variable,
    ///         the valuation lacks a needed variable, the function has no update function or
    ///         its formula does not read, or an arithmetic operation does not exist.
    fn evaluate(&self, py: Python<'_>, var_id: u32, valuation: &Bound<'_, PyDict>) -> Result<u32> {
        let mut table = BTreeMap::new();
        for (key, value) in valuation.iter() {
            table.insert(key.extract::<u32>()?, value.extract::<u32>()?);
        }
        let result = self.inner.network().evaluate(var_id, &table);
        result.map_err(|error| evaluation_error_to_pyerr(py, &error))
    }

    /// Check the network and the layout of the model, and return every problem that was found.
    /// The list is empty when there are none.
    ///
    /// Each problem is a dictionary with a `code` (a stable kebab-case name of the kind of the
    /// problem), a `severity` (`"error"` or `"warning"`), a `message`, and the identifier of the
    /// affected object as `variable_id`, `relationship_id` or `container_id`.
    ///
    /// The validation can take long for a variable with many regulators. Other threads can run
    /// during the computation, and Ctrl+C interrupts it.
    ///
    /// Raises:
    ///     KeyboardInterrupt: if a signal handler raised an exception of any type.
    fn validate<'py>(&self, py: Python<'py>) -> PyResult<Vec<Bound<'py, PyDict>>> {
        let problems = py.detach(|| cancel_this::on_python(|| self.inner.validate()))?;
        problems_to_dicts(py, problems)
    }

    fn __str__(&self) -> String {
        format!(
            "BmaModel(variables={}, relationships={}, boolean={})",
            self.inner.network().variables().len(),
            self.inner.network().relationships().len(),
            self.inner.is_boolean(),
        )
    }

    fn __repr__(&self) -> String {
        self.__str__()
    }

    fn __eq__(&self, other: &Bound<'_, PyAny>) -> bool {
        other
            .extract::<PyBmaModel>()
            .is_ok_and(|other| self.inner == other.inner)
    }
}

impl PyBmaModel {
    /// The wrapped Rust model — the bridge to Rust code that holds a wrapped model (the
    /// wrapper crate's own tests and the conversions of the Python package reach through it).
    #[must_use]
    pub fn rust_model(&self) -> &BmaModel {
        &self.inner
    }
}

impl From<BmaModel> for PyBmaModel {
    fn from(inner: BmaModel) -> Self {
        PyBmaModel { inner }
    }
}
#[cfg(test)]
mod rust_model_bridge_test {
    use super::*;

    #[test]
    fn the_bridge_reaches_the_rust_model() {
        let wrapped = PyBmaModel::from(BmaModel::default());
        assert_eq!(wrapped.rust_model(), &BmaModel::default());
    }
}
