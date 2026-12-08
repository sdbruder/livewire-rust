#!/usr/bin/env bash
# Helpers shared by the repository's maintenance scripts. Source this file; do not run it.

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DEFAULT_TIMEOUT="${LW_WAIT_TIMEOUT:-900}"
CRATES="livewire-rust"
SITE="https://livewirerust.com"
EXAMPLE="https://example.livewirerust.com"
COOLIFY_APP="t9atjbiqgugmsjt7rylaannk"

say() {
    printf '== %s\n' "$*"
}

note() {
    printf '   %s\n' "$*"
}

die() {
    printf 'error: %s\n' "$*" >&2
    exit 1
}

need() {
    command -v "$1" >/dev/null 2>&1 || die "missing required command: $1"
}

version() {
    sed -n 's/^version = "\(.*\)"/\1/p' "$ROOT/Cargo.toml" | head -1
}

head_short() {
    git -C "$ROOT" rev-parse --short HEAD
}

# wait_until <seconds> <description> <command...>
wait_until() {
    local timeout="$1" description="$2"
    shift 2
    local deadline=$((SECONDS + timeout))

    until "$@"; do
        if ((SECONDS >= deadline)); then
            die "timed out after ${timeout}s waiting for ${description}"
        fi
        sleep 10
    done
}

# gh_run_field <workflow file> <field> [limit]
gh_run_field() {
    local workflow="$1" field="$2" limit="${3:-1}"
    gh run list -w "$workflow" -L "$limit" --json "$field" -q ".[0].$field"
}

# latest_run_matches <workflow> <prefix>
latest_run_head() {
    local workflow="$1" prefix="$2"
    local sha
    sha="$(gh_run_field "$workflow" headSha)"
    [[ "$sha" == "$prefix"* ]]
}

run_completed() {
    local workflow="$1"
    [[ "$(gh_run_field "$workflow" status)" == "completed" ]]
}

# site_answers
# True when the Coolify site answers the current index with 200.
site_answers() {
    local code
    code="$(curl -sS -o /dev/null -w '%{http_code}' "$SITE/index.html?cachebust=$(date +%s)")"
    [[ "$code" == "200" ]]
}

# deployment_ok
# True when the newest Coolify deployment for the app has finished; fails on a failed one.
# The old site keeps answering while a deployment runs, so the probe must wait for this.
deployment_ok() {
    local status
    status="$(coolify app deployments list "$COOLIFY_APP" --format json 2>/dev/null | jq -r '.[0].status // empty')"
    case "$status" in
        finished) return 0 ;;
        failed) die "the Coolify deployment failed" ;;
        *) return 1 ;;
    esac
}
