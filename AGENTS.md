# Agent Instructions — SkillManager (Rust)

> SkillManager is a Rust 2024 workspace for **Ubuntu 24.04+ Wayland only**
> (GTK 4 + libadwaita via Relm4). There is no backward-compatibility burden:
> no real customers, no data migration. The legacy Python tree still in this
> repo is reference-only and is deleted at cutover — do not extend it.

## Layout

| Crate | Role |
|---|---|
| `crates/sm-domain` | Pure types, port traits, errors. No I/O, no async, no GTK. |
| `crates/sm-store` | SQLite (`rusqlite`, WAL, `user_version` migrations, FTS5). Single source of truth. |
| `crates/sm-core` | Services: discovery, parsing, search, copier, quick-copy, packages, git-sync planning, tasks, refresh. |
| `crates/sm-platform` | Ubuntu/Wayland adapters ONLY: `wl-copy` clipboard, ydotool paste, input guard, portals probe, git, keyring, notifications, screenshots. |
| `crates/sm-ui` | GTK4/libadwaita/Relm4 views. Builds ONLY in the 24.04 container. |
| `crates/sm-mcp` | MCP stdio server (`rmcp`, exact-pinned — see crate comments). |
| `crates/sm-app` | `skill-manager` binary. GUI behind `--features gui`. |

Dependency rule: domain ← store/platform ← core ← ui/mcp; `sm-app` wires.
Core never imports GTK/SQLite/subprocess crates — ports only.

## Commands

| Task | Command |
|---|---|
| Test (host crates) | `cargo test --workspace --exclude sm-ui` |
| Clippy (host) | `cargo clippy --workspace --exclude sm-ui --all-targets -- -D warnings` |
| Format | `cargo fmt --all` (must pass `--check`) |
| UI gate (container) | `bash testing/build-ui.sh` |
| Package (.deb/AppImage) | `bash testing/build-package.sh` |
| Wayland smoke (sway, in-container) | `bash testing/wayland-smoke.sh` |
| Run (container GUI) | build in container, run binary under Xvfb (see `testing/`) |
| Doctor | `cargo run -p skill-manager -- doctor` |
| MCP smoke | `printf '…' \| cargo run -p skill-manager -- --mcp` |

The host intentionally has **no GTK dev headers**. Never `apt install`
them on the host; all GTK compilation happens in `testing/Dockerfile.ui`
(Ubuntu 24.04: GTK 4.14 / libadwaita 1.5 — pin crate features `v4_14`/`v1_5`).

## Mandatory rules

1. **Protected paths:** never modify `.agents/commands/**` or
   `.agents/skills/**`. `image/TODO/**` is packaging reference.
2. **Git:** any revert/reset/checkout-discarding command needs explicit user
   approval first. Conventional Commits; protected `main` (branch + PR).
3. **Secrets:** never log/print/commit tokens. Secrets go to the OS keyring
   via `sm-platform`; errors must never embed secret values. `.env` is
   gitignored and unused by the Rust app.
4. **Input injection (ZERO TOLERANCE):** synthetic keystrokes (`ydotool`)
   must route through `sm_platform::input_guard` — the single source of
   truth. Tests must use fakes (`FakeCommandRunner`); never inject into the
   user's live session from tests/CI. Clipboard tests that mutate the real
   clipboard are `#[ignore]` live tests only.
5. **No blocking the UI thread:** view code calls `sm-core` services; ports
   are synchronous by design and run via `spawn_blocking` at the app layer
   when they can block (subprocess, disk, git).
6. **UI verification:** after any layout/visibility/text change in `sm-ui`,
   visually verify the REAL app: build `--features gui` in the container,
   run under Xvfb, screenshot each affected view, and inspect. Visual
   evidence overrides property values. No ad-hoc widget harnesses.
7. **Migrations are append-only:** never edit a shipped migration in
   `sm-store`; add the next one. Each step runs in one transaction.
8. **rmcp pin:** `rmcp`/`rmcp-macros` are exact-pinned (`=3.5.1`) in
   `crates/sm-mcp` — macro skew and structuredContent changes break newer
   versions. Bump both together with full revalidation.
9. **FigCraft is the UI source of truth:** every `sm-ui` change (layout,
   visibility, text, states, dialogs, toasts) must mirror
   `design/figcraft/skill-manager-ui.figcraft` in the same change — update
   the design first or alongside it, never ship UI that diverges from the
   design; the app must look exactly like the FigCraft design. Re-export
   the affected PNGs/`prototype.html` and record the round in
   `design/figcraft/DESIGN-AUDIT.md`. After any UI or design change,
   validate in both directions before claiming done: (a) convert the
   design (`figcraft-cli convert …`) and run
   `python3 design/figcraft/audit.py <converted.json>` — it must report
   0 mismatches/overlaps/dead destinations; and (b) the rule-6 real-app
   Xvfb screenshots, compared frame-by-frame against the FigCraft frames.
   Fix mismatches on whichever side is wrong; report the audit output
   and screenshots as evidence.

## Conventions

- Errors: `thiserror` in libraries; `anyhow` only in `sm-app`.
- No `unsafe` (`[workspace.lints] unsafe_code = "forbid"`).
- QML-era rules that still apply in spirit: semantic theme tokens only (no
  hex literals in widgets — `sm-ui/src/theme.rs` is the only place),
  accessible names never empty, toggles get labelled checkable buttons.
- New features: spec/sub-plan first under
  `conductor/tracks/rust-rewrite-wayland/`; ADRs in `docs/adr/` (next: 0052).

## Verification before claiming done

Run the crate's tests + clippy `-D warnings` + `cargo fmt --check`, and for
`sm-ui`/`sm-app --features gui` the container gates above. Report exact
commands and exit codes — summaries are claims, not evidence.
