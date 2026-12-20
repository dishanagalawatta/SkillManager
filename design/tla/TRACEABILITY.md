# Traceability — FigCraft co-design ↔ TLA+ model ↔ Rust code

Generated from the frozen inventory (`design/tla/inventory/transitions.json`:
833 actions, 516 distinct frame transitions, types navigate 248 /
openOverlay 434 / closeOverlay 140 / scrollTo 11) and the sm-ui code
inventory (explorer lane, 2026-12-20). Frame names below are FigCraft
names; the model's ASCII ids replace `—` with `-` and `·` with `-`.

Coverage summary: 31/31 modelled screen frames reachable in TLA+
(probes, evidence/reach-*.log); 100/100 overlay frames present in the
model's Toasts(90)+Dropdowns(10) sets and each assigned by ≥1 action;
design-side audit.py clean (0 mismatched/dead/unreachable).

## Frame → model → code map

| FigCraft frame(s) | TLA+ encoding | Rust owner |
|---|---|---|
| Library — Main Window / Empty / No match / Search / Starred only / Compact rows / Detail · No preview | `page=Library` + hasSkills/libNoMatch/libSearching/libStarredOnly/libCompact/libDetailNoPreview (CurrentFrame precedence) | `library.rs` (component), `library_model.rs` (filters `apply_library_filters:250`, `batch_bar_visible:368`) |
| Dialog — Bring to project | `dialog=BringToProject`, OpenBring/OpenBringGuard/BringConfirm/BringCancel | `library.rs:841 open_deploy_dialog`, handlers `:3186-3220`; core `store_source.rs:324 deploy_skill_into` |
| QuickCopy / — Symlink mode / — Clipboard history | `page=QuickCopy`, qcSub, qcSel/qcCmdSel guards | `quick_copy.rs`, `quick_copy_model.rs` (`reference_for:255`), `commands_model.rs` |
| Dialog — Edit Command | `dialog=EditCommand` | `quick_copy.rs:307 open_command_edit`, save handler `:1461` |
| Snap to Project / — No capture yet / — copy failed | `dialog=Snap` + snapCapture/snapCopyFailed/snapMarks/snapColour guards | `library.rs:987 open_snap_dialog` (see D-SNAP-01), `library_model.rs` snap geometry, paste via `store_source.rs:1707` → input_guard |
| Settings (+ Watching off / Portal unavailable / Skill source added) | `page=Settings` + watchingOff/portalUnavailable/sourceAdded | `settings.rs`, `settings_model.rs`, `tasks_model.rs`; watcher `app.rs:400 rebuild_watcher` |
| Dialog — Remove project confirmation | `dialog=RemoveProjectConfirm` | `settings.rs:256 AdwAlertDialog` |
| File Chooser — ×3 kinds + Search | `dialog=FileChooser`, fcKind, fcSearch; NoForward guard | `settings.rs` FileDialogs `:1713,:1765,:2077` |
| Skill Packages — Updates / Update available / Check failed / Pull failed / Download failed / Catalog (all) | `page=Updates`, updState | `updates.rs` (model+component in one file), `store_source.rs:1358 StorePackagesSource` |
| Dialog — Edit Package | `dialog=EditPackage` | `updates.rs:576 open_package_edit` |
| 100 overlays (90 toasts + 10 dropdowns) | `overlay` variable; Toasts/Dropdowns sets; CloseOverlay/ChooseDropdown; nav-on-close cases | Shell toast: `app.rs:378 show_toast` → `AdwToastOverlay` (see D-TOAST-01); dropdowns are widget popovers/dropdowns per view |

## Invariants → code seams

| TLA+ invariant | Rust seam / test surface |
|---|---|
| TypeOK | `Page::ALL` (`app.rs:37`), msg enums per component |
| ExclToast / ExclDropdown | Dialog Option slots (`deploy_window`, `command_edit_window`, `edit_window`) — cleared on every close path after D-DIALOG-01 fix; toast choke point `show_toast` |
| ArmedIffRebind | `capture_armed: Option<…>` singleton (`settings.rs:226`), capture/cancel clearing `:1968-1995` |
| SnapGuardSound | Snap sensitivity latch (`library.rs:1457-1461`) + handler guards (redact needs rects `:1595`) |
| DeploySound / OpenBring guard | `open_deploy_dialog` empty-projects toast (`library.rs:843`), selection guards `:3165-3178` |
| NavTo refresh (I7) | `select_page` (`app.rs:422-465`): Library/QC/Updates refresh, Settings none — matches DESIGN.md (D-REFRESH-01 resolved, not drift) |
| npx guard (UpdCheckNpx/Fail outcomes) | `package_action_guard` (pure, `updates.rs`) + unit test `package_action_guard_short_circuits_npx_pull_and_check` — D-NPX-01 FIXED |

