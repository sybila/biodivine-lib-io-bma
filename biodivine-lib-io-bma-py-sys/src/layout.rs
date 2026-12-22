//! The layout classes: [`PyBmaLayout`], [`PyBmaLayoutVariable`] and [`PyBmaLayoutContainer`].
//!
//! The wrappers are immutable mirrors of the library's layout types. Their constructors accept
//! every property of the type, so to change a layout, build the changed objects and pass the new
//! layout to `BmaModel.set_layout`.

use biodivine_lib_io_bma::{BmaLayout, BmaLayoutContainer, BmaLayoutVariable, VariableType};
use pyo3::prelude::*;
use pyo3::types::PyAny;

use crate::decimal::PyBmaDecimal;

/// The layout of a [`BmaModel`](crate::PyBmaModel): the positions of the variables and the
/// containers, the description and the canvas settings.
///
/// The mirror of `biodivine_lib_io_bma::BmaLayout`.
#[pyclass(
    module = "biodivine_sys.io_bma",
    frozen,
    from_py_object,
    name = "BmaLayout"
)]
#[derive(Debug, Clone)]
pub struct PyBmaLayout {
    pub(crate) inner: BmaLayout,
}

#[pymethods]
impl PyBmaLayout {
    /// An empty layout.
    #[new]
    fn new() -> Self {
        PyBmaLayout {
            inner: BmaLayout::default(),
        }
    }

    /// A layout from its parts, as the file readers build one.
    #[staticmethod]
    #[allow(clippy::too_many_arguments)]
    fn from_parts(
        variables: Vec<PyBmaLayoutVariable>,
        containers: Vec<PyBmaLayoutContainer>,
        description: &str,
        zoom_level: Option<PyBmaDecimal>,
        pan: Option<(PyBmaDecimal, PyBmaDecimal)>,
    ) -> Self {
        PyBmaLayout {
            inner: BmaLayout::from_parts(
                variables.into_iter().map(|v| v.inner).collect(),
                containers.into_iter().map(|c| c.inner).collect(),
                description.to_owned(),
                zoom_level.map(PyBmaDecimal::into_inner),
                pan.map(|(x, y)| (x.into_inner(), y.into_inner())),
            ),
        }
    }

    /// The layout entries of the variables, in the order the file declares them.
    #[getter]
    fn variables(&self) -> Vec<PyBmaLayoutVariable> {
        self.inner
            .variables()
            .iter()
            .cloned()
            .map(PyBmaLayoutVariable::from)
            .collect()
    }

    /// The containers of the layout, in the order the file declares them.
    #[getter]
    fn containers(&self) -> Vec<PyBmaLayoutContainer> {
        self.inner
            .containers()
            .iter()
            .cloned()
            .map(PyBmaLayoutContainer::from)
            .collect()
    }

    /// The description of the layout.
    #[getter]
    fn description(&self) -> &str {
        self.inner.description()
    }

    /// The zoom level of the canvas, or `None` when the file carries none.
    #[getter]
    fn zoom_level(&self) -> Option<PyBmaDecimal> {
        self.inner.zoom_level().map(PyBmaDecimal::from)
    }

    /// The pan of the canvas as `(x, y)`, or `None` when the file carries none.
    #[getter]
    fn pan(&self) -> Option<(PyBmaDecimal, PyBmaDecimal)> {
        self.inner
            .pan()
            .map(|(x, y)| (PyBmaDecimal::from(x), PyBmaDecimal::from(y)))
    }

    /// The layout entry of the variable `id`, or `None`.
    fn find_variable(&self, id: u32) -> Option<PyBmaLayoutVariable> {
        self.inner
            .find_variable(id)
            .cloned()
            .map(PyBmaLayoutVariable::from)
    }

    /// The container `id`, or `None`.
    fn find_container(&self, id: u32) -> Option<PyBmaLayoutContainer> {
        self.inner
            .find_container(id)
            .cloned()
            .map(PyBmaLayoutContainer::from)
    }

    fn __str__(&self) -> String {
        format!(
            "BmaLayout(variables={}, containers={})",
            self.inner.variables().len(),
            self.inner.containers().len(),
        )
    }

    fn __repr__(&self) -> String {
        self.__str__()
    }

    fn __eq__(&self, other: &Bound<'_, PyAny>) -> bool {
        other
            .extract::<PyBmaLayout>()
            .is_ok_and(|other| self.inner == other.inner)
    }

    fn __hash__(&self) -> u64 {
        crate::hash_value(&self.inner)
    }
}

impl PyBmaLayout {
    /// The wrapped Rust layout.
    pub(crate) fn into_inner(self) -> BmaLayout {
        self.inner
    }
}

impl From<BmaLayout> for PyBmaLayout {
    fn from(inner: BmaLayout) -> Self {
        PyBmaLayout { inner }
    }
}

/// The layout entry of one variable.
///
/// The mirror of `biodivine_lib_io_bma::BmaLayoutVariable`. The type is `"Default"`,
/// `"Constant"`, `"MembraneReceptor"`, or other text the file holds.
#[pyclass(
    module = "biodivine_sys.io_bma",
    frozen,
    from_py_object,
    name = "BmaLayoutVariable"
)]
#[derive(Debug, Clone)]
pub struct PyBmaLayoutVariable {
    pub(crate) inner: BmaLayoutVariable,
}

