# Changelog

## 0.2.0

Several bugs are fixed, and the API is cleaned up: the model types are encapsulated, the
errors carry data, and layout numbers and errors no longer use types of other libraries.

Fixes:

- Converting a `BooleanNetwork` that contains `^`, `<=>` or `=>` no longer panics.
- The variable names of an exported `.aeon` model are always valid, so the model can be read
  back. Names such as `IL-2` or `p53.act` were written unchanged before.
- Too deeply nested update functions are an error instead of a stack overflow, and long or deep
  functions can be evaluated, printed and compared without one.
- The order of the arguments in a default update function no longer changes between runs.
- Evaluating a function whose values are too large is an error instead of a panic.
- Reading, writing and reading a JSON model again gives an equal model, including the layout
  coordinates.
- A layout coordinate that is not a number, or is out of range, is an error. It was read as zero
  before.
- The XML round trip keeps everything that XML can express, and
  `BmaModel::xml_expressiveness_issues` reports the rest.
- Writing a model as XML is an error when a text contains a character that XML forbids. The
  written file could not be read back before.
- An XML model that has only the zoom level or only the pan no longer gets a zero for the other
  one.
- The order of the metadata, of the regulators and of the validation errors no longer changes
  between runs.

Other additions:

- The feature `param-bn` (on by default) can be turned off to drop the dependency on
  `biodivine-lib-param-bn`.
- `RegulatorErrorType` is exported, so that every `BmaVariableError` can be matched.
- The constant `VERSION` holds the version of the library.
- The minimum supported Rust version is 1.95.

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
- **The conversions between `BmaModel` and `BooleanNetwork`, and
  `BmaUpdateFunction::try_from_fn_update`, return `BooleanNetworkConversionError`** instead of
  `anyhow::Error`.
- **`BmaUpdateFunction::collect_variables` returns a `BTreeSet`** instead of a `HashSet`.
- **The metadata of a model is a `BTreeMap`** instead of a `HashMap`.
- **`to_json_string`/`from_json_string`/`to_json_string_pretty`/`to_xml_string`/
  `from_xml_string` return `BmaFormatError`** instead of `serde_json::Error` and
  `serde_xml_rs::Error`. It holds the format, the message and, for JSON, the position.
- **The derived serde shape of the model types changes with the field names** (for example a
  relationship serialises `source`/`target`/`relationship_type` now). The file formats go
  through the JSON/XML layer, whose wire names are unchanged.
- **`VecReporter` and `ReporterWrapper` are deprecated**: the reporters are an implementation
  detail of `Validation::validate`.

The two file formats, the validation rules and the evaluation arithmetic are unchanged.
