# Changelog

## [Unreleased]

### Added — Rust rewrite (1.0.0)

Complete clean-slate rewrite of SkillManager in Rust for Ubuntu 24.04+
Wayland (ADR-0051, PR #50), replacing the Python/PySide6 implementation
(git history holds the old tree; see `docs/FEATURE_PARITY.md` for the
full audit trail):

- Native GTK4/libadwaita GUI (top nav bar, adaptive library split,
  themed light/dark), SQLite + FTS5 store with versioned migrations.
- Library with filters/grouping/multi-select, inspector (metadata,
  rendered Contents, references, annotations editor), QuickCopy with
  per-client brand logos, commands with emoji icons, clipboard history.
- Project + source indexing with a debounced file watcher; deploy and
  repo-wide git-sync overview with pull.
- Skill packages: built-in seven-package catalog, git + npx installs,
  orphan adoption, edit/check/pull; app release check with
  checksum-verified download hand-off.
- Snap to Project: portal capture (full-frame or region), crop,
  drag-redaction, colour inspector, save/copy/paste.
- MCP stdio server (9 tools), global-hotkey portal session where
  available, `--activate` CLI, rebindable shortcuts, appearance
  (accent/font/density), diagnostics + report export, daily file logs.
- Packaging: `.deb` (cargo-deb, GTK binary verified by ldd gate) and
  AppImage built in the Ubuntu 24.04 container; headless Wayland
  (sway) smoke harness for GUI verification.
- Follow-up fixes (#52–#63): adaptive dark theming, per-size app icon,
  sidebar→top-bar layout, adaptive library split, polish pass
  (coloured icons, toasts, motion).

### Changed — FigCraft UI redesign implemented

The FigCraft redesign is now implemented in the real GTK views, not just the
prototype (ADR-0052):

- Shared semantic stylesheet in `crates/sm-ui/src/theme.rs` and reusable
  presentation helpers in `crates/sm-ui/src/ui_kit.rs` (avatar tiles, icon
  buttons/badges, section headings, cards). All colours remain adaptive
  libadwaita named colours; no widget CSS hardcodes hex/rgb.
- Restyled shell/navigation, Library split view + inspector + batch bar,
  QuickCopy, Settings, Updates, and the Snap/Edit command/Edit package
  dialogs.
- Library empty inventory now uses the full pane; the no-match state gained a
  **Clear search & filters** action that resets query, toggles and
  the collection filter.
- Design source, prototype exports and audit evidence live under
  `design/figcraft/` (`DESIGN-AUDIT.md` Round 12).
- Verified in the Ubuntu 24.04 container: 152 `sm-ui` tests pass, clippy
  `-D warnings` clean, fmt clean; real views screenshotted under Xvfb.
  Moderated participant usability testing remains outstanding.

### Fixed — copy actions belong to QuickCopy; Library settings card

- **Library no longer copies references.** The inspector “Copy reference”
  and batch-bar “Copy references” buttons were QuickCopy's job sitting in
  the Library section, hardcoded to Claude Code format with no way to
  pick a client format. Both are removed (with their handlers, helpers
  and the `LibrarySource::record_history` recording path), so reference
  copying happens only in QuickCopy, feeding its clipboard history.
- **Compact rows moved out of Appearance.** The persisted Library density
  switch (“Use tighter Library rows”) now sits in its own **Library**
  card in Settings, immediately below Appearance; behaviour unchanged.
- FigCraft design updated to match (`design/figcraft/`, DESIGN-AUDIT
  Round 15): Library frames lost both copy buttons (footer/batch bars
  re-flowed), the orphaned `CopiedReferences` overlay was deleted, and
  all four Settings frames gained the Library card. Container gate:
  149 `sm-ui` tests pass (3 copy-helper tests removed with the code).

### Fixed — Library is a project-agnostic store with bring-to-project

- **Library disconnected from projects.** The Rust rewrite had turned
  project into a browsing dimension (an “All projects” filter, a
  Sort-by-Project option, and “<project> · vX” inspector labels) over
  what was always a unified store. All three are removed (model, view
  and tests); the inspector meta is version-only, and Settings copy no
  longer promises skills appear “under the project name”. Collections
  (store shelves) and the Snap-to-Project picker (a destination) stay.
- **Bring-to-project restored in Library** (the legacy flow): inspector
  “Deploy…” and batch-bar “Deploy to project…” open a “Bring to
  project” dialog (target project + Copy/Symlink mode) that deploys via
  the same store helper as QuickCopy's Deploy — per-skill continue-on-
  error with a summarised status. QuickCopy's Deploy section is unchanged.
- FigCraft updated to match (`design/figcraft/`, DESIGN-AUDIT Round 16):
  filter row re-flowed to Sort + Collections, Sort overlay lost its
  Project option, Project-dropdown overlay deleted, new Bring-to-project
  dialog frame wired from the Library Deploy buttons. Container gate:
  152 `sm-ui` tests pass.

### Fixed — refresh-on-navigate, package removal reclaims disk, shortcut rows

- **QuickCopy and Updates refresh on navigate.** Like Library, both
  pages now re-read their source-backed inventory when selected
  (projects/skills/commands/history; installed packages), preserving
  QuickCopy dropdown selections by id — installs, removals and
  Settings changes made while on another page appear without a restart.
- **Removing a package deletes its cloned folder.** Package removal
  now reclaims `dest_root/<name>` on disk (sanitized display name for
  git packages, `<owner>-<repo>` for npx) before deleting the row; a
  removal failure leaves the row untouched for retry. Previously only
  the row was deleted and the files were orphaned.
- **System-wide shortcut rows no longer vanish.** The shortcut
  editor's refresh path rebuilt rows from in-app actions only, so the
  three portal hotkey rows disappeared after the first rebind/reset.
  Both fill paths now share `all_shortcut_rows`.
- **Smaller Settings/Updates fixes.** Removing a project asks with a
  destructive confirmation first (removal unindexes its skills);
  diagnostics report-export chooser failures surface as status + toast
  instead of vanishing silently; disabled npx Pull/Check buttons now
  keep their explanatory tooltips (“npx packages have no git clone /
  remote …”) instead of the generic action tooltip overwriting them.
- FigCraft DESIGN-AUDIT Rounds 13–14 (deep/exhaustive source-to-design
  audit: 106 → 145 frames, all toast/dropdown/dialog states) landed
  with this batch. Container gate: 156 `sm-ui` tests pass, clippy
  `-D warnings` clean; host `cargo fmt --check` clean.


### Changed — TLA+ backport of the FigCraft co-design; UI alignment fixes

The FigCraft co-design is now also an executable TLA+ model
(`design/tla/SkillManagerUI.tla`, ADR-0053): scripted inventory extraction
(833 actions), TLC bounded safety suites, 31/31 frame-reachability probes
and an abstract toast/rebind liveness check (evidence in
`design/tla/evidence/`). `design/tla/TRACEABILITY.md` maps every frame and
overlay to model actions and Rust symbols, with a drift register. Code was
refactored slice-by-slice to match the verified design:

- npx Pull/Check pills are clickable again and report the design's
  NpxNote text (were insensitive); dialogs clear their stored
  window/status slots on WM close; Snap-to-Project is single-instance;
  toasts replace instead of queueing (single-overlay model); ~19
  success/guard outcomes that only set the status line now emit their
  design toasts; annotation-add and task-toggle report feedback;
  single-skill deploy reads “Deployed: <dest>”.
- Verified in the Ubuntu 24.04 container: 157 `sm-ui` tests pass,
  clippy `-D warnings` clean, fmt clean; real app driven in headless
  sway (Snap dialog single-instance + close, rapid-toast lifecycle)
  with screenshots inspected. Canonical FigCraft snapshot committed
  with the audit rounds that used it (DESIGN-AUDIT Addenda 1–5).

## [2.15.2] - 2026-12-07

### Fixed
- **The Workbench tab did not switch views.** The top-bar button emitted `"Quick Copy"` (with a space) while the cached-view host is keyed `"QuickCopy"`, so `viewLoader.show()` missed and Library content stayed on screen behind a highlighted Workbench tab. Navigation now normalises the key, so a display label can never miss the registry again.
- **The tab highlight could go stale.** Clicking a tab assigned `currentView` on the top bar itself, which destroyed its binding to `window.currentView`; a later keyboard or controller navigation (Alt+1–4, the snap auto-switch) moved the content but left the old tab highlighted. Handlers now only emit, and `viewTransitionTimer` writes the controller instead of `window.currentView`, so the binding survives.
- **Dropdown chevrons were invisible in light mode.** `dropdown-arrow-icon.svg` is white-filled and was drawn raw on the white pill, which is the default theme. All four dropdown indicators now render through a `ColorOverlay` tinted with `Theme.iconLabel` (black in light mode, off-white in dark mode).

### Changed
- The navigation contract tests now assert that the cached view actually flips, not just that `ui_controller.currentView` changed — the old assertion is what let the Workbench-tab regression ship green.

## [2.15.1] - 2026-10-30

### Changed
- Commands are marked with 📜 instead of ⚡. The list rows, the command section header and the Create/Edit Command dialog share one default, and the emoji picker now offers 📜 as its first tile and as the "Reset to Default" target; ⚡ remains available as an ordinary choice.
- The default lives in one place (`DEFAULT_COMMAND_EMOJI`), mirrored by `Theme.commandEmoji` for QML, so a single edit changes every command surface. The old bolt SVG asset is gone.

## [2.15.0] - 2026-10-29

### Added
- Verified in-app self-update: Settings → About and the Updates hub now share one update card with **Download & Install**, progress, cancel and error states, and the update toast offers **Update Now** next to **View Release** ([ADR-0050](docs/adr/ADR-0050-verified-in-app-self-update.md)).
- Release assets are picked per install kind (AppImage, `.deb`, Windows installer, with architecture tokens) and checked against the release `SHA256SUMS`. A release without a matching checksum is refused instead of installed.
- AppImage updates replace the running file atomically and relaunch it. A `.deb` install hands off to a detached helper that waits for exit and then runs `pkexec` plus `apt-get`/`dpkg`. Windows runs the Inno Setup installer silently. Source checkouts stay non-updatable.

### Fixed
- **View Release** did nothing because `UpdateToast.qml` bound to the `AppController` singleton without `import App 1.0`, so both handlers raised `ReferenceError`.
- External links now open through `utils/external_url.py`, which runs `gio`/`xdg-open` with a repaired environment. Packaged builds exported a bundled `LD_LIBRARY_PATH`; the host `gio` then died with `undefined symbol: g_unix_mount_entry_get_options` while `QDesktopServices.openUrl` still reported success.
- The `SHA256SUMS` download now follows GitHub's asset redirect (HTTP 302), which previously made every install unverifiable.
- The generated `/bin/sh` update helper quotes paths with `Path.as_posix()`, so it stays valid POSIX even when produced on Windows.

### Changed
- The app-update tests now exercise the Linux opener chain and POSIX shell helper on any host, so the Windows CI job covers them too.

## [2.14.0] - 2026-10-28

### Changes
- Release version bump.

## [2.13.4] - 2026-10-26

### Changes
- Release version bump.

## [2.13.3] - 2026-10-21

### Fixed
- Inspector controls now expose accessible names: the command name field, the image zoom percentage, and the annotation text overlay. The decorative collapse chevrons in the Metadata and Documentation headers are hidden from assistive technology, which already sees the header as the labelled toggle. The live audit drops from six unnamed controls to zero across all four views.
- `scripts/release.py` now aborts before touching version files when the clone has no `user.name`/`user.email`, instead of failing later at `git commit` with every version already bumped.

## [2.13.2] - 2026-10-21

### Fixed
- Window state now remembers whether the window was maximized and restores it on launch. Position persistence is skipped on Wayland, where the compositor owns placement.
- MCP tool calls emit exactly one `mcp_tool_call` event, now carrying `ok` and `duration_ms`.
- Normal list rows are tighter (40 px) with a 28 px icon.

### Changed
- MCP visual captures render the real UI offscreen in the background by default, so screenshots no longer steal focus or switch the view.
- OpenCode's MCP configuration now uses the headless mode.
- README gained a feature index covering updates, the MCP bridge, and accessibility.

### Documentation
- Release, app-update, MCP, and API docs refreshed; docs links and ADR anchors repaired.
- Release preflight tests no longer depend on the checkout directory name or leak delayed npm installs.

## [2.13.1] - 2026-10-20

### Fixed
- The app now checks GitHub Releases for a newer SkillManager on its own: ~4 seconds after launch, then once a day, in addition to the Settings button. A newer version raises a bottom-right toast with **View Release** ([ADR-0044](docs/adr/ADR-0044-automatic-app-release-checks.md)).
- Development builds no longer mark the update check as completed, so Settings can't report "Up to Date" for a check that never ran.
- Skill-package auto-update no longer re-promotes the same folder every scan: package ids now include install arguments, and a destination that already holds the managed folder counts as done. Stops the repeated `Could not promote package storage` failures and the perpetual outdated count.

### Changed
- The Settings update button stays enabled after an up-to-date result, so the check can be repeated.

## [2.13.0] - 2026-10-19

### Changes
- Release version bump.

## [2.12.1] - 2026-10-18

### Changes
- Release version bump.

## [2.12.0] - 2026-10-17

### Changes
- Release version bump.

## [2.11.2] - 2026-09-25

### Changes
- Release version bump.

## [2.11.1] - 2026-09-25

### Changes
- Release version bump.

## [2.11.0] - 2026-09-25

### Changes
- Release version bump.

## [2.10.1] - 2026-09-20

### Changes
- Release version bump.

## [2.10.0] - 2026-09-20

### Changes
- Release version bump.

## [2.9.1] - 2026-09-20

### Changes
- Release version bump.

## [2.9.0] - 2026-09-12

### Changes
- Release version bump.

## [2.8.0] - 2026-09-12

### Changes
- Release version bump.

## [2.7.2] - 2026-09-12

### Changes
- Release version bump.

## [2.7.1] - 2026-09-12

### Changes
- Release version bump.

## [2.7.0] - 2026-09-07

### Changes
- Release version bump.

## [Unreleased]

### Fixes
- Fix silent partial install for `npx skills add <repo> -g`: known global skills stores are now accepted as relocation copy sources instead of rejected as outside the staging directory (ADR-0033).
- Fix unbalanced quoting in generated package `verify_command`.

### Added
- Add `scripts/update-local.sh`: build the `.deb` from local source and install it in one command, with no GitHub download.

## [2.6.3] - 2026-09-06

### Changes
- Release version bump.

## [2.6.2] - 2026-08-31

### Changes
- Release version bump.

## [2.6.1] - 2026-08-30

### Changes
- Release version bump.

## [2.6.0] - 2026-08-30

### Changes
- Release version bump.

## [2.5.5] - 2026-08-23

### Changes
- Release version bump.

## [2.5.4] - 2026-08-23

### Changes
- Release version bump.

## [2.5.3] - 2026-08-21

### Changes
- Release version bump.

## [2.5.2] - 2026-08-21

### Changes
- Release version bump.

## [2.5.1] - 2026-08-21

### Changes
- Release version bump.

## [2.5.0] - 2026-08-21

### Changes
- Release version bump.

## [2.4.0] - 2026-08-21

### Changes
- Release version bump.

## [2.3.5] - 2026-08-21

### Changes
- Release version bump.

## [2.3.4] - 2026-08-20

### Changes
- Release version bump.

## [2.3.3] - 2026-08-20

### Changes
- Release version bump.

## [2.3.2] - 2026-08-20

### Changes
- Release version bump.

## [2.3.1] - 2026-08-19

### Changes
- Release version bump.

## [2.3.0] - 2026-08-19

### Changes
- Release version bump.

## [2.2.5] - 2026-08-19

### Changes
- Release version bump.

## [2.2.5-dev.1] - 2026-08-19

### Changes
- Release version bump.

## [2.2.4] - 2026-08-19

### Changes
- Release version bump.

## [2.2.3] - 2026-08-19

### Changes
- Release version bump.

## [2.2.2] - 2026-08-19

### Changes
- Release version bump.

## [2.2.1] - 2026-08-19

### Changes
- Release version bump.

## [2.2.0] - 2026-08-18

### Changes
- Release version bump.

## [2.1.5] - 2026-08-16

### Changes
- Release version bump.

## [2.1.4] - 2026-08-17

### Fixes
- Fix malformed package path resolution and self-heal missing leading slashes and duplicated root prefixes.
- Eliminate model incubation deadlock and delegate destruction warnings during discovery and tab transitions.
- Fix cross-platform Windows CI test regressions.

## [2.1.3] - 2026-08-16

### Changes
- Release version bump.

## [2.1.2] - 2026-08-15

### Changes
- Release version bump.

## [2.1.1] - 2026-08-15

### Changes
- Release version bump.

## [2.1.0] - 2026-08-14

### Changes
- Release version bump.

## [2.0.0] - 2026-08-14

### Changes
- Release version bump.

## Unreleased

### Features
- Silent background cache refresh: all refresh paths (watcher, poll, manual button, keyboard shortcut, rebuild cache) now run entirely on background threads with no `isLoading` flicker and no status text. The app remains fully responsive during refresh.
- Cooperative in-flight refresh cancellation: a new generation counter lets a fresh refresh cancel an in-progress one, preventing stale data from overwriting newer results.
- Add 4 diagnostic categories: `CATEGORY_REFRESH_DEBOUNCED`, `CATEGORY_REFRESH_CANCELLED`, `CATEGORY_REFRESH_COMMITTED`, `CATEGORY_REFRESH_BACKGROUND_START`, `CATEGORY_CACHE_REBUILD_ASYNC`

### Refactoring
- Introduce `PreparedModelState` dataclass + `SkillModel.replacePreparedState()` to swap a fully-computed model state in a single atomic reset, replacing the previous incremental `setSkills` / `_apply_filter` calls that ran on the main thread.
- Rewrite `DiscoveryController` pipeline: heavy work (skill construction, filter pass, search-index build, row prep, visibility) runs in `_run_pipeline` on a background thread; only the final atomic commit runs on the main thread.
- `rebuildCache()` now executes asynchronously via `BackgroundTaskRunner` instead of blocking the UI.

### Bug Fixes
- Fix batch operations (`copySelectedSkillsToClipboard`, `deleteSelectedSkills`, `archiveSelectedSkills`, `copySelectedSkillsToProject`) failing when invoked from the Quick Copy view by routing selection inspection to `quickCopyModel` when `currentView == "QuickCopy"`, preventing silent no-ops and fixing Windows CI test `test_ui_comprehensive_flow`.
- Fix newly added or updated skill packages not appearing in the Master Library view by dynamically registering package storage paths (`resolved_package_path`) with `SkillFolderWatcher` and triggering asynchronous discovery refreshes (`app.loadInitialData()`).
- Fix `DiscoveryService.discover_single()` and `_discover_single_skill_folder()` hardcoding `is_package=False`, enabling typed `is_package=True` and `project_label="Master Library"` assignment so newly discovered package skills pass `FilterEngine` criteria in the Library model.
- Fix application UI freeze and OS "Not Responding" modal during skill package addition (`addSkillPackage`) by replacing blocking subprocess retry loops with direct HTTP NPM registry lookups (`fetch_npm_registry_version`, 3.0s timeout) and fast command execution.
- Fix package version resolution failure for GitHub repository shorthand packages (e.g. `vercel-labs/find-skills`) by probing remote GitHub HTTPS repositories rather than failing over SSH Git commands.
- Support graceful fallback to `"latest"` version for valid packages when remote tags or offline registries are unavailable, preventing false-positive blocking errors on package addition.
- Fix "Cannot create delegate / Object or context destroyed during incubation" QML warning at startup by deferring `beginResetModel`/`endResetModel` via `Qt.callLater` (one event-loop tick) so QML can process `cacheBuffer = 0` before delegates are destroyed.
- Fix filter-setter re-entrancy during incubation: `_commit_prepared_state` no longer toggles the `incubating` flag at end of commit (avoids premature queue drain); only sets `incubating = True` when the model already has skills (skips on first startup).
- Connect `onAboutToMutateStructure` / `onStructureMutated` in `QuickCopyView.qml` so `cacheBuffer` is zeroed and restored around model resets (matches `LibraryView.qml` pattern).


### Tests
- Add 5 regression tests in `test_incubation_coordination.py` for `replacePreparedState` incubation deferral (deferred-when-incubating, applied-when-empty, replayed-on-ready, replayed-on-force-end, applied-when-not-incubating).
- Update 13 test files for the new `_commit_prepared_state` / `PreparedModelState` / `FilterState` API.

### Chores
- Workspace cleanup: audit `.gitignore`, archive 24 orphan conductor plans
- Add ADR-0015 (conductor root plan archival) and ADR-0016 (`.opencode` gitignore policy)
- Add `docs/HOUSEKEEPING.md` with cleanup rules and exclusion list
- Add `metadata.json` to 7 conductor tracks missing it
- Fix `docs/ARCHITECTURE.md` CI/CD section: replace release-please reference with python-semantic-release
- Update `docs/API.md`: document package add/edit JSON return types (ADR-0013/0014)
- Update `AGENTS.md`: add housekeeping pointer and `image/TODO` exclusion
- Update `README.md`: add `docs/HOUSEKEEPING.md` to documentation table
- Update `DESIGN.md`: add ADR-0003/0004/0008 cross-links

## v1.5.0

### Features
- Add 7 diagnostic categories for app update flow (app_update_check, app_update_available, app_update_up_to_date, app_update_applied, app_update_failed, app_update_skipped_dev, tuf_client_init, tuf_bundle_validation)
- Emit structured diagnostic events across check/apply/init paths in AppUpdateController and AppUpdateService
- Add post-apply bundle version validation
- Harden progress_hook for tufup signature variants (1-arg, 2-arg, zero-arg)

### Tests
- Add test_app_update_diagnostic.py (12 cases for diagnostic event emission)
- Add test_app_update_e2e.py (6 cases with local TUF repo + HTTP server)
- Add test_app_update_progress_hook.py (5 cases for hook signature variants)
- Extend test_app_update_sdet.py (+6 cases for edge cases and error paths)

### Bug Fixes
- Fix silent dev-mode skip in checkForUpdates (now emits diagnostic event)
- Fix progress_hook crash on unexpected tufup signature

## v1.1.1

### Features
- Add tests for package storage resolution and fingerprinting functionality
- Refactor skill package management to support npx

### Bug Fixes
- Enforce package storage isolation and prevent data loss

## v1.1.0

### Features
- Add TUF release publishing script and new UI components
- Enhance error handling and update logic in AppUpdateController
- Refactor DiscoveryController for synchronous discovery
- Implement testing environment setup and enhance UI components
- Improve KeySequenceCapture keyboard accessibility
- Update README with inline video and improved formatting

### Refactoring
- Improve logging setup and clean up imports across multiple modules
- Robustify build script and add missing hidden imports

## v1.0.1

### Features
- Add LICENSE file and update authorship in pyproject.toml
- Search, categorization optimization, updating process optimization

## v1.0.0

### Features
- Release 1.0 major version
- Version bump calculator implementation
- Dual-branch release strategy

## v0.5.0

### Features
- Documentation updates and release workflow improvements

### Refactoring
- Core architecture updates

## v0.4.5

### Features
- Sentinel security fixes for path traversal vulnerabilities

## v0.4.4

### Features
- Documentation and release process updates

## v0.4.3

### Features
- Release workflow improvements

## v0.4.2-dev.3

### Features
- Implement version bump calculator and update release workflow
- Sentinel security fixes

## v0.4.0

### Features
- Release workflow migration to dynamic refs
- Documentation and process updates

## v0.3.3

### Features
- Release trigger handling improvements

## v0.3.2-dev.1

### Refactoring
- Update release trigger descriptions and handling
- Sentinel security fixes
