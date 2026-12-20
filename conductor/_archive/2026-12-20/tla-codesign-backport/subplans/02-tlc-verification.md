# Sub-plan 02 — TLC verification (P2 → G2)

Owner: orchestrator. Artifact: `design/tla/run-tlc.sh`, `design/tla/evidence/`.

## Toolchain (pinned, no host apt)
- `tla2tools.jar` v1.7.4 from tlaplus GitHub releases, SHA256
  `936a262061c914694dfd669a543be24573c45d5aa0ff20a8b96b23d01e050e88`
  (verified at download 2026-12-20; runner re-checks hash, fetches to
  `design/tla/tools/` (gitignored) if absent).
- JRE ≥ 17: container `eclipse-temurin:21-jre` via docker if host has no
  java (host checked 2026-12-20: none); runner auto-selects host java →
  docker → clear error. Never `apt install` on host.
- Runner: `bash design/tla/run-tlc.sh [cfg…]`; writes logs+summary to
  `design/tla/evidence/<date>-<cfg>.log`, prints explored states, diameter,
  wall time, exit code. Non-zero TLC exit = red gate, full stop.

## Check suites (one cfg per suite, small state spaces first)
- MCType: I1 type invariants.
- MCExcl: I2 exclusivity + I6 (navigate clears overlay; nothing opens over
  dialog except its own confirm-toast path).
- MCDead: I3 deadlock-freedom (TLC `-deadlock` check inverted: PASS means no
  dead-end states; terminal-free model so any deadlock is a design bug).
- MCReach: I4 — visited-frame invariant (all 29 screens + modelled overlays
  visited) as a single TLC run with a `Visited` history variable bounded by
  the frame set; failure prints the unvisited remainder.
- MCGuard: I5 enablement — actions with false preconditions must be disabled:
  encoded structurally (guards in actions) + audit-style property over
  `ENABLED` in a few probe states via TLC `PROPERTIES` on invariant
  `GuardSoundness` (e.g. `snapHasCapture = FALSE ⇒ Paste leads only to
  CaptureFirst`).
- MCLive: L1 under weak fairness on CloseOverlay/RebindCapture/RebindCancel.
  Implemented as abstract module `ToastLifecycle.tla` (unbounded, 5 states):
  TLC cannot temporally check the full model under a VIEW because the
  fairness formulas range over `Vars` including the hidden step counter
  (observed exception, 2026-12-20). Guards are copied from the full model;
  the module proves the lifecycle pattern, labelled as abstraction check.

## Counterexample protocol
Each violation: save trace to evidence/, classify (design-bug → fix FigCraft
+ re-export under rule 9 first; model-bug → fix model; intended → add
assumption + ADR note). Weakening an invariant to go green requires a written
rationale in the triage log and my explicit sign-off in the PR. Re-run full
suites after every fix; budgets: each suite < ~2M states / < 10 min on this
host; if exploded, re-abstract (sub-plan 01) — never silently drop checks.

## Gate G2
All suites exit 0 on the frozen G0 design snapshot; evidence logs committed;
state counts recorded in `design/tla/evidence/README.md` summary table.
