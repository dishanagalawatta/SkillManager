# Sub-plan 03 — Traceability & conformance tests (P3 → G3)

Owner: orchestrator + fixer lane (mechanical test scaffolding only).
Artifact: `design/tla/TRACEABILITY.md` (generated tables checked in, script
`design/tla/build_traceability.py` regenerates the mechanical parts).

## Matrix schema (one row per design element)
`ID | FigCraft frame/control (source) | Inventory edge/action | TLA+ action/invariant | Rust file:symbol | Test (existing/new) | Status (match/drift D-xx/fixed)`
Rows seeded from: 29 screens, 100 overlays, 516 distinct frame transitions,
plus code-side behaviours with no design element (reverse rows, marked
"code-only — justify or remove").

## Conformance-test strategy (model-based, bounded)
- sm-ui pure model layers (`*_model.rs`) are the test seam: for each TLA+
  action sequence in the trace, a Rust unit test drives the model with the
  same message sequence and asserts the same abstract post-state (page,
  dialog, overlay/toast kind, enablement). Toast *kinds* — not literal
  strings — are the assertable surface; literal copy is covered by audit.py
  label checks + screenshots.
- Where a view has no pure model yet (dialogs wired directly in view code),
  the slice (sub-plan 04) first extracts the model — that extraction is part
  of the slice, test-first.
- Core-service outcomes behind toasts (deploy copy/symlink, paste guard,
  updates pull) are tested at service level with fakes
  (`FakeCommandRunner`); UI tests assert only that success/failure maps to
  the design's toast. Never live clipboard/input in tests (AGENTS.md rule 4;
  live tests stay `#[ignore]`).
- Naming: `conformance_<tla_action>_…` so failures grep back to the model.

## Gate G3
Zero rows in "unmapped" either direction for in-scope slices; every drift
item D-xx has a row; test list exists (red tests may precede their slice fix,
but must be enumerated with slice IDs from sub-plan 04).
