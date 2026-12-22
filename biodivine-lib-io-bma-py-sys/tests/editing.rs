//! Building and changing models from Python: the keyword arguments of the layout constructors,
//! the hashing of the classes, and the inputs that depend on an order.

mod common;

use pyo3::prelude::*;
use pyo3::types::PyDict;
use std::ffi::CString;

/// Runs Python code in which `io` is the module of the wrapper.
fn run(code: &str) {
    Python::attach(|py| {
        let locals = PyDict::new(py);
        let module = common::bma_module(py).expect("the module registers");
        locals.set_item("io", module).expect("the module is set");
        let code = CString::new(code).expect("the code has no zero byte");
        if let Err(error) = py.run(&code, Some(&locals), None) {
            error.print(py);
            panic!("the Python code failed: {error}");
        }
    });
}

/// Every property of the layout classes can be set, and a layout built in Python survives the
/// XML round trip.
#[test]
fn layout_constructors_accept_every_property() {
    run(r#"
d = io.BmaDecimal.from_str
entry = io.BmaLayoutVariable(
    1, "a", 7, variable_type="Constant", description="text",
    position=(d("1.5"), d("-2")), angle=d("90"), cell=(3, 4),
)
assert (entry.id, entry.name, entry.container_id) == (1, "a", 7)
assert (entry.variable_type, entry.description) == ("Constant", "text")
assert entry.position == (d("1.5"), d("-2"))
assert entry.angle == d("90")
assert entry.cell == (3, 4)

container = io.BmaLayoutContainer(7, "c", size=3, position=(d("10"), d("20")))
assert (container.id, container.name, container.size) == (7, "c", 3)
assert container.position == (d("10"), d("20"))

plain = io.BmaLayoutVariable(1, "a")
assert (plain.container_id, plain.variable_type, plain.description) == (None, "Default", "")
assert (plain.position, plain.angle, plain.cell) == ((d("0"), d("0")), d("0"), None)
assert io.BmaLayoutContainer(7, "c").size == 1

model = io.BmaModel.from_json_string(
    '{"Model":{"Name":"","Variables":[{"Name":"a","Id":1,"RangeFrom":0,"RangeTo":1,"Formula":"1"}],"Relationships":[]}}'
)
entry = io.BmaLayoutVariable(1, "a", 7, position=(d("1.5"), d("-2")), cell=(3, 4))
model.set_layout(io.BmaLayout.from_parts([entry], [container], "", None, None))
assert model.xml_expressiveness_issues() == []
assert io.BmaModel.from_xml_string(model.to_xml_string()) == model
"#);
}

/// The report names layout entries that the XML format drops.
#[test]
fn dropped_layout_entries_are_reported() {
    run(r#"
model = io.BmaModel.from_json_string(
    '{"Model":{"Name":"","Variables":[{"Name":"a","Id":1,"RangeFrom":0,"RangeTo":1,"Formula":"1"}],"Relationships":[]}}'
)
entries = [io.BmaLayoutVariable(i, "a") for i in (1, 1, 5)]
model.set_layout(io.BmaLayout.from_parts(entries, [], "", None, None))
issues = [(issue["kind"], issue["variable_id"]) for issue in model.xml_expressiveness_issues()]
assert issues == [("layout-variable-duplicate", 1), ("layout-variable-not-in-network", 5)], issues

network = io.BmaNetwork([io.BmaVariable.new_boolean(1, name, None) for name in ("a", "b")], [])
model.set_network(network)
issue = model.xml_expressiveness_issues()[0]
assert (issue["kind"], issue["variable_id"]) == ("network-variable-duplicate", 1), issue

network.set_name("a\x01")
model.set_network(network)
try:
    model.to_xml_string()
    raise AssertionError("XML cannot hold a control character")
except io.BmaFormatError as error:
    assert "U+0001" in str(error), error
"#);
}

/// A network can be edited, so it is not hashable. The immutable classes are.
#[test]
fn only_immutable_classes_are_hashable() {
    run(r#"
network = io.BmaNetwork([], [])
assert network == io.BmaNetwork([], [])
try:
    hash(network)
except TypeError:
    pass
else:
    raise AssertionError("the network is hashable")
one = io.BmaUpdateFunction.mk_constant(1)
assert hash(one) == hash(io.BmaUpdateFunction.mk_constant(1))
"#);
}

/// A name shared by several variables is refused, and the message does not depend on the order
/// of the mapping.
#[test]
fn ambiguous_names_are_refused_deterministically() {
    run(r#"
messages = set()
for ids in (range(1, 20), range(19, 0, -1)):
    for _ in range(10):
        try:
            io.BmaUpdateFunction.parse("var(a)", {i: "a" for i in ids})
        except io.InvalidExpressionError as error:
            messages.add(str(error))
        else:
            raise AssertionError("the ambiguous name was accepted")
assert len(messages) == 1, messages
"#);
}

/// The error message of an unsupported number covers finite numbers that are too large.
#[test]
fn numbers_out_of_range_are_refused() {
    run(r#"
for value in (float("nan"), float("inf"), 1e300):
    assert io.BmaDecimal.from_f64(value) is None
    try:
        io.BmaDecimal(value)
    except ValueError as error:
        assert "too large" in str(error)
    else:
        raise AssertionError(value)
"#);
}

/// A result too large for a decimal raises an error that names the operator.
#[test]
fn overflow_raises_the_evaluation_error() {
    run(r#"
function = io.BmaUpdateFunction.parse("2000000000 * 2000000000 * 2000000000 * 2000000000", None)
try:
    function.evaluate({})
except io.EvaluationError as error:
    assert (error.kind, error.function) == ("overflow", "*")
else:
    raise AssertionError("the overflow was not reported")
"#);
}
