#!/usr/bin/env bash
# Build and deploy the live lab (../laravel-rust) to host.bruder.com.br.
#
# Usage: scripts/deploy-example.sh [--no-build]
#
# Env overrides:
#   APP_DIR      application checkout          (default: ../laravel-rust)
#   HOST         ssh alias                     (default: host.bruder.com.br)
#   REMOTE_DIR   deployment directory          (default: /var/www/livewire-rust-example)
#   URL          public URL to probe           (default: https://livewire-rust-example.bruder.com.br)
#
# The application reads its views and component modules from REMOTE_DIR, not from the binary, so
# this always syncs resources/views. A binary-only deploy leaves the previous markup live.
#
# The musl build is slow; run this under ~/.omp/agent/bin/zj-run.sh when using omp.

source "$(dirname "$0")/lib.sh"

build=1
while (($#)); do
    case "$1" in
        --no-build) build=0; shift ;;
        -h|--help)
            sed -n '2,18p' "$0" | sed 's/^# \{0,1\}//'
            exit 0
            ;;
        *) die "unknown option: $1" ;;
    esac
done

app="${APP_DIR:-$ROOT/../laravel-rust}"
host="${HOST:-host.bruder.com.br}"
remote="${REMOTE_DIR:-/var/www/livewire-rust-example}"
url="${URL:-$EXAMPLE}"
target="aarch64-unknown-linux-musl"

[[ -f "$app/Cargo.toml" ]] || die "no application at $app"

if grep -q 'livewire-rust = { path' "$app/Cargo.toml"; then
    note "warning: $app uses a path dependency; deploy that working tree deliberately"
fi
note "app $app -> $host:$remote"

if ((build)); then
    need cargo
    need jq
    say "cross-build $target"
    (cd "$app" && cargo zigbuild --release --target "$target")
fi

bin_name="$(cargo metadata --quiet --no-deps --format-version 1 --manifest-path "$app/Cargo.toml" \
    | jq -r '.packages[0].targets[] | select(.kind[] == "bin") | .name' | head -1)"
[[ -n "$bin_name" ]] || die "no binary target in $app/Cargo.toml"
binary="$app/target/$target/release/$bin_name"
[[ -f "$binary" ]] || die "no built binary at $binary"

# The systemd unit starts `bin/app`; install the package's binary under that stable name so a
# package rename does not require a unit change.
say "sync binary and runtime views"
rsync -a "$binary" "$host:$remote/bin/app"
rsync -a --delete "$app/resources/views/" "$host:$remote/resources/views/"

say "restart the service"
ssh "$host" "sudo -n systemctl restart livewire-rust-example && systemctl is-active livewire-rust-example"

say "probe $url/livewire/lab"
code="$(curl -sS -o /dev/null -w '%{http_code}' "$url/livewire/lab?cachebust=$(date +%s)")"
say "live lab: $code"
((code == 200)) || die "the live lab answered $code"
