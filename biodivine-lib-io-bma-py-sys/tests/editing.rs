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
from decimal import Decimal as d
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

# Integers and floats are accepted as well, and all digits of a decimal number are kept.
exact = d("0.1234567890123456789012345678")
mixed = io.BmaLayoutVariable(1, "a", position=(1.5, exact), angle=90)
assert mixed.position == (d("1.5"), exact) and mixed.angle == 90
assert isinstance(mixed.angle, d)
half = io.BmaUpdateFunction.parse("var(1) / 2", None)
assert [half.evaluate({1: x}) for x in (1, 1.0, d(1))] == [d("0.5")] * 3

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

def values():
    formula = lambda text: io.BmaModel.from_json_string(
        '{"Model":{"Name":"","Variables":[{"Name":"a","Id":1,"RangeFrom":0,"RangeTo":1,"Formula":"%s"}],"Relationships":[]}}' % text
    ).network.variables[0].formula
    return [
        io.BmaUpdateFunction.mk_constant(1),
        io.BmaVariable.new_boolean(1, "a", None),
        io.BmaRelationship.new_activator(1, 2, 3),
        io.BmaLayout(),
        io.BmaLayoutVariable(1, "a"),
        io.BmaLayoutContainer(1, "a"),
        formula("1"),
        formula("1 +").error,
    ]
for left, right in zip(values(), values()):
    assert left == right and hash(left) == hash(right), left
assert len(set(values() + values())) == len(values())
"#);
}

/// The default update functions, the function tables and the validation.
#[test]
fn networks_can_be_completed_and_checked() {
    run(r#"
variables = [io.BmaVariable.new_boolean(i, name, None) for i, name in ((1, "a"), (2, "b"), (3, "c"))]
relationships = [io.BmaRelationship.new_activator(1, 2, 1), io.BmaRelationship.new_activator(2, 3, 1)]
network = io.BmaNetwork(variables, relationships)
assert network.validate() == []

default = network.build_default_update_function(1)
assert str(default) == "(avg(var(2), var(3)) - 0)", default
assert default.collect_variables() == [2, 3]
assert (default.as_constant, io.BmaUpdateFunction.mk_constant(4).as_constant) == (None, 4)

table = network.build_function_table(1)
assert len(table) == 4 and table[0] == ({2: 0, 3: 0}, 0) and table[-1] == ({2: 1, 3: 1}, 1), table

assert network.set_default_function(1) is None
assert network.set_default_function(1).function == default
assert network.evaluate(1, {2: 1, 3: 1}) == 1
assert network.variables[1].formula is None
network.populate_missing_functions()
assert str(network.variables[1].formula) == "0"

for call in (network.build_default_update_function, network.set_default_function):
    try:
        call(7)
        raise AssertionError("the variable does not exist")
    except io.BmaEditError as error:
        assert "7" in str(error)
try:
    network.build_function_table(7)
    raise AssertionError("the variable does not exist")
except io.EvaluationError as error:
    assert (error.kind, error.var_id) == ("unknown-variable", 7)

network = io.BmaNetwork(variables, relationships + relationships[:1])
problems = network.validate()
assert [(p["code"], p["severity"], p["relationship_id"]) for p in problems] == [
    ("relationship-id-not-unique", "error", 1)] * 2, problems
assert all("unique" in p["message"] for p in problems)
assert io.BmaModel(network, io.BmaLayout(), None).validate() == problems

# A relationship that the function does not use is only a warning.
constant = io.BmaVariable.new_boolean(1, "a", io.BmaUpdateFunction.mk_constant(1))
unused = io.BmaNetwork([constant, variables[1]], relationships[:1]).validate()
assert [(p["code"], p["severity"], p["variable_id"]) for p in unused] == [
    ("regulator-unused", "warning", 1)], unused

containers = [io.BmaLayoutContainer(4, "c"), io.BmaLayoutContainer(4, "d")]
entries = [io.BmaLayoutVariable(9, "x", None)]
layout = io.BmaLayout.from_parts(entries, containers, "", None, None)
problems = io.BmaModel(io.BmaNetwork([], []), layout, None).validate()
assert [p["code"] for p in problems] == ["layout-variable-not-in-network"] + [
    "layout-container-id-not-unique"] * 2, problems
assert problems[0]["variable_id"] == 9 and problems[1]["container_id"] == 4
"#);
}

/// The module reports the version of the library, not the version of the wrapper.
#[test]
fn module_reports_the_library_version() {
    let code = format!(
        "assert io.__version__ == {:?}",
        biodivine_lib_io_bma::VERSION
    );
    run(&code);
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

/// A number that does not fit into a decimal is refused.
#[test]
fn numbers_out_of_range_are_refused() {
    run(r#"
from decimal import Decimal
for value in (float("nan"), float("inf"), 1e300, Decimal("1e30")):
    try:
        io.BmaLayoutVariable(1, "a", angle=value)
    except ValueError:
        pass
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
