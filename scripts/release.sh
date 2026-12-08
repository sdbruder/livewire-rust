#!/usr/bin/env bash
# Cut a livewire-rust release: bump, gate, commit, tag, publish, and verify.
#
# Usage: scripts/release.sh <X.Y.Z> [--dry-run] [--skip-checks] [--no-wait] [--no-example]
#                              [--timeout N]
#
# The changelog is editorial input: this script requires a non-empty `## [X.Y.Z]` section in
# CHANGELOG.md and an empty `## [Unreleased]` above it. Write those first.
#
# Releases are grouped: run this when the user asks for one or a batch is complete, not after
# every task.
#
# After the publish and Pages checks, the example lab is redeployed from ../livewire-rust-live
# through ../cax21/scripts/update-livewire.sh, so the live demo runs the released version.
# --no-example skips that step.

source "$(dirname "$0")/lib.sh"

usage() {
    sed -n '2,/^$/p' "$0" | sed 's/^# \{0,1\}//'
}

if [[ "${1:-}" == "-h" || "${1:-}" == "--help" ]]; then usage; exit 0; fi

target="${1:-}"
[[ -n "$target" && "$target" != -* ]] || { usage; exit 2; }
shift || true

skip_checks=0
wait=1
dry_run=0
example=1
timeout="$DEFAULT_TIMEOUT"

while (($#)); do
    case "$1" in
        --dry-run) dry_run=1; shift ;;
        --skip-checks) skip_checks=1; shift ;;
        --no-wait) wait=0; shift ;;
        --no-example) example=0; shift ;;
        --timeout) timeout="$2"; shift 2 ;;
        *) die "unknown option: $1" ;;
    esac
done

[[ "$target" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || die "version must look like 1.2.3"
need gh
need git
need cargo

current="$(version)"
say "release $current -> $target"

section="$(awk -v v="## [$target]" 'index($0, v) == 1 { found = 1; next } /^## \[/ { if (found) exit } found { print }' "$ROOT/CHANGELOG.md")"
[[ -n "$section" ]] || die "CHANGELOG.md has no non-empty '## [$target]' section; write the release notes first"
headline="$(printf '%s\n' "$section" | sed '/^$/d' | head -1)"
[[ -n "$headline" ]] || die "the changelog section needs a headline before its headings"

if ((dry_run)); then
    say "dry run: would bump $current to $target, gate, commit, tag v$target, publish, verify,"
    say "         and redeploy the example lab"
    exit 0
fi

[[ -z "$(git -C "$ROOT" status --porcelain)" ]] || die "working tree is not clean; commit or stash first"

if git -C "$ROOT" rev-parse -q --verify "refs/tags/v$target" >/dev/null; then
    die "tag v$target already exists"
fi

say "bump Cargo.toml"
tmp="$(mktemp)"
awk -v current="$current" -v target="$target" '
    !done && $0 == "version = \"" current "\"" { print "version = \"" target "\""; done = 1; next }
    { print }
' "$ROOT/Cargo.toml" > "$tmp"
mv "$tmp" "$ROOT/Cargo.toml"
grep -q "^version = \"$target\"" "$ROOT/Cargo.toml" || die "the version bump did not land"
cargo metadata --quiet --format-version 1 --manifest-path "$ROOT/Cargo.toml" >/dev/null

say "format check"
cargo fmt --manifest-path "$ROOT/Cargo.toml" --check

if ((skip_checks)); then
    note "checks skipped on request"
else
    say "full gate (scripts/check.sh)"
    "$ROOT/scripts/check.sh"
fi

say "commit, tag, and push"
git -C "$ROOT" add Cargo.toml Cargo.lock CHANGELOG.md
git -C "$ROOT" commit -q -m "Release $target: $headline"
git -C "$ROOT" tag -a "v$target" -m "$target: $headline"
git -C "$ROOT" push -q origin HEAD
git -C "$ROOT" push -q origin "v$target"

say "GitHub release"
notes="/tmp/livewire-rust-$target.md"
printf '%s\n' "$section" > "$notes"
gh release create "v$target" --title "$target" --notes-file "$notes"

sha="$(head_short)"
say "release v$target points at $sha"

if ((wait)); then
    "$ROOT/scripts/watch.sh" publish "$target" --timeout "$timeout"
    say "waiting for the site"
    wait_until "$timeout" "the site at $SITE" site_answers
fi

if ((example)); then
    if [[ -x "$ROOT/scripts/deploy-example.sh" ]]; then
        say "deploy the example lab"
        # The release is already published at this point; a failed lab deploy
        # must not hide that. Retry with the command printed below.
        if ! "$ROOT/scripts/deploy-example.sh"; then
            note "the lab was not redeployed; retry with scripts/deploy-example.sh"
        fi
    else
        note "no scripts/deploy-example.sh; the lab was not redeployed"
    fi
else
    note "example lab not redeployed (--no-example)"
fi

say "done: $CRATES $target"
