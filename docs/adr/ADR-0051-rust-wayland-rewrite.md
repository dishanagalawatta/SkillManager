# ADR-0051: Rust Rewrite for Ubuntu Wayland Only

> Status: **Accepted** | Date: 2026-12-14 | Owner: @DIKKA
> Decided 2026-12-14: ① GTK4 + libadwaita via Relm4 ② **Clean slate — no backward compatibility** (no real customers; Python is behaviour reference only, internal data formats and MCP surface are designed fresh, Python tree deleted at cutover).
> Track: [`rust-rewrite-wayland`](../../conductor/tracks/rust-rewrite-wayland/plan.md)

## Context

SkillManager is Python 3.12 + PySide6/QML (37,309 LOC Python, 20,210 LOC QML,
142 py + 74 qml files, 171 test files), shipped cross-platform (Windows
primary historically, Ubuntu Wayland supported via `wl-copy`/`ydotool`/portal
helpers in `utils/linux.py`).

Problems motivating a rewrite:

1. **Performance ceiling is structural, not algorithmic.** Discovery/search run
   through joblib pools and Qt meta-objects (ADR-0019/0021 workarounds);
   cold start carries PySide6 + QML incubation costs.
2. **Platform surface is mostly dead weight for the actual target.** The
   supported target is now Ubuntu Wayland only. Windows/macOS/X11 paths
   (`win32.py`, `pynput`, `pyautogui`, `xdotool`, PyInstaller, winget) exist
   solely as compatibility fallback branches in core flows (clipboard,
   hotkeys, paste, capture), complicating every change.
