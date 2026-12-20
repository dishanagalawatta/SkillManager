# Sub-plan 01 — TLA+ model (P1 → G1)

Owner: orchestrator (model author), explorer lane for code facts.
Artifact: `design/tla/SkillManagerUI.tla` (+ `MC.tla`-style cfg files per
check suite; plain TLA+, no PlusCal).

## Abstraction decisions (recorded, revisable only with rationale)
- One page variable: `page ∈ {Library, QuickCopy, Settings, Updates}`;
  Snap is a dialog over QuickCopy (per e83d299 move), file choosers are
  dialogs over Settings (or over Snap for export — inventory decides).
- `dialog ∈ {None, EditPackage, EditCommand, BringToProject,
  RemoveProjectConfirm, FileChooserProject, FileChooserSource,
  FileChooserReport, Snap}` — at most one modal at a time (I2).
- `overlay ∈ {None} ∪ Toasts ∪ Dropdowns` — toasts are the 100-overlay set
  minus dropdowns (Accent/Appearance/Collection/Project/Command/Sort/Deploy
  selects) minus Rebind-armed which is modelled as overlay+`rebindArmed` flag.
- Library sub-state, abstracted to design-visible facts only:
  `libHasSkills`, `libFilter ∈ {All, StarredOnly}`, `libSearching`,
  `libSelectionEmpty` (bool; cardinality abstracted away), `libCompact`,
  `libDetailPreview` — enough to reach Empty/No-match/Search/Starred/Compact/
  Detail frames and to guard batch/deploy actions.
- Settings variants: `watchingOff`, `portalUnavailable` booleans reach the
  Watching-off / Portal-unavailable frames without modelling the portal.
- Updates variants: `updState ∈ {Idle, UpdateAvailable, CheckFailed,
  PullFailed, DownloadFailed, Catalog}` as page sub-state.
- Snap sub-state: `snapHasCapture`, `snapHasMarks`, `snapColourPicked`,
  `snapProjectSelected`, `snapCopyFailed` — guards CaptureFirst/DrawRectFirst/
  PickColourFirst/NoSnapProject/PasteSent/toast outcomes.
- Environment outcomes (service success/failure) are nondeterministic choices
  in actions (e.g. DeployConfirm → Deployed toast ∨ DeployFailed toast),
  mirroring design error overlays; core-service internals are out of model
  scope except where UI-visible (toast kind, state resets).
- Reference "All skills n/m" frames: not states; listed in README as
  content-documentation frames.

## Actions (one per design transition class, annotated with source frame+control)
Navigate(page) [nav pills, I6], ScrollSelf, OpenDialog(d) guarded by modal=None,
ConfirmDialog/CancelDialog per dialog (close + specific toast), OpenOverlay(t)
guarded by overlay=None ∧ dialog=None (dropdowns) / dialog-dependent (toasts
from dialog confirms), CloseOverlay (toast pill click; some toasts also
navigate — inventory `Overlay — X → navigate` edges), LibraryToggleStarred/
Archive/ClearSelection/Deploy…, SnapCapture/ApplyCrop/Redact/Isolate/Paste/Save
with guard toasts, RebindArm/RebindCapture/RebindCancel, FileChooserSearch/
Forward-guard/Open/Cancel, Settings toggles (compact on/off → CompactOn/
CompactOff), Updates Check/Pull/Download/Install/Remove with outcome toasts.
RefreshOnNavigate(page) folded into Navigate (I7).

## Invariants & properties
I1–I7 + L1 from plan.md, stated as TLA+ definitions; MC cfg asserts them.
Frame-reachability is checked per-frame as `<> (page=… ∧ …)` marker
properties in a separate cfg (bounded) or via TLC invariant "visited" trick —
choose visited-set invariant in cfg to keep runs short.

## Gate G1
SANY parses; TLC smoke run (tiny cfg) completes; mapping table in README:
every screen frame ↔ ≥1 reachable model state predicate; every overlay ↔
overlay value; every inventory transition class ↔ action or recorded
abstraction. Unmodelled items listed explicitly — silence is failure.
