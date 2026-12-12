#!/usr/bin/env bash
# Watch the recurring remote state of this repository.
#
# Usage: scripts/watch.sh <mode> [argument] [--timeout N] [--sha SHA]
#   status            print versions, latest runs, and live URLs (no waiting)
#   ci                wait for the latest ci run (optionally for --sha) and report its conclusion
#   pages             wait for the live docs site and report it
#   publish [VERSION] wait for the release workflow for vVERSION (default: the manifest version)
#   crates [VERSION]  wait until crates.io publishes VERSION (default: the manifest version)
#   all               wait for ci and the live site on HEAD, then print status
#
# Exit status is non-zero when the watched run failed or the timeout elapsed.
# Timeout defaults to LW_WAIT_TIMEOUT, 900 seconds.

source "$(dirname "$0")/lib.sh"

usage() {
    sed -n '2,16p' "$0" | sed 's/^# \{0,1\}//'
}

mode="${1:-}"
[[ -n "$mode" ]] || { usage; exit 2; }
shift || true

want_version=""
timeout="$DEFAULT_TIMEOUT"
sha=""

while (($#)); do
    case "$1" in
        --timeout)
            timeout="$2"
            shift 2
            ;;
        --sha)
            sha="$2"
            shift 2
            ;;
        -*)
            die "unknown option: $1"
            ;;
        *)
            want_version="$1"
            shift
            ;;
    esac
done

sha_prefix() {
    [[ -z "$sha" ]] || git -C "$ROOT" rev-parse --short "$sha"
}

crates_version() {
    curl -fsS -A "livewire-rust-watch" "https://crates.io/api/v1/crates/$CRATES" \
        | sed -n 's/.*"max_version":"\([^"]*\)".*/\1/p'
}

http_code() {
    curl -sS -o /dev/null -w '%{http_code}' "$1"
}

status() {
    say "repository $(head_short) on $(git -C "$ROOT" branch --show-current), manifest $(version)"
    if command -v gh >/dev/null 2>&1; then
        note "ci      $(gh run list -w ci.yml -L 1 --json status,conclusion,headSha -q '.[0] | "\(.status) \(.conclusion // "-") \(.headSha[0:7])"')"
        note "pages   $(gh api repos/sdbruder/livewire-rust/pages/builds/latest --jq '.status + " " + .commit[0:7]' 2>/dev/null || echo unknown)"
        note "publish $(gh run list -w publish.yml -L 1 --json headBranch,status,conclusion -q '.[0] | "\(.headBranch) \(.status) \(.conclusion // "-")"')"
    else
        note "gh is not installed; remote state skipped"
    fi
    note "crates  $(crates_version 2>/dev/null || echo unknown)"
    note "site    $(http_code "$SITE/") $(http_code "$SITE/index.html")"
    note "example $(http_code "$EXAMPLE/livewire/lab")"
}

wait_ci() {
    local prefix="${1:-}"
    if [[ -n "$prefix" ]]; then
        wait_until "$timeout" "a ci run for $prefix" latest_run_head ci.yml "$prefix"
    fi
    wait_until "$timeout" "ci to complete" run_completed ci.yml

    local report conclusion
    report="$(gh run list -w ci.yml -L 1 --json status,conclusion,headSha -q '.[0] | "\(.conclusion) \(.headSha[0:7])"')"
    say "ci: $report"
    conclusion="${report%% *}"
    [[ "$conclusion" == "success" ]] || die "ci finished as $conclusion"
}

wait_pages() {
    local prefix="${1:-}" report
    # The docs site deploys through the Coolify app when docs/ changes, not through GitHub
    # Pages, so wait for that deployment and then for the live index. Coolify does not expose
    # the deployed commit through this path, so --sha can only label the wait, not verify it.
    wait_until "$timeout" "the Coolify deployment${prefix:+ for $prefix}" deployment_ok
    wait_until "$timeout" "the site at $SITE" site_answers

    report="$(http_code "$SITE/index.html")"
    say "site: $report"
    [[ "$report" == "200" ]] || die "the site answered $report"
}

wait_publish() {
    local tag="v${want_version:-$(version)}" report conclusion
    wait_until "$timeout" "a publish run for $tag" publish_head_matches "$tag"
    wait_until "$timeout" "publish to complete" run_completed publish.yml

    report="$(gh run list -w publish.yml -L 1 --json headBranch,status,conclusion -q '.[0] | "\(.headBranch) \(.conclusion)"')"
    say "publish: $report"
    conclusion="${report##* }"
    [[ "$conclusion" == "success" ]] || die "publish finished as $conclusion"
}

publish_head_matches() {
    [[ "$(gh_run_field publish.yml headBranch)" == "$1" ]]
}

wait_crates() {
    local want="${want_version:-$(version)}"
    crates_ok() {
        [[ "$(crates_version 2>/dev/null)" == "$want" ]]
    }
    wait_until "$timeout" "crates.io $CRATES $want" crates_ok
    say "crates.io: $CRATES $want"
}

case "$mode" in
    status) ;;
    ci) ;;
    pages) ;;
    publish) ;;
    crates) ;;
    all) ;;
    -h|--help|help) usage; exit 0 ;;
    *) usage; exit 2 ;;
esac

case "$mode" in
    status) status ;;
    ci) wait_ci "$(sha_prefix)" ;;
    pages) wait_pages "$(sha_prefix)" ;;
    publish) wait_publish; wait_crates ;;
    crates) wait_crates ;;
    all)
        wait_ci "$(sha_prefix)"
        wait_pages "$(sha_prefix)"
        status
        ;;
esac
