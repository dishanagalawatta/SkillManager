# ADR-0053: TLA+ backport of the FigCraft co-design as the verified refactor target

Status: Accepted · Date: 2026-12-20 · Track: `conductor/_archive/2026-12-20/tla-codesign-backport/`

## Context

AGENTS.md rule 9 makes `design/figcraft/skill-manager-ui.figcraft` the UI
source of truth, and DESIGN-AUDIT rounds have repeatedly found app↔design
drift (phantom controls, dead destinations, unequal states) fixed by manual
deep-audits. The prototype encodes the intended logic as 29 screens + 100
overlays wired by 799 interactions / 833 actions, but nothing checked that
logic mechanically, and nothing pinned the Rust implementation to it beyond
audit.py's design-side checks and periodic screenshots.

## Decision

1. Extract the design's transition inventory scriptedly
   (`design/tla/extract_inventory.py` over `figcraft-cli convert` output;
   frozen snapshot hashed in `design/tla/inventory/`).
2. Encode the design intent in plain TLA+ (`design/tla/SkillManagerUI.tla`):
   shell navigation, per-page state, selection, dialogs/file choosers,
   toasts/dropdowns, control-enablement guards, refresh-on-navigate.
3. Verify with TLC (pinned tla2tools v1.7.4, SHA256-verified, container or
   host JRE — never host apt): bounded safety suites (global ≤8 steps,
   per-page ≤14), unbounded per-frame reachability probes (31/31),
   and an abstract unbounded liveness module for toast/rebind lifecycle.
4. Maintain `design/tla/TRACEABILITY.md` (design ↔ model ↔ Rust ↔ test +
   drift register) and refactor in slices (S1–S8) until code matches;
   completed so far: npx Pull/Check guard (D-NPX-01) and dialog WM-close
   slot clearing (D-DIALOG-01), both gated by the container UI build.
5. Any future design change re-runs extraction + audit.py + TLC in the
   same change (rule 9 procedure, now including the formal gate).

## Consequences and honest limits

- TLC proves properties of the *design model* within the stated bounds.
  It does **not** prove the Rust code equivalent to the model. Code
  conformance rests on traceability, model-shaped conformance tests at
  the pure-logic seams, audit.py, and Xvfb screenshots — the same
  evidence chain as before, now with a formal statement of intent to
  test against. Unbounded global checking exceeded 15M states at depth
  15 and is reported as residual risk, not hidden.
- The `==>` lexer quirk (both tested jar versions split `==>` in this
  environment) is worked around with `~P \/ Q`; if a future jar fixes
  it, the model remains valid either way.
- Cost: design changes now carry a TLC re-run (minutes, scripted via
  `design/tla/run-tlc.sh all`). Benefit: counterexamples instead of
  eyeballs for exclusivity/guard/reachability defects, and every drift
  item gets an ID that slices close one by one.

## Alternatives considered

- PlusCal: rejected — plain TLA+ is more reviewable for this audience.
- Model only core services (discovery/deploy/watcher): deferred — the
  co-design under dispute is the UI logic; core outcomes enter the model
  as environment choices behind toasts. A core-services model remains a
  possible follow-up (see track closeout next steps).
- Skip formalization, rely on audit.py + screenshots: status quo that
  produced repeated drift rounds; rejected.