3. **Wayland restrictions punish generic toolkits.** Verified 2026-12-14:
   Mutter on Ubuntu 24.04 (GNOME 46) has no `wlr-data-control` and gained
   `ext-data-control-v1` only opt-in in Mutter 47 — pure-Rust GUI clipboard
   paths relying on data-control (e.g. iced, iced-rs#3418) fail on the LTS.
   `xdg-desktop-portal-gnome` 46 does not implement GlobalShortcuts (GNOME 49+
   does). Screenshot portal and `wl-copy` (forked selection owner) work on
   24.04; `ydotool` uinput is the only practical synthetic-paste path.
4. **The codebase is otherwise healthy** — rich ADR/test corpus (ADR-0001…
   0050, 171 test files) that can drive a behaviour-parity rewrite with
   golden fixtures, and JSON data files whose schemas are stable contracts.

## Decision (proposed; items marked ◆ pending kickoff answers)

1. **Language/workspace:** Rust 2024 edition, Cargo workspace:
   `sm-domain` (pure types/ports/errors) ← `sm-store`, `sm-platform` ←
   `sm-core` ← `sm-ui`, `sm-mcp` ← `sm-app` (binary). Ports-and-adapters:
   core/services never import GTK, Wayland, or subprocess code.
2. **Platform:** Ubuntu 24.04 LTS+ Wayland only. All Windows/macOS/X11 code
   deleted at cutover, not ported. Generic wlroots compositors supported via
   runtime capability detection (degraded hotkey/clipboard paths), GNOME/
   Mutter is the reference target. Build floor: Ubuntu 24.04 libraries
   (GTK 4.14 / libadwaita 1.5 feature pins), one `.deb` for 24.04→26.04.
3. **GUI ◆:** GTK 4 + libadwaita via Relm4 (Elm/MVU components = parallel
   sub-agent lanes). Native clipboard ownership, AT-SPI accessibility,
   `GtkListView` virtualization, portal parent windows, and Ubuntu theming
   come from the platform instead of being rebuilt in a custom renderer.
4. **Persistence (clean slate, supersedes the proposed JSON-compat draft):**
   single SQLite database (`rusqlite` bundled, WAL, `user_version` migrations,
   FTS5 search index in the same transactions) at
   `~/.local/share/skill-manager/skill-manager.db`; settings in a typed table;
   secrets in the OS keyring. No JSON store files, no migration from Python-era
   state — there are no customers to migrate. `SKILL.md` files in user repos
   remain the external ecosystem format and are parsed as-is.
5. **Wayland services behind ports** (`sm-platform` sole owner):
   clipboard = GTK owner + `wl-copy`/`wl-paste` dual-write verification
   (ADR-0024); hotkeys = ashpd GlobalShortcuts where available, else GNOME
   custom-shortcut → `skill-manager --activate …`, plus in-app accelerators;
   screenshots = ashpd Screenshot portal (+PermissionStore); paste =
   optional `ydotool` with health probe and clipboard-only fallback;
   notifications via zbus; secrets via Secret Service (`keyring`).
   RemoteDesktop portal input injection is **rejected for v1**.
6. **MCP:** official `rmcp` SDK stdio server on `sm-core` directly (headless —
   no GUI bridge) with a **clean toolset designed for agents** (e.g.
   `skills_search`, `skills_get`, `projects_list`, write-gated `skills_copy`),
   not byte-compatible with the Python registry. Write containment + input
   guard retained in spirit (ADR-0045 lessons), reimplemented cleanly.
7. **Execution:** long-lived `rust-rewrite` branch beside the frozen Python
   reference tree; interface freeze in phase 0, then parallel crate lanes
   (sub-plans 00–05); cutover PR deletes the Python tree and tags v1.0.0.
   No soak/rollback machinery — no customers, no compat burden.

## Consequences

### Positive

- Discovery/search/startup leave the Python/Qt ceiling behind (target ≥3×
  scan speed, <1.5 s cold start on 5k skills — measured, spec §6).
- One platform contract: clipboard/hotkey/screenshot behaviour is designed
  for Mutter's actual protocols instead of probed through 4 fallbacks.
- Crates map 1:1 to parallel agent lanes; domain/store/core are testable
  headlessly with CI-grade coverage, no display needed.
- Clean persistence: one SQLite truth with migrations + FTS5, proper XDG paths;
  no compat shims, no dual formats, no legacy files to maintain.

### Negative

- GTK4-rs is a binding stack: compile times, `glib` lifetime learning curve,
  and the 1.5 API floor (no newer widgets until all targets pass 24.04
  relevance — permanent while 24.04 is supported).
- `.deb` links system GTK/libadwaita — no fully static binary; AppImage
  must bundle carefully (ADR-0050 `LD_LIBRARY_PATH` failure mode).
- QML-only MCP introspection tools are lost (§6); visual parity with the
  QML "liquid glass" UI is approximated inside libadwaita conventions, not
  pixel-identical (custom `Theme.qml` glass effects have no GTK equal).
- Two implementations coexist during the rewrite (branch discipline cost).

### Neutral

- Telemetry (PostHog/Sentry) dropped in v1; `tracing` only — needs a fresh
  opt-in decision post-3.0 (ADR-0042 boundaries still apply if re-added).
- i18n deferred; string constants live in `sm-ui`.

## Alternatives Considered

### Iced (pure-Rust custom renderer)

Rejected as primary ◆: clipboard broken on Mutter w/o `ext-data-control-v1`
(iced-rs#3418, Ubuntu 24.04), accessibility must be hand-built to AT-SPI
parity, no native portal parent-window story. Would force sub-plan 03 to
grow a subprocess clipboard anyway — at which point GTK's remaining native
advantages are free. Revisit only if GTK spike (00 S4) fails its gate.

### Slint

Rejected as primary ◆: strong declarative DSL and 1.x stability, but same
Mutter clipboard/a11y gaps as iced, plus a second UI language for agents to
learn; licensing to verify for commercial redistribution.

### egui/eframe, Dioxus, Tauri

Rejected: egui = immediate-mode ergonomics against a 5k-row virtualized
library + a11y needs; Dioxus/Tauri bring a webview whose Wayland clipboard/
hotkey story on Ubuntu is Electron-class fragile and contradicts the
"native, fast, no browser engine" goal.

### Rewrite in C++/Qt6 (keep QML)

Rejected: retains Qt weight and the meta-object lifecycle bugs; gains
nothing toward the low-level/fast goal over Rust, and C++ memory/threading
safety is strictly weaker for a codebase meant to be agent-maintained.

### Big-bang single-crate rewrite

Rejected: unparallelizable, unverifiable until the end, and mixes platform
spikes with product code. The crate/phase split exists precisely to make
each risk (clipboard, hotkeys, GTK perf) fail early and cheaply.

## References

- Track spec §4 (platform truths, verified 2026-12-14 with sources)
- iced-rs/iced#3418 (clipboard on Mutter w/o ext-data-control-v1)
- xdg-desktop-portal-gnome 46 GlobalShortcuts absence (Ubuntu 24.04);
  org.freedesktop.portal.GlobalShortcuts docs (flatpak.github.io)
- ADR-0024 dual-write clipboard, ADR-0031 accessibility matrix,
  ADR-0045 MCP write containment + input guard, ADR-0046 cache schema,
  ADR-0050 verified update (host allow-list + SHA256SUMS)
- modelcontextprotocol/rust-sdk (`rmcp`), gtk-rs/gtk4-rs + libadwaita-rs,
  relm4, ashpd/zbus (crates.io/docs.rs, Dec 2026)
