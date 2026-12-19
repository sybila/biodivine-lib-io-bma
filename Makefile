# Convenience entry points. Everything here is also runnable by hand.
.PHONY: help build test lint docs verify

help:
	@echo "make build            build the crate (default features)"
	@echo "make test             run the test suite (default and no-default features)"
	@echo "make lint             cargo fmt --check and cargo clippy (warnings denied)"
	@echo "make docs             build rustdoc with warnings denied"
	@echo "make verify           run every gate and print each command with its exit code"

build:
	cargo build

test:
	cargo test
	cargo test --no-default-features

lint:
	cargo fmt --check
	cargo clippy --all-targets -- -D warnings
	cargo clippy --all-targets --no-default-features -- -D warnings
	cargo clippy --all-targets --all-features -- -D warnings

docs:
	env RUSTDOCFLAGS="-D warnings" cargo doc --no-deps

verify:
	scripts/verify.sh