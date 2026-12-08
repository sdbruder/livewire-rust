#!/usr/bin/env bash
# Renders the demo video: records the live lab, then adds the title and end cards.
#
#   scripts/demo-video.sh
#
# Needs node with Playwright and ffmpeg. The result is artifacts/livewire-rust-demo.mp4.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

raw="$(node scripts/demo-video.mjs | tail -1)"
[[ -f "$raw" ]] || { echo "no recording at $raw" >&2; exit 1; }

mkdir -p artifacts

card() {
    local out="$1" seconds="$2" title="$3" subtitle="$4"
    ffmpeg -y -loglevel error -f lavfi -i "color=c=0x0a0c10:s=1280x720:d=$seconds" \
        -vf "drawtext=text='$title':fontcolor=0xffffff:fontsize=64:x=(w-text_w)/2:y=(h-text_h)/2-40,drawtext=text='$subtitle':fontcolor=0x9aa4b2:fontsize=28:x=(w-text_w)/2:y=(h-text_h)/2+50" \
        -c:v libx264 -pix_fmt yuv420p "$out"
}

card artifacts/title.mp4 3 "livewire-rust" "Reactive components. Written in Rust."
card artifacts/end.mp4 4 "livewirerust.com" "live examples: live.livewirerust.com"

ffmpeg -y -loglevel error -i artifacts/title.mp4 -i "$raw" -i artifacts/end.mp4 \
    -filter_complex "[1:v]scale=1280:720,setsar=1,fps=30[v];[0:v][v][2:v]concat=n=3:v=1:a=0[out]" \
    -map "[out]" -c:v libx264 -pix_fmt yuv420p -crf 20 -movflags +faststart \
    artifacts/livewire-rust-demo.mp4

echo "artifacts/livewire-rust-demo.mp4"