## Drift register

| ID | Severity | Status | Summary |
|---|---|---|---|
| D-NPX-01 | P2 | **Fixed 2026-12-20 (slice S7a)** | npx Pull/Check were `set_sensitive(false)` → design's NpxNote overlay unreachable. Now clickable; handlers short-circuit via pure `package_action_guard`; test added. Container gate green (157 sm-ui tests). |
| D-DIALOG-01 | P2 | **Fixed 2026-12-20 (slices S3/S4/S7 partial)** | WM-close left stale dialog windows in `deploy_window`/`command_edit_window`/`edit_window` slots. All three dialogs now `connect_close_request` → clear slot (DeployCancelClicked / new `CommandEditClosed` / `PackageEditClosed`), returning `Propagation::Proceed`. |
| D-SNAP-01 | P2 | **Fixed 2026-12-20 (slice S5)** | Snap dialog was not stored (`open_snap_dialog(&self)`, state in closures): repeated opens could stack Snap windows; model assumes single modal + fresh state per open. Now `snap_window: Option<Window>` in Library; reopen presents existing; any close path clears via `SnapClosed`/`connect_close_request`. Container gate PASS; Wayland smoke PASS. |
| D-TOAST-01 | P3 | **Fixed 2026-12-20 (slice S1)** | Model: single overlay. Code queued a new `AdwToast` per `ShowToast`. Now `App::show_toast` dismisses the current toast (`current_toast` slot) before adding the next — single-toast replacement semantics. Container gate PASS; Wayland smoke PASS (rapid-toast visual sequence not specifically driven; residual noted in slice status). |
| D-GUARDCOPY-01 | P3 | **Resolved 2026-12-20** | All guard strings compared programmatically against FigCraft toast-frame texts: NothingToCheck/Deploy, NoSkill/NoCommand/NoProject/NoCollection/NoCollectionProject-selected, NoSnapProject, CaptureFirst/DrawRectFirst/PickColourFirst all verbatim. One fix: NpxNote is a single combined design sentence ("…no git clone to pull or remote to check.") — `package_action_guard` now returns it verbatim for both pills (was split per-action). "No project to deploy into." (`library.rs:844`) has no design frame counterpart (code-only safety guard) — left as-is. |
| D-REFRESH-01 | — | Resolved, not drift | Settings has no refresh-on-navigate in code AND design (DESIGN.md lists Library/QuickCopy/Updates). Model encodes the asymmetry. |
| D-BATCH-01 | — | Resolved, not drift | Batch/inspector buttons stay sensitive in code but handlers guard identically to model guards; widget sensitivity is not user-visible difference. |
| D-FEEDBACK-02 | P3 | **Fixed 2026-12-20 (slices S1/S4/S6/S8)** | Toast-emission sweep: ~19 success/guard arms in settings.rs/quick_copy.rs set the status line but never toasted, though the design has overlays for each (AccentSet, AppearanceSet, FontSet/Reset, ShortcutCaptured/Reset/ResetAll, RebindCancelled, CollectionCreated/RemovedCollection, AddedToCollection + guards, CollectionMemberRemoved, CopiedSnapCommand, DiagnosticsCopied, CommandCreated, AddedToCommand + guards, RemovedFromCommand, Checked/StaleStatus, NoCommandSelected). All now emit `Output::Toast` on success/guard paths (error paths keep status-only, except copy-failure arms whose design counterparts are toasts). Also: FolderPickFailed and CompactRowsToggled now toast (FolderChooserFailed/NotAFolder, CompactOn/Off). |
| D-CHOOSER-01 | — | Resolved, not drift (S8) | Design file-chooser frames (search sub-view, forward button, view dropdown) are mock-prototype abstractions of GTK `FileDialog`, which has its own search UI and no forward history. Behavioural parity = outcomes: ProjectAdded/SourceAdded/ReportSaved and failure toasts (FolderChooserFailed, NotAFolder, CouldNotSaveReport) all match (D-FEEDBACK-02 closed the FolderPickFailed toast gap); dismissed/cancel is silent in both. NoForward has no code counterpart by construction. |
| D-FEEDBACK-01 | P3 | **Fixed 2026-12-20 (slices S2/S3/S6)** | Copy-outcome conformance pass (all 100 overlay texts extracted from converted design JSON and compared to code strings): annotation-add and task-toggle successes produced no feedback text (design: AnnotationAdded/TaskUpdated toasts) — now set status + toast. Library single-skill deploy text now uses the design's `Deployed: <dest>` form (`deploy_status_text` takes the dest `deploy()` already returns; batch/partial forms unchanged, no design counterexample). Everything else matched verbatim or by template pattern (incl. Updates hero "You're up to date.", Copied: {reference} per-client formats, Library empty/no-match panes). |

