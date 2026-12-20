----------------------------- MODULE SkillManagerUI -----------------------------
(*****************************************************************************
 * TLA+ backport of the SkillManager FigCraft co-design.
 *
 * Sources (frozen 2026-12-20, sub-plan 00 of conductor track
 * tla-codesign-backport): design/figcraft/skill-manager-ui.figcraft
 * (working-tree canonical file), extracted inventory
 * design/tla/inventory/transitions.json (833 actions: navigate 248,
 * openOverlay 434, closeOverlay 140, scrollTo 11), DESIGN.md,
 * docs/ARCHITECTURE.md, ADR-0052.
 *
 * The model encodes DESIGN INTENT. Where current Rust code diverges
 * (design/tla/TRACEABILITY.md, drift IDs), the model follows the
 * design and refactor slices move the code. Service success/failure
 * behind a toast is nondeterministic choice.
 *
 * Deliberate abstractions (sub-plan 01):
 *  - selection cardinality capped at 2 (0 / 1 / many);
 *  - reference "All skills n/m" frames, Icon Library, Logo & Brand, logo
 *    are content documentation frames, not states (31 modelled frames);
 *  - EditCommand/EditPackage inline validation errors are modelled as
 *    the design's CommandNameEmpty/PackageNameEmpty overlays over the
 *    still-open dialog (code shows them as inline labels); likewise the
 *    FileChooser NoForward toast is chooser-internal feedback;
 *  - Snap save has no success-toast edge in the design inventory, so
 *    only its failure outcomes (CaptureFailed, NoSnapProject,
 *    CaptureFirst) are modelled; CopiedSnapCommand is reachable from
 *    the Settings copy-command control as in the design;
 *  - env facts (hasSkills, projCount, watchingOff, portalUnavailable)
 *    change via explicit Env actions so guard branches are reachable.
 *****************************************************************************)
EXTENDS Naturals

Pages == {"Library", "QuickCopy", "Settings", "Updates"}
Dialogs == {"None", "BringToProject", "EditCommand", "EditPackage",
            "RemoveProjectConfirm", "FileChooser", "Snap"}
Dropdowns == {"Accent dropdown", "Appearance dropdown",
              "Collection dropdown", "Collection select", "Command select",
              "Deploy skill", "Project select", "Sort dropdown",
              "Chooser view", "Reference formats"}
Toasts == {"AccentSet", "AddedToCollection", "AddedToCommand",
  "AlreadyStarred", "AnnotationAdded", "AppearanceSet", "Archived", "Capture",
  "CaptureDisplayFailed", "CaptureFailed", "CaptureFirst", "CheckFailed",
  "Checked", "CollectionCreated", "CollectionMemberRemoved", "CommandCreated",
  "CommandEdited", "CommandNameEmpty", "CompactOff", "CompactOn", "Copied",
  "CopiedSnapCommand", "CopyFailed", "CouldNotSaveReport", "Cropped",
  "Deployed", "DiagnosticsCopied", "DownloadFailed", "Downloaded",
  "DrawRectFirst", "FolderChooserFailed", "FontReset", "FontSet",
  "HistoryCleared", "HotkeysUnavailable", "InstallFailed", "InstalledFromUrl",
  "Isolate", "LastProjectRemoved", "LibraryUpdated", "MarksCleared",
  "NoCollectionProjectSelected", "NoCollectionSelected", "NoCommandSelected",
  "NoForward", "NoProjectSelected", "NoSkillSelected", "NoSnapProject",
  "NotAFolder", "NotDeployedYet", "NothingToCheck", "NothingToDeploy",
  "NpxInstalled", "NpxNote", "PackageInstalled", "PackageNameEmpty",
  "PackageRemoved", "PackageUpToDate", "PackageUpdateAvailable",
  "PackageUpdated", "PasteSent", "PickColourFirst", "PullAlreadyUpToDate",
  "PullFailed", "PullUpdated", "Rebind", "RebindCancelled", "Redacted",
  "RemoveFailed", "Removed", "RemovedCollection", "RemovedFromCommand",
  "ReportSaved", "Rescan", "ResetAllShortcuts", "RevealFailed", "Revealed",
  "SelectionCleared", "ShortcutCaptured", "ShortcutReset", "SourceAdded",
  "SourceRemoved", "SourceRescan", "StaleStatus", "Starred", "TaskAdded",
  "TaskUpdated", "UpToDate", "WatchingUnavailable", "ProjectAdded"}
AllOverlays == Dropdowns \union Toasts
FcKinds == {"Project", "Source", "Report"}
QcSubs == {"Main", "Symlink", "History"}
UpdStates == {"Idle", "Available", "CheckFailed", "PullFailed",
              "DownloadFailed", "Catalog"}
SelCounts == {0, 1, 2}
ProjCounts == {0, 1, 2}

VARIABLES page, dialog, fcKind, fcSearch, overlay, armed,
          hasSkills, libNoMatch, libStarredOnly, libSearching,
          libDetailNoPreview, libCompact, sel,
          qcSub, qcSel, qcCmdSel, projCount,
          watchingOff, portalUnavailable, sourceAdded,
          updState,
          snapCapture, snapCopyFailed, snapMarks, snapColour, step

Vars == <<page, dialog, fcKind, fcSearch, overlay, armed,
          hasSkills, libNoMatch, libStarredOnly, libSearching,
          libDetailNoPreview, libCompact, sel,
          qcSub, qcSel, qcCmdSel, projCount,
          watchingOff, portalUnavailable, sourceAdded,
          updState,
          snapCapture, snapCopyFailed, snapMarks, snapColour, step>>

InitPage(p) ==
    /\ page = p /\ dialog = "None" /\ fcKind = "Project"
    /\ fcSearch = FALSE /\ overlay = "None" /\ armed = FALSE
    /\ hasSkills = TRUE /\ libNoMatch = FALSE /\ libStarredOnly = FALSE
    /\ libSearching = FALSE /\ libDetailNoPreview = FALSE
    /\ libCompact = FALSE /\ sel = 0
    /\ qcSub = "Main" /\ qcSel = FALSE /\ qcCmdSel = FALSE
    /\ projCount = 1
    /\ watchingOff = FALSE /\ portalUnavailable = FALSE
    /\ sourceAdded = FALSE /\ updState = "Idle"
    /\ snapCapture = FALSE /\ snapCopyFailed = FALSE
    /\ snapMarks = FALSE /\ snapColour = FALSE /\ step = 0

Init == InitPage("Library")

