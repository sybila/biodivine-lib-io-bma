# Convenience entry points. Everything here is also runnable by hand.
.PHONY: help build test lint docs verify verify-py-sys

help:
	@echo "make build            build the crate"
	@echo "make test             run the test suite"
	@echo "make lint             cargo fmt --check and cargo clippy (warnings denied)"
	@echo "make docs             build rustdoc with warnings denied"
	@echo "make verify           run every gate and print each command with its exit code"
	@echo "make verify-py-sys    run the gates of the Python wrapper crate alone"

build:
	cargo build

test:
	cargo test

lint:
	cargo fmt --check
	cargo clippy --all-targets -- -D warnings

docs:
	env RUSTDOCFLAGS="-D warnings" cargo doc --no-deps

verify:
	scripts/verify.sh

# The wrapper crate's gates.
verify-py-sys:
	cargo clippy -p biodivine-lib-io-bma-py-sys --all-targets -- -D warnings
	cargo test -p biodivine-lib-io-bma-py-sys
	cargo +1.95.0 check -p biodivine-lib-io-bma-py-sys --all-targets
	env RUSTDOCFLAGS="-D warnings" cargo doc -p biodivine-lib-io-bma-py-sys --no-deps
