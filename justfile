# List repository recipes (default).
[default]
help:
    just --list

# Run the development CLI; pass arguments directly, or omit them for CLI help.
[positional-arguments]
run *args:
    cargo run --locked -- "$@"

# Regenerate both configuration schemas from the current Rust model.
schema:
    just run schema --output assets/polyfw.schema.json
    just run schema --local --output assets/polyfw.local.schema.json

# Check formatting, Clippy and tests.
check:
    cargo fmt --check
    cargo clippy --locked --all-targets -- -D warnings
    cargo test --locked
    cargo test --locked --no-default-features --test library

# Measure coverage with the default-feature test suite and export HTML and LCOV.
coverage:
    cargo llvm-cov --locked --no-rustc-wrapper --remap-path-prefix --html --output-dir coverage
    cargo llvm-cov report --remap-path-prefix --lcov --output-path coverage/lcov.info

# Run library unit tests, API integration tests and doctests with default features disabled.
test-lib:
    cargo test --locked --no-default-features --lib --test library
    cargo test --locked --no-default-features --doc

# Run binary unit tests and CLI integration tests.
test-cli:
    cargo test --locked --bin plfw --test standalone --test project_root --test platforms

# Run the demo project tests with optional test harness arguments.
[positional-arguments]
test-demos *args:
    cargo test --locked --test demos -- "$@"

# Format Rust sources and apply Clippy fixes; review the resulting diff.
fix:
    cargo fmt
    cargo clippy --locked --all-targets --fix --allow-dirty --allow-staged

# Clean build artifacts, coverage reports and demo outputs.
clean:
    cargo clean
    rm -rf coverage
    rm -rf dist
    rm -rf demos/*/target
    rm -rf demos/*/.polyfw-state