(* ------------------------- Current frame ------------------------- *)
CurrentFrame ==
    CASE dialog = "BringToProject" -> "Dialog - Bring to project"
      [] dialog = "EditCommand" -> "Dialog - Edit Command"
      [] dialog = "EditPackage" -> "Dialog - Edit Package"
      [] dialog = "RemoveProjectConfirm"
                      -> "Dialog - Remove project confirmation"
      [] dialog = "FileChooser" ->
            IF fcSearch THEN "File Chooser - Search"
            ELSE CASE fcKind = "Project"
                      -> "File Chooser - Choose project folder"
                   [] fcKind = "Source"
                      -> "File Chooser - Choose skill source folder"
                   [] OTHER -> "File Chooser - Export diagnostics report"
      [] dialog = "Snap" ->
            IF snapCopyFailed THEN "Snap - copy failed"
            ELSE IF ~snapCapture THEN "Snap - No capture yet"
            ELSE "Snap to Project"
      [] page = "Library" ->
            IF ~hasSkills THEN "Library - Empty"
            ELSE IF libNoMatch THEN "Library - No match"
            ELSE IF libStarredOnly THEN "Library - Starred only"
            ELSE IF libSearching THEN "Library - Search"
            ELSE IF libCompact THEN "Library - Compact rows"
            ELSE IF libDetailNoPreview THEN "Library - Detail - No preview"
            ELSE "Library - Main Window"
      [] page = "QuickCopy" ->
            CASE qcSub = "History" -> "QuickCopy - Clipboard history"
              [] qcSub = "Symlink" -> "QuickCopy - Symlink mode"
              [] OTHER -> "QuickCopy"
      [] page = "Settings" ->
            IF portalUnavailable THEN "Settings - Portal unavailable"
            ELSE IF watchingOff THEN "Settings - Watching off"
            ELSE IF sourceAdded THEN "Settings - Skill source added"
            ELSE "Settings"
      [] OTHER ->
            CASE updState = "Available" -> "Updates - Update available"
              [] updState = "CheckFailed" -> "Updates - Check failed"
              [] updState = "PullFailed" -> "Updates - Pull failed"
              [] updState = "DownloadFailed" -> "Updates - Download failed"
              [] updState = "Catalog" -> "Updates - Catalog (all)"
              [] OTHER -> "Skill Packages - Updates"

ModelledFrames ==
    {"Library - Main Window", "Library - Empty", "Library - No match",
     "Library - Search", "Library - Starred only", "Library - Compact rows",
     "Library - Detail - No preview",
     "QuickCopy", "QuickCopy - Symlink mode", "QuickCopy - Clipboard history",
     "Settings", "Settings - Watching off", "Settings - Portal unavailable",
     "Settings - Skill source added",
     "Skill Packages - Updates", "Updates - Update available",
     "Updates - Check failed", "Updates - Pull failed",
     "Updates - Download failed", "Updates - Catalog (all)",
     "Snap to Project", "Snap - No capture yet", "Snap - copy failed",
     "Dialog - Bring to project", "Dialog - Edit Command",
     "Dialog - Edit Package", "Dialog - Remove project confirmation",
     "File Chooser - Choose project folder",
     "File Chooser - Choose skill source folder",
     "File Chooser - Export diagnostics report", "File Chooser - Search"}

(* ------------------------- Invariants ------------------------- *)
TypeOK ==
    /\ page \in Pages /\ dialog \in Dialogs /\ fcKind \in FcKinds
    /\ qcSub \in QcSubs /\ updState \in UpdStates
    /\ sel \in SelCounts /\ projCount \in ProjCounts
    /\ overlay \in (AllOverlays \union {"None"})
    /\ armed \in BOOLEAN /\ hasSkills \in BOOLEAN
    /\ libNoMatch \in BOOLEAN /\ libStarredOnly \in BOOLEAN
    /\ libSearching \in BOOLEAN /\ libDetailNoPreview \in BOOLEAN
    /\ libCompact \in BOOLEAN /\ qcSel \in BOOLEAN /\ qcCmdSel \in BOOLEAN
    /\ watchingOff \in BOOLEAN /\ portalUnavailable \in BOOLEAN
    /\ sourceAdded \in BOOLEAN /\ snapCapture \in BOOLEAN
    /\ snapCopyFailed \in BOOLEAN /\ snapMarks \in BOOLEAN
    /\ snapColour \in BOOLEAN /\ fcSearch \in BOOLEAN
    /\ CurrentFrame \in ModelledFrames

(* I2: toast never over a modal dialog, except Snap outcome toasts and
   the two inline-validation overlays (see header abstraction note). *)
ExclToast == (~(overlay \in Toasts)
                 \/ dialog = "None" \/ dialog = "Snap"
                 \/ (overlay = "CommandNameEmpty" /\ dialog = "EditCommand")
                 \/ (overlay = "PackageNameEmpty" /\ dialog = "EditPackage")
                 \/ (overlay = "NoForward" /\ dialog = "FileChooser"))

(* I2: dropdown only over its design hosts. *)
ExclDropdown == (~(overlay \in Dropdowns)
                    \/ dialog = "None"
                    \/ (dialog \in {"BringToProject", "Snap"}
                          /\ overlay = "Project select")
                    \/ (dialog = "FileChooser" /\ overlay = "Chooser view"))

(* Shortcut capture is a singleton: armed exactly while Rebind shows. *)
ArmedIffRebind == (armed <=> overlay = "Rebind")

(* I5 probe: Snap edit-success toasts require a capture. *)
SnapGuardSound == (~(overlay \in {"Isolate", "Cropped", "Redacted",
                                    "MarksCleared"})
                      \/ (dialog = "Snap" /\ snapCapture))

(* I5 probe: deploy success is reported with no dialog open. *)
DeploySound == (overlay /= "Deployed" \/ dialog = "None")

(* Partial-state consistency: copy-failed Snap frame implies a capture
   was attempted in this dialog session. *)
SnapConsistent == (~snapCopyFailed \/ snapCapture)

(* ------------------------- Guards ------------------------- *)
NoModal == dialog = "None"
ClearOv == overlay = "None"
OnLib == page = "Library" /\ NoModal /\ ClearOv
OnQc == page = "QuickCopy" /\ NoModal /\ ClearOv
OnSet == page = "Settings" /\ NoModal /\ ClearOv
OnUpd == page = "Updates" /\ NoModal /\ ClearOv
InSnap == dialog = "Snap" /\ ClearOv

PagesFor(d) ==
    CASE d \in {"Sort dropdown", "Collection dropdown"} -> {"Library"}
      [] d \in {"Accent dropdown", "Appearance dropdown",
                "Collection select"} -> {"Settings"}
      [] d \in {"Command select", "Deploy skill",
                "Reference formats"} -> {"QuickCopy"}
      [] OTHER -> Pages

ChooseToast(d) ==
    CASE d = "Accent dropdown" -> "AccentSet"
      [] d = "Appearance dropdown" -> "AppearanceSet"
      [] OTHER -> "None"

(* ------------------------- Shell actions ------------------------- *)
(* Nav pills: enabled with no dialog open; closes overlay. Same-page is
   scrollTo-self + refresh-on-navigate (I7). Settings gets no reset
   (drift candidate vs uniform refresh). *)
NavTo(p) ==
    /\ NoModal /\ p \in Pages /\ p /= "Snap"
    /\ page' = p /\ overlay' = "None" /\ armed' = FALSE
    /\ sourceAdded' = FALSE /\ fcSearch' = FALSE
    /\ updState' = IF p = "Updates" THEN "Idle" ELSE updState
    /\ libSearching' = IF p = "Library" THEN FALSE ELSE libSearching
    /\ libNoMatch' = IF p = "Library" THEN FALSE ELSE libNoMatch
    /\ libDetailNoPreview' = IF p = "Library" THEN FALSE
                              ELSE libDetailNoPreview
    /\ qcSub' = IF p = "QuickCopy" THEN "Main" ELSE qcSub
    /\ UNCHANGED <<dialog, fcKind, hasSkills, libStarredOnly, libCompact,
                   sel, qcSel, qcCmdSel, projCount, watchingOff,
                   portalUnavailable, snapCapture, snapCopyFailed,
                   snapMarks, snapColour>>