## Slice status (sub-plan 04)

S7a npx guard + dialog-close clearing (S3/S4/S7 parts) done with gates:
`cargo fmt --check`, `bash testing/build-ui.sh` PASS (157 tests),
`cargo test --workspace --exclude sm-ui` exit 0, host clippy exit 0.

Second pass 2026-12-20: S5 Snap single-instance (D-SNAP-01), S1 toast
replacement (D-TOAST-01), NpxNote verbatim copy + guard-copy audit
(D-GUARDCOPY-01 resolved). Gates: `bash testing/build-ui.sh` PASS
(157 tests, clippy, fmt), `bash testing/wayland-smoke.sh` PASS (real
GUI binary in sway; screenshot inspected — Library view renders with
seeded skills; missing icon glyphs are the container's icon theme,
pre-existing). Residual honesty: the smoke drives launch + keyboard
nav only — rapid-toast replacement and double-Snap-open were not
visually driven; those paths are pinned by code inspection against
the model + compile/test gates and remain screenshot TODOs.

Final pass 2026-12-20: D-FEEDBACK-02 (toast-emission sweep, ~19 arms),
D-CHOOSER-01 resolved (S8 parity analysis), S2 behaviour verified by
inspection against model seams (empty/no-match/copy verbatim; refresh,
selection, batch, inspector guards as modelled). Snap visual drive:
`--activate snap` launch shows exactly Snap + main windows in sway;
compositor kill of the dialog (real close request) returns to one
window; screenshot inspected — dialog renders with correct controls
and capture-gated disabled states. (In sway's tiling layout the modal
sits side-by-side rather than centred. The Height crop spinner
clipping seen there was investigated 2026-12-20: headless output is
1280x720, so the tile is 640px wide — below the dialog's GTK minimum
width (crop row natural width ~650px+). A desktop WM honours GtkWindow
minimum size, so no clipping occurs there; sway tiling forcibly
allocates below-minimum widths. Verdict: tiling artefact, not an app
defect; a two-row responsive layout was rejected because it would
diverge from the FigCraft frame (single row, fields 76px, row ends
x=770/1280) for a non-desktop scenario. Revisit only with a design
round if narrow-window support becomes a requirement.)

Gates at settled state: TLC invariants+live+reach all OK (model
unchanged this pass; evidence logs refreshed), audit.py 0 defects on
fresh convert, `bash testing/build-ui.sh` PASS (157 tests),
`bash testing/wayland-smoke.sh` PASS, host test/clippy/fmt exit 0.
Residual visual TODO closed 2026-12-20 (post-archive drive): rapid
watcher toasts in sway — modify watched skill file, screenshot (exactly
one "Library updated" pill), modify again, screenshot (exactly one
pill, no stacking), wait past timeout, screenshot (no toast). Frames
`testing/smoke-toast-*.png` inspected. Replacement mechanism itself is
pinned by `show_toast` dismissing the current toast in code; the drive
proves single-visible-toast + timeout lifecycle live. Track archived
2026-12-20 (G6).

Third pass 2026-12-20 (copy-outcome conformance): D-FEEDBACK-01 closed.
Gates: `bash testing/build-ui.sh` PASS (157 tests), host
`cargo test --workspace --exclude sm-ui` exit 0, fmt clean. Toast-text
changes are programmatic-verbatim vs design frames; visual driving of
the new toasts remains the same documented residual as above.
