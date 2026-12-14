#!/usr/bin/env bash
# =============================================================================
# Lane 05b gate: build the Ubuntu 24.04 .deb (and, best-effort, AppImage).
#
#   bash testing/build-package.sh        # from the repository root
#
# Flow:
#   1. docker build testing/Dockerfile.package (image skillmanager-package)
#   2. inside the container:
#      a. `cargo deb -p skill-manager` — cargo-deb reads
#         [package.metadata.deb] from crates/sm-app/Cargo.toml, whose
#         `features = ["gui"]` key makes cargo-deb build the GTK binary
#         itself (no default-feature flip, no --no-build prebuild).
#      b. desktop-file-validate on the .desktop entry.
#      c. ldd gate: extract the built .deb and require libgtk-4 +
#         libadwaita in the packaged binary's library list. This is what
#         stops a non-GUI (headless) binary ever shipping in the .deb.
#      d. AppImage attempt via linuxdeploy + gtk plugin (timeboxed,
#         non-fatal: prints "APPIMAGE: SKIPPED <reason>" on any failure).
#   3. host-side verification: dpkg-deb --info, dpkg-deb -c (first 30
#      lines), sha256sum of the .deb in dist/rust/.
#
# Exit code: non-zero if the image build, .deb build, validation, or the
# ldd gate fails. AppImage failure alone does NOT fail the script.
# Re-running is incremental: cargo registry/target are named volumes.
# =============================================================================
set -uo pipefail

IMAGE="skillmanager-package:ubuntu24.04"
REGISTRY_VOLUME="skillmanager-package-cargo-registry"
TARGET_VOLUME="skillmanager-package-target"

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