OpenDropdown(d) ==
    /\ d \in Dropdowns /\ ClearOv /\ page \in PagesFor(d)
    /\ \/ NoModal
       \/ (dialog \in {"BringToProject", "Snap"}
             /\ d = "Project select")
       \/ (dialog = "FileChooser" /\ d = "Chooser view")
    /\ overlay' = d
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, updState, snapCapture, snapCopyFailed,
                   snapMarks, snapColour>>

ChooseDropdown ==
    /\ overlay \in Dropdowns /\ overlay' = ChooseToast(overlay)
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, updState, snapCapture, snapCopyFailed,
                   snapMarks, snapColour>>

(* Toast pill click; some design toasts navigate on close (inventory). *)
CloseOverlay ==
    /\ overlay \in Toasts /\ overlay' = "None" /\ armed' = FALSE
    /\ page' = CASE overlay = "CheckFailed" -> "Updates"
                 [] overlay = "DownloadFailed" -> "Updates"
                 [] overlay = "LastProjectRemoved" -> "Library"
                 [] overlay = "CompactOn" -> "Library"
                 [] overlay = "HotkeysUnavailable" -> "Settings"
                 [] (overlay = "PasteSent" /\ snapCopyFailed) -> "QuickCopy"
                 [] OTHER -> page
    /\ updState' = CASE overlay = "CheckFailed" -> "CheckFailed"
                     [] overlay = "DownloadFailed" -> "DownloadFailed"
                     [] OTHER -> updState
    /\ hasSkills' = IF overlay = "LastProjectRemoved" THEN FALSE
                    ELSE hasSkills
    /\ portalUnavailable' = IF overlay = "HotkeysUnavailable" THEN TRUE
                            ELSE portalUnavailable
    /\ dialog' = IF overlay = "PasteSent" /\ snapCopyFailed THEN "None"
                 ELSE dialog
    /\ snapCopyFailed' = IF overlay = "PasteSent" /\ snapCopyFailed
                         THEN FALSE ELSE snapCopyFailed
    /\ UNCHANGED <<fcKind, fcSearch, libNoMatch, libStarredOnly,
                   libSearching, libDetailNoPreview, libCompact, sel,
                   qcSub, qcSel, qcCmdSel, projCount, watchingOff,
                   sourceAdded, snapCapture, snapMarks, snapColour>>

(* ------------------------- Library actions ------------------------- *)
LibSelectPreview ==
    /\ OnLib /\ hasSkills /\ sel' = 1 /\ libDetailNoPreview' = FALSE
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, overlay, armed,
                   hasSkills, libNoMatch, libStarredOnly, libSearching,
                   libCompact, qcSub, qcSel, qcCmdSel, projCount,
                   watchingOff, portalUnavailable, sourceAdded, updState,
                   snapCapture, snapCopyFailed, snapMarks, snapColour>>

LibSelectNoPreview ==
    /\ OnLib /\ hasSkills /\ sel' = 1 /\ libDetailNoPreview' = TRUE
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, overlay, armed,
                   hasSkills, libNoMatch, libStarredOnly, libSearching,
                   libCompact, qcSub, qcSel, qcCmdSel, projCount,
                   watchingOff, portalUnavailable, sourceAdded, updState,
                   snapCapture, snapCopyFailed, snapMarks, snapColour>>

LibSelectMulti ==
    /\ OnLib /\ hasSkills /\ sel' = 2 /\ libDetailNoPreview' = FALSE
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, overlay, armed,
                   hasSkills, libNoMatch, libStarredOnly, libSearching,
                   libCompact, qcSub, qcSel, qcCmdSel, projCount,
                   watchingOff, portalUnavailable, sourceAdded, updState,
                   snapCapture, snapCopyFailed, snapMarks, snapColour>>

LibClearSelection ==
    /\ OnLib /\ sel > 0 /\ sel' = 0 /\ libDetailNoPreview' = FALSE
    /\ overlay' = "SelectionCleared"
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching, libCompact,
                   qcSub, qcSel, qcCmdSel, projCount, watchingOff,
                   portalUnavailable, sourceAdded, updState, snapCapture,
                   snapCopyFailed, snapMarks, snapColour>>

LibToggleStarred ==
    /\ OnLib /\ hasSkills
    /\ libStarredOnly' = ~libStarredOnly /\ libDetailNoPreview' = FALSE
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, overlay, armed,
                   hasSkills, libNoMatch, libSearching, libCompact, sel,
                   qcSub, qcSel, qcCmdSel, projCount, watchingOff,
                   portalUnavailable, sourceAdded, updState, snapCapture,
                   snapCopyFailed, snapMarks, snapColour>>

LibSearchMatch ==
    /\ OnLib /\ hasSkills /\ libSearching' = TRUE /\ libNoMatch' = FALSE
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, overlay, armed,
                   hasSkills, libStarredOnly, libDetailNoPreview,
                   libCompact, sel, qcSub, qcSel, qcCmdSel, projCount,
                   watchingOff, portalUnavailable, sourceAdded, updState,
                   snapCapture, snapCopyFailed, snapMarks, snapColour>>

LibSearchNoMatch ==
    /\ OnLib /\ hasSkills /\ libSearching' = TRUE /\ libNoMatch' = TRUE
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, overlay, armed,
                   hasSkills, libStarredOnly, libDetailNoPreview,
                   libCompact, sel, qcSub, qcSel, qcCmdSel, projCount,
                   watchingOff, portalUnavailable, sourceAdded, updState,
                   snapCapture, snapCopyFailed, snapMarks, snapColour>>

(* "Clear search & filters" (DESIGN.md): resets query, toggles, collection. *)
LibClearSearch ==
    /\ OnLib /\ (libSearching \/ libNoMatch \/ libStarredOnly)
    /\ libSearching' = FALSE /\ libNoMatch' = FALSE /\ libStarredOnly' = FALSE
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, overlay, armed,
                   hasSkills, libDetailNoPreview, libCompact, sel, qcSub,
                   qcSel, qcCmdSel, projCount, watchingOff,
                   portalUnavailable, sourceAdded, updState, snapCapture,
                   snapCopyFailed, snapMarks, snapColour>>

LibStar ==
    /\ OnLib /\ sel >= 1 /\ overlay' \in {"Starred", "AlreadyStarred"}
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, updState, snapCapture, snapCopyFailed,
                   snapMarks, snapColour>>

LibArchive ==
    /\ OnLib /\ sel >= 1 /\ overlay' = "Archived" /\ sel' = 0
    /\ libDetailNoPreview' = FALSE
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching, libCompact,
                   qcSub, qcSel, qcCmdSel, projCount, watchingOff,
                   portalUnavailable, sourceAdded, updState, snapCapture,
                   snapCopyFailed, snapMarks, snapColour>>

LibReveal ==
    /\ OnLib /\ sel >= 1 /\ overlay' \in {"Revealed", "RevealFailed"}
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, updState, snapCapture, snapCopyFailed,
                   snapMarks, snapColour>>

LibAnnotate ==
    /\ OnLib /\ sel >= 1 /\ overlay' = "AnnotationAdded"
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, updState, snapCapture, snapCopyFailed,
                   snapMarks, snapColour>>

(* Bring-to-project (Deploy) dialog: Library inspector + batch entry. *)
OpenBring ==
    /\ OnLib /\ sel >= 1 /\ projCount >= 1 /\ dialog' = "BringToProject"
    /\ UNCHANGED <<page, fcKind, fcSearch, overlay, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, updState, snapCapture, snapCopyFailed,
                   snapMarks, snapColour>>

