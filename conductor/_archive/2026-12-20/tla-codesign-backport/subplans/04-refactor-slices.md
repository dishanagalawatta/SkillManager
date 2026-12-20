# Sub-plan 04 — Refactor slices (P4 → G4 per slice, P5 → G5)

Owner: fixer/designer lanes per slice (disjoint write scopes, orchestrator
reconciles); final validation by orchestrator at settled state.
Branch+PR per slice (protected main, Conventional Commits). Design and code
change in the same PR when a slice alters visuals/text (rule 9); re-export
PNGs/prototype.html and record the round in DESIGN-AUDIT.md in that PR.

## Slice template (every slice)
1. Pick traceability rows (sub-plan 03) + drift IDs in scope.
2. Write/adjust conformance tests → red (evidence: failing output).
3. Minimal refactor to verified design; extract pure model first if missing.
   Zero patch-ups (Scenario 9): rename/remove legacy branches the design
   contradicts; no shims beside old paths.
4. Slice gates: focused tests (`cargo test -p <crate>`), then
   `cargo test --workspace --exclude sm-ui` if core touched, clippy
   `-D warnings`, `cargo fmt --check`. sm-ui always via container gate.
5. If visuals/text changed: sub-plan 05 evidence (audit.py + Xvfb shots).
6. PR description carries the traceability rows closed + exact commands/exits.

## Slices (dependency order)
- **S1 Shell & toast lifecycle** (app.rs): nav pills, refresh-on-navigate,
  single-toast overlay, watching-off banner. Foundation for all overlays.
- **S2 Library** (library.rs, library_model.rs): filters/starred/search
  states, selection + batch bar enablement, inspector actions, compact rows,
  empty/no-match states, clear-search reset. Largest slice; split PRs by
  sub-state if needed (still one traceability cluster).
- **S3 Deploy flow** (library inspector/batch + quick_copy deploy path):
  "Bring to project" dialog (project select, Copy/Symlink), Deployed/
  failure toasts, NothingToDeploy/NoProjectSelected guards.
- **S4 QuickCopy** (quick_copy.rs, quick_copy_model.rs): cards, format pills,
  command chips/dialogs (Edit Command, CommandCreated/Edited/NameEmpty),
  clipboard history, copy/paste-sent through `sm_platform::input_guard`
  (fakes in tests only), Snap entry point (e83d299 placement preserved).
- **S5 Snap to Project** (dialog over QuickCopy): capture/crop/redact/
  isolate/colour-inspector/save/paste guards (CaptureFirst, DrawRectFirst,
  PickColourFirst, NoSnapProject, CaptureFailed→copy-failed frame),
  PasteSent only via input guard.
- **S6 Settings** (settings.rs, settings_model.rs, tasks_model.rs): projects/
  sources/collections, appearance/accent/font dropdowns+toasts, compact
  toggle, shortcuts list + rebind-armed/capture/cancel + resets, tasks
  composer/checkboxes, diagnostics copy/export, watching-off &
  portal-unavailable variants, remove-project confirmation dialog.
- **S7 Updates** (updates.rs): package cards + check/pull/download/install/
  remove outcomes and failure frames, catalog, Edit Package dialog,
  up-to-date/available states, notification dots.
- **S8 File choosers** (shared): project/source/report kinds, search view,
  forward-guard (NoForward), chooser-failure/not-a-folder toasts.
Order rationale: S1 unblocks overlay semantics everywhere; S2–S3 share the
library selection model; S8 last (shared but low interaction with others).

## Hard rules inside slices
Protected paths untouched; sm-store migrations append-only; rmcp pin intact;
no hex colours in widgets (theme.rs only); accessible names never empty;
blocking ports via `spawn_blocking` at app layer (rule 5); FigCraft is source
of truth — if code and design disagree and the TLA+ verification of the
design is green, code moves (design bug → fix design first, re-verify TCL).

## Gate G4/G5 per slice
As in template step 4–5. A slice with red gates does not merge; the next
slice does not start on top of it.
