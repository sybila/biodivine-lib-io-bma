[![Crates.io](https://img.shields.io/crates/v/biodivine-lib-io-bma?style=flat-square)](https://crates.io/crates/biodivine-lib-io-bma)
[![Api Docs](https://img.shields.io/badge/docs-api-yellowgreen?style=flat-square)](https://docs.rs/biodivine-lib-io-bma/)
[![Continuous integration](https://img.shields.io/github/actions/workflow/status/sybila/biodivine-lib-io-bma/build.yml?branch=main&style=flat-square)](https://github.com/sybila/biodivine-lib-io-bma/actions?query=workflow%3Abuild)
[![Coverage](https://img.shields.io/codecov/c/github/sybila/biodivine-lib-io-bma?style=flat-square)](https://codecov.io/gh/sybila/biodivine-lib-io-bma)
[![GitHub issues](https://img.shields.io/github/issues/sybila/biodivine-lib-io-bma?style=flat-square)](https://github.com/sybila/biodivine-lib-io-bma/issues)
[![GitHub last commit](https://img.shields.io/github/last-commit/sybila/biodivine-lib-io-bma?style=flat-square)](https://github.com/sybila/biodivine-lib-io-bma/commits/main)
[![Crates.io](https://img.shields.io/crates/l/biodivine-lib-io-bma?style=flat-square)](https://github.com/sybila/biodivine-lib-io-bma/blob/main/LICENSE)

# Biodivine BMA IO Library

Rust library for working with models in the [BMA format](https://biomodelanalyzer.org/).

Currently supported features:
 - Input and output from both `.json` and `.xml` BMA files (to the best of our ability, parts of the format seem
   to have changed over the years).
 - Detection of model integrity issues:
   - Invalid IDs, variable types, variable ranges, function expressions, etc.;
   - Invalid regulations and errors in regulation monotonicity;
   - Errors in function evaluation (division by zero, etc.).
 - Function evaluation, including the normalization process used by BMA.
 - Conversions between `BmaModel` and `biodivine-lib-param-bn::BooleanNetwork` (**including 
   binarization of multivalued models**).

## The XML layout asymmetry

The XML format stores the layout of a variable inside the variable element, so every XML
`<Variable>` carries layout data and "no layout entry" is not representable in it:
`from_xml_string ∘ to_xml_string` fabricates a default layout entry for a variable that had
none. The network part of the XML round trip is always equal;
`BmaModel::xml_expressiveness_issues` reports what XML cannot express.

The JSON format has no place for the metadata of a model, or for the zoom level and the pan of
its layout. Everything else survives the JSON round trip exactly.

## Cargo features

- `param-bn` (on by default) — the conversions between `BmaModel` and
  `biodivine-lib-param-bn::BooleanNetwork` (the `.aeon` ecosystem), including the
  binarization of multi-valued models. Without it the crate still reads, writes,
  validates and evaluates BMA models, and `biodivine-lib-param-bn` is not in the
  dependency graph. The example binaries in `src/bin/` require this feature.

## Building

The crate builds on Rust 1.95 and newer. `make verify` runs every gate: format,
Clippy with warnings denied (both feature configurations), the tests (both
configurations), a real build with the minimum Rust version, and rustdoc with
warnings denied. See `AGENTS.md` for the contribution rules.