in_container() {
    cd /work || return 1
    mkdir -p dist/rust

    echo "==> cargo deb -p skill-manager (features=gui from Cargo.toml metadata)"
    cargo deb -p skill-manager
    deb_status=$?
    if [ "$deb_status" -ne 0 ]; then
        echo "FAIL: cargo deb failed (exit $deb_status)"
        return "$deb_status"
    fi

    deb_src="$(ls -t target/debian/*.deb 2>/dev/null | head -n 1)"
    if [ -z "$deb_src" ] || [ ! -f "$deb_src" ]; then
        echo "FAIL: cargo deb reported success but no .deb found under target/debian/"
        return 1
    fi
    cp "$deb_src" dist/rust/
    chmod 644 dist/rust/*.deb
    echo "Built: dist/rust/$(basename "$deb_src")"

    echo "==> desktop-file-validate packaging/linux/skill-manager.desktop"
    if command -v desktop-file-validate >/dev/null 2>&1; then
        desktop-file-validate packaging/linux/skill-manager.desktop
        validate_status=$?
        if [ "$validate_status" -ne 0 ]; then
            echo "FAIL: desktop-file-validate failed (exit $validate_status)"
            return "$validate_status"
        fi
    else
        echo "WARN: desktop-file-validate not available in container; skipping (host fallback in README)"
    fi

    echo "==> ldd gate on packaged binary (must link libgtk-4 + libadwaita)"
    rm -rf /tmp/debtest
    mkdir -p /tmp/debtest
    dpkg-deb -x "dist/rust/$(basename "$deb_src")" /tmp/debtest || return 1
    packaged_bin=/tmp/debtest/usr/bin/skill-manager
    if [ ! -x "$packaged_bin" ]; then
        echo "FAIL: packaged binary missing at $packaged_bin"
        dpkg-deb -c "dist/rust/$(basename "$deb_src")"
        return 1
    fi
    ldd "$packaged_bin" | tee /tmp/packaged-ldd.txt
    if ! grep -q 'libgtk-4\.so' /tmp/packaged-ldd.txt; then
        echo "FAIL: packaged binary does NOT link libgtk-4 — the non-GUI binary would have shipped. Aborting."
        return 1
    fi
    if ! grep -q 'libadwaita-1\.so' /tmp/packaged-ldd.txt; then
        echo "FAIL: packaged binary does NOT link libadwaita-1. Aborting."
        return 1
    fi
    echo "PASS: packaged binary links libgtk-4 and libadwaita-1"

    attempt_appimage
    return 0
}

attempt_appimage() {
    local log=/tmp/appimage.log
    : > "$log"
    echo "==> AppImage attempt (best-effort; failure here does not fail the .deb gate)"

    if [ ! -x /opt/linuxdeploy/linuxdeploy-x86_64.AppImage ]; then
        echo "APPIMAGE: SKIPPED (linuxdeploy AppImage not present in container — see Dockerfile.package download step)"
        return 0
    fi
    if [ ! -x /opt/linuxdeploy/linuxdeploy-plugin-gtk.sh ]; then
        echo "APPIMAGE: SKIPPED (linuxdeploy-plugin-gtk.sh not present in container)"
        return 0
    fi

    # Extract the linuxdeploy AppImage (no FUSE needed with
    # --appimage-extract). The gtk plugin is a shell script; expose both
    # on PATH under the names linuxdeploy expects for --plugin gtk.
    rm -rf /tmp/ld-x /tmp/ld-bin
    mkdir -p /tmp/ld-x /tmp/ld-bin
    (cd /tmp/ld-x && /opt/linuxdeploy/linuxdeploy-x86_64.AppImage --appimage-extract >>"$log" 2>&1) \
        || { echo "APPIMAGE: SKIPPED (linuxdeploy extract failed; see below)"; tail -n 20 "$log"; return 0; }
    ln -s /tmp/ld-x/squashfs-root/AppRun /tmp/ld-bin/linuxdeploy
    ln -s /opt/linuxdeploy/linuxdeploy-plugin-gtk.sh /tmp/ld-bin/linuxdeploy-plugin-gtk

    # Assemble the AppDir.
    local appdir=/tmp/AppDir
    rm -rf "$appdir"
    mkdir -p "$appdir/usr/bin" \
             "$appdir/usr/share/applications" \
             "$appdir/usr/share/icons/hicolor/512x512/apps" \
             "$appdir/usr/share/metainfo"
    cp target/release/skill-manager "$appdir/usr/bin/skill-manager" \
        || { echo "APPIMAGE: SKIPPED (built binary not found at target/release/skill-manager)"; return 0; }
    cp packaging/linux/skill-manager.desktop "$appdir/usr/share/applications/app.skillmanager.SkillManager.desktop"
    cp assets/brand/logo.png "$appdir/usr/share/icons/hicolor/512x512/apps/app.skillmanager.SkillManager.png"
    cp packaging/linux/app.skillmanager.SkillManager.metainfo.xml "$appdir/usr/share/metainfo/app.skillmanager.SkillManager.metainfo.xml"
    chmod +x "$appdir/usr/bin/skill-manager"

    rm -f /tmp/*.AppImage
    (cd /tmp && ARCH=x86_64 PATH="/tmp/ld-bin:$PATH" timeout 300 linuxdeploy \
        --appdir "$appdir" \
        --executable "$appdir/usr/bin/skill-manager" \
        --desktop-file "$appdir/usr/share/applications/app.skillmanager.SkillManager.desktop" \
        --plugin gtk \
        --output appimage >>"$log" 2>&1)
    ld_status=$?
    if [ "$ld_status" -ne 0 ]; then
        echo "APPIMAGE: SKIPPED (linuxdeploy exited $ld_status; last log lines:)"
        tail -n 20 "$log"
        return 0
    fi

    local appimage
    appimage="$(ls -t /tmp/*.AppImage 2>/dev/null | head -n 1)"
    if [ -z "$appimage" ] || [ ! -f "$appimage" ]; then
        echo "APPIMAGE: SKIPPED (linuxdeploy reported success but produced no .AppImage; last log lines:)"
        tail -n 20 "$log"
        return 0
    fi
    cp "$appimage" "/work/dist/rust/$(basename "$appimage")"
    chmod 755 "/work/dist/rust/$(basename "$appimage")"
    echo "APPIMAGE: OK dist/rust/$(basename "$appimage")"
    return 0
}

# --- container entrypoint ---------------------------------------------------
if [ "${1:-}" = "--in-container" ]; then
    in_container
    exit $?
fi

# --- host flow ---------------------------------------------------------------
fail() {
    echo ""
    echo "FAIL: $1"
    echo "FAIL: package build did not complete (see log above)."
    exit "${2:-1}"
}

command -v docker >/dev/null 2>&1 || fail "docker is not on PATH" 127

cd "$ROOT"
mkdir -p dist/rust
rm -f dist/rust/*.deb dist/rust/*.AppImage

echo "==> [1/3] Building container image $IMAGE (cached)"
if ! docker build -f testing/Dockerfile.package -t "$IMAGE" testing; then
    fail "docker build failed" "$?"
fi

echo "==> [2/3] Building .deb (+ AppImage attempt) inside container"
docker run --rm \
    -v "$ROOT:/work" \
    -v "$REGISTRY_VOLUME:/root/.cargo/registry" \
    -v "$TARGET_VOLUME:/work/target" \
    -w /work \
    "$IMAGE" \
    bash testing/build-package.sh --in-container
container_status=$?
if [ "$container_status" -ne 0 ]; then
    fail "container package build failed (exit $container_status)" "$container_status"
fi

echo "==> [3/3] Host-side verification of dist/rust/"
deb_file="$(ls dist/rust/*.deb 2>/dev/null | head -n 1)"
if [ -z "$deb_file" ] || [ ! -f "$deb_file" ]; then
    fail "no .deb produced in dist/rust/"
fi
echo "--- dpkg-deb --info $deb_file ---"
dpkg-deb --info "$deb_file" || fail "dpkg-deb --info failed" "$?"
echo "--- dpkg-deb -c $deb_file (first 30 lines) ---"
dpkg-deb -c "$deb_file" | head -n 30
echo "--- sha256sum ---"
sha256sum "$deb_file"

appimage_file="$(ls dist/rust/*.AppImage 2>/dev/null | head -n 1)"
if [ -n "$appimage_file" ] && [ -f "$appimage_file" ]; then
    sha256sum "$appimage_file"
else
    echo "APPIMAGE: SKIPPED (see container log above for the reason)"
fi

echo ""
echo "PASS: .deb built and verified: $deb_file"
exit 0
