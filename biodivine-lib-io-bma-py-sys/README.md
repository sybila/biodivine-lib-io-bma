# biodivine-lib-io-bma-py-sys

The thin PyO3 layer of [`biodivine-lib-io-bma`](../README.md): one Python class per public Rust
item of the BMA model library, exposed through a `register(module)` function that the Python
extension of the `biodivine-py` repository calls to build its `biodivine_sys.io_bma` module.

The wrappers mirror the library **without** its `param-bn` feature — the conversions to
`biodivine-lib-param-bn` are not reachable from Python through this crate, and the repository's
verify script asserts that `biodivine-lib-param-bn` is absent from this package's dependency
graph (`cargo tree -p biodivine-lib-io-bma-py-sys`).

## What is wrapped

| Rust | Python |
| --- | --- |
| `BmaModel` | `BmaModel` — JSON and XML reading and writing, evaluation, validation, the XML expressiveness report |
| `BmaNetwork`, `BmaVariable`, `BmaRelationship` | the network and its parts, with the editing methods, the default update functions, the function tables and validation |
| `BmaLayout`, `BmaLayoutVariable`, `BmaLayoutContainer` | the layout; the constructors accept every property |
| `BmaUpdateFunction`, `Formula`, `InvalidBmaExpression` | the update functions: parsing, printing, evaluation |
| `BmaDecimal` | the exact decimal number at the library's API boundary |
| the error types | the exception hierarchy `BmaError` ← `BmaFormatError` (carries `kind`), `EvaluationError` (carries `kind` and the data of the failure), `InvalidExpressionError` (carries `expression`, `position`, `message`), `BmaEditError` |

The deprecated surface of the library (the reporter plumbing, `get_regulators`,
`get_max_var_level`) is deliberately not wrapped.

The GIL is released around every read, write, parse and evaluation; `tests/gil.rs` is the
behavioural proof (a debug build needs seconds on a 100,000-variable model, so the test tells a
released GIL from a held one).

## Verifying

From the repository root:

```sh
cargo test -p biodivine-lib-io-bma-py-sys                                  # the tests, param-bn off
cargo clippy -p biodivine-lib-io-bma-py-sys --all-targets -- -D warnings   # the lint gate
```

or the whole repository with `make verify`, whose script runs these gates and the assertions
that the package's graph holds no `biodivine-lib-param-bn`.

The tests read the repository's own sample models under `../models/`; the hand-written fixtures
are recorded in `test-inputs/README.md`. No external corpus, no network.

## Licence

MIT, like the library it wraps.