# Spec — Rust Rewrite, Ubuntu Wayland Only (Clean Slate)

> Track: `rust-rewrite-wayland` · Master plan: [`plan.md`](plan.md) ·
> Decision record: [`ADR-0051`](../../../docs/adr/ADR-0051-rust-wayland-rewrite.md) (**Accepted** 2026-12-14)
>
> **Owner decisions (2026-12-14):** ① GUI = GTK 4 + libadwaita via Relm4.
> ② **No backward compatibility.** There are no real customers, so there is no
> data migration, no JSON-schema preservation, no Python rollback, no
> byte-compatible MCP surface. The Python codebase is a *behaviour reference*
> only. The Rust codebase is designed clean from scratch and the Python tree
> is deleted when the Rust app becomes the product.

## 1. Goal

Replace Python 3.12 / PySide6 (142 `.py` / 37,309 LOC; 74 `.qml` / 20,210 LOC;
171 test files) with a clean Rust workspace that:

- runs **only on Ubuntu 24.04 LTS or newer, Wayland** (GNOME/Mutter primary;
  wlroots via capability detection, degraded where the compositor lacks portals);
- is fast where it matters: cold start, discovery over thousands of skills,
  search responsiveness, idle memory;
- has **one** clean persistence design (below) — no dual JSON/SQLite truth, no
  compat shims, no accumulated fallback branches;
- is structured as crates with frozen trait contracts so sub-agents can build
  in parallel without stepping on each other (`plan.md` §4).

### Persistence design (clean, final)

| Concern | Design |
|---|---|
| Source of truth | Single SQLite database (`rusqlite`, bundled): `~/.local/share/skill-manager/skill-manager.db` |
| Schema evolution | Sequential migrations array, applied transactionally, version in `PRAGMA user_version` |
| Journal | WAL mode, `foreign_keys = ON`, busy timeout |
| Search index | FTS5 virtual table maintained in the same transactions — no separate cache file |
| Settings/preferences | Typed `settings` table — **no config.toml**, one less file to reason about |
| Logs | `~/.local/state/skill-manager/` (`dirs::state_dir`), rotating via `tracing-appender` |
| Secrets | OS keyring (Secret Service) via platform crate — never in the DB, never logged |
| Paths | `dirs::ProjectDirs` (`skill-manager`, lowercase) — proper XDG separation of data/state/cache |

Skills themselves stay as files in user/source repos (`SKILL.md` ecosystem format —
that *is* interop with every agent tool, and stays). The DB holds the discovered
inventory, user state (starred/archived/annotations), projects, collections,
commands, tasks, packages, and settings.

## 2. Product scope (capability backlog — designed fresh, not parity-cloned)

| # | Capability | Rust design |
|---|-----------|-------------|
| F1 | Library: search/filter/inspect/star/archive across projects | Virtualized `GtkListView` over DB inventory + FTS5/fuzzy search |
| F2 | Inspector: preview, metadata, references, annotations | GTK pane over domain types |
| F3 | QuickCopy / workbench: copy refs in per-client syntax, project cycling, dependency carry | Core service + GTK view; clipboard via platform port |
| F4 | Custom commands CRUD + carry skills | Core service + dialogs |
| F5 | Projects & collections | DB-backed, Settings UI |
| F6 | Git sync: stale-skill diff per repo, surgical sync | `GitPort` (git CLI), review dialog |
| F7 | Skill packages: catalog, install/update/remove, versioning | Core service, clean package dir under data dir |
| F8 | Snap to Project: hotkey → portal screenshot → PII redact → save → paste | Platform ports (portal/ydotool), clean flow |
| F9 | Project tasks | DB + panel |
| F10 | MCP server for agents | **Clean toolset designed for agents** (not byte-compatible with Python): `skills_search`, `skills_get`, `projects_list`, `skills_copy` (write-gated), `commands_list`, `tasks_list`… headless via `sm-core` |
| F11 | App update check | Release check + verified download; install hand-off per packaging |
| F12 | Accessibility & theming | Native GTK roles (ADR-0031 intent), libadwaita theming, keyboard-first |
| F13 | Diagnostics | `tracing` logs + `skill-manager doctor` CLI subcommand. **Telemetry removed entirely** — no PostHog/Sentry, no analytics |