OpenBringGuard ==
    /\ OnLib /\ (sel = 0 \/ projCount = 0)
    /\ overlay' = IF sel = 0 THEN "NoSkillSelected"
                  ELSE "NoProjectSelected"
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, updState, snapCapture, snapCopyFailed,
                   snapMarks, snapColour>>

BringCancel ==
    /\ dialog = "BringToProject" /\ dialog' = "None" /\ page' = "Library"
    /\ overlay' = "None"
    /\ UNCHANGED <<fcKind, fcSearch, armed, hasSkills, libNoMatch,
                   libStarredOnly, libSearching, libDetailNoPreview,
                   libCompact, sel, qcSub, qcSel, qcCmdSel, projCount,
                   watchingOff, portalUnavailable, sourceAdded, updState,
                   snapCapture, snapCopyFailed, snapMarks, snapColour>>

BringConfirm ==
    /\ dialog = "BringToProject" /\ ClearOv
    /\ dialog' = "None" /\ overlay' = "Deployed"
    /\ UNCHANGED <<page, fcKind, fcSearch, armed, hasSkills, libNoMatch,
                   libStarredOnly, libSearching, libDetailNoPreview,
                   libCompact, sel, qcSub, qcSel, qcCmdSel, projCount,
                   watchingOff, portalUnavailable, sourceAdded, updState,
                   snapCapture, snapCopyFailed, snapMarks, snapColour>>

(* ------------------------- QuickCopy actions ------------------------- *)
QcArmSkill ==
    /\ OnQc /\ hasSkills /\ qcSel' = TRUE
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, overlay, armed,
                   hasSkills, libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcCmdSel,
                   projCount, watchingOff, portalUnavailable, sourceAdded,
                   updState, snapCapture, snapCopyFailed, snapMarks,
                   snapColour>>

QcToggleSymlink ==
    /\ OnQc /\ qcSub \in {"Main", "Symlink"}
    /\ qcSub' = IF qcSub = "Main" THEN "Symlink" ELSE "Main"
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, overlay, armed,
                   hasSkills, libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSel, qcCmdSel,
                   projCount, watchingOff, portalUnavailable, sourceAdded,
                   updState, snapCapture, snapCopyFailed, snapMarks,
                   snapColour>>

QcOpenHistory ==
    /\ OnQc /\ qcSub' = "History"
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, overlay, armed,
                   hasSkills, libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSel, qcCmdSel,
                   projCount, watchingOff, portalUnavailable, sourceAdded,
                   updState, snapCapture, snapCopyFailed, snapMarks,
                   snapColour>>

QcCopyOK ==
    /\ OnQc /\ qcSel /\ overlay' \in {"Copied", "CopyFailed"}
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, updState, snapCapture, snapCopyFailed,
                   snapMarks, snapColour>>

QcCopyGuard ==
    /\ OnQc /\ ~qcSel /\ overlay' = "NoSkillSelected"
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, updState, snapCapture, snapCopyFailed,
                   snapMarks, snapColour>>

QcAddToCommand ==
    /\ OnQc /\ qcSel /\ qcCmdSel /\ overlay' = "AddedToCommand"
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, updState, snapCapture, snapCopyFailed,
                   snapMarks, snapColour>>

QcAddNoCommand ==
    /\ OnQc /\ qcSel /\ ~qcCmdSel /\ overlay' = "NoCommandSelected"
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, updState, snapCapture, snapCopyFailed,
                   snapMarks, snapColour>>

QcArmCommand ==
    /\ OnQc /\ qcCmdSel' = TRUE
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, overlay, armed,
                   hasSkills, libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   projCount, watchingOff, portalUnavailable, sourceAdded,
                   updState, snapCapture, snapCopyFailed, snapMarks,
                   snapColour>>

QcCreateCommand ==
    /\ OnQc /\ overlay' = "CommandCreated" /\ qcCmdSel' = TRUE
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   projCount, watchingOff, portalUnavailable, sourceAdded,
                   updState, snapCapture, snapCopyFailed, snapMarks,
                   snapColour>>

QcRemoveFromCommand ==
    /\ OnQc /\ qcCmdSel /\ overlay' = "RemovedFromCommand"
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, updState, snapCapture, snapCopyFailed,
                   snapMarks, snapColour>>

QcDeployOK ==
    /\ OnQc /\ qcSel /\ projCount >= 1 /\ overlay' = "Deployed"
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, updState, snapCapture, snapCopyFailed,
                   snapMarks, snapColour>>

QcDeployGuard ==
    /\ OnQc /\ (~qcSel \/ projCount = 0) /\ overlay' = "NothingToDeploy"
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, updState, snapCapture, snapCopyFailed,
                   snapMarks, snapColour>>

QcCheckStatus ==
    /\ OnQc /\ qcSel /\ overlay' \in {"Checked", "StaleStatus", "UpToDate",
                                     "NotDeployedYet"}
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, updState, snapCapture, snapCopyFailed,
                   snapMarks, snapColour>>

QcCheckGuard ==
    /\ OnQc /\ ~qcSel /\ overlay' = "NothingToCheck"
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, updState, snapCapture, snapCopyFailed,
                   snapMarks, snapColour>>

QcPull ==
    /\ OnQc /\ overlay' \in {"PullUpdated", "PullAlreadyUpToDate"}
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, updState, snapCapture, snapCopyFailed,
                   snapMarks, snapColour>>

QcClearHistory ==
    /\ OnQc /\ overlay' = "HistoryCleared"
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, updState, snapCapture, snapCopyFailed,
                   snapMarks, snapColour>>

OpenEditCommand ==
    /\ OnQc /\ qcCmdSel /\ dialog' = "EditCommand"
    /\ UNCHANGED <<page, fcKind, fcSearch, overlay, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, updState, snapCapture, snapCopyFailed,
                   snapMarks, snapColour>>

OpenEditCommandGuard ==
    /\ OnQc /\ ~qcCmdSel /\ overlay' = "NoCommandSelected"
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, updState, snapCapture, snapCopyFailed,
                   snapMarks, snapColour>>

EditCmdCancel ==
    /\ dialog = "EditCommand" /\ dialog' = "None" /\ page' = "QuickCopy"
    /\ overlay' = "None"
    /\ UNCHANGED <<fcKind, fcSearch, armed, hasSkills, libNoMatch,
                   libStarredOnly, libSearching, libDetailNoPreview,
                   libCompact, sel, qcSub, qcSel, qcCmdSel, projCount,
                   watchingOff, portalUnavailable, sourceAdded, updState,
                   snapCapture, snapCopyFailed, snapMarks, snapColour>>

EditCmdSaveOK ==
    /\ dialog = "EditCommand" /\ overlay' = "CommandEdited"
    /\ dialog' = "None" /\ qcCmdSel' = TRUE
    /\ UNCHANGED <<page, fcKind, fcSearch, armed, hasSkills, libNoMatch,
                   libStarredOnly, libSearching, libDetailNoPreview,
                   libCompact, sel, qcSub, qcSel, projCount, watchingOff,
                   portalUnavailable, sourceAdded, updState, snapCapture,
                   snapCopyFailed, snapMarks, snapColour>>

