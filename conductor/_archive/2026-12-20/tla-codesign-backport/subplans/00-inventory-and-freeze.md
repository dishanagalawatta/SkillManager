# Sub-plan 00 — Inventory & freeze (P0 → G0)

Owner: explorer lane (read-only) + orchestrator extraction scripts.
Inputs: canonical `design/figcraft/skill-manager-ui.figcraft` (working-tree,
frozen by SHA256 at G0), `design/figcraft/audit.py`, DESIGN.md,
docs/ARCHITECTURE.md, ADR-0052, `crates/sm-ui/src/*`.

## Steps
1. Freeze: record SHA256 + node count of canonical file in
   `design/tla/inventory/source.json`. Confirm `.UNSAVED-RECOVERY` file is
   superseded (older sliced frames) and excluded. Neither file modified.
2. Convert: `figcraft-cli convert … converted.json`; run audit.py (expect the
   2026-12-20 baseline: pages 10, frames 129 = 29 screens + 100 overlays,
   interactions 799, actions 833, all zero-defect counters).
3. Extract transition inventory with a checked-in script
   (`design/tla/extract_inventory.py`): for every node interaction, resolve
   source frame (ancestor), action type (navigate/openOverlay/closeOverlay/
   scrollTo), destination frame, control name, trigger. Output
   `design/tla/inventory/transitions.json` + human summary grouped by source
   frame (the 2026-12-20 run found 516 distinct frame-level transitions).
4. Classify frames: screens (29), overlays (100: toasts, dropdowns, rebind
   armed, chooser view), reference-only ("All skills n/m" paged frames —
   audit-excluded, listed in audit.py Round-20 unreachable set; modelled as
   documentation of list contents, not states).
5. Code inventory (explorer): per sm-ui file — Relm4 model/view split, state
   variables, messages, guards/enablement, dialog/toast mechanics, with
   file:line references; same for core actions reachable from UI
   (deploy, quick-copy paste via input_guard, refresh, updates).
6. Drift list `design/tla/inventory/DRIFT.md`: design-only controls (phantom),
   code-only behaviours (undocumented), mismatched labels/destinations/
   enablement, missing states. Each item gets an ID (D-01…) consumed by
   sub-plan 03/04.

## Gate G0
Inventory counts match audit.py; every frame classified; drift list has IDs;
hash recorded. Modelling a moving target is forbidden — after G0 the design
changes only via rule-9 refactor slices (which re-run this extraction).
