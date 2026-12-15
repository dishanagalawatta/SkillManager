#!/usr/bin/env bash
# Regenerate the hicolor PNG set from icons/app-icon.svg.
#
# Requires librsvg2-bin (rsvg-convert). Inside the plain
# ubuntu:24.04 container:
#   docker run --rm -v "$PWD:/work" -w /work ubuntu:24.04 bash -c \
#     'apt-get update && apt-get install -y librsvg2-bin && \
#      bash packaging/linux/render-icons.sh'
set -euo pipefail

if ! command -v rsvg-convert >/dev/null 2>&1; then
    echo "error: rsvg-convert not found — install librsvg2-bin" >&2
    echo "  apt-get install -y librsvg2-bin" >&2
    exit 1
fi

cd "$(dirname "$0")"
SRC="icons/app-icon.svg"

for size in 16 24 32 48 64 128 256 512; do
    out="icons/hicolor/${size}x${size}/apps/app.skillmanager.SkillManager.png"
    mkdir -p "$(dirname "$out")"
    rsvg-convert -w "$size" -h "$size" "$SRC" -o "$out"
    echo "rendered $out"
done