#[pymethods]
impl PyBmaLayoutVariable {
    /// A new layout entry for the variable `id` with the name, in the container `container_id`
    /// when one is given.
    ///
    /// The remaining properties are optional keyword arguments. By default, the type is
    /// `"Default"`, the description is empty, the position is `(0, 0)`, the angle is `0`, and
    /// the variable sits in no grid cell.
    #[new]
    #[pyo3(signature = (id, name, container_id=None, *, variable_type="Default", description="",
                        position=None, angle=None, cell=None))]
    #[allow(clippy::too_many_arguments)]
    fn new(
        id: u32,
        name: &str,
        container_id: Option<u32>,
        variable_type: &str,
        description: &str,
        position: Option<(PyBmaDecimal, PyBmaDecimal)>,
        angle: Option<PyBmaDecimal>,
        cell: Option<(u32, u32)>,
    ) -> Self {
        let mut inner = BmaLayoutVariable::new(id, name, container_id);
        inner.set_variable_type(VariableType::from(variable_type));
        inner.set_description(description);
        if let Some((x, y)) = position {
            inner.set_position((x.into_inner(), y.into_inner()));
        }
        if let Some(angle) = angle {
            inner.set_angle(angle.into_inner());
        }
        inner.set_cell(cell);
        PyBmaLayoutVariable { inner }
    }

    /// The identifier of the variable the entry describes.
    #[getter]
    fn id(&self) -> u32 {
        self.inner.id()
    }

    /// The name of the entry, which the XML format drops when it differs from the network
    /// name.
    #[getter]
    fn name(&self) -> &str {
        self.inner.name()
    }

    /// The container the variable sits in, or `None`.
    #[getter]
    fn container_id(&self) -> Option<u32> {
        self.inner.container_id()
    }

    /// The type of the variable as text.
    #[getter]
    fn variable_type(&self) -> String {
        self.inner.variable_type().to_string()
    }

    /// The description of the entry, which the XML format drops.
    #[getter]
    fn description(&self) -> &str {
        self.inner.description()
    }

    /// The position of the variable as `(x, y)`.
    #[getter]
    fn position(&self) -> (PyBmaDecimal, PyBmaDecimal) {
        let (x, y) = self.inner.position();
        (PyBmaDecimal::from(x), PyBmaDecimal::from(y))
    }

    /// The rotation angle of the variable.
    #[getter]
    fn angle(&self) -> PyBmaDecimal {
        PyBmaDecimal::from(self.inner.angle())
    }

    /// The grid cell the variable sits in as `(x, y)`, or `None`.
    #[getter]
    fn cell(&self) -> Option<(u32, u32)> {
        self.inner.cell()
    }

    fn __str__(&self) -> String {
        format!(
            "BmaLayoutVariable(id={}, name={:?}, type={})",
            self.inner.id(),
            self.inner.name(),
            self.inner.variable_type(),
        )
    }

    fn __repr__(&self) -> String {
        self.__str__()
    }

    fn __eq__(&self, other: &Bound<'_, PyAny>) -> bool {
        other
            .extract::<PyBmaLayoutVariable>()
            .is_ok_and(|other| self.inner == other.inner)
    }

    fn __hash__(&self) -> u64 {
        crate::hash_value(&self.inner)
    }
}

impl From<BmaLayoutVariable> for PyBmaLayoutVariable {
    fn from(inner: BmaLayoutVariable) -> Self {
        PyBmaLayoutVariable { inner }
    }
}

/// A container of a layout: a region that holds variables.
///
/// The mirror of `biodivine_lib_io_bma::BmaLayoutContainer`.
#[pyclass(
    module = "biodivine_sys.io_bma",
    frozen,
    from_py_object,
    name = "BmaLayoutContainer"
)]
#[derive(Debug, Clone)]
pub struct PyBmaLayoutContainer {
    pub(crate) inner: BmaLayoutContainer,
}

#[pymethods]
impl PyBmaLayoutContainer {
    /// A new container with the identifier `id` and the name.
    ///
    /// The size and the position are optional keyword arguments. By default, the size is `1` and
    /// the position is `(0, 0)`.
    #[new]
    #[pyo3(signature = (id, name, *, size=1, position=None))]
    fn new(id: u32, name: &str, size: u32, position: Option<(PyBmaDecimal, PyBmaDecimal)>) -> Self {
        let mut inner = BmaLayoutContainer::new(id, name);
        inner.set_size(size);
        if let Some((x, y)) = position {
            inner.set_position((x.into_inner(), y.into_inner()));
        }
        PyBmaLayoutContainer { inner }
    }

    /// The identifier of the container.
    #[getter]
    fn id(&self) -> u32 {
        self.inner.id()
    }

    /// The name of the container.
    #[getter]
    fn name(&self) -> &str {
        self.inner.name()
    }

    /// The size of the container.
    #[getter]
    fn size(&self) -> u32 {
        self.inner.size()
    }

    /// The position of the container as `(x, y)`.
    #[getter]
    fn position(&self) -> (PyBmaDecimal, PyBmaDecimal) {
        let (x, y) = self.inner.position();
        (PyBmaDecimal::from(x), PyBmaDecimal::from(y))
    }

    fn __str__(&self) -> String {
        format!(
            "BmaLayoutContainer(id={}, name={:?})",
            self.inner.id(),
            self.inner.name(),
        )
    }

    fn __repr__(&self) -> String {
        self.__str__()
    }

    fn __eq__(&self, other: &Bound<'_, PyAny>) -> bool {
        other
            .extract::<PyBmaLayoutContainer>()
            .is_ok_and(|other| self.inner == other.inner)
    }

    fn __hash__(&self) -> u64 {
        crate::hash_value(&self.inner)
    }
}

impl From<BmaLayoutContainer> for PyBmaLayoutContainer {
    fn from(inner: BmaLayoutContainer) -> Self {
        PyBmaLayoutContainer { inner }
    }
}