EditCmdSaveInvalid ==
    /\ dialog = "EditCommand" /\ ClearOv /\ overlay' = "CommandNameEmpty"
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, updState, snapCapture, snapCopyFailed,
                   snapMarks, snapColour>>

(* ------------------------- Snap actions ------------------------- *)
(* Snap is opened from QuickCopy (e83d299: entry moved Library->QuickCopy);
   design close returns to QuickCopy. Opening presents a fresh dialog
   (code: new window each call, state in closures) - snap state resets. *)
OpenSnap ==
    /\ OnQc /\ dialog' = "Snap"
    /\ snapCapture' = FALSE /\ snapCopyFailed' = FALSE
    /\ snapMarks' = FALSE /\ snapColour' = FALSE
    /\ UNCHANGED <<page, fcKind, fcSearch, overlay, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, updState>>

CloseSnap ==
    /\ dialog = "Snap" /\ ClearOv /\ dialog' = "None"
    /\ page' = "QuickCopy" /\ snapCopyFailed' = FALSE
    /\ UNCHANGED <<fcKind, fcSearch, overlay, armed, hasSkills, libNoMatch,
                   libStarredOnly, libSearching, libDetailNoPreview,
                   libCompact, sel, qcSub, qcSel, qcCmdSel, projCount,
                   watchingOff, portalUnavailable, sourceAdded, updState,
                   snapCapture, snapMarks, snapColour>>

SnapCapture ==
    /\ InSnap /\ snapCapture' = TRUE /\ snapMarks' = FALSE
    /\ snapCopyFailed' = FALSE
    /\ overlay' \in {"Capture", "CaptureDisplayFailed"}
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, updState, snapColour>>

SnapDrawMarks ==
    /\ InSnap /\ snapCapture /\ snapMarks' = TRUE
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, overlay, armed,
                   hasSkills, libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, updState, snapCapture, snapCopyFailed,
                   snapColour>>

SnapCrop ==
    /\ InSnap /\ snapCapture /\ overlay' = "Cropped" /\ snapMarks' = FALSE
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, updState, snapCapture, snapCopyFailed,
                   snapColour>>

SnapCropGuard ==
    /\ InSnap /\ ~snapCapture /\ overlay' = "CaptureFirst"
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, updState, snapCapture, snapCopyFailed,
                   snapMarks, snapColour>>

SnapRedact ==
    /\ InSnap /\ snapCapture /\ snapMarks /\ overlay' = "Redacted"
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, updState, snapCapture, snapCopyFailed,
                   snapMarks, snapColour>>

SnapRedactGuard ==
    /\ InSnap /\ overlay' = IF snapCapture THEN "DrawRectFirst"
                             ELSE "CaptureFirst"
    /\ ~snapMarks \/ ~snapCapture
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, updState, snapCapture, snapCopyFailed,
                   snapMarks, snapColour>>

SnapClearMarks ==
    /\ InSnap /\ snapCapture /\ overlay' = "MarksCleared"
    /\ snapMarks' = FALSE
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, updState, snapCapture, snapCopyFailed,
                   snapColour>>

SnapIsolate ==
    /\ InSnap /\ snapCapture /\ snapColour /\ overlay' = "Isolate"
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, updState, snapCapture, snapCopyFailed,
                   snapMarks, snapColour>>

SnapIsolateGuard ==
    /\ InSnap /\ overlay' = IF ~snapCapture THEN "CaptureFirst"
                             ELSE "PickColourFirst"
    /\ (~snapCapture \/ ~snapColour)
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, updState, snapCapture, snapCopyFailed,
                   snapMarks, snapColour>>

SnapPickColour ==
    /\ InSnap /\ snapCapture /\ snapColour' = TRUE
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, overlay, armed,
                   hasSkills, libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, updState, snapCapture, snapCopyFailed,
                   snapMarks>>

SnapSaveFail ==
    /\ InSnap /\ snapCapture /\ projCount >= 1
    /\ overlay' = "CaptureFailed" /\ snapCopyFailed' = TRUE
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, updState, snapCapture, snapMarks,
                   snapColour>>

SnapSaveGuardProj ==
    /\ InSnap /\ snapCapture /\ projCount = 0 /\ overlay' = "NoSnapProject"
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, updState, snapCapture, snapCopyFailed,
                   snapMarks, snapColour>>

SnapSaveGuardCapture ==
    /\ InSnap /\ ~snapCapture /\ overlay' = "CaptureFirst"
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, updState, snapCapture, snapCopyFailed,
                   snapMarks, snapColour>>

(* Paste is always enabled in design+code, even with no capture
   (Snap - No capture yet --paste--> PasteSent). Injection itself is
   behind sm_platform::input_guard; only the outcome is modelled. *)
SnapPaste ==
    /\ InSnap /\ overlay' = "PasteSent"
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, updState, snapCapture, snapCopyFailed,
                   snapMarks, snapColour>>

(* ------------------------- Settings actions ------------------------- *)
EnvWatchingOff == page = "Settings" /\ NoModal /\ ClearOv /\ watchingOff' = TRUE
  /\ UNCHANGED <<page, dialog, fcKind, fcSearch, overlay, armed, hasSkills,
                 libNoMatch, libStarredOnly, libSearching,
                 libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                 qcCmdSel, projCount, portalUnavailable, sourceAdded,
                 updState, snapCapture, snapCopyFailed, snapMarks,
                 snapColour>>
EnvWatchingOn == page = "Settings" /\ NoModal /\ ClearOv /\ watchingOff' = FALSE
  /\ UNCHANGED <<page, dialog, fcKind, fcSearch, overlay, armed, hasSkills,
                 libNoMatch, libStarredOnly, libSearching,
                 libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                 qcCmdSel, projCount, portalUnavailable, sourceAdded,
                 updState, snapCapture, snapCopyFailed, snapMarks,
                 snapColour>>
EnvPortalLost == page = "Settings" /\ NoModal /\ ClearOv /\ portalUnavailable' = TRUE
  /\ UNCHANGED <<page, dialog, fcKind, fcSearch, overlay, armed, hasSkills,
                 libNoMatch, libStarredOnly, libSearching,
                 libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                 qcCmdSel, projCount, watchingOff, sourceAdded,
                 updState, snapCapture, snapCopyFailed, snapMarks,
                 snapColour>>
EnvPortalBack == page = "Settings" /\ NoModal /\ ClearOv /\ portalUnavailable' = FALSE
  /\ UNCHANGED <<page, dialog, fcKind, fcSearch, overlay, armed, hasSkills,
                 libNoMatch, libStarredOnly, libSearching,
                 libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                 qcCmdSel, projCount, watchingOff, sourceAdded,
                 updState, snapCapture, snapCopyFailed, snapMarks,
                 snapColour>>

OpenFileChooser(k) ==
    /\ OnSet /\ k \in FcKinds /\ dialog' = "FileChooser"
    /\ fcKind' = k /\ fcSearch' = FALSE
    /\ UNCHANGED <<page, overlay, armed, hasSkills, libNoMatch,
                   libStarredOnly, libSearching, libDetailNoPreview,
                   libCompact, sel, qcSub, qcSel, qcCmdSel, projCount,
                   watchingOff, portalUnavailable, sourceAdded, updState,
                   snapCapture, snapCopyFailed, snapMarks, snapColour>>

