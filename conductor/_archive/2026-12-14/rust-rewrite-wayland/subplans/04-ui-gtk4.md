# Sub-plan 04 — `sm-ui` GTK4 + libadwaita + Relm4 (Phases 4–5, lanes 04a–04d)

Depends: 00 S4 skeleton (seed), 01a types, 02 service traits (fakes ok).
**Fallback clause:** if kickoff Q1 selects iced/Slint instead of GTK, this
sub-plan is rewritten before lane 04a starts — platform constraints in spec §4
(clipboard/hotkeys/a11y on Mutter) then become explicit adapter work in 03.

## Design system mapping (Theme.qml → GTK)

- [ ] Extract palette/spacing/typography tokens from `Theme.qml` into
  `sm-ui/src/theme.rs`: `AdwStyleManager` + generated CSS `@define-color`
  tokens (no hardcoded hex in widgets — same rule as AGENTS.md QML tokens).
- [ ] Component kit parity: pill ribbons → `GtkBox` in `AdwBin` with
  `border-radius: 24px` + 4px inner margins (AGENTS ribbon rules carried
  over); glass buttons → `AdwButton`/`GtkButton` icon buttons (solar icon
  set re-hosted as `image`/symbolic icons — extract SVGs from `assets/ui`).
- [ ] Accessibility role matrix (ADR-0031) → native GTK: toggles =
  `GtkToggleButton`/`AdwSwitch` with `checkable` semantics; tabs/views =
  `AdwViewStack` + `AdwViewSwitcher` (PageTab equivalent via `GtkAccessible`
  interface); accessible names never empty (same fallback chain); tooltips
  focus-visible. Every interactive widget keyboard-reachable, visible focus.

## Lanes (parallel after 04a)

- [ ] **04a Shell + theme + app** (seed from 00 S4): `AdwApplicationWindow` +
  `AdwNavigationSplitView` (sidebar Library/QuickCopy/Settings/Updates),
  `AdwHeaderBar`, window-state persistence (`UIStateRecord`), GApplication
  activation actions (`--activate`), cached-view-host equivalent
  (`AdwStack` keeps pages alive — ADR-0048), reduced-motion respect
  (`AdwStyleManager` + settings), compact-rows pref.
- [ ] **04b Library + Inspector** (F1/F2): `GtkListView` + `gio::ListStore`
  virtualized model (filter/sort via `GtkFilter`/`GtkSorter` or core-driven
  model updates), multi-select single-tab-stop (ADR-0035), skill rows
  (star/archive state), inspector pane (preview render, metadata,
  references, annotations view/edit), category headers, search entry with
  debounced core query, keyboard reorder (ADR-0034) where applicable.
- [ ] **04c QuickCopy + commands** (F3/F4): project cycler, per-client format
  pills, copy actions (→ ClipboardPort, with verify feedback), command
  composer/editor dialogs, carry-skills dialog (ADR-0036 batching),
  emoji/icon picker port (keep scope: reuse GTK emoji chooser first).
- [ ] **04d Settings + Updates + dialogs + tasks** (F5–F7 UI, F9, F11):
  settings pages (sources/projects/shortcuts incl. 03 hotkey guidance,
  appearance, behaviour), packages hub list/install/update UI, git-sync
  review dialog (stale-only diff list), updates view + toast
  (`AdwToast` with Update Now action), tasks panel + inline composer
  (ADR-0049), confirm/archive/missing-skills dialogs.

## Wiring rules (copied lessons from Python era)

- UI holds **view-models only**; all behaviour calls `sm-core` services.
  Translating Relm4 `Msg` → service call → `Msg` is the only pattern;
  no blocking work on the main loop (service calls on Tokio, results via
  channel) — replaces `joblib`/`BackgroundTaskRunner`.
- Selection persistence + shutdown sync (ADR-0025): persist `UIStateRecord`
  on selection change (debounced) and on `close-request`.
- No QML: no `cacheBuffer`/incubation class of bugs; GTK disposal is
  reference-counted — still audit `glib` clone lifetimes in review.

## Verification (replaces AGENTS rule 6 QML procedure)

- [ ] Real-app screenshots on Ubuntu Wayland host for **every** affected view
  (portal screenshot via own ScreenshotPort), `look_at` review, view-match
  confirmation — property/log evidence never overrides visual clipping.
- [ ] Keyboard-only walkthrough + screen-reader spot check (Orca) per view.
- [ ] Model/view-model unit tests per component (Relm4 makes this cheap);
  screenshot smoke in `weston` headless CI is best-effort, never a gate.

Gate per lane: clippy/fmt/nextest for `sm-ui`; visual evidence attached.
