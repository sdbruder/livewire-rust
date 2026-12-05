#!/usr/bin/env bash
# Prepares the isolated database the browser suite runs against. Safe to re-run.
set -euo pipefail

cd "$(dirname "$0")/../tests/fixtures/app"

export DATABASE_URL='sqlite:////tmp/livewire-rust-e2e.sqlite?mode=rwc'
export CACHE_STORE=memory
export SESSION_DRIVER=cookie
export APP_KEY='base64:HPSMrEiUpE2MRDa347tQgThzlb8ncoQkmab+9mmDtIM='

cargo run --quiet -- migrate:fresh --force
cargo run --quiet -- db:seed --force