FcSearchOpen ==
    /\ dialog = "FileChooser" /\ ClearOv /\ fcSearch' = TRUE
    /\ UNCHANGED <<page, dialog, fcKind, overlay, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, updState, snapCapture, snapCopyFailed,
                   snapMarks, snapColour>>

FcBack ==
    /\ dialog = "FileChooser" /\ ClearOv /\ fcSearch' = FALSE
    /\ UNCHANGED <<page, dialog, fcKind, overlay, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, updState, snapCapture, snapCopyFailed,
                   snapMarks, snapColour>>

FcForwardGuard ==
    /\ dialog = "FileChooser" /\ fcSearch /\ ClearOv
    /\ overlay' = "NoForward"
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, updState, snapCapture, snapCopyFailed,
                   snapMarks, snapColour>>

FcOpenConfirm ==
    /\ dialog = "FileChooser" /\ ClearOv /\ dialog' = "None"
    /\ page' = "Settings"
    /\ overlay' = CASE fcKind = "Project" -> "ProjectAdded"
                    [] fcKind = "Source" -> "SourceAdded"
                    [] OTHER -> "ReportSaved"
    /\ projCount' = IF fcKind = "Project" /\ projCount < 2
                    THEN projCount + 1 ELSE projCount
    /\ sourceAdded' = IF fcKind = "Source" THEN TRUE ELSE sourceAdded
    /\ UNCHANGED <<fcKind, fcSearch, armed, hasSkills, libNoMatch,
                   libStarredOnly, libSearching, libDetailNoPreview,
                   libCompact, sel, qcSub, qcSel, qcCmdSel, watchingOff,
                   portalUnavailable, updState, snapCapture,
                   snapCopyFailed, snapMarks, snapColour>>

FcOpenFail ==
    /\ dialog = "FileChooser" /\ ClearOv
    /\ dialog' = "None" /\ page' = "Settings"
    /\ overlay' \in {"FolderChooserFailed", "NotAFolder",
                     "CouldNotSaveReport"}
    /\ UNCHANGED <<fcKind, fcSearch, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, updState, snapCapture, snapCopyFailed,
                   snapMarks, snapColour>>

FcCancel ==
    /\ dialog = "FileChooser" /\ dialog' = "None" /\ page' = "Settings"
    /\ overlay' = "None"
    /\ UNCHANGED <<fcKind, fcSearch, armed, hasSkills, libNoMatch,
                   libStarredOnly, libSearching, libDetailNoPreview,
                   libCompact, sel, qcSub, qcSel, qcCmdSel, projCount,
                   watchingOff, portalUnavailable, sourceAdded, updState,
                   snapCapture, snapCopyFailed, snapMarks, snapColour>>

OpenRemoveConfirm ==
    /\ OnSet /\ projCount >= 1 /\ dialog' = "RemoveProjectConfirm"
    /\ UNCHANGED <<page, fcKind, fcSearch, overlay, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, updState, snapCapture, snapCopyFailed,
                   snapMarks, snapColour>>

RemoveConfirm ==
    /\ dialog = "RemoveProjectConfirm" /\ ClearOv /\ dialog' = "None"
    /\ projCount' = projCount - 1
    /\ overlay' = IF projCount = 1 THEN "LastProjectRemoved"
                  ELSE "Removed"
    /\ UNCHANGED <<page, fcKind, fcSearch, armed, hasSkills, libNoMatch,
                   libStarredOnly, libSearching, libDetailNoPreview,
                   libCompact, sel, qcSub, qcSel, qcCmdSel, watchingOff,
                   portalUnavailable, sourceAdded, updState, snapCapture,
                   snapCopyFailed, snapMarks, snapColour>>

RemoveCancel ==
    /\ dialog = "RemoveProjectConfirm" /\ dialog' = "None"
    /\ page' = "Settings" /\ overlay' = "None"
    /\ UNCHANGED <<fcKind, fcSearch, armed, hasSkills, libNoMatch,
                   libStarredOnly, libSearching, libDetailNoPreview,
                   libCompact, sel, qcSub, qcSel, qcCmdSel, projCount,
                   watchingOff, portalUnavailable, sourceAdded, updState,
                   snapCapture, snapCopyFailed, snapMarks, snapColour>>

CompactToggle ==
    /\ OnSet /\ libCompact' = ~libCompact
    /\ overlay' = IF libCompact THEN "CompactOff" ELSE "CompactOn"
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, sel, qcSub, qcSel, qcCmdSel,
                   projCount, watchingOff, portalUnavailable, sourceAdded,
                   updState, snapCapture, snapCopyFailed, snapMarks,
                   snapColour>>

AddTaskOK ==
    /\ OnSet /\ projCount >= 1 /\ overlay' = "TaskAdded"
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, updState, snapCapture, snapCopyFailed,
                   snapMarks, snapColour>>

AddTaskGuard ==
    /\ OnSet /\ projCount = 0 /\ overlay' = "NoProjectSelected"
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, updState, snapCapture, snapCopyFailed,
                   snapMarks, snapColour>>

ToggleTask ==
    /\ OnSet /\ overlay' = "TaskUpdated"
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, updState, snapCapture, snapCopyFailed,
                   snapMarks, snapColour>>

AssignOK ==
    /\ OnSet /\ projCount >= 1 /\ overlay' = "AddedToCollection"
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, updState, snapCapture, snapCopyFailed,
                   snapMarks, snapColour>>

AssignGuardNoProj ==
    /\ OnSet /\ projCount = 0
    /\ overlay' = "NoCollectionProjectSelected"
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, updState, snapCapture, snapCopyFailed,
                   snapMarks, snapColour>>

CreateCollection ==
    /\ OnSet /\ overlay' = "CollectionCreated"
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, updState, snapCapture, snapCopyFailed,
                   snapMarks, snapColour>>

CollectionMemberRemovedAct ==
    /\ OnSet /\ overlay' = "CollectionMemberRemoved"
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, updState, snapCapture, snapCopyFailed,
                   snapMarks, snapColour>>

DeleteCollection ==
    /\ OnSet /\ overlay' = "RemovedCollection"
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, updState, snapCapture, snapCopyFailed,
                   snapMarks, snapColour>>

FontApply ==
    /\ OnSet /\ overlay' = "FontSet"
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, updState, snapCapture, snapCopyFailed,
                   snapMarks, snapColour>>

FontResetAct ==
    /\ OnSet /\ overlay' = "FontReset"
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, updState, snapCapture, snapCopyFailed,
                   snapMarks, snapColour>>

CopyDiagnostics ==
    /\ OnSet /\ overlay' \in {"DiagnosticsCopied", "CopyFailed"}
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, updState, snapCapture, snapCopyFailed,
                   snapMarks, snapColour>>

CopySnapCmd ==
    /\ OnSet /\ overlay' = "CopiedSnapCommand"
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, updState, snapCapture, snapCopyFailed,
                   snapMarks, snapColour>>

SettingsRescan ==
    /\ OnSet /\ overlay' = "Rescan"
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, updState, snapCapture, snapCopyFailed,
                   snapMarks, snapColour>>

SourceRescanAct ==
    /\ OnSet /\ sourceAdded /\ overlay' = "SourceRescan"
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, updState, snapCapture, snapCopyFailed,
                   snapMarks, snapColour>>

RemoveSource ==
    /\ OnSet /\ sourceAdded /\ overlay' = "SourceRemoved"
    /\ sourceAdded' = FALSE
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   updState, snapCapture, snapCopyFailed, snapMarks,
                   snapColour>>

