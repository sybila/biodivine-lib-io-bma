#!/usr/bin/env bash
#
# Fails when the dependency graph of the Python wrapper crate contains `biodivine-lib-param-bn`,
# either as a package or through a feature. It also fails when the graph cannot be computed.
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/.."

for edges in normal,build,dev features; do
    # A separate assignment, so that a failure of `cargo tree` ends the script.
    tree="$(cargo tree -p biodivine-lib-io-bma-py-sys -e "$edges")"
    # Without this line, the output is not the graph this script is meant to check.
    grep -q '^biodivine-lib-io-bma-py-sys ' <<<"$tree"
    if grep 'param-bn' <<<"$tree"; then
        echo "the graph of biodivine-lib-io-bma-py-sys contains param-bn (edges: $edges)" >&2
        exit 1
    fi
done
