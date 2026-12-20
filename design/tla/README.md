# TLA+ backport of the FigCraft co-design

Executable specification of SkillManager's UI/co-design logic, extracted
from the canonical FigCraft file and verified with TLC. Track:
`conductor/_archive/2026-12-20/tla-codesign-backport/` (spec, master plan, sub-plans
00–06). Decision record: `docs/adr/ADR-0053-tla-backport-of-figcraft-codesign.md`.

## Run it

```bash
bash design/tla/run-tlc.sh invariants   # bounded safety suites (5 cfgs)
bash design/tla/run-tlc.sh live         # abstract toast/rebind liveness
bash design/tla/run-tlc.sh reach        # 31 frame-reachability probes
bash design/tla/run-tlc.sh all
```

Pinned toolchain: `tla2tools.jar` v1.7.4 (SHA256
`936a262061c914694dfd669a543be24573c45d5aa0ff20a8b96b23d01e050e88`,
auto-fetched to `tools/` (gitignored) and hash-checked) on a host JRE ≥17
if present, else `docker run eclipse-temurin:21-jre`. Nothing is installed
on the host. Logs land in `evidence/`; rollup in `evidence/README.md`.

Regenerate the design inventory after any FigCraft change (rule 9):

```bash
figcraft-cli convert design/figcraft/skill-manager-ui.figcraft /tmp/converted.json
python3 design/figcraft/audit.py /tmp/converted.json
python3 design/tla/extract_inventory.py /tmp/converted.json
```

## Contents

| File | What |
|---|---|
| `SkillManagerUI.tla` | Full model: shell, Library, QuickCopy+Snap, Settings, Updates, dialogs/choosers, 90 toasts + 10 dropdowns, invariants I1–I7 probes |
| `ToastLifecycle.tla` | Abstract unbounded liveness check (toast dismiss / rebind capture-cancel) |
| `MCInvariants.cfg`, `MCBound{Lib,Qc,Set,Upd}.cfg` | Bounded safety suites (global ≤8 steps; per-page ≤14) |
| `MCLive.cfg` | Liveness properties for ToastLifecycle |
| `run-tlc.sh` | Pinned runner + reachability probes (generates ReachProbe modules) |
| `extract_inventory.py`, `inventory/` | Scripted FigCraft → transition inventory (833 actions) |
| `TRACEABILITY.md` | Design ↔ model ↔ Rust map + drift register (D-NPX-01, D-DIALOG-01 fixed; D-SNAP-01, D-TOAST-01, D-GUARDCOPY-01 open) |
| `evidence/` | TLC logs + rollup + counterexample triage |

## Modelling notes (read before editing)

- Frame ids are ASCII-sanitized (`—` → `-`, `·` → `-`): SANY rejects
  non-ASCII string literals. 31 modelled frames = all non-reference
  frames; reference frames (Icon Library, Logo & Brand, logo, paged
  "All skills n/m") are documentation, not states.
- Implications are written `~P \/ Q`, not `==>`: in this environment
  both the v1.7.4 and v1.8.0 jars' SANY lexers split `==>` as `==`+`>`
  (parse errors reproduced on minimal specs). `<=>` and `~>` are fine.
- A `step` counter bounds the safety suites (see evidence README for
  the honest bounded-checking statement). `Next == NextRaw /\ step' =
  step+1`; actions must not prime `step` themselves.
- TLC under a VIEW cannot evaluate this spec's fairness formulas
  (Vars includes the hidden step counter) — hence the separate
  ToastLifecycle module for liveness.
- Changing the design: re-run extraction + audit + TLC; update
  TRACEABILITY rows in the same change (AGENTS.md rule 9).
