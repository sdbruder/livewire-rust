#!/usr/bin/env bash
# Publish the static documentation site (docs/) through GitHub Pages.
#
# Usage: scripts/site.sh [MESSAGE] [--no-wait] [--timeout N]
#   MESSAGE    commit message for changed docs; defaults to "Update the documentation site"
#   --no-wait  push without waiting for the Pages build
#
# Only docs/ is staged. Other working-tree changes are left alone; commit those separately.
# Requires gh, and a cleanly configured origin remote.

source "$(dirname "$0")/lib.sh"

message="Update the documentation site"
wait=1
timeout="$DEFAULT_TIMEOUT"

while (($#)); do
    case "$1" in
        -h|--help)
            sed -n '2,10p' "$0" | sed 's/^# \{0,1\}//'
            exit 0
            ;;
        --no-wait)
            wait=0
            shift
            ;;
        --timeout)
            timeout="$2"
            shift 2
            ;;
        -*)
            die "unknown option: $1"
            ;;
        *)
            message="$1"
            shift
            ;;
    esac
done

need gh
need git

say "checking docs links"
runner=""
for candidate in bun node; do
    if command -v "$candidate" >/dev/null 2>&1; then
        runner="$candidate"
        break
    fi
done
[[ -n "$runner" ]] || die "bun or node is required for scripts/check-docs.js"
"$runner" "$ROOT/scripts/check-docs.js" "$ROOT/docs"

if [[ -n "$(git -C "$ROOT" status --porcelain -- docs)" ]]; then
    say "committing docs"
    git -C "$ROOT" add docs
    git -C "$ROOT" commit -q -m "$message"
else
    note "docs are clean; nothing to commit"
fi

sha="$(head_short)"
if git -C "$ROOT" rev-parse --abbrev-ref '@{u}' >/dev/null 2>&1 \
    && [[ "$(git -C "$ROOT" rev-list --count '@{u}..HEAD')" != "0" ]]; then
    say "pushing $sha"
    git -C "$ROOT" push -q origin HEAD
else
    note "nothing to push; checking what is already live"
fi

if ((wait)); then
    say "waiting for the Pages build"
    wait_until "$timeout" "the Pages build for $sha" pages_build_for "$sha"
    report="$(gh api repos/sdbruder/livewire-rust/pages/builds/latest --jq '.status + " " + .commit[0:7]')"
    say "pages: $report"
    [[ "$report" == built* ]] || die "Pages finished as $report"
fi

code="$(curl -sS -o /tmp/livewire-rust-site.html -w '%{http_code}' "$SITE/index.html?cachebust=$(date +%s)")"
say "live index: $code"
((code == 200)) || die "the live site answered $code"
