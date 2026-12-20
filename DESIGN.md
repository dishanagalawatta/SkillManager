# System Design

> Status: **Current** | Last reviewed: 2026-12-17
> Applies to the Rust/GTK application. The pre-rewrite Python/PySide6 design is
> historical and lives in git history (see [ADR-0051](docs/adr/ADR-0051-rust-wayland-rewrite.md)).
> UI decision record: [ADR-0052](docs/adr/ADR-0052-gtk-design-system-and-view-restyle.md).

SkillManager is a Rust 2024 workspace with a GTK 4 + libadwaita + Relm4
presentation layer, targeting Ubuntu 24.04+ Wayland only. The full crate map
and data flows are in [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md).

## Design system

### Tokens (`crates/sm-ui/src/theme.rs`)

`theme.rs` is the **only** module allowed to contain colour values. It
generates one stylesheet of semantic classes built from libadwaita *named*
colours (`window_bg_color`, `card_bg_color`, `accent_bg_color`, `view_fg_color`,
`error_color`, `warning_color`, `success_color`, plus the blue/green/orange/
purple/yellow palette entries). Every colour flips with the light/dark scheme;
there are no hex or rgb literals in the generated widget CSS (unit-tested).
The accent picker uses a separate `accent_css()` provider because the
libadwaita 1.5 bindings expose no accent setter.

Widgets reference classes, never raw colours:

| Group | Classes |
|---|---|
| Surfaces | `sm-card`, `sm-card-row`, `sm-card-list`, `sm-content-card`, `sm-placeholder-card`, `sm-status-panel`, `sm-dialog-surface` |
| Rows | `sk-row`, `sm-row-selected`, `sm-group-header`, `sm-row-error`, `sm-archived` |
| Avatars/badges | `sm-avatar` + `sm-avatar-{blue,green,orange,purple,yellow}`, `sm-avatar-large`, `sm-badge*`, `sm-update-pill` |
| Controls | `sm-pill`, `sm-outline`, `sm-soft-destructive`, `sm-soft-accent`, `sm-format-button`, `sm-link-button`, `sm-link-destructive`, `sm-nav-button` |
| Type/metadata | `sm-page-heading`, `sm-card-title`, `sm-section-heading`, `sm-metadata-label`, `sm-page-subtitle`, `sm-field-label`, `sm-file-chip`, `sm-skill-detail` |

### Shared widgets (`crates/sm-ui/src/ui_kit.rs`)

Reusable presentation helpers keep views consistent: `avatar_tile`/`apply_avatar`
(initials + deterministic colour class), `icon_badge`, `icon_button`,
`section_heading`, and `card`. Pure helpers (`initials`, `avatar_class`) are
unit-tested.

### Surfaces

- **Shell** (`app.rs`): 1280×800 default window, brand block, pill navigation
  with selected state, persistent watching-off banner, toast overlay.
  Navigating to Library, QuickCopy or Updates re-reads their source-backed
  inventory (refresh-on-navigate), so changes made on another page appear
  without a restart.
- **Library** (`library.rs`): adaptive `AdwNavigationSplitView`; the
  project-agnostic skill store — search and filter pills (starred/archived/
  group-by-category, sort by name/path, collections), virtualised avatar
  rows with star/archived state, grouped headers, multi-select batch bar,
  and an inspector with metadata, rendered Contents, references,
  annotations and skill actions. Bringing a skill into a project lives
  here as **Deploy** (inspector/batch dialog: target project + Copy/Symlink
  mode, reusing the QuickCopy deploy path), restoring the legacy
  copy-to-project flow. Empty inventory expands to a full-pane first-run
  state; a no-match state offers **Clear search & filters** (resets query,
  toggles and the collection filter).
- **QuickCopy** (`quick_copy.rs`): skill cards with selected accent, client
  format pills, command chips, deploy controls, status panel and clipboard
  history.
- **Settings** (`settings.rs`): two-column cards for Projects/Skill sources and
  Collections/Appearance/Library, a full-width Keyboard Shortcuts card, and
  Project Tasks + Diagnostics below. Reference copying lives only in
  QuickCopy (where the per-client format picker is); the Library inspector
  and batch bar have no copy buttons.
- **Updates** (`updates.rs`): hero version card, package cards with inline
  errors/updates, catalog cards, notification dots and icon actions.
- **Dialogs** (`library.rs`, `quick_copy.rs`, `updates.rs`): opaque card
  surface, labelled fields, equal-width actions; Snap to Project keeps its
  capture/crop/redact/colour-inspector workflow.

### Theming and accessibility

Appearance settings select System/Light/Dark, accent colour and font; the
Library card holds the compact-rows density switch (compact mode adds
`sm-compact` to the library list). Controls use native
GTK roles and accessible names; icon-only buttons carry tooltips and
accessible labels. Decorative images are marked as presentation.

## Architectural patterns

### Ports and adapters

`sm-domain` holds pure types and port traits; `sm-core` implements services
against those traits; `sm-store` (SQLite/FTS5) and `sm-platform` (wl-copy,
ydotool, portals, git, keyring, notifications, screenshots) are adapters.
`sm-ui` and `sm-mcp` consume services; `sm-app` wires the concretes. Core never
imports GTK, SQLite or subprocess crates.

### Relm4 components

Each page is a Relm4 component with an init payload, messages and a pure model
layer where possible. View code calls `sm-core` services; blocking ports run
through `spawn_blocking` at the app layer so the GTK main loop never blocks.
Persisted settings (last page, appearance, density, shortcuts) flow through
`sm-core`/`sm-store`, not widget state.

### Store and search

One SQLite database at `~/.local/share/skill-manager/skill-manager.db` (WAL,
append-only `user_version` migrations, FTS5). Skills remain `SKILL.md` files in
the user's repositories; the store indexes metadata and bodies.

### Verification

- Headless gate: `bash testing/build-ui.sh` — `cargo fmt --check`,
  `cargo test -p sm-ui`, `cargo clippy -D warnings` in the Ubuntu 24.04
  container (GTK 4.14 / libadwaita 1.5).
- Host crates: `cargo test --workspace --exclude sm-ui`.
- GUI: build `--features gui` in the container and screenshot the real app
  under Xvfb; never run GUI verification against the host desktop session.
  Design evidence lives in [`design/figcraft/`](design/figcraft/) and
  [`design/figcraft/DESIGN-AUDIT.md`](design/figcraft/DESIGN-AUDIT.md).
- Formal spec: `bash design/tla/run-tlc.sh all` — TLC safety invariants
  (bounded), frame-reachability probes and abstract liveness for the
  FigCraft co-design model; evidence in `design/tla/evidence/`
  (ADR-0053).
- Packaging: `bash testing/build-package.sh` builds the `.deb` (with an `ldd`
  GTK gate) and a best-effort AppImage into `dist/rust/`.

## ADR cross-references

| ADR | Decision | Impact |
|-----|----------|--------|
| ADR-0043 | PR-gated `main`, manual releases | Branch + PR workflow |
| ADR-0045 | MCP write containment / injection guard | MCP tool boundaries |
| ADR-0046 | Schema-versioned cache index | Store migrations |
| ADR-0047 | Common side-panel shell | Superseded by the Rust shell |
| ADR-0048 | Cached view host | Superseded by Relm4 page components |
| ADR-0050 | Verified in-app self-update | Release check/download hand-off |
| ADR-0051 | Rust rewrite for Ubuntu Wayland | Workspace, crates, platform scope |
| ADR-0052 | GTK design system and view restyle | `theme.rs`, `ui_kit.rs`, all views |
