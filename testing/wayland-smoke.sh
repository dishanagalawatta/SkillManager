#!/usr/bin/env bash
# Wayland (sway headless, in-container) smoke test for the GUI build.
#
# - Builds the GUI binary in the 24.04 container (cached toolchain/target).
# - Seeds a throwaway HOME with a project + two skills in the SQLite store.
# - Runs sway with the headless backend; the app talks real Wayland
#   (GDK_BACKEND=wayland, no X11/Xvfb involved) and never touches the host.
# - Verifies wl-copy/wl-paste against sway's data-control protocol.
# - Screenshots via grim after launch and after keyboard focus sequences
#   (wtype virtual-keyboard), written to testing/smoke-wayland-*.png.
#
# Usage: bash testing/wayland-smoke.sh
set -euo pipefail

cd "$(dirname "$0")/.."
IMAGE="skillmanager-wayland:ubuntu24.04"

echo "==> [1/3] Building Wayland smoke image (base: skillmanager-ui:ubuntu24.04)"
docker build -f testing/Dockerfile.wayland -t "$IMAGE" testing

echo "==> [2/3] Building GUI binary + running smoke inside container"
docker run --rm \
  -v "$PWD:/work" \
  -v skillmanager-ui-cargo-registry:/root/.cargo/registry \
  -v skillmanager-ui-target:/work/target \
  -w /work "$IMAGE" bash testing/wayland-smoke-inner.sh

echo "==> [3/3] Screenshots:"
ls -la testing/smoke-wayland-*.png
echo "PASS: Wayland smoke completed (inspect screenshots + log above)."
