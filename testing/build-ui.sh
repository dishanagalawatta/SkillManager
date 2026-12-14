#!/usr/bin/env bash
# =============================================================================
# Lane 04a gate: build sm-ui inside the Ubuntu 24.04 container.
#
#   bash testing/build-ui.sh        # from the repository root
#
# Runs, inside ghcr-free local Docker image built from testing/Dockerfile.ui:
#   1. docker build (cached after the first run)
#   2. cargo fmt --check -p sm-ui          (fast, no GTK needed)
#   3. cargo test -p sm-ui                 (the compile + unit-test gate)
#   4. cargo clippy -p sm-ui --all-targets -- -D warnings   (lane 04b+)
#
# Why `cargo test` and not `cargo check` underneath a display: every test in
# sm-ui is a *pure* logic test (theme CSS generation, page destinations,
# synthetic-row generation). None of them call gtk::init() or create a
# widget, so the test binaries link against GTK (proving the bindings
# compile against the 24.04 headers) but never open a display. No Xvfb,
# no Wayland compositor, and nothing touches the host desktop session.
# Live GUI verification is deliberately NOT done here — the orchestrator
# runs the real app on the host and screenshots each view (AGENTS.md rule 6
# successor for the Rust UI). Stdout/stderr of the container run are passed
# through verbatim; this script adds a final PASS/FAIL line and preserves
# the cargo exit code.
#
# Volumes: the workspace is bind-mounted at /work (Cargo.lock updates ride
# back to the host, which the integrator expects). The cargo *registry* and
# *target dir* live in named volumes so reruns are incremental and no
# root-owned build artifacts appear in the checkout.
# =============================================================================
set -uo pipefail

IMAGE="skillmanager-ui:ubuntu24.04"
REGISTRY_VOLUME="skillmanager-ui-cargo-registry"
TARGET_VOLUME="skillmanager-ui-target"

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

fail() {
    echo ""
    echo "FAIL: $1"
    echo "FAIL: sm-ui did not build/test cleanly in the Ubuntu 24.04 container (see log above)."
    exit "${2:-1}"
}

command -v docker >/dev/null 2>&1 || fail "docker is not on PATH" 127

echo "==> [1/4] Building container image $IMAGE (cached)"
if ! docker build -f testing/Dockerfile.ui -t "$IMAGE" testing; then
    fail "docker build failed" "$?"
fi

echo "==> [2/4] cargo fmt --check -p sm-ui"
docker run --rm \
    -v "$ROOT:/work" \
    -v "$REGISTRY_VOLUME:/root/.cargo/registry" \
    -v "$TARGET_VOLUME:/work/target" \
    -w /work \
    "$IMAGE" \
    cargo fmt -p sm-ui -- --check
fmt_status=$?
if [ "$fmt_status" -ne 0 ]; then
    fail "cargo fmt --check failed (exit $fmt_status)" "$fmt_status"
fi

echo "==> [3/4] cargo test -p sm-ui"
docker run --rm \
    -v "$ROOT:/work" \
    -v "$REGISTRY_VOLUME:/root/.cargo/registry" \
    -v "$TARGET_VOLUME:/work/target" \
    -w /work \
    "$IMAGE" \
    cargo test -p sm-ui
test_status=$?
if [ "$test_status" -ne 0 ]; then
    fail "cargo test -p sm-ui failed (exit $test_status)" "$test_status"
fi

echo "==> [4/4] cargo clippy -p sm-ui --all-targets -- -D warnings"
docker run --rm \
    -v "$ROOT:/work" \
    -v "$REGISTRY_VOLUME:/root/.cargo/registry" \
    -v "$TARGET_VOLUME:/work/target" \
    -w /work \
    "$IMAGE" \
    cargo clippy -p sm-ui --all-targets -- -D warnings
clippy_status=$?
if [ "$clippy_status" -ne 0 ]; then
    fail "cargo clippy -p sm-ui failed (exit $clippy_status)" "$clippy_status"
fi

echo ""
echo "PASS: sm-ui compiles and its (headless, pure-logic) tests pass in $IMAGE"
echo "PASS: runtime/GUI behaviour is unverified by design — orchestrator screenshots each view on the host."
exit 0
