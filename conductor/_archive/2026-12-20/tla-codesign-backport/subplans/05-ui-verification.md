# Sub-plan 05 — UI verification, both directions (P5 → G5)

Owner: designer lane for FigCraft work; orchestrator for evidence assembly.
Authority: AGENTS.md rules 6 + 9. Visual evidence overrides property values;
no ad-hoc widget harnesses; never host desktop session.

## Direction A — design integrity (after any design change)
1. `figcraft-cli convert design/figcraft/skill-manager-ui.figcraft <out>.json`
2. `python3 design/figcraft/audit.py <out>.json` → must report 0 mismatches,
   0 overlaps, 0 dead destinations, 0 unreachable (baseline 2026-12-20:
   pages 10, frames 129, interactions 799, actions 833).
3. Re-run inventory extraction (sub-plan 00 script) — diff transitions.json;
   any new/removed edge needs a traceability row + TLA+ update + TLC re-run.
4. Re-export affected PNGs + prototype.html; add round to
   `design/figcraft/DESIGN-AUDIT.md`.

## Direction B — real app vs frames (after any code/layout/text change)
1. `bash testing/build-ui.sh` (container: fmt check, sm-ui tests, clippy).
2. Build `--features gui` in container, run under Xvfb (testing/ harness,
   reused container), screenshot every affected view/state (incl. dialog and
   toast states the slice touches — drive via the app's own flows, not
   synthetic global input; in-app test hooks only if already present).
3. Frame-by-frame compare vs FigCraft frames: layout, visibility, copy,
   selected/enabled states. Record pass/fail per frame in the PR; mismatches
   fixed on whichever side is wrong (then Direction A re-run if design moved).

## Evidence bundle per slice
audit.py output block, TLC log references (if model changed), screenshot
filenames, exact commands + exit codes. Stored with the PR; key numbers
summarised in `design/tla/evidence/README.md` rollup at closeout.

## Gate G5
Both directions green for the slice's frames; zero unexplained diffs.
A slice that changes only pure model logic (no visuals) may mark Direction B
"N/A — no layout/visibility/text change" with the reason recorded.
