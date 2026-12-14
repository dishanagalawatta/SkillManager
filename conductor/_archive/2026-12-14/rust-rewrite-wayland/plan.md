# Master Plan — Rust Rewrite, Ubuntu Wayland Only (Clean Slate)

> Spec: [`spec.md`](spec.md) · Sub-plans: [`subplans/`](subplans/) ·
> ADR: [`ADR-0051`](../../../docs/adr/ADR-0051-rust-wayland-rewrite.md) (Accepted)
> Decisions locked 2026-12-14: **GTK4 + libadwaita + Relm4**, **no backward compatibility**.
> Execution model: interface-first. Phase 0 freezes trait signatures; afterwards
> lanes run **in parallel with disjoint crate ownership**. One integrator owns
> merges, the crate graph, and every gate.

## 1. Target layout

```
Cargo.toml                  # workspace, edition 2024, shared lints/deps, [profile.release] opt
crates/
  sm-domain/                # pure types + ports traits + errors. NO io, NO gtk.
  sm-store/                 # SQLite store (rusqlite, migrations, FTS5) — single source of truth
  sm-core/                  # services: discovery, parsing, search, copier, quick-copy,
                            # commands, packages, git-sync planning, tasks
  sm-platform/              # Ubuntu/Wayland adapters ONLY: clipboard, hotkeys, screenshot,
                            # paste (ydotool), notify, keyring, git subprocess
  sm-mcp/                   # rmcp stdio server, clean agent toolset, write-gated
  sm-ui/                    # GTK4 + libadwaita + Relm4
  sm-app/                   # binary `skill-manager`: clap CLI, wiring, GApplication bootstrap
packaging/linux/            # cargo-deb .deb, AppImage, .desktop, metainfo
testing/                    # 24.04 Docker build container + headless smokes
```

Dependency rule: `sm-domain` ← all; `sm-store`/`sm-platform` depend on domain
only; `sm-core` depends on domain (+ traits, never adapters); `sm-ui`/`sm-mcp`
depend on core+domain; `sm-app` wires concretes. Python tree is deleted in the
same PR that makes Rust the default build — there is no `legacy/` soak and no
compatibility layer anywhere.

## 2. Stack

| Concern | Decision |
|---|---|
| Language | Rust 2024 edition, MSRV latest stable −1 |
| GUI | **GTK 4 + libadwaita via Relm4** (accepted) — native clipboard/a11y/portals/lists on Ubuntu |
| Async | Tokio for core/mcp/platform; GTK loop bridged via channels; `spawn_blocking` for fs/git |
| Errors | `thiserror` in libs, `anyhow` only in `sm-app` |
| Persistence | **`rusqlite` (bundled) SQLite, WAL, migrations via `user_version`, FTS5 index** — one DB, no JSON files |
| Frontmatter | Hand-rolled splitter + `serde_yaml` for `SKILL.md` (external ecosystem format — the one interop surface that stays) |
| Search | FTS5 + `nucleo-matcher` fuzzy ranking in core |
| Git | `git` CLI behind `GitPort` (in sm-platform) |
| Watcher | `notify` crate |
| Portals/D-Bus | `ashpd` + `zbus` |
| Clipboard | GTK `Clipboard` + `wl-copy`/`wl-paste` verify adapter |
| MCP | Official `rmcp` SDK, stdio, clean toolset |
| CLI | `clap` derive: subcommands/flags `--mcp`, `--mcp-allow-write`, `--activate <action>`, `doctor` |
| Logging | `tracing` + file appender to state dir; **no telemetry SDKs** |
| Packaging | `cargo-deb` (.deb primary) + AppImage; built in Ubuntu 24.04 container, gtk4 `v4_14` / libadwaita `v1_5` features pinned (24.04 ships adw 1.5.0 — measured by lane 04a) |
| Tests | `cargo nextest`, `insta` goldens for parsers, port fakes, live-host manual gates per sub-plan |

## 3. Phases and gates

| Phase | Sub-plan | Gate |
|---|---|---|
| 0 — Spikes & freeze | [00](subplans/00-spikes-and-gates.md) | Verdicts recorded; traits frozen; **workspace skeleton compiles** |
| 1 — Domain + store | [01](subplans/01-domain-and-store.md) | Migration tests, store CRUD tests, ≥80% cov |
| 2 — Core services | [02](subplans/02-core-services.md) | Parser/service tests on behaviour corpus (SKILL.md fixtures) |
| 3 — Platform adapters | [03](subplans/03-platform-wayland.md) | Live host: copy→paste terminal/VS Code, portal screenshot, ydotool or documented fallback |
| 4 — UI MVP (Library) | [04](subplans/04-ui-gtk4.md) | Real-app screenshot verification per affected view; keyboard pass |
| 5 — QuickCopy/Settings/packages/tasks | [02]+[04] | F3–F7/F9 checklists |
| 6 — MCP + updater | [05](subplans/05-mcp-packaging-cutover.md) | Real MCP client drives clean toolset; write-gate tests |
| 7 — Snap/hotkeys polish | [03]+[04] | End-to-end on 24.04 (fallback) + 26.04 (portal) |
| 8 — Cutover | [05](subplans/05-mcp-packaging-cutover.md) | Fresh-install E2E on 26.04 + 24.04 VM; Python deleted in same PR; v1.0.0 |

## 4. Parallel execution graph

```
00 spikes+freeze ──┬─► 01a sm-domain ──► 01b sm-store ──┐
                   │        └────────► 02 sm-core ──────┤
                   ├─► 03 sm-platform (traits→fakes→live)│
                   └─► 04a UI shell ──► Library ─► QuickCopy/Settings
                                          02+03 ──► 05 sm-mcp ──► packaging (integrator)
```

| Batch | Lanes (disjoint paths) | Needs first |
|---|---|---|
| B1 | `01a` domain · `03a` platform vs fakes · `04a` UI shell/theme | ✅ phase 0 |
| B2 | `01b` store · `02a` parsing/discovery · `02b` copier/quick-copy · `02c` packages/git/tasks | domain |
| B3 | `04b` Library+Inspector · `04c` QuickCopy · `04d` Settings/dialogs · `05a` MCP | core traits |
| B4 | `03b` snap polish · `05b` packaging/CI · integrator cutover | — |

Lane rules: own only your crate; consume traits, never edit another lane's
crate (interface changes go to the integrator); run only your crate's tests
plus clippy/fmt; report exact commands + exit codes. Integrator reconciles all
writers, then runs the full suite once at the settled state.

## 5. Performance budget

Parallel discovery (`ignore` WalkParallel) → streaming parse → single DB
transaction per scan batch. `GtkListView` virtualization. Search = FTS5 +
nucleo re-rank, debounced 120 ms in UI. No I/O/CPU on the GTK main thread.

## 6. Definition of done (whole rewrite)

Spec §5 metrics evidenced; F1–F12 shipped (F13 = logs + `doctor`); ADR-0051
Accepted (done); Python/QML/Windows/X11 **deleted from the tree**;
`README`/`docs/ARCHITECTURE.md` rewritten with Mermaid crate + portal-flow
diagrams; first Rust release tagged **v1.0.0**.
