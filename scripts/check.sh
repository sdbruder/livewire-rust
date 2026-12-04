#!/usr/bin/env bash
# Every gate this crate promises, in the order that fails fastest. Run from anywhere in the repo.
set -euo pipefail

cd "$(dirname "$0")/.."

echo "== format =="
cargo fmt --check

echo "== features =="
cargo check --no-default-features
cargo check --features database-sqlite

echo "== lint =="
cargo clippy --workspace --all-targets --all-features -- -D warnings

echo "== docs =="
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --all-features

echo "== tests =="
cargo test --workspace --all-features

if command -v npm >/dev/null 2>&1 && [ -d node_modules ]; then
    echo "== browser runtime =="
    npm run test:run
else
    echo "== browser runtime skipped: no node_modules =="
fi
