# Feature Parity Audit — Original (Python) vs Rust Rewrite

> Audited 2026-12-15 against the pre-rewrite tree (`ef1d7ed`).
> Status: ✅ present · 🟡 partial · ❌ missing · ⏭️ intentionally dropped
> Batches: **P1** core/MCP · **P2** UI parity · **P3** follow-up (watcher, snap redaction, multi-select)

## Library & Inspector

| Feature (old) | Rust today | Status | Batch |
|---|---|---|---|
| Search (Ctrl+F) | Text search + FTS store; Ctrl+F focuses (P2) | ✅ | — |
| Category tree (main_category grouping, expand/collapse) | Group-by-category toggle with header rows (P2); expand/collapse | 🟡 grouping done, collapse n/a | — |
| Filter pills (starred/essential/archived/project/collection) | Starred/Archived toggles + project dropdown + collection dropdown (P2) | ✅ | — |
| Star / archive / essentials | Star + archive toggles (persistent) | ✅ | — |
| Multi-select + batch ops | Single selection only | ❌ | P3 |
| Sort options | Name/Path/Project sort dropdown (P2) | ✅ | — |
| Inspector: metadata, preview, references | Metadata + markdown-lite Contents (P2); references list still missing | 🟡 | P3 |
| Annotations (points/redactions editor) | Stored JSON only, no UI | ❌ | P3 |
| Reveal/open skill in editor/files | — | ❌ | P3 |
| Compact/comfortable density setting | Fixed rows | ❌ | P3 |

## QuickCopy, Commands, Deploy

| Feature (old) | Rust today | Status | Batch |
|---|---|---|---|
| Per-client reference formats (6 clients) | ✅ incl. brand logos | ✅ | — |
| Project cycling | Project dropdown | ✅ | — |
| Custom commands CRUD + carry dialog | Create/add-selected/remove (no edit/rename, no emoji/icon picker) | 🟡 | P2 (edit deferred P3) |
| Temp copies / clipboard history | — | ❌ | P3 |
| Surgical git sync (stale per-repo diff) | Per-skill Check status + Deploy (copy/symlink) | 🟡 no repo-wide stale overview, no pull | P3 |

## Packages & Updates

| Feature (old) | Rust today | Status | Batch |
|---|---|---|---|
| Built-in catalog (7 git pkgs) | ✅ one-click installs (PR #53) | ✅ | — |
| Install from URL / npx | Git URL only; npx unsupported | 🟡 | P3 |
| Package edit (rename/source), version pinning | Remove row only (files stay) | 🟡 | P3 |
| Package update checks (fetch → newer?) | — | ❌ | P1 (`check_for_update` core exists, unwired) |
| App release check + download/install | Real GitHub release check via sm-core app_update (P1+P2); download/install hand-off still placeholder | 🟡 check ✅ | — |
| Orphan-install recovery | ✅ adoption (PR #57) | ✅ | — |

## Snap to Project

| Feature (old) | Rust today | Status | Batch |
|---|---|---|---|
| Capture (portal), save to project, copy, paste | ✅ full-frame flow | ✅ | — |
| Region selection overlay | Full frame only | ❌ | P3 |
| PII redaction editor (points/blur) | — | ❌ | P3 |
| Image inspector (colour isolation/pixel) | — | ❌ | P3 |

## Settings, Tasks, Diagnostics

| Feature (old) | Rust today | Status | Batch |
|---|---|---|---|
| Projects CRUD + rescan | ✅ + indexing | ✅ | — |
| Collections CRUD/assign | ✅ | ✅ | — |
| Sources management (skill roots ≠ projects) | Projects double as sources | 🟡 | P3 |
| Shortcuts editor (rebindable) | Fixed defaults only (P2), no editor | 🟡 | P3 editor |
| Appearance: theme toggle, fonts, accent | System/Light/Dark setting + Ctrl+T cycle (P2); fonts/accent pickers missing | 🟡 | P3 fonts/accent |
| Window state persistence | Size/maximized/last-page persisted via settings (P2) | ✅ | — |
| Diagnostics pane (health/logs/report bundle) | In-app Diagnostics group (counts/schema/portal/db path + copy) (P2); report bundle missing | 🟡 | P3 bundle |
| Tasks (composer + panel) | ✅ CRUD + toggle | ✅ | — |
| Telemetry/analytics | Removed by design (no customers) | ⏭️ | — |

## Platform & MCP

| Feature (old) | Rust today | Status | Batch |
|---|---|---|---|
| Global hotkeys | Settings guidance only (portal session deferred) | 🟡 | P3 |
| File watcher (auto-rescan on change) | Manual rescan only | ❌ | P3 |
| Single-instance activation (`--activate <action>`) | `--activate library/quickcopy/settings/updates/snap` wired sm-app→sm-ui (P2+integrator) | ✅ | — |
| Clipboard (text/image, verified) | ✅ wl-copy dual-write | ✅ | — |
| MCP: skills search/get/copy, projects, commands, tasks, packages, screenshot | 9 tools (P1): +packages_list, tasks_add, screenshot; skills_get body excerpt | ✅ | — |
| MCP: GUI/QML introspection, build/debug/perf tools (12 modules) | — | ⏭️ dropped: QML-bound, no Rust analogue (screenshot via portal instead) | — |
| Keyboard shortcuts (Alt+1–4, Ctrl+F, F5, Ctrl+T…) | Old defaults implemented (P2), fixed (no editor) | ✅ fixed | P3 editor |

## Batch plan

- **P1 (fixer, sm-core+sm-mcp):** `app_update` release-check service (GitHub API, pure parser + ureq); MCP `packages_list`, `tasks_add` (write-gated), `screenshot` (portal image content); `skills_get` gains body excerpt.
- **P2 (designer, sm-ui):** Library filters (starred/archived/project/sort) + category grouping; inspector markdown-lite; old-default shortcuts (Alt+1–4, Ctrl+F, F5, Ctrl+T theme cycle); appearance setting; window-state persistence; Diagnostics group; `InitialAction` for `--activate` (sm-app wiring by integrator).
- **P3 (follow-up):** file watcher, snap region/redaction, multi-select batch ops, shortcuts editor, package edit/update UI, repo-wide git-sync overview, reveal-in-files.
