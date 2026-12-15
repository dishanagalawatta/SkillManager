# Linux packaging (Rust rewrite, lane 05b)

Ubuntu 24.04+ Wayland only. The `.deb` is the primary artifact; the
AppImage is best-effort. Everything is built inside the Ubuntu 24.04
container so the binary targets the platform floor, not the build host.

## Build

From the repository root:

```sh
bash testing/build-package.sh
```

This builds `testing/Dockerfile.package` (image
`skillmanager-package:ubuntu24.04`), runs `cargo deb` inside it, and
writes artifacts to `dist/rust/` on the host:

- `skill-manager_1.0.0_amd64.deb` — verified with `dpkg-deb --info` /
  `dpkg-deb -c` / `sha256sum` by the script itself.
- `SkillManager-*.AppImage` — only if the linuxdeploy step succeeds.
  If linuxdeploy tooling or extraction fails, the script prints
  `APPIMAGE: SKIPPED <reason>` and still passes on the `.deb`; it never
  fakes AppImage success.

Install the `.deb` with:

```sh
sudo apt install ./dist/rust/skill-manager_1.0.0_amd64.deb
```

Reruns are incremental (named Docker volumes for the cargo registry and
`target/`), so a second run only relinks what changed.

## Platform floor

Built against Ubuntu 24.04 libraries, so one `.deb` serves 24.04 → newer:

| Library | Floor | Why |
|---|---|---|
| GTK 4 | `libgtk-4-1 (>= 4.14)` | 24.04 ships 4.14.5; crate feature `v4_14` |
| libadwaita | `libadwaita-1-0 (>= 1.5)` | 24.04 ships 1.5.0; crate feature `v1_5` |

## Dependencies rationale

From `[package.metadata.deb]` in `crates/sm-app/Cargo.toml`:

- **Depends:** `libgtk-4-1 (>= 4.14)`, `libadwaita-1-0 (>= 1.5)` — the
  GUI stack. Everything else (libc, etc.) arrives transitively through
  these.
- **Recommends:** `wl-clipboard` — the Wayland clipboard adapter forks
  `wl-copy` as the persistent selection owner and reads back with
  `wl-paste` for verification (Mutter has no background clipboard
  access). `git` — smart sync / stale-skill diffs shell out to the git
  CLI behind the platform port.
- **Suggests:** `ydotool` — optional uinput paste injection for
  "Snap to Project". Clipboard-only completion always works without it;
  the user must also be in the `input` group for ydotool to function.

## The `gui` feature packaging solution

`sm-app`'s default features are empty so host builds stay header-free
(`cargo build` / `cargo test` work without GTK headers). The `.deb`
must nonetheless contain the GTK build. The solution used here:

`[package.metadata.deb]` sets **`features = ["gui"]`** (and
`default-features = false`). cargo-deb supports a `features` metadata
key and passes it to the cargo build it runs internally, so
`cargo deb -p skill-manager` inside the 24.04 container builds the GUI
binary and packages `target/release/skill-manager` explicitly via the
`assets` table. No default-feature flip (host contributors keep the
header-free build) and no `--no-build` prebuild step.

Safety gate: `testing/build-package.sh` extracts the built `.deb`,
runs `ldd` on the packaged binary, and **fails the build** unless both
`libgtk-4.so` and `libadwaita-1.so` appear. A non-GUI binary cannot
slip into a passing package.

cargo-deb is pinned: **3.8.0** (`cargo install cargo-deb --locked`),
recorded as `CARGO_DEB_VERSION` in `testing/Dockerfile.package`.

## Packaged files

| Source | Installed path |
|---|---|
| built binary | `/usr/bin/skill-manager` |
| `packaging/linux/skill-manager.desktop` | `/usr/share/applications/app.skillmanager.SkillManager.desktop` |
| `packaging/linux/icons/hicolor/<size>/apps/app.skillmanager.SkillManager.png` (16–512) | `/usr/share/icons/hicolor/<size>/apps/app.skillmanager.SkillManager.png` |
| `packaging/linux/app.skillmanager.SkillManager.metainfo.xml` | `/usr/share/metainfo/app.skillmanager.SkillManager.metainfo.xml` |
| `LICENSE` (repo root) | `/usr/share/doc/skill-manager/copyright` (via cargo-deb `license-file`) |

Icon: full-bleed composed source `packaging/linux/icons/app-icon.svg`
(indigo→violet gradient squircle + white S-arrows/sparkle glyph
extracted from `assets/brand/logo.svg`). Regenerate the hicolor set
(16–512) with `packaging/linux/render-icons.sh` (needs
`librsvg2-bin`; works in a plain `ubuntu:24.04` container — see the
script header). Do not install the 512px render into a small slot
without rendering that size — shells downscale it directly and it
shimmers; per-size renditions stay crisp. A legibility contact
sheet (actual sizes on light/dark) lives at
`packaging/linux/icons/contact-sheet.png`.

App IDs: the GTK application id is `app.skillmanager.SkillManager`
(`crates/sm-ui`). The `.desktop` filename, `Icon=`, `StartupWMClass=`,
metainfo `<id>`, and `<launchable>` all match it.

The older `packaging/linux/org.dishanagalawatta.SkillManager.metainfo.xml`
is the Python-era metainfo kept as a reference file only; it is not
packaged by the Rust build.
