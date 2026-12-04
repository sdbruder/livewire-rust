#!/usr/bin/env bash
# Prepares the isolated database the browser suite runs against. Safe to re-run.
set -euo pipefail

cd "$(dirname "$0")/.."

export DATABASE_URL='sqlite:////tmp/livewire-rust-e2e.sqlite?mode=rwc'
export CACHE_STORE=memory
export SESSION_DRIVER=cookie

cd ../laravel-rust
~/.laravel/bin/laravel migrate:fresh --force
~/.laravel/bin/laravel db:seed
