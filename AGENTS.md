# AGENTS.md

Guide for agents and contributors working in this repository.

## What this is

`biodivine-lib-io-bma` is a Rust library for the **BMA model format**: reading and writing
models in the BMA JSON and XML serializations (`BmaModel` — a `BmaNetwork` of variables and
relationships, a `BmaLayout` with positions, and metadata), and parsing and evaluating the BMA
arithmetic update functions (`BmaUpdateFunction`).

It is one of the Biodivine model format libraries, and it does not depend on any other Biodivine
library. Conversions to other formats, including the binarization of multi-valued models, belong
to `biodivine-lib-io-logical`, which depends on this library.

The repository is a Cargo workspace with two members: this library (the root package) and
`biodivine-lib-io-bma-py-sys`, the thin PyO3 wrapper of the library that the `biodivine-py`
repository links into its Python extension. Bare cargo commands at the repository root select
the library alone (`default-members`); the wrapper is built, linted and tested through its own
`-p biodivine-lib-io-bma-py-sys` gates.

## Commands

- `make verify` runs every gate: format check, Clippy with warnings denied, the test suite, a
  real build with the minimum supported Rust version (1.95), rustdoc with warnings denied, and
  the same gates for the Python wrapper crate. It must pass before a change is committed.
- `make build`, `make test`, `make lint`, `make docs` run single gates; `make verify-py-sys`
  runs the wrapper crate's gates alone.
- The tests read the model files under `models/`, which the repository tracks. They need no
  environment variable and no network.

## Rules

- Work on a branch, never directly on `main`. Commit small, self-contained steps. Never push.
- `models/` holds the repository's own sample models. Do not commit new model files from
  external corpora; tests that need them read a directory from an environment variable and
  skip when it is unset.
- Dependencies point one way: this crate never depends on `biodivine-lib-io-logical` or on
  any other format crate. New dependencies need a reason in the commit message, and the
  build must work offline.
- Iteration order is part of the contract: never iterate a hash container in a way that
  reaches the output (the metadata map is a `BTreeMap` for this reason), and keep integer
  conversions explicit.
- Numbers that came from a file travel as exact decimals (`serde::decimal`), never through
  `f64` — the `f64 <-> Decimal` conversions are not inverses and break round trips.
- The wrapper crate mirrors this library's public API, and does not
  wrap the deprecated surface (the reporters, `get_regulators`, `get_max_var_level`). A
  change to the public API updates the wrapper in the same commit; its gates are part of
  `make verify`.
- Deeply nested update functions are a diagnostic, never a stack overflow: the formula
  parser refuses nesting beyond `MAX_FORMULA_NESTING_DEPTH` and parses deep formulas on a
  dedicated large-stack thread. Chains of operators are parsed in a loop, and the limit also
  applies to the printed form of the function, so what is accepted can be read back. Keep any new recursive code path on that formula under the
  same guard.

## API guidelines

The API rules shared by the Biodivine model format libraries:

- Fields of public types are private, with getters and edit methods.
- No `bool` parameter in a public function; use an enum or an options struct. Options
  structs implement `Default`, are `#[non_exhaustive]` and have `with_*` methods.
- Getters have no `get_` prefix; `to_*` borrows, `into_*` consumes.
- Public types implement `Debug`, `Clone`, `PartialEq` (and `Eq`, `Hash` where possible) and
  are `Send + Sync`. Third-party types do not appear in public signatures.
- Errors implement `Error`, `Send`, `Sync`, `'static` and carry data, not only text.
  Diagnostic messages say what is wrong, where, and what was expected.
- A function that may panic is not public for input that comes from a file.
- Every public item is documented; every crate and module has an example that starts from a
  realistic task.