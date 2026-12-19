# Changelog

## 0.2.0

The API pass of the workspace's library guidelines: the model types are encapsulated, the
errors carry data, and the decimal numbers of the layout travel through a crate type. These
are breaking changes; no release was cut from the `feat/repair` branch between 0.1.5 and this
version, so the breakages land at once instead of through a deprecation cycle.

Breaking changes:

- **The fields of the model types are private** (`BmaModel`, `BmaNetwork`, `BmaVariable`,
  `BmaRelationship`, `BmaLayout`, `BmaLayoutVariable`, `BmaLayoutContainer`, and the data of
  `InvalidBmaExpression`). Read through the getters (`id`, `name`, `range`, `formula`,
  `variables`, `relationships`, `position`, `angle`, …); edit through the `set_*` methods,
  the `add_*`/`remove_*` methods that check what they can check, and the raw `*_mut`
  accessors whose invariants `Validation` checks. Construction goes through the constructors
  (`new`, `new_activator`, `new_inhibitor`, `BmaRelationship::new`) or the `from_parts`
  constructors.
- **`BmaRelationship`'s fields are renamed** to the regulation vocabulary: `from_variable` →
  `source`, `to_variable` → `target`, `type` → `relationship_type` (getter). The JSON/XML wire
  names (`From`, `To`, `Type`) are unchanged.
- **`BmaVariable::formula` is no longer an `Option<Result<..>>`.** A new `Formula` enum says
  the two states a read formula can be in: `Valid(BmaUpdateFunction)` or
  `Invalid(InvalidBmaExpression)`. `InvalidBmaExpression`'s fields are private; read them with
  `expression_text`/`position`/`message`.
- **`get_regulators` and `get_max_var_level` are deprecated** in favour of `regulators`
  (which iterates in increasing id order, each once, instead of a `HashSet` whose order varies
  per process) and `max_variable_level`.
- **The decimal numbers of the API are `BmaDecimal`**, a newtype: the layout positions, the
  rotation angle, the zoom level and the pan, `normalize_input_level`/`normalize_output_level`
  and `evaluate_raw`. `rust_decimal` no longer appears in a public signature.
- **`evaluate`, `build_function_table` and `evaluate_raw` return `EvaluationError`** instead of
  `anyhow::Error`; every variant carries its data (the variable id, the value, the formula).
- **`to_json_string`/`from_json_string`/`to_json_string_pretty`/`to_xml_string`/
  `from_xml_string` return `BmaFormatError`** instead of `serde_json::Error` and
  `serde_xml_rs::Error`.
- **The derived serde shape of the model types changes with the field names** (for example a
  relationship serialises `source`/`target`/`relationship_type` now). The file formats go
  through the JSON/XML layer, whose wire names are unchanged.
- **`VecReporter` and `ReporterWrapper` are deprecated**: the reporters are an implementation
  detail of `Validation::validate`.

Not changes: the two file formats, the validation rules, the evaluation arithmetic, the
`param-bn` feature and its conversions.

## 0.1.5

The defect repairs of the workspace's BMA goals (B1–B6): clippy clean, valid `.aeon` export
names, no stack overflow on nested parentheses, the JSON round trip exact, the XML round trip
reported, deterministic metadata order.
