# ADR-0052: GTK Design System and View Restyle

> Status: **Accepted** | Date: 2026-12-17 | Owner: @DIKKA
> Supersedes: none. Builds on [ADR-0051](ADR-0051-rust-wayland-rewrite.md).

## Context

The Rust rewrite shipped a working GTK4/libadwaita UI, but each view styled
itself ad hoc: spacing, surfaces, row treatments, badges and dialogs differed
between Library, QuickCopy, Settings and Updates. The Python-era design
document and QML token tables no longer described the shipping application.

A FigCraft redesign prototype (`design/figcraft/`) established a consistent
visual language: card surfaces, avatar tiles, pill controls, compact metadata,
clear section hierarchy, inline failure states and dialog cards. The prototype
was reviewed against the real views and audited for bounds, contrast, target
size and dead interactions before implementation.

## Decision

1. **One semantic stylesheet.** `crates/sm-ui/src/theme.rs` remains the only
   module allowed to contain colour values. It generates semantic classes from
   adaptive libadwaita named colours (`card_bg_color`, `accent_bg_color`,
   `view_fg_color`, `error_color`, …) so light/dark and accent changes flow
   automatically. Widget CSS must not contain hex/rgb literals; the no-literal
   invariant is unit-tested.
2. **Shared presentation helpers.** `crates/sm-ui/src/ui_kit.rs` owns avatar
   tiles (initials + deterministic colour class), icon badges/buttons, section
   headings and card containers. Views compose these instead of duplicating
   widget trees.
3. **Restyle every real surface, not a parallel demo.** Shell/navigation,
   Library (split view, rows, inspector, batch bar, empty/no-match states),
   QuickCopy, Settings, Updates and the Snap/Edit command/Edit package dialogs
   use the shared classes and helpers. Functional behaviour, messages and
   persistence stay unchanged.
4. **No invented navigation.** Controls shown in the prototype that the real
   app does not own (for example separate "All skills" or "Clipboard history"
   pages) are not added as dead links; the existing real controls are restyled.
5. **Verification is visual and executable.** `bash testing/build-ui.sh` runs
   fmt/tests/clippy in the Ubuntu 24.04 container. GUI changes are built with
   `--features gui` in that container and screenshot under Xvfb; the host
   desktop session is never used for GUI verification.
6. **Design artifacts are versioned.** The prototype, PNG exports and
   `DESIGN-AUDIT.md` live under `design/figcraft/` so later changes can be
   compared against the reviewed source.

## Consequences

- Positive: consistent hierarchy and controls across all pages; theme changes
  are one-file edits; light/dark and accent settings are honoured everywhere;
  reusable helpers reduce widget duplication; design evidence is reviewable.
- Trade-offs: `theme.rs` grows as the single styling surface; visual review is
  required for layout changes because GTK allocation differs from HTML; the
  design source adds binary prototype exports to the repository.
- Verification: 152 `sm-ui` unit tests, clippy `-D warnings` and fmt are clean
  in the 24.04 container; real views (including dark scheme, grouped,
  multi-select, no-match, empty, dialogs) were captured under Xvfb. Moderated
  participant usability testing has **not** run yet; automated/audit evidence
  must not be presented as participant evidence.

## References

- [`DESIGN.md`](../../DESIGN.md) — current design system and surfaces
- [`design/figcraft/DESIGN-AUDIT.md`](../../design/figcraft/DESIGN-AUDIT.md) — prototype audit + Round-12 implementation evidence
- [`docs/ARCHITECTURE.md`](../ARCHITECTURE.md) — crate map and data flows
