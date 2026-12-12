#!/usr/bin/env bash
# Build and deploy the live lab (../livewire-rust-live) to the Coolify Service on cax21.
#
# Usage: scripts/deploy-example.sh [--no-build] [--no-deploy] [--check]
#
# Env overrides:
#   APP_DIR      application checkout     (default: ../livewire-rust-live)
#   CAX21_REPO   migration repository     (default: ../cax21)
#   URL          public URL to probe      (default: https://livewire-rust-example.bruder.com.br)
#
# The lab runs as the `livewire` Service on cax21.bruder.com.br (5.222.50.246).
# Its packaging, image build and Coolify deploy live in the migration repository,
# next to the image that runs it: ../cax21/scripts/update-livewire.sh.
#
# The application reads its views and component modules from disk, not from the
# binary, so that script syncs resources/ and database/ on every run: a
# binary-only deploy leaves the previous markup live.

source "$(dirname "$0")/lib.sh"

app="${APP_DIR:-$ROOT/../livewire-rust-live}"
cax21="${CAX21_REPO:-$ROOT/../cax21}"
update="$cax21/scripts/update-livewire.sh"

args=()
while (($#)); do
    case "$1" in
        --no-build|--no-deploy|--check) args+=("$1"); shift ;;
        -h|--help)
            sed -n '2,18p' "$0" | sed 's/^# \{0,1\}//'
            exit 0
            ;;
        *) die "unknown option: $1" ;;
    esac
done

[[ -f "$app/Cargo.toml" ]] || die "no application at $app"
[[ -x "$update" ]] || die "no deployment script at $update (set CAX21_REPO)"

note "delegating to $update"
# An empty array under `set -u` is an error in bash before 4.4, which is macOS's /bin/bash.
APP_DIR="$app" URL="${URL:-$EXAMPLE}" exec "$update" ${args[@]+"${args[@]}"}
