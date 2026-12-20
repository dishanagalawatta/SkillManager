# Master plan — TLA+ backport of the FigCraft co-design → verified refactor

Companion: `spec.md` (why/what). This file is the phase/gate map; detail lives
in `subplans/00..06`. Skills (AGENTS.md Scenario 9): `/find-skills` run at P0,
`/brainstorming`+`/concise-planning` produced this plan, `/conductor-implement`
governs P4 slices. No slice starts before its gate passes.

## Phases and gates

| Phase | Sub-plan | Output | Gate (must pass to proceed) |
|---|---|---|---|
| P0 Inventory & freeze | 00 | Scripted extraction of all frames/interactions from canonical .figcraft; drift list vs sm-ui; snapshot hash | **G0**: inventory covers 29 screens + 100 overlays, 833 actions; every frame classified (screen/overlay/reference); drift list written |
| P1 TLA+ model | 01 | `design/tla/SkillManagerUI.tla` (+ MC* cfg), variables/actions/invariants annotated with design sources | **G1**: SANY/TLC parses; every in-scope frame reachable in model or declared unreachable-by-design; every extracted navigate/openOverlay/closeOverlay edge represented or explicitly abstracted |
| P2 TLC verification | 02 | Clean TLC runs; counterexample triage log; state-count evidence | **G2**: all invariants hold, no deadlock (under fairness), liveness promises hold in bounded cfg; logs committed to `design/tla/evidence/` |
| P3 Traceability | 03 | `TRACEABILITY.md`: design element ↔ TLA+ ↔ Rust symbol ↔ test; model-based conformance tests stubbed | **G3**: zero unmapped in-scope elements on either side |
| P4 Refactor slices | 04 | Vertical slices in dependency order; design+code change in same slice (rule 9) | **G4 (per slice)**: conformance test red→green, `cargo test --workspace --exclude sm-ui` (as applicable), clippy `-D warnings`, `cargo fmt --check` |
| P5 UI verification | 05 | audit.py clean on re-exported design; Xvfb screenshots per affected view vs FigCraft frames | **G5**: both rule-9 directions green with screenshot evidence attached to the PR |
| P6 Closeout | 06 | ADR-0053, DESIGN.md/ARCHITECTURE sync, metrics + researched next steps, track archived | **G6**: full host + container gates green at settled state |

## Slice ordering inside P4 (detail in sub-plan 04)

S1 Shell/navigation + toast overlay lifecycle (app.rs) → S2 Library selection,
filters, inspector enablement, batch bar (library.rs/library_model.rs) →
S3 Deploy dialog flow ("Bring to project": Library + QuickCopy entry points,
Copy/Symlink mode, success/failure toasts) → S4 QuickCopy cards/formats/
commands/history + paste-through-input-guard (quick_copy.rs; fakes only in
tests) → S5 Snap-to-Project states (capture/crop/redact/save guards from
"Snap — No capture yet" / CaptureFirst / DrawRectFirst / PickColourFirst) →
S6 Settings (projects/sources/collections/appearance/shortcuts rebind armed
state, watching-off + portal-unavailable variants) → S7 Updates
(check/pull/download failure states + edit-package dialog) → S8 File choosers
(search view, no-forward guard) + remove-project confirmation.
Each slice: one PR, design re-export + DESIGN-AUDIT.md round in the same PR
when visuals change (rule 9), screenshots per rule 6.

## Invariant catalogue (model-level; formal statements in sub-plan 01/02)

- I1 Type: page ∈ {Library, QuickCopy, Settings, Updates}; dialog ∈
  {None, EditPackage, EditCommand, BringToProject, RemoveProjectConfirm,
  FileChooser(kind), Snap}; overlay ∈ {None} ∪ Toasts ∪ Dropdowns.
- I2 Exclusivity: at most one modal (dialog XOR file-chooser XOR snap) open;
  toast and dropdown never both visible; a dropdown never opens over a dialog.
- I3 No dead ends: from every reachable non-terminal configuration some
  action is enabled (formal audit.py dead-destination check).
- I4 Reachability: every screen frame reachable from initial Library; every
  overlay reachable from ≥1 screen that the inventory says opens it.
- I5 Enablement guards: deploy/paste/batch actions enabled only under their
  design preconditions (selection non-empty, project selected, capture exists,
  marks drawn before redact, colour picked before isolate — per overlay
  guard frames such as CaptureFirst, DrawRectFirst, PickColourFirst,
  NoProjectSelected, NoSkillSelected, NothingToDeploy).
- I6 Navigation: nav pills always enabled except where design shows
  scrollTo-self; navigate closes any open overlay/dropdown first.
- I7 Refresh-on-navigate: entering Library/QuickCopy/Updates re-reads source
  inventory (modelled as state reset of stale flags; DESIGN.md shell rule).
- L1 Liveness (bounded, fairness-stated): toast eventually dismissed
  (auto/manual); rebind-armed eventually captured or cancelled; dialog
  eventually closed by confirm/cancel. No unconditional liveness claims.

## Evidence discipline

Exact commands + exit codes + log excerpts in PRs and in
`design/tla/evidence/`; summaries are claims, not evidence. TLC logs record
explored states/diameter so bounded-checking limits stay visible. Container
reuse for GTK/Xvfb (`testing/` harness); never host desktop. Revert/reset/
checkout-discarding git commands need explicit user approval (AGENTS.md).

## Status (2026-12-20)

- [x] G0 extraction run (29 screens, 100 overlays, 833 actions; audit.py clean) + drift list (`design/tla/TRACEABILITY.md` register)
- [x] G1 model parses; 31 frame predicates + 100 overlays mapped
- [x] G2 TLC clean within stated bounds (global ≤8 steps, per-page ≤14; reachability 31/31 unbounded; abstract liveness unbounded) — see `design/tla/evidence/README.md`
- [x] G3 traceability matrix written; zero unmapped frames/overlays (conformance tests enumerated per slice, added as slices land)
- [~] G4/G5 slices: S7a npx guard (D-NPX-01) + dialog WM-close clearing (D-DIALOG-01) done, container PASS (157 tests). Second pass: S5 Snap single-instance (D-SNAP-01), S1 toast replacement (D-TOAST-01), guard-copy audit resolved incl. verbatim NpxNote (D-GUARDCOPY-01); Wayland smoke PASS, screenshot inspected. Remaining: S2 remainder (behaviour beyond copy), S8 parity note, G6 closeout; rapid-toast/double-Snap visual sequences still TODO. Third pass: copy-outcome conformance done (D-FEEDBACK-01 closed).
- [x] G6 closeout 2026-12-20: settled-state gates all green (TLC, audit.py, container, smoke, host); ADR-0053 written; residuals recorded in TRACEABILITY.md (rapid-toast drive closed in Addendum 4; Snap narrow-width clipping investigated in Addendum 5 — tiling artefact, no change). Track archived to conductor/_archive/2026-12-20/tla-codesign-backport/.
