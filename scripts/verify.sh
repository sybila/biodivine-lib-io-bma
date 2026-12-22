#!/usr/bin/env bash
#
# Runs every verification gate of this repository and prints each command with its exit code.
#
#     scripts/verify.sh          # from the repository root, or anywhere
#     make verify                # same thing
#
# Scope notes:
#   * clippy runs with `-D warnings`, so the gate fails on a warning, not just on an error.
#     Both feature configurations are linted: the default (which includes `param-bn`) and no
#     default features. `--all-features` is the same as the default here — `param-bn` is the
#     only feature — but it runs anyway, so adding a feature later extends the gate.
#   * the test gate runs both feature configurations; the no-default-features run must stay
#     non-vacuous (it compiles and runs the tests that do not need `biodivine-lib-param-bn`).
#   * the minimum-Rust-version gate is a real build with the oldest toolchain the crate declares
#     (`rust-version` in Cargo.toml), not a version-string check; it covers the tests too.
#   * rustdoc runs with warnings denied, so a broken link fails the gate.
#   * the tests read the model files under `models/`, which the repository tracks; no external
#     corpus or environment variable is needed.
#   * the last section runs the gates of the Python wrapper crate
#     (`biodivine-lib-io-bma-py-sys`), each selecting only that package: the wrapper
#     uses this library with its default features off, while a workspace-wide build would turn
#     them on.
set -uo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

MSRV="1.95.0"

failures=0
run() {
    printf '\n$ %s\n' "$*"
    "$@"
    local status=$?
    printf -- '-> exit %s\n' "$status"
    if [ "$status" -ne 0 ]; then
        failures=$((failures + 1))
        printf '!!! FAILED: %s\n' "$*"
    fi
    return 0
}

printf '=== environment\n'
rustc --version
cargo --version
if rustc "+$MSRV" --version >/dev/null 2>&1; then
    rustc "+$MSRV" --version
else
    printf 'toolchain %s is not installed\n' "$MSRV"
fi

# --- format and lint --------------------------------------------------------------------------
run cargo fmt --check
run cargo clippy --all-targets -- -D warnings
run cargo clippy --all-targets --no-default-features -- -D warnings
run cargo clippy --all-targets --all-features -- -D warnings

# --- tests -------------------------------------------------------------------------------------
run cargo test
run cargo test --no-default-features

# --- minimum supported Rust version -------------------------------------------------------------
run cargo "+$MSRV" check --all-targets
run cargo "+$MSRV" check --all-targets --no-default-features
run cargo "+$MSRV" test --no-run

# --- documentation ------------------------------------------------------------------------------
run env RUSTDOCFLAGS="-D warnings" cargo doc --no-deps

# --- the Python wrapper crate --------------------------------------------------------------------
# Every gate below selects only the wrapper, because a workspace-wide build would turn on the
# default features of this library, which the wrapper turns off.
run cargo clippy -p biodivine-lib-io-bma-py-sys --all-targets -- -D warnings
run cargo test -p biodivine-lib-io-bma-py-sys
run cargo "+$MSRV" check -p biodivine-lib-io-bma-py-sys --all-targets
run env RUSTDOCFLAGS="-D warnings" cargo doc -p biodivine-lib-io-bma-py-sys --no-deps

printf '\n=== summary\n'
if [ "$failures" -eq 0 ]; then
    printf 'all gates passed\n'
    exit 0
else
    printf '%d gate(s) FAILED\n' "$failures"
    exit 1
fi
