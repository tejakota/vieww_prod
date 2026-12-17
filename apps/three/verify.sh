#!/usr/bin/env bash
# The gate: formatting, lints, and every test, headless.
set -euo pipefail
cd "$(dirname "$0")"

command -v cargo >/dev/null || { echo "error: cargo is required" >&2; exit 127; }

cargo fmt --all -- --check
cargo clippy --release --workspace --all-targets -- -D warnings
cargo test --release --workspace
# Every screen of the app, rendered from a seeded demo store.
store="$(mktemp -d)"
cargo run --release -q -p three-cli -- seed "$store/store"
cargo run --release -q -p three-app -- "$store/store" --snapshot "$store/screens"
echo "screens in $store/screens"