WatchingRescanGuard ==
    /\ OnSet /\ watchingOff /\ overlay' = "WatchingUnavailable"
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, updState, snapCapture, snapCopyFailed,
                   snapMarks, snapColour>>

HotkeysGuard ==
    /\ OnSet /\ portalUnavailable /\ overlay' = "HotkeysUnavailable"
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, updState, snapCapture, snapCopyFailed,
                   snapMarks, snapColour>>

ArmRebind ==
    /\ OnSet /\ overlay' = "Rebind" /\ armed' = TRUE
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, hasSkills, libNoMatch,
                   libStarredOnly, libSearching, libDetailNoPreview,
                   libCompact, sel, qcSub, qcSel, qcCmdSel, projCount,
                   watchingOff, portalUnavailable, sourceAdded, updState,
                   snapCapture, snapCopyFailed, snapMarks, snapColour>>

RebindCapture ==
    /\ armed /\ overlay = "Rebind" /\ overlay' = "ShortcutCaptured"
    /\ armed' = FALSE
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, hasSkills, libNoMatch,
                   libStarredOnly, libSearching, libDetailNoPreview,
                   libCompact, sel, qcSub, qcSel, qcCmdSel, projCount,
                   watchingOff, portalUnavailable, sourceAdded, updState,
                   snapCapture, snapCopyFailed, snapMarks, snapColour>>

RebindCancel ==
    /\ armed /\ overlay = "Rebind" /\ overlay' = "RebindCancelled"
    /\ armed' = FALSE
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, hasSkills, libNoMatch,
                   libStarredOnly, libSearching, libDetailNoPreview,
                   libCompact, sel, qcSub, qcSel, qcCmdSel, projCount,
                   watchingOff, portalUnavailable, sourceAdded, updState,
                   snapCapture, snapCopyFailed, snapMarks, snapColour>>

ResetShortcut ==
    /\ OnSet /\ ~armed /\ overlay' = "ShortcutReset"
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, updState, snapCapture, snapCopyFailed,
                   snapMarks, snapColour>>

ResetAllShortcuts ==
    /\ OnSet /\ overlay' = "ResetAllShortcuts"
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, updState, snapCapture, snapCopyFailed,
                   snapMarks, snapColour>>

(* ------------------------- Updates actions ------------------------- *)
UpdCheckOK ==
    /\ OnUpd /\ overlay' = "UpToDate" /\ updState' = "Idle"
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, snapCapture, snapCopyFailed, snapMarks,
                   snapColour>>

UpdCheckAvailable ==
    /\ OnUpd /\ overlay' = "PackageUpdateAvailable" /\ updState' = "Available"
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, snapCapture, snapCopyFailed, snapMarks,
                   snapColour>>

UpdCheckFail ==
    /\ OnUpd /\ overlay' = "CheckFailed" /\ updState' = "CheckFailed"
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, snapCapture, snapCopyFailed, snapMarks,
                   snapColour>>

UpdCheckNpx ==
    /\ OnUpd /\ overlay' = "NpxNote"
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, updState, snapCapture, snapCopyFailed,
                   snapMarks, snapColour>>

UpdPullOK ==
    /\ OnUpd /\ overlay' = "PullUpdated" /\ updState' = "Idle"
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, snapCapture, snapCopyFailed, snapMarks,
                   snapColour>>

UpdPullFail ==
    /\ OnUpd /\ overlay' = "PullFailed" /\ updState' = "PullFailed"
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, snapCapture, snapCopyFailed, snapMarks,
                   snapColour>>

UpdPullUpToDate ==
    /\ OnUpd /\ overlay' = "PullAlreadyUpToDate"
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, updState, snapCapture, snapCopyFailed,
                   snapMarks, snapColour>>

UpdDownloadOK ==
    /\ OnUpd /\ updState = "Available" /\ overlay' = "Downloaded"
    /\ updState' = "Idle"
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, snapCapture, snapCopyFailed, snapMarks,
                   snapColour>>

UpdDownloadFail ==
    /\ OnUpd /\ updState = "Available" /\ overlay' = "DownloadFailed"
    /\ updState' = "DownloadFailed"
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, snapCapture, snapCopyFailed, snapMarks,
                   snapColour>>

UpdOpenCatalog ==
    /\ OnUpd /\ updState' = "Catalog"
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, overlay, armed,
                   hasSkills, libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, snapCapture, snapCopyFailed, snapMarks,
                   snapColour>>

UpdInstallPkg ==
    /\ OnUpd /\ overlay' = "PackageInstalled"
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, updState, snapCapture, snapCopyFailed,
                   snapMarks, snapColour>>

UpdInstallPkgFail ==
    /\ OnUpd /\ overlay' = "InstallFailed"
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, updState, snapCapture, snapCopyFailed,
                   snapMarks, snapColour>>

UpdInstallUrl ==
    /\ OnUpd /\ overlay' = "InstalledFromUrl"
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, updState, snapCapture, snapCopyFailed,
                   snapMarks, snapColour>>

UpdInstallNpx ==
    /\ OnUpd /\ overlay' = "NpxInstalled"
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, updState, snapCapture, snapCopyFailed,
                   snapMarks, snapColour>>

UpdRemovePkg ==
    /\ OnUpd /\ overlay' \in {"Removed", "PackageRemoved"}
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, updState, snapCapture, snapCopyFailed,
                   snapMarks, snapColour>>

UpdRemovePkgFail ==
    /\ OnUpd /\ overlay' = "RemoveFailed"
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, updState, snapCapture, snapCopyFailed,
                   snapMarks, snapColour>>

OpenEditPackage ==
    /\ OnUpd /\ dialog' = "EditPackage"
    /\ UNCHANGED <<page, fcKind, fcSearch, overlay, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, updState, snapCapture, snapCopyFailed,
                   snapMarks, snapColour>>

EditPkgCancel ==
    /\ dialog = "EditPackage" /\ dialog' = "None" /\ page' = "Updates"
    /\ overlay' = "None"
    /\ UNCHANGED <<fcKind, fcSearch, armed, hasSkills, libNoMatch,
                   libStarredOnly, libSearching, libDetailNoPreview,
                   libCompact, sel, qcSub, qcSel, qcCmdSel, projCount,
                   watchingOff, portalUnavailable, sourceAdded, updState,
                   snapCapture, snapCopyFailed, snapMarks, snapColour>>

EditPkgSaveOK ==
    /\ dialog = "EditPackage" /\ dialog' = "None"
    /\ overlay' = "PackageUpdated"
    /\ UNCHANGED <<page, fcKind, fcSearch, armed, hasSkills, libNoMatch,
                   libStarredOnly, libSearching, libDetailNoPreview,
                   libCompact, sel, qcSub, qcSel, qcCmdSel, projCount,
                   watchingOff, portalUnavailable, sourceAdded, updState,
                   snapCapture, snapCopyFailed, snapMarks, snapColour>>

EditPkgSaveInvalid ==
    /\ dialog = "EditPackage" /\ ClearOv /\ overlay' = "PackageNameEmpty"
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, updState, snapCapture, snapCopyFailed,
                   snapMarks, snapColour>>


(* Watcher noticed a library change: Refresh + "Library updated" toast
   (app.rs PollWatcher; design frame Overlay - LibraryUpdated). *)
