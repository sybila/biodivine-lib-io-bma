# AGENTS.md

Guide for agents and contributors working in this repository.

## What this is

`biodivine-lib-io-bma` is a Rust library for the **BMA model format**: reading and writing
models in the BMA JSON and XML serializations (`BmaModel` — a `BmaNetwork` of variables and
relationships, a `BmaLayout` with positions, and metadata), parsing and evaluating the BMA
arithmetic update functions (`BmaUpdateFunction`), and — with the default-on `param-bn`
feature — converting to and from `biodivine-lib-param-bn`'s `BooleanNetwork` (the `.aeon`
ecosystem): `BmaModel -> BooleanNetwork` binarizes multi-valued variables one level per
Boolean bit, `BooleanNetwork -> BmaModel` goes the other way.

It is a format crate of the Biodivine model I/O programme. It depends on
`biodivine-lib-param-bn` (behind the `param-bn` feature) and nothing else from Biodivine;
`biodivine-lib-io-logical` depends on it. It does not depend on `biodivine-lib-io-core`.

## Commands

- `make verify` runs every gate: format check, Clippy with warnings denied (default features,
  no default features, all features), the test suite in both feature configurations, a real
  build with the minimum supported Rust version (1.95), and rustdoc with warnings denied.
  It must pass before a change is committed.
- `make build`, `make test`, `make lint`, `make docs` run single gates.
- The tests read the model files under `models/`, which the repository tracks. They need no
  environment variable and no network.

## Rules

- Work on a branch, never directly on `main`. Commit small, self-contained steps. Never push.
- `models/` holds the repository's own sample models. Do not commit new model files from
  external corpora; tests that need them read a directory from an environment variable and
  skip when it is unset.
- The `param-bn` feature is on by default and may gate API, but the crate must keep building
  and testing without it (`cargo tree --no-default-features` must contain no
  `biodivine-lib-param-bn`). The four binaries in `src/bin/` need the feature
  (`required-features`).
- Dependencies point one way: this crate never depends on `biodivine-lib-io-logical` or on
  any other format crate. New dependencies need a reason in the commit message, and the
  build must work offline.
- Iteration order is part of the contract: never iterate a hash container in a way that
  reaches the output (the metadata map is a `BTreeMap` for this reason), and keep integer
  conversions explicit.
- Numbers that came from a file travel as exact decimals (`serde::decimal`), never through
  `f64` — the `f64 <-> Decimal` conversions are not inverses and break round trips.
- Deeply nested update functions are a diagnostic, never a stack overflow: the formula
  parser refuses nesting beyond `MAX_FORMULA_NESTING_DEPTH` and parses deep formulas on a
  dedicated large-stack thread. Keep any new recursive code path on that formula under the
  same guard.

## API guidelines

The programme's API rules (the ones that apply to this crate):

- Fields of public types stay private where the type is constructed through functions;
  `BmaModel`'s fields are public for historical reasons — do not add new public fields to
  types built through constructors.
- No `bool` parameter in a public function; use an enum or an options struct. Options
  structs implement `Default`, are `#[non_exhaustive]` and have `with_*` methods.
- Getters have no `get_` prefix; `to_*` borrows, `into_*` consumes.
- Public types implement `Debug`, `Clone`, `PartialEq` (and `Eq`, `Hash` where possible) and
  are `Send + Sync`. Third-party types do not appear in public signatures; the exceptions
  are Biodivine's own types (`biodivine-lib-param-bn` behind the feature) and primitives.
- Errors implement `Error`, `Send`, `Sync`, `'static` and carry data, not only text.
  Diagnostic messages say what is wrong, where, and what was expected.
- A function that may panic is not public for input that comes from a file.
- Every public item is documented; every crate and module has an example that starts from a
  realistic task.