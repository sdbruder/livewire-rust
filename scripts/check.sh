#!/usr/bin/env bash
# Every gate this crate promises, in the order that fails fastest. Run from anywhere in the repo.
set -euo pipefail

cd "$(dirname "$0")/.."

echo "== scripts =="
for script in scripts/*.sh; do
    bash -n "$script"
done

if command -v node >/dev/null 2>&1; then
    node scripts/check-docs.js docs
else
    echo "docs link check skipped: no node"
fi

echo "== sitemap =="
python3 scripts/sitemap.py --check

if command -v uv >/dev/null 2>&1; then
    echo "== docs markdown =="
    uv run --with markdownify --with beautifulsoup4 python scripts/docs-md.py --check
else
    echo "docs Markdown drift check skipped: no uv"
fi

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

    if [ -x node_modules/.bin/playwright ]; then
        echo "== browser suite =="
        scripts/e2e-db.sh >/dev/null
        npx playwright test
    fi
else
    echo "== browser runtime skipped: no node_modules =="
fi