Ship order: foundation → F1/F2 → F3/F4/F5 → F6/F7/F9 → F10 → F8 → F11.
Each ships when its sub-plan gate passes; nothing is blocked on
"parity" with Python behaviour that doesn't deserve to survive.

## 3. Explicit deletions (do not port)

Windows/macOS entirely · X11 fallbacks (xclip/xsel/xdotool/pynput/pyautogui) ·
joblib multiprocessing hacks · QML meta-object/incubation/bridge machinery ·
MCP QML-introspection tools · JSON store files (`config.json`,
`skill_library_index.json`, …) · PyInstaller/winget/.ps1 packaging ·
PostHog/Sentry/analytics · single-instance socket + peer heartbeat + cooperative
locks (replaced by `GApplication`) · every "dual-write/fallback" branch that
existed only to straddle two platforms. One platform, one path per feature,
capability-detected where Wayland itself varies (portal availability).

## 4. Platform truths on Ubuntu Wayland (verified 2026-12-14)

1. **Clipboard — owning client only.** Mutter (Ubuntu 24.04/GNOME 46) has no
   `wlr-data-control` and gained `ext-data-control-v1` only opt-in in Mutter 47;
   background clipboard reading is intentionally impossible. The app sets the
   selection itself: GTK `Clipboard` while running + `wl-copy` forked-owner
   subprocess with `wl-paste` read-back verification (ADR-0024 pattern, kept
   because it is *correct on Wayland*, not as a compat shim).
2. **Global hotkeys — portal is version-dependent.** GNOME 46 portal lacks
   `GlobalShortcuts`; GNOME 49+ implements it (verified present on the 26.04
   dev host). Primary: ashpd session where available. Fallback (24.04):
   GNOME custom shortcut → `skill-manager --activate snap`. In-app
   accelerators always. Never X11 grabs.
3. **Screenshots:** Screenshot portal works 24.04+ (interactive dialog unless
   PermissionStore grant holds). v1: full-frame portal capture → local
   crop/redact. Screencast/PipeWire region capture is a later option.
4. **Input injection:** no protocol-level paste on Wayland. Optional `ydotool`
   uinput adapter (dev host: user is in `input` group, package available —
   viable), clipboard-only completion is the guaranteed path. RemoteDesktop
   portal is not v1.
5. **GTK floor:** Ubuntu 24.04 = GTK 4.14.5 / libadwaita 1.5.0 (measured in-container, lane 04a; there is no libadwaita `v1_14` crate feature — pin `v1_5`). Build in a 24.04
   container, pin crate features to those APIs → one `.deb` for 24.04→26.04.

## 5. Success metrics

- Cold start to interactive Library on 5,000 skills: < 1.5 s (baseline recorded
  in sub-plan 00 before deletion of Python timing code matters — for reference only)
- Full discovery scan: ≥ 3× the Python implementation on the same fixture tree
- Idle RSS < 150 MB
- `cargo clippy -- -D warnings`, `cargo fmt --check`, `cargo nextest` green;
  `cargo deny` clean; coverage ≥ 80% on `sm-domain`/`sm-store`/`sm-core`
- Fresh-install end-to-end on Ubuntu 26.04 host + 24.04 VM: install `.deb` →
  add project → discover → copy ref → paste into terminal/VS Code → MCP call
- Zero references to Python, QML, Windows, or X11 in the shipped tree

## 6. Risks

| Risk | Mitigation |
|---|---|
| GTK4-rs/Relm4 learning curve, compile times | Phase-0 shell spike; `sccache` + mold; 24.04 Docker build container |
| Clipboard ownership edge cases on Mutter | Prove both adapters in spike 00 (host + VM) before UI lane |
| GlobalShortcuts absent on 24.04 | Custom-shortcut fallback is v1, portal is enhancement |
| libadwaita API drift 1.5→newer | 24.04 build container pins the floor in CI |
| Scope invention (clean slate temptation) | Backlog above is the scope; new features need spec amendment |
