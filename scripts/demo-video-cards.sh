#!/usr/bin/env bash
# Renders the announcement video: six 1080x1080 cards in the style of a product motion piece.
#
#   scripts/demo-video-cards.sh
#
# Needs ImageMagick and ffmpeg. The result is artifacts/livewire-rust-announce.mp4.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

out=artifacts/cards
mkdir -p "$out"

font="/System/Library/Fonts/HelveticaNeue.ttc"
mono="/System/Library/Fonts/Menlo.ttc"
bg="#0a0c10"
fg="#e9edf3"
muted="#9aa4b2"
accent="#7c3aed"

card() {
    local file="$1"
    shift
    magick -size 1080x1080 "xc:$bg" "$@" "$out/$file"
}

chapter() {
    local label="$1"
    magick -size 1080x1080 "xc:$bg" -font "$mono" -pointsize 28 -fill "$accent" -annotate +80+140 "$label" miff:-
}

# 01: the title.
magick -size 1080x1080 "xc:$bg" \
    -font "$mono" -pointsize 28 -fill "$accent" -annotate +80+140 'LIVEWIRE FOR RUST' \
    -font "$font" -pointsize 132 -fill "$fg" -annotate +80+470 'livewire·rust' \
    -pointsize 44 -fill "$muted" -annotate +80+540 '0.1.14' \
    -pointsize 58 -fill "$fg" -annotate +80+720 'Reactive components.' \
    -annotate +80+795 'Written in Rust.' \
    "$out/title.png"

# 02: the protocol.
magick -size 1080x1080 "xc:$bg" \
    -font "$mono" -pointsize 28 -fill "$accent" -annotate +80+140 '01 / THE PROTOCOL' \
    -font "$font" -pointsize 74 -fill "$fg" -annotate +80+400 'The Livewire 4 protocol,' \
    -annotate +80+490 'implemented in Rust.' \
    -fill "$muted" -pointsize 34 -annotate +80+620 'One snapshot. One update endpoint.' \
    -annotate +80+668 'The vendored browser client, unchanged.' \
    "$out/protocol.png"

# 03: the components.
magick -size 1080x1080 "xc:$bg" \
    -font "$mono" -pointsize 28 -fill "$accent" -annotate +80+140 '02 / COMPONENTS' \
    -font "$font" -pointsize 74 -fill "$fg" -annotate +80+400 'Typed components.' \
    -annotate +80+490 'Jinja views.' \
    -fill "$muted" -pointsize 34 -annotate +80+620 'A Rust struct is the state on the wire.' \
    -annotate +80+668 'Its public methods are the actions.' \
    "$out/components.png"

# 04: the async.
magick -size 1080x1080 "xc:$bg" \
    -font "$mono" -pointsize 28 -fill "$accent" -annotate +80+140 '03 / ASYNC' \
    -font "$font" -pointsize 74 -fill "$fg" -annotate +80+400 'Async actions are awaited' \
    -annotate +80+490 'before the render.' \
    -fill "$muted" -pointsize 34 -annotate +80+620 'A query, a job, a stream: the template' \
    -annotate +80+668 'never reads half-finished state.' \
    "$out/async.png"

# 05: the docs for agents.
magick -size 1080x1080 "xc:$bg" \
    -font "$mono" -pointsize 28 -fill "$accent" -annotate +80+140 '04 / DOCS FOR AGENTS' \
    -font "$font" -pointsize 74 -fill "$fg" -annotate +80+400 'The guide ships' \
    -annotate +80+490 'in the crate.' \
    -fill "$muted" -pointsize 34 -annotate +80+620 'Version-matched Markdown, plus livewire:ai,' \
    -annotate +80+668 'which writes the skill and AGENTS.md.' \
    "$out/agents.png"

# 06: the live lab.
magick -size 1080x1080 "xc:$bg" \
    -font "$mono" -pointsize 28 -fill "$accent" -annotate +80+140 '05 / LIVE' \
    -font "$font" -pointsize 74 -fill "$fg" -annotate +80+400 'Real examples,' \
    -annotate +80+490 'running live.' \
    -fill "$muted" -pointsize 34 -annotate +80+620 'live.livewirerust.com' \
    -annotate +80+668 'livewirerust.com' \
    "$out/live.png"

ffmpeg -y -loglevel error \
    -loop 1 -t 5 -i "$out/title.png" \
    -loop 1 -t 5 -i "$out/protocol.png" \
    -loop 1 -t 5 -i "$out/components.png" \
    -loop 1 -t 5 -i "$out/async.png" \
    -loop 1 -t 5 -i "$out/agents.png" \
    -loop 1 -t 5 -i "$out/live.png" \
    -filter_complex "\
[0:v][1:v]xfade=transition=fade:duration=0.5:offset=4.5[v1];\
[v1][2:v]xfade=transition=fade:duration=0.5:offset=9.0[v2];\
[v2][3:v]xfade=transition=fade:duration=0.5:offset=13.5[v3];\
[v3][4:v]xfade=transition=fade:duration=0.5:offset=18.0[v4];\
[v4][5:v]xfade=transition=fade:duration=0.5:offset=22.5[v5]" \
    -map "[v5]" -r 30 -c:v libx264 -pix_fmt yuv420p -crf 20 -movflags +faststart \
    artifacts/livewire-rust-announce.mp4

echo "artifacts/livewire-rust-announce.mp4"
