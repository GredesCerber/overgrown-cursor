#!/usr/bin/env bash
# The full run. On Linux the Windows host (src/win) is compiled out.
set -euo pipefail
cd "$(dirname "$0")/.."
cargo fmt --all -- --check
cargo clippy --locked -j 2 --all-targets -- -D warnings
cargo test --locked -j 2
cargo build --locked -j 2 --release
if cargo deny --version >/dev/null 2>&1; then
    cargo deny check
else
    echo "cargo-deny is not installed: licences and advisories were not checked"
fi