LibWatcherNotice ==
    /\ OnLib /\ overlay' = "LibraryUpdated"
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, updState, snapCapture, snapCopyFailed,
                   snapMarks, snapColour>>

(* Member-remove with no collection selected (design guard toast;
   collection selection itself is abstracted away). *)
CollectionMemberRemoveGuard ==
    /\ OnSet /\ overlay' = "NoCollectionSelected"
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, updState, snapCapture, snapCopyFailed,
                   snapMarks, snapColour>>

(* Per-package Check reporting up-to-date (design pill Check outcome). *)
UpdCheckPkgUpToDate ==
    /\ OnUpd /\ overlay' = "PackageUpToDate"
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, armed, hasSkills,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, updState, snapCapture, snapCopyFailed,
                   snapMarks, snapColour>>

(* ------------------------- Environment actions ------------------------- *)
EnvSkillsGone ==
    /\ NoModal /\ ClearOv /\ hasSkills' = FALSE
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, overlay, armed,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, updState, snapCapture, snapCopyFailed,
                   snapMarks, snapColour>>

EnvSkillsFound ==
    /\ NoModal /\ ClearOv /\ hasSkills' = TRUE
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, overlay, armed,
                   libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, projCount, watchingOff, portalUnavailable,
                   sourceAdded, updState, snapCapture, snapCopyFailed,
                   snapMarks, snapColour>>

EnvProjectsLost ==
    /\ NoModal /\ ClearOv /\ projCount' = 0
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, overlay, armed,
                   hasSkills, libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, watchingOff, portalUnavailable, sourceAdded,
                   updState, snapCapture, snapCopyFailed, snapMarks,
                   snapColour>>

EnvProjectsGained ==
    /\ NoModal /\ ClearOv /\ projCount = 0 /\ projCount' = 1
    /\ UNCHANGED <<page, dialog, fcKind, fcSearch, overlay, armed,
                   hasSkills, libNoMatch, libStarredOnly, libSearching,
                   libDetailNoPreview, libCompact, sel, qcSub, qcSel,
                   qcCmdSel, watchingOff, portalUnavailable, sourceAdded,
                   updState, snapCapture, snapCopyFailed, snapMarks,
                   snapColour>>

(* ------------------------- Spec ------------------------- *)
NextRaw ==
    \/ \E p \in Pages: NavTo(p)
    \/ \E d \in Dropdowns: OpenDropdown(d)
    \/ ChooseDropdown
    \/ CloseOverlay
    \/ LibSelectPreview \/ LibSelectNoPreview \/ LibSelectMulti
    \/ LibClearSelection \/ LibToggleStarred
    \/ LibSearchMatch \/ LibSearchNoMatch \/ LibClearSearch
    \/ LibStar \/ LibArchive \/ LibReveal \/ LibAnnotate \/ LibWatcherNotice
    \/ OpenBring \/ OpenBringGuard \/ BringCancel \/ BringConfirm
    \/ QcArmSkill \/ QcToggleSymlink \/ QcOpenHistory
    \/ QcCopyOK \/ QcCopyGuard \/ QcAddToCommand \/ QcAddNoCommand
    \/ QcArmCommand \/ QcCreateCommand \/ QcRemoveFromCommand
    \/ QcDeployOK \/ QcDeployGuard \/ QcCheckStatus \/ QcCheckGuard
    \/ QcPull \/ QcClearHistory
    \/ OpenEditCommand \/ OpenEditCommandGuard
    \/ EditCmdCancel \/ EditCmdSaveOK \/ EditCmdSaveInvalid
    \/ OpenSnap \/ CloseSnap \/ SnapCapture \/ SnapDrawMarks
    \/ SnapCrop \/ SnapCropGuard \/ SnapRedact \/ SnapRedactGuard
    \/ SnapClearMarks \/ SnapIsolate \/ SnapIsolateGuard
    \/ SnapPickColour \/ SnapSaveFail \/ SnapSaveGuardProj
    \/ SnapSaveGuardCapture \/ SnapPaste
    \/ EnvWatchingOff \/ EnvWatchingOn \/ EnvPortalLost \/ EnvPortalBack
    \/ \E k \in FcKinds: OpenFileChooser(k)
    \/ FcSearchOpen \/ FcBack \/ FcForwardGuard
    \/ FcOpenConfirm \/ FcOpenFail \/ FcCancel
    \/ OpenRemoveConfirm \/ RemoveConfirm \/ RemoveCancel
    \/ CompactToggle \/ AddTaskOK \/ AddTaskGuard \/ ToggleTask
    \/ AssignOK \/ AssignGuardNoProj \/ CreateCollection \/ CollectionMemberRemoveGuard
    \/ CollectionMemberRemovedAct \/ DeleteCollection
    \/ FontApply \/ FontResetAct \/ CopyDiagnostics \/ CopySnapCmd
    \/ SettingsRescan \/ SourceRescanAct \/ RemoveSource
    \/ WatchingRescanGuard \/ HotkeysGuard
    \/ ArmRebind \/ RebindCapture \/ RebindCancel
    \/ ResetShortcut \/ ResetAllShortcuts
    \/ UpdCheckOK \/ UpdCheckAvailable \/ UpdCheckFail \/ UpdCheckNpx \/ UpdCheckPkgUpToDate
    \/ UpdPullOK \/ UpdPullFail \/ UpdPullUpToDate
    \/ UpdDownloadOK \/ UpdDownloadFail \/ UpdOpenCatalog
    \/ UpdInstallPkg \/ UpdInstallPkgFail \/ UpdInstallUrl \/ UpdInstallNpx
    \/ UpdRemovePkg \/ UpdRemovePkgFail
    \/ OpenEditPackage \/ EditPkgCancel \/ EditPkgSaveOK \/ EditPkgSaveInvalid
    \/ EnvSkillsGone \/ EnvSkillsFound \/ EnvProjectsLost \/ EnvProjectsGained

Next == NextRaw /\ step' = step + 1

(* Bounded-checking bound (sub-plan 02): full unbounded exploration
   exceeded 15M distinct states at depth 15 on 2026-12-20; safety is
   therefore checked globally to 8 steps and per-page to 14 steps
   (MCBound* cfgs), complemented by unbounded reachability probes. *)
StepBound == step <= 8
BoundLib == step <= 14 /\ page = "Library"
BoundQc == step <= 14 /\ page = "QuickCopy"
BoundSet == step <= 14 /\ page = "Settings"
BoundUpd == step <= 14 /\ page = "Updates"

OverlayArmedView == <<overlay, armed, step>>
BoundAny == step <= 14

Spec == Init /\ [][Next]_Vars
SpecLib == InitPage("Library") /\ [][Next]_Vars
SpecQc == InitPage("QuickCopy") /\ [][Next]_Vars
SpecSet == InitPage("Settings") /\ [][Next]_Vars
SpecUpd == InitPage("Updates") /\ [][Next]_Vars

FairSpec ==
    /\ Spec
    /\ WF_Vars(CloseOverlay)
    /\ WF_Vars(RebindCapture)
    /\ WF_Vars(RebindCancel)

(* Liveness promises (bounded-checked under FairSpec only). *)
CopiedClears == [](overlay = "Copied" ~> <>(overlay /= "Copied"))
ArmedClears == [](armed ~> <>~armed)
DialogCloses == []((dialog = "BringToProject" /\ ClearOv) ~>
                      <>(dialog /= "BringToProject"))

=============================================================================
