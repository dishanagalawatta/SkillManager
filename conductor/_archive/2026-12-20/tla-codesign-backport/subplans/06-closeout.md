# Sub-plan 06 — Closeout (P6 → G6)

Owner: orchestrator. Inputs: G0–G5 evidence, merged slice PRs S1..S8.

## Steps
1. Settled-state validation, once, in order, exact outputs captured:
   `bash design/tla/run-tlc.sh` (all suites);
   `figcraft-cli convert` + `python3 design/figcraft/audit.py` (0 defects);
   `cargo test --workspace --exclude sm-ui`;
   `cargo clippy --workspace --exclude sm-ui --all-targets -- -D warnings`;
   `cargo fmt --all --check`; `bash testing/build-ui.sh`;
   `bash testing/build-package.sh` if packaging files were touched by any
   slice (expected: no) — record N/A explicitly if skipped.
2. `docs/adr/ADR-0053-tla-backport-of-figcraft-codesign.md`: context (drift
   problem), decision (FigCraft → TLA+ → TLC → traceability → slice refactor),
   consequences incl. honest limits (bounded checking ≠ proof; design-model
   verification ≠ code equivalence; conformance rests on tests+audit+
   screenshots), and the regeneration commands for future maintainers.
3. Sync DESIGN.md (verification section: TLC gate alongside existing gates)
   and docs/ARCHITECTURE.md only where slices changed architecture facts.
4. Final traceability rollup: % design elements with passing conformance
   tests; open drift items (expected: none in-scope; out-of-scope listed).
5. Executive summary per AGENTS.md: plain-language narrative + metrics table
   (frames/overlays/transitions modelled, invariants, TLC states explored,
   slices/PRs, tests added, audit counters) + deep-researched next steps
   (each with Priority, Technical Rationale, Verified Reference).
6. Archive track per conductor-manage conventions; update plan.md status
   checklist to all-green with links to evidence.

## Gate G6
All commands green at settled state (or failures proven pre-existing and
out-of-scope, with evidence); ADR-0053 merged; no protected-path diffs
(`git diff --stat` audit in the closeout PR).

## Residual risks (stated, not buried)
Bounded TLC ≠ unbounded proof (state counts published); FigCraft→model
extraction is scripted but abstraction choices are human judgement
(documented in sub-plan 01); future design edits must re-run extraction+TLC
or the model silently rots — mitigated by putting both commands in
DESIGN-AUDIT.md round template and ADR-0053.
