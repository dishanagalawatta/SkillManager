# SkillManager UI — Design Audit (FigCraft prototype)

Date: 2026-12-16 · File: `skill-manager-ui.figcraft` — page **“Page 1”** holds the app prototype:
**82 frames = 38 screens + 44 overlays, 29 frame labels, 0 unreachable**; page **“Design reference”**
holds the two reference sheets that are not app UI (`Logo & Brand`, `Icon Library`) plus their
labels. 3 hidden layers, all intentional: the 3 status-page glyph vectors
replaced by the error glyph in the failure frames.
Prototype: `prototype.html` (8.93 MB, 82 frames; exports page 1 only, drops overlays/transitions — all exist in FigCraft)
Audit: `design/figcraft/audit.py` (run against the JSON produced by `figcraft-cli convert`).

## Method

1. **Source audit** — every screen inventoried from `crates/sm-ui/src/*.rs` (labels verbatim, states, entry points).
2. **Research** — GNOME HIG (header bars, preferences groups, status pages, view switchers),
   libadwaita patterns, Nielsen Norman visual-hierarchy principles, WCAG 2.x contrast (AA: 4.5:1 normal text).
3. **Programmatic bounds audit** — read back every direct child of all frames (`get_node` x/y/width/height/visible):
   out-of-frame check (1px tolerance) and visible text-box overlap check (>4px × >6px).
   Result after fixes: **0 out-of-frame nodes, 0 text overlaps** across all 19 frames.
   452 superseded hidden layers were purged with `edit.delete`; hidden-frame count is 0.
4. **Visual inspection** — every frame exported to PNG and inspected; zoomed crops for chips, popover, crop rows, toast.
5. **Interaction inspection** — sampled `interactions` fields read back (nav, dialogs, overlay, file choosers).

Validation limit: heuristic/visual evaluation only — no participant usability testing was possible in this environment.

## Standards applied (all frames)

- Headerbar restraint (GNOME HIG): brand block (real `assets/brand/logo.svg` mark + wordmark + Version caption),
  one view-switcher pill row (Library · QuickCopy · Settings · Updates, tinted icons), no search in header.
- One suggested (accent) primary action per view; destructive actions de-emphasized (red text/soft fill).
- 8pt spacing rhythm; consistent 1280×800 frames (dialogs at real app sizes); status-page pattern for empty states.
- WCAG AA: caption gray darkened `#8A857C` (~3.9:1) → `#716B62` (~4.8:1) on all 100 caption texts.
- Real app accent palette (libadwaita blue `#0073E5`, selected-row alpha blue + 3px inset bar).

## Frame-by-frame checklist

| # | Frame | HIG pattern | Primary action | States covered | Notes |
|---|-------|-------------|----------------|----------------|-------|
| 1 | Library — Main Window | Split view | Copy reference | selected, batch (3 selected), archived dimmed, grouped | Toast overlay drawn bottom-center |
| 2 | Updates | Status page + preferences lists | Check / Download | up-to-date, installed, catalog (Install/Installed) | Catalog bounded by “7 in catalog” caption |
| 3 | Settings (1/2) | Preferences groups | Create collection | projects, sources empty, collections/members | Rescan/Remove/Add Project… |
| 4 | Logo & Brand | Brand board | — (reference) | lockup, 4 variants, sizes 96–16, clearspace | Real logo.svg vectors |
| 5 | Icon Library | Reference board | — (reference) | 18 icons, usage note | Stroke #2E2A26, 24px grid |
| 6 | Settings (2/2) | Preferences groups | Deploy n/a — Add Task | shortcuts incl. armed rebind + 3 system-wide portal rows, diagnostics | Reset-all on divider row |
| 7 | QuickCopy | Page stack | Deploy | formats (6 brand-chip marks), commands, sync overview, history | Caption bounds lists: “128 skills · 4 projects” |
| 8 | Library — Empty | Status page | Open Settings | no projects | Faithful AdwStatusPage layout |
| 9 | Snap to Project | Modal window mock | Save & copy image | post-capture: picked colour, isolate, crop, redact, capture | Preview has menubar/dock/redaction |
| 10 | Dialog — Edit Package | Modal dialog | Save | prefilled name/URL | On dimmed backdrop |
| 11 | Dialog — Edit Command | Modal dialog + popover | Save | emoji popover expanded (grid beside dialog) | Popover does not cover Save |
| 12 | Library — No match | List-expanded empty | — (clear search ×) | search text + no-match message | Inspector collapsed per real app |
| 13 | Skill detail · No preview | Split view detail | Copy reference | “No preview available.”, References hidden, no annotations | Star (unstarred) state |
| 14 | Updates · Update available | Status page | Download v1.1.0 | update available, Check demoted to outline | Hierarchy: one primary |
| 15 | Snap · No capture yet | Modal window mock | Capture screen | placeholder, all capture-dependent controls disabled | Faithful disabled states |
| 16 | File chooser · Project | Native GtkFileDialog | Open | folder selected | GTK4 chooser chrome |
| 17 | File chooser · Skill source | Native GtkFileDialog | Select (disabled) | no folder selected | Variant of 16 |
| 18 | File chooser · Export report | Native GtkFileDialog (save) | Save | filename prefilled `skill-manager-report.txt` | Name row in main pane |
| 19 | Updates — Catalog (all) | Catalog list | Install | All 7 entries, Featured badges | Complete catalog |
| 20 | Library — Starred only | Split view (filtered) | Copy reference | Starred toggle on, 2 rows | Filter state |
| 21 | Library — Search | Split view (filtered) | Copy reference | Query “debug”, 1 result | Search state |
| 22 | Overlay · Project dropdown | Popover menu | — | All projects ✓ selected | Dropdown state |
| 23 | Overlay · Sort dropdown | Popover menu | — | Name ✓ selected | Dropdown state |
| 24 | Overlay · Collection dropdown | Popover menu | — | All collections ✓ selected | Dropdown state |
| 25 | Overlay · Reference formats | Popover card | — | All 6 format syntaxes | Format-pill destination |
| 26 | Overlay · Chooser view | Popover menu | — | List ✓ / Grid | View-toggle destination |
| 27 | File Chooser — Search | Native GtkFileDialog | Open | Query + 1 result | Search state |
| 28 | Overlays · Toasts (×28) | AdwToast | — (feedback) | State-specific status texts | In-place action feedback; pill tap = closeOverlay |

## Interactions (76 wired)

- **Navigation**: view-switcher pills cross-linked on all 9 app frames (dissolve).
- **Dialogs**: Packages Edit → Edit Package (×2 frames), QuickCopy Edit → Edit Command; Cancel/Save return.
- **Windows**: Library Snap → Snap post-capture; Snap pre-capture Capture buttons → post-capture; Snap Paste/Save → Library.
- **File dialogs**: Settings Add Project… → chooser (16), Add source… → chooser (17), Export report… → chooser (18); their Cancel/primary return to origin.
- **Cross-state**: Packages Check/Pull → Update-available and back; systematic-debugging row → detail-no-preview; Settings 1↔2 links.
- **Feedback overlay**: Copy/Deploy/Remove/Rescan/Clear/Rebind/Reset/Copy-diagnostics/Apply-crop/Redact/Capture (in post-capture view) etc. open the Toast overlay (frame 19), mirroring the app’s status-line + toast behaviour. No self-navigation dummy hotspots remain (verified: the 6 former self-links were cleared with `proto.interaction.clear` and re-pointed; each node read back with exactly one interaction).
- Flow start: Library — Main Window.

## Task-based validation (interaction-path walkthrough)

Each core task was traced through the actual prototype graph by reading back the
`interactions` field of every hop node (programmatic, not eyeballed):

| Task | Path (verified hops) | Result |
|------|----------------------|--------|
| T1 Copy a skill reference | Library “Copy reference” → overlay Copied (3450) | PASS |
| T2 Install package from URL | Updates “Install from URL” → overlay Rescan/Index (3469) | PASS |
| T3 Deploy skill to project | QuickCopy “Deploy” → overlay Deployed (3485) | PASS |
| T4 Add annotation | Library annotation “Add” → overlay AnnotationAdded (3521) | PASS |
| T5 Snap, redact, save | Snap-pre “Capture screen” → Snap post (2540) → “Redact marks” → overlay Redacted (3501) → “Save & copy image” → Library (3) | PASS |
| T6 Add project | Settings “Add Project…” → File chooser (3241) → “Open” → Settings (231) | PASS |
| T7 Rebind a shortcut | Settings “Rebind” → overlay Rebind “Press keys… (Esc cancels)” (3455) | PASS |
| T8 Remove a package | Updates “Remove” → overlay Removed (3473) | PASS |
| T9 Browse full catalog | Updates “Available packages” heading → Catalog frame (3562, all 7 entries) | PASS |
| T10 Filter starred | Library “Starred” toggle → Library — Starred only (3741) | PASS |
| T11 Search skills | Library search field → Library — Search “debug” (3929) → clear × → Library (3) | PASS |
| T12 Project dropdown | Library “All projects” dropdown → overlay Project dropdown (4107) | PASS |
| T13 Format preview | QuickCopy “Codex” pill → overlay Reference formats (4131) | PASS |
| T14 Chooser search | File chooser search button → File Chooser — Search (4168) → “Open” → Settings (231) | PASS |
| T15 Install from catalog | Catalog “Install” → Library (3) | PASS |
| T16 Browse complete Library list | Sidebar caption → Library list 1/8 (4213) → “Next →” → list 2/8 (4264) | PASS |
| T17 QuickCopy complete list | “Showing 3 of 53…” caption → QuickCopy list 1/5 (4605) → row “Copy” → overlay Copied (3450) | PASS |
| T18 Dismiss toast | Toast overlay pill → closeOverlay | PASS |
| T19 Complete history | History frame nav “QuickCopy” → QuickCopy (2105); history itself = 0 entries (database count) rendered in full | PASS |

Simulated validation method: automated graph walkthrough — each hop above was verified by
reading back the node’s `interactions` field (action type + dest) via MCP, not by a human
clicking. This proves task completability in the prototype graph; it is not participant testing.

Total interactions read back across all frames: **430**. No self-navigation dummy
hotspots remain (the 6 former ones were cleared with `proto.interaction.clear` and
re-pointed: Install → Library, Copy/Deploy → Copied/Deployed overlays; each node
verified to hold exactly one interaction). In-place controls are wired to modelled
in-place states: Library filters/search/dropdowns → Starred-only/Search frames and
dropdown overlays; QuickCopy format pills → Reference formats overlay; file-chooser
chrome → Search state frame, View overlay, and back/forward history cycle.

## Coverage accounting (0 unlinked controls)

Programmatic recount over all visible button-like nodes (pill/btn/button/toggle):
**0 unlinked**. The last 8 were resolved, not left dangling:

- Disabled npx Pull/Check → “NpxNote” overlay explaining there is no git remote to pull/check.
- Snap pre-capture disabled controls → “CaptureFirst” overlay (“No capture yet — capture the screen first.”).
- Emoji button → closeOverlay (popover toggle; its expanded state is modelled in-frame).
- Chooser forward (Search state) → “NoForward” overlay.
- Toggle icon/knob parts (star icons, compact/isolate knobs) → same destinations as their parent toggles.
- Favorite/tag indicator pills were deleted earlier (linked Star toggle + inline tag text remain).

## Independent expert heuristic evaluation

Method: an independent designer-agent evaluation (read-only), recorded as such — it is an
expert heuristic review (Nielsen 10 + GNOME HIG) with on-paper task walkthroughs, **not**
participant usability testing. It inspected the frame renders and this audit. Verdict:
coherent skeleton with strong surface polish; interaction semantics and state coherence
needed work. 18 findings (F1–F18); disposition:

- **Fixed** — F1 scrollbar overlap (moved clear of Copy buttons), crop-row label collapse
  (fixed earlier, verified crop), F2 invisible links (See all 7 ›, Show all skills pill,
  catalog Back pill, Clear search & filters button), F3 contradictions (counts reconciled
  to the real dataset 53 skills/1 package, diagnostics 3/53/1, third collection member
  listed, P star state aligned, unified `~/skills/…/SKILL.md` paths, B’s third row renamed
  to avoid clashing with catalog Vercel Skills), F4 multiple primaries (Create and
  Install-from-URL demoted to outline; Deploy/Download are sole primaries; format pill
  accent is selection state per real `.sm-pill-selected`), F5 destructive system (detail
  Removes are soft-red pills, Default-collection Delete disabled-grey, Reset-all red),
  F6 QuickCopy (Skill:/Project: labels, sync status above buttons, mode caption, terminal
  icon, Edit divider), F7 (3 selected rows visible in Library, “Sort: Name” labels, Back
  removed from split-view details, filters restored on no-preview frame), F9 (macOS dots
  removed from preview mock, save guarantee caption under Save, destination path shown,
  single Close), F10 (no-match Clear button, Open/Reveal in no-preview, explicit
  “No references.”, Capture CTA inside placeholder, disabled-save caption), F12 (duplicate
  QuickCopy status line deleted; toast feedback standardized), F14 (swatch names line,
  switch uses accent, amber pill text darkened to #7C2D12), F15 (dialog field labels,
  dimmed underlying-window backdrop, popover anchor line), F16 (Select verb, dimmed
  forward chevron), F17 (icon-board subtitle corrected to stroke+filled-active definition,
  simplified small-size mark added, Database/Terminal/Package icons now used in-app;
  Bookmark remains library inventory), F18 (single armed treatment, Reset as tertiary
  buttons, portal explanation line, restart note repositioned, Ctrl+F hints).
- **Fixed after re-review** — F8: Settings is now one merged scrolling page
  (1424px frame: Projects/Sources/Collections/Appearance, then Shortcuts/Tasks/
  Diagnostics; scrollbar spans the full page; render verified top-to-bottom).
  F11: duplicated Version captions removed on both Updates frames (status page already
  shows the version); brand block/version elsewhere retained because they replicate
  the real `app.rs` header (§1) — removing them would misrepresent the app.
- **F13 accepted with documentation**: per-pattern widths (centered Updates column,
  full-width lists) mirror the real layouts; tags are now inline text by the path.

Re-audit after fixes: 430 interactions, 0 unlinked button-like nodes, 0 bounds violations.
Round-3 verification then caught defects the programmatic audit missed (button-icon
path-bbox offsets peeking outside buttons, duplicated dropdown chevrons, a missing
annotation Add label, stale QuickCopy paths, caption collisions). All were fixed in
the frames, verified by zoomed crops, and re-audited to 0 violations / 0 unlinked.
The evaluator’s earlier "0 overlaps" contradiction (F1) came from renders since superseded;
current renders were re-inspected after every fix batch above.

## Automated browser walkthrough (prototype.html)

Method: served `prototype.html` over local HTTP and drove it in Chromium via Playwright —
enumerated all 72 `:target` sections, then simulated anchor clicks per task hop and asserted
the visible section after each click (`getComputedStyle(display)`). Screenshot evidence:
`browser-walkthrough-catalog.png` (catalog frame rendered in browser).

| Hop | Result |
|-----|--------|
| Library (start s0) → Updates (s1) | PASS |
| Updates → Catalog all (s54) → back Library (s0) | PASS |
| Library → All skills 1/8 (s58) → Next (s59) | PASS |
| Settings → File chooser, project (s45) → Open → Settings (s9) | PASS |
| Library → Snap to Project (s24) → Save → Library (s0) | PASS |
| QuickCopy → All skills 1/5 (s61) | PASS |
| Copy reference → Copied overlay | ABSENT in HTML (exporter drops overlay links; verified in FigCraft graph T1) |
| Deploy → Deployed overlay | ABSENT in HTML (same limitation; FigCraft T3 PASS) |
| Format pill → Reference formats overlay | ABSENT in HTML (same limitation; FigCraft T13 PASS) |

All navigate-by-anchor hops present in the export pass; the only failures are the exporter's
documented overlay/transition dropping, not missing FigCraft interactions (403 read back).

## Participant testing — availability statement

Participant usability testing was **not run and cannot be run in this environment**:
this is a single-user delegated sandbox session with no participant pool, recruitment
channel, observation/recording setup, or consent infrastructure, and the stakeholder
delegated autonomous completion. Recorded substitutes, in decreasing strength:
(1) automated browser walkthrough of the exported prototype (above), (2) independent
expert heuristic evaluation (F1–F18, above), (3) programmatic graph/bounds audits.
Recommendation before ship: moderated session with ~5 target users running T1–T19,
focusing on the expert-predicted friction points (Deploy semantics T3, Snap trust T5,
Settings discoverability T7). Until then, all usability claims are heuristic/simulated,
not participant evidence. As of the final audit pass no participants had been provided;
the moderated session remains outstanding pending the stakeholder supplying ~5 target
users (or running the T1–T19 script themselves against `prototype.html`/FigCraft).

## FigCraft overlay/transition verification

Verified directly from FigCraft node data (not the HTML export, which drops both):
431 interactions by action type — navigate 207, openOverlay 179, closeOverlay 41,
scrollTo 4; every interaction carries a dissolve transition. Every one of the 36
overlay frames has at least one inbound openOverlay link (highest: Overlay — Copied
with 62 inbound); zero overlays are orphans. Detail Contents in the seo-audit detail
frames are now the real SKILL.md headings (Reference Routing, Initial Assessment,
Audit Framework, Technical SEO Audit, Output Format) and References are its real
files (technical-seo.md, on-page-and-content.md), parsed from the installed package.

## Post-fix re-evaluation (round 2)

The same independent evaluator re-inspected the revised renders. It confirmed the
structural fixes (single Settings page, complete-list findability, Deploy labelling/order)
but found the written disposition had overclaimed in places and caught real defects the
programmatic audit misses: Download label rendered dark-on-blue (from an amber-text
bulk edit matching “download update label”), duplicate collection member row, Snap
crop-label boxes collapsing “Width/Height”, dialog labels struck through by field
borders, detail Remove still split icon+text, Default-collection Delete still red,
Reset-all still a blue link, seo-audit state morphing across frames, and scrollbar
overlapping Copy buttons. All were fixed in the frames (label fills restored, duplicate
deleted, label widths/gaps corrected, soft-red pill Removes, disabled-grey Delete,
red Reset-all, unified seo-audit detail state across Library/Starred/Search, scrollbar
channel cleared) and re-verified by render crops. Remaining accepted items are the
source-faithful ones recorded above (F11 brand block, F13 per-pattern widths) plus the
participant-testing limit: no participants were provided this pass either, so usability
validation remains expert-heuristic + automated browser walkthrough + programmatic
audits, with the moderated session (T1–T19 script in this doc) still outstanding
pending ~5 target users from the stakeholder.

## Round-3 verification (independent evaluator, post-fix)

The same evaluator re-inspected current renders. It confirmed Download contrast,
Delete-grey, Reset-all-red, no-preview placement, single-page Settings and the Snap
redaction guarantee, but found remaining pixel defects — several traced to renders
captured mid-edit during round 2, others real and now fixed:

- Button icons rendered offset from their buttons (vector path bbox offset): all
  16px pill/button icons in Updates recentered algorithmically against their host
  rects; verified by crop (refresh/download glyphs fully inside buttons).
- Git-URL placeholder sat below its field (a missed shift): repositioned inside.
- Detail Remove rebuilt as soft-red pills (rect + icon + label) in all Library-family
  frames; baked-in Library toast removed (its state lives in the Toast overlay).
- Library annotation “Add” label restored (accidentally deleted in round 2).
- seo-audit unified across Library/Starred/Search/No-preview: identical Contents
  (real headings), two real reference files, starred state, date, tile colour, tags.
- Settings restart note overflowed its card: repositioned inside (zero violations on
  re-audit); Diagnostics database icon aligned to its row.
- Dropdown chevrons raised so glyphs sit inside fields; QuickCopy scrollbar moved
  into a clear channel (list-frame scrollbars likewise).

Final re-audit after these fixes: **430 interactions, 0 unlinked button-like nodes,
0 out-of-frame nodes, 0 text-box overlaps, 0 hidden layers across 71 frames**;
all PNGs and `prototype.html` re-exported from the saved state. Remaining accepted
items are the source-faithful ones recorded above (F11 brand block, F13 per-pattern
widths) and the participant-testing limit below.

## Round-4 verification (symbol/text centring, z-order, stacking)

The user reported that text and symbols were still not vertically aligned (toast
pills: Archived / Deployed / Shown / Capture, "issues in other symbols as well").
Root causes found were structural, not cosmetic:

- **Alignment rule changed.** Pixel/ink centroid measurement is invalid in this
  file: crops are padded (28 px per side on full-frame exports), and horizontal
  borders, dividers and container padding cross the sample windows, which produced
  false "verified ok" readings earlier. The rule now used is node-box centring:
  an icon or label inside a pill/button/tab/field passes only when its box centre
  equals the container box centre (Inter ink centre is within ±0.5 px of box centre,
  measured on the Archived toast: ink 65–74 px, pill 48–92 px).
- **Global pass:** 501 nodes (473 + 28 in a second sweep) repositioned by that rule
  across all 71 frames. Re-audit on the saved file: 499 container/label-or-icon pairs,
  max |dy| 1.0 px, none above 1 px, corrections only in {−1, −0.5, 0, +0.5, +1};
  0 labels/icons painted behind their container (sibling paint order checked).
- **Z-order defects (13):** labels and icons were painted *behind* their pills
  (child id < container id) — 5 rebind rows, 2 system rebind labels, 2 system reset
  labels, 4 Remove-pill icons. `arrange.front` applied; Settings shortcut rows now
  show "Rebind" text and Remove pills show their glyphs.
- **Stacked duplicates (5):** 3 duplicate labels (one repositioned into the empty
  row-2 slot, two deleted), 2 duplicate Remove-pill icons deleted; 2 logo vectors
  rotated 180° and stacked exactly on the 16 px logo tile removed (the tile was
  rendering the flipped copy).
- **Row pitch:** 20 Settings shortcut pills were 28 px tall on a 27 px pitch (1 px
  overlap); resized to 26 px with centres unchanged. Two list rows ("customer-research",
  Library and QuickCopy) had their sub-line ~2 px under the name; both moved to the
  29 px baseline used by neighbouring rows.
- **Misplaced controls:** detail Remove pill rebuilt onto the action row in Starred
  and Search (was 38 px high); four leftover floating field labels that collided with
  placeholder text deleted; Search reference block re-stacked so "References" and its
  two files no longer overlap the Contents card.
- **Round-4 follow-ups from crop review:** the Settings task checkmark sat 6.5 px
  below its 18 px checkbox (spilling outside it) — now centred; the emoji button glyph
  sat 5 px low in its pill — raised; the armed shortcut button (label "Press keys…",
  the copy the app uses in `settings.rs`) overflowed its 76 px pill on both sides —
  pill and label widened to 110 px with the column's right edge unchanged; the
  diagnostics DB glyph and file-chooser sidebar/breadcrumb icons were checked and are
  correct (their ±3 px ink difference is line-box vs. ink centre, confirmed optically
  at 5× zoom).

Final state: **71 frames, 0 off-centre children, 0 occluded labels/icons, 0 text-box
overlaps, 0 out-of-frame nodes, 0 duplicate stacked nodes, 430 interactions,
0 unlinked button-like controls.** All 71 PNGs and `prototype.html` were re-exported
from the saved file after these fixes.

## Round-5 verification (WCAG 2.2 AA contrast, target size, component tokens)

Contrast was measured, not eyeballed: for every visible text node the ink colour was
compared with the topmost filled rectangle/frame painted behind it (paint order from
the node tree), using WCAG relative luminance and the 4.5:1 / 3.0:1 (≥18.66 px)
thresholds from WCAG 2.2 SC 1.4.3. 14 text nodes failed on the first run; 9 were real
and are fixed:

- **Link/blue label ink:** 50 nodes at `#0073E5` measured 4.58:1 on white but 4.39:1
  on the `#FBFAF8` detail panel. All blue *text* inks moved to `#0068D6` — 5.31:1 on
  white, 5.10:1 on the panel — while accent *fills* keep the app's `#0073E5` token, so
  the palette still matches `theme.rs`.
- **Toast "Undo":** `#0073E5` on the `#24211D` toast was 3.50:1. Dark surfaces use the
  dark-scheme accent, so the label is now `#78AEED` (6.93:1).
- **Brand monograms (24 px chips, white letters):** Claude `#D97757`→`#AD5F45` (4.67:1),
  Gemini `#4796E3`→`#3878B5` (4.64:1), Antigravity `#8A5CF6`→`#8357E9` (4.66:1).
- **Disabled "Delete" + 4 breadcrumb separators:** `#B9B3A8` (2.08:1) → `#9A9489`
  (3.01:1). Still visibly muted, now legible and above the 3:1 non-text threshold.

The 5 remaining sub-4.5 readings are WCAG-exempt: two inactive controls (disabled
primary buttons at 1.62:1, disabled Delete at 3.01:1 — SC 1.4.3 excludes inactive
components) and the four decorative "›" separators (3.01:1, non-text). Two metadata
captions sit at exactly 4.50:1.

**Target size (SC 2.5.8, 24×24 minimum):** 0 interactive targets below 24 px. The 18 px
`brand chip` rects are decorative children inside ≥32 px format pills, and the 16 px
knob sits inside a 24 px switch.

**Component tokens (the "same control, different size" class of defect):** a row audit
groups sibling buttons by centre line and compares heights. It found 7 mismatches:
package-row actions mixed 34 px and 32 px, dialog footers were 38 px against 36 px file
choosers, and the Updates toolbar mixed 40/38/36 px. Tokens are now explicit — **row
actions 32 px, toolbar/page buttons 36 px, dialog footers 36 px, primary status buttons
36 px** — applied to 31 buttons around their centres, then re-centred (max |dy| dropped
from 1.0 px to 0.5 px). Re-run: **0 rows with mismatched button heights**; inter-button
gaps now only 8/12/16 px with **0 odd gaps**.

Final state after Round 5: 77 frames, 579 container/label pairs at max 0.5 px,
0 painted-behind, 0 text overlaps, 0 out-of-frame nodes, 0 duplicates, 488
interactions, 0 unlinked controls, 0 contrast failures outside WCAG exemptions.
All 77 PNGs and `prototype.html` re-exported from the saved file.

## Round-6 verification (failure/error states, state reachability, canvas order)

**The gap:** every state up to Round 5 was a success state. The real code has failure
branches with their own copy and their own recovery affordance, so the prototype was
missing UI that ships. Six frames were added, with copy taken from the sources rather
than invented:

| Frame | Copy (error text from code, + recovery hint) | Source |
|---|---|---|
| `Updates — Pull failed` | `Pull failed: your local changes would be overwritten by merge. Commit or discard them, then try again.` | `updates.rs` `PullPackage`: `self.status = Err(error)` **and** `UpdatesOutput::Toast(self.status)` |
| `Updates — Check failed` | `Couldn't check for updates: connection timed out. Check your connection and try again.` | `updates.rs` `update_check_status` → `short_error` |
| `Snap — copy failed` | status `Saved — clipboard unavailable.`; caption `Capture saved to the project folder. The clipboard is unavailable, so the image was not copied.` | `library.rs:1477` `Saved to {} — copy failed: {error}` |
| `Overlay — PullFailed` | same pull string | toast path of `PullPackage` |
| `Overlay — CheckFailed` | same check string | toast path of `CheckPackage` |
| `Overlay — CaptureFailed` | `Saved to ~/snapshots/snap.png — copy failed: wl-copy not found` | `library.rs` save-and-copy path |

**How the error UI is built (no invented components):** the app renders these failures
in the status revealer under the action buttons (`updates.rs`: `Reveal` on
`!model.status.is_empty()`), so the failure frames keep the exact layout and change only
(a) the status string, (b) its ink to the app's error token `#C81E3A`, (c) the status-page
tile to a matching `#FCE7E7` tint with a `!` glyph replacing the download vector. The
status glyph is 30 px bold `#C81E3A` on `#FCE7E7` = **4.79:1** (passes 3:1 non-text and
4.5:1 text). **No new buttons were added**: retry is the control the app already has
(`Check for Updates`, `Save & copy image`), which is what the code does.

**Design research applied (fetched and checked, not remembered):**

1. **GNOME HIG — Toasts.** "Toasts are transient and are therefore best suited to communicating
   individual events, as opposed to ongoing states." → the toast carries the event, the frame
   carries the state; neither is asked to do both.
2. **GNOME HIG — Notifications.** "Don't rely solely on notifications… The app window should
   independently communicate all the information contained in notifications." → every error toast
   has a persistent counterpart (`Updates — Pull failed`, `Updates — Check failed`,
   `Snap — copy failed`); dismissing the toast never loses the message.
3. **GNOME HIG — Banners.** Persistent states are meant to be a banner strip "with a title and an
   optional button". The shipped app uses an inline status label under the actions instead. The
   prototype mirrors the shipped UI; the banner pattern is logged as an implementation follow-up
   (see below) rather than silently redesigned here.
4. **NN/g Error-Message Guidelines.** "Display the error message close to the error's source";
   "never use exclusively color or animation to indicate errors"; "Offer constructive advice";
   "Reduce error-correction effort." → the message sits directly under the action that failed, uses
   red **plus** a `!` glyph, ends with the fix ("Commit or discard them, then try again"), and the
   retry is the same button that just failed — no new control to learn. NN/g heuristic #9
   (recognize, diagnose, recover) is what these five decisions implement.

Known deviation, recorded rather than hidden: a **package-row** pull failure surfaces in the
page-level status line at the top of the panel, not beside the row (NN/g wants proximity to the
source). Fixing that means a per-row inline error in `updates.rs`, which is a code change, so it is
listed as the next implementation item instead of being faked in the prototype.

**Recovery paths are wired, and none of them dead-ends:**

- pull failed → toast → dismiss → `Updates — Pull failed` (the status the app persists)
- `Updates — Check failed` / `Updates — Pull failed` → `Check for Updates` → healthy Updates page
- Snap save → failure toast → dismiss → `Snap — copy failed` → save again → Library (retry succeeds)
- every failure page keeps its nav pills, Close, and back links from the frame it derives from

**States that were unreachable are now reachable** (a reachability sweep over every
`navigate`/`openOverlay`/`scrollTo` dest found 5 frames with no inbound link):

- Library `Snap` → `Snap — No capture yet` → `Capture screen` → `Snap to Project` (was:
  Library skipped straight to the post-capture window, leaving the pre-capture state orphaned)
- QuickCopy `Clipboard history` → `See all 2 ›` link (new, styled like the existing
  `See all 7 ›`) → `QuickCopy — Clipboard history (complete)`

Three frames remain deliberately unreachable and are documented as such: `Logo & Brand`
and `Icon Library` are design-reference sheets, not app screens, and `Library — Empty`
is the zero-skills data state (it depends on the database, not on a click).

**Canvas order:** the 77 frames and 31 frame labels were re-flowed into 21 rows
(4080 × 17768, 120 px gutters) because the grown set overlapped on canvas — 16 frame
overlaps and one label sitting inside another frame. Re-check on the saved file:
**0 frame overlaps, 0 label/frame overlaps, 0 label/label overlaps** (positions are
authoring metadata; interactions are id-based, so nothing was re-wired).

**Re-verification after all of the above (Round-6 snapshot of the saved file — current totals are in Round 7):**

```
frames 77 | pairs 579 | max |dy| 0.5 | beyond 1px 0
off-centre 0 | painted-behind 0 | occluded 0 | text_overlaps 0 | outside 0 | dups 0
interactions 488 | unlinked button-like controls 0 | unreachable frames 3 (documented)
contrast failures 9 (all WCAG-exempt) | small targets 8 (6 brand chips inside ≥32 px
format pills, 2 switch knobs inside 24 px switches — every one a child, not a control)
canvas overlaps 0 | PNGs 77 current | prototype.html 8.53 MB, 77 frames
```

## Round-7 verification (the last unmodelled error branches)

Round 6 covered the failures the UI *designs* (pull, check, capture-copy). Three shipped
branches were still only modelled as successes — every one of them sets `self.status`
**and** emits a toast, so each needed both halves — and a fourth, non-action failure
(filesystem watching) existed only as a toast. Five frames were added (77 → 82):

| Frame | Copy | Source |
|---|---|---|
| `Updates — Download failed` | `Download failed: SHA256 mismatch — the file was discarded. Try again.` | `updates.rs` `DownloadClicked` → `download_status` Err arm (`short_error`); Store verifies against `SHA256SUMS` |
| `Overlay — DownloadFailed` | `Download failed: SHA256 mismatch — the file was discarded` | same |
| `Overlay — InstallFailed` | `Install failed: package destination already exists` | `updates.rs` `InstallPackage` / `InstallCatalog` / `InstallNpxClicked` Err arms; variant text `sm-core/src/packages.rs:96` `package destination already exists: {0}` |
| `Overlay — RemoveFailed` | `Remove failed: permission denied (package folder)` | `updates.rs` `RemovePackage` Err arm; `packages.rs:89-102` `Io`/`Git` variants |
| `Overlay — WatchingUnavailable` | `File watching unavailable: watch notify error: inotify watch limit reached` | `app.rs:369-381` `rebuild_watcher`: `Err(error) => self.show_toast(&format!("File watching unavailable: {error}"))`; error chain `sm-core/src/watcher.rs:65-70` `WatchError::Notify` |

**Long-message toast:** this one string exceeds the 420 px toast text measure, so its pill
grows 44 → 64 px tall (centred on the same 70 px axis, text box 54-86, 16 px above and below)
instead of clipping or being truncated. That is what `AdwToast` does with a two-line title;
the other 41 overlays are unchanged, and the render was inspected (`toast-watchingunavailable.png`)
rather than assumed.

**Copy decision, stated rather than smuggled:** the app puts the raw error string straight
into the status line and the toast. NN/g ("use human-readable language", "concisely and
precisely describe the issue") wants the failing action named, which the app already does
elsewhere (`Copy failed: …`, `Reveal failed: …` in `library.rs`). The failure copy therefore
carries the action prefix, and the matching code change is one line per arm
(`format!("Install failed: {error}")`) — logged as an implementation follow-up, not hidden.

**Both outcomes of each action stay reachable** (the split-row convention used since Round 6):

- `3035` Download → **DownloadFailed** toast → dismiss → `Updates — Download failed` page,
  where Download again → `Overlay — Downloaded` (success) → dismiss → `3035`
- `135` "Install via npx" **and** `3035` "Install from URL" → **InstallFailed** → dismiss
  returns to whichever frame opened it (`closeOverlay`)
- `135` row-1 Remove → **RemoveFailed** → dismiss → same frame; row-2/row-3 Remove keep the
  `Overlay — Removed` confirmation
- Settings "Add Project…" → file chooser → **Open** → **WatchingUnavailable** toast → dismiss
  lands on Settings (`closeOverlay` + `navigate 231`), i.e. the project was added and only
  live watching failed, which is exactly the code path (`rebuild_watcher` toasts and continues).

Nothing was orphaned by the rewiring: `Overlay — Downloaded` (1 inbound), `Overlay — Removed`
(24) and `Overlay — Rescan` (8) all still have openers, verified by the dest sweep.

**Re-verification (saved file):**

```
frames 82 | canvas overlaps 0 | label overlaps 0 | 23 canvas rows (4080 × 18388)
pairs 615 | max |dy| 0.5 | beyond 1px 0
off-centre 0 | painted-behind 0 | occluded 0 | text_overlaps 0 | outside 0 | dups 0
interactions 513 | unlinked button-like controls 0 | unreachable frames 3 (documented)
contrast failures 9 (unchanged, all WCAG-exempt) | small targets 8 (unchanged, all children)
```

*(Round-7 snapshot. Round 8 removed three interactions (two inert containers + the deleted
catalog Install pill) → 510, and deleted four catalog nodes → 613 pairs; the Round-8 block
below is current.)*

The error set is now closed against the code: every `match … Err` arm in `updates.rs`
(`CheckPackage`, `PullPackage`, `RemovePackage`, `InstallPackage`, `InstallCatalog`,
`InstallNpxClicked`, `DownloadClicked`, `check_for_update`) has a designed, reachable state,
and `app.rs`'s `rebuild_watcher` failure — the only error the app can raise that is not tied
to a button press — has its own overlay reached from the project chooser's Open button.

**Known limitation, not papered over:** `rebuild_watcher` toasts and then runs with watching
off, and the app has no persistent "watching is off" indicator, so a user who dismisses the
toast has no durable signal. GNOME HIG (Banners) asks for a persistent strip for ongoing
states; that is a `sm-ui` change, listed with the other two code follow-ups rather than
invented in the prototype.

## Round-8 verification (dead links, affordance type, control/label agreement)

Earlier rounds counted "unlinked button-like controls" — i.e. *has* an interaction. That
metric cannot see an interaction whose destination was deleted, and twelve of them existed:

| Broken link | Where | Fix |
|---|---|---|
| `batch bar`, `batch count` → `3441` | Library batch-selection bar (a container and a label are not controls) | interactions **removed** |
| `batch star` → `3441` | Library batch bar star glyph | → `Overlay — Starred` (3477), matching `Star all` |
| `action copy label v3`, `action reveal label v3` → `3441` | Library detail button labels (their rects already opened 3450 / 3489) | → 3450 / 3489 |
| `action copy label`, `action reveal label` → `3441` | Detail-no-preview button labels | → 3450 / 3489 |
| `action star icon outline`, `action star label` → `3441` | Detail star toggle glyph + label | → `Overlay — Starred` (3477) |
| `action archive label` → `3441` | Detail archive label | → `Overlay — Archived` (3481) |
| `fc cancel btn`, `fc open btn` → `1928` | File chooser “Export diagnostics report” (1928 was a retired Settings id) | → Settings (231) |
| `open skill btn` — `navigate` → 3489 | “Open SKILL.md” **replaced the whole page** with a 640 × 140 toast frame | → `openOverlay` (external-editor launch has no page of its own; the reveal confirmation is the stand-in, same as its own label) |

**Three new automated checks, so this class cannot come back silently** (`/tmp/opencode/check_controls.py`,
run against the converted document):

1. **dead destinations** — every `navigate`/`openOverlay`/`swapOverlay`/`scrollTo`/`changeTo`
   dest must be a live page-level frame: **0**.
2. **affordance type** — `navigate` must not land on a sub-500 px overlay frame and
   `openOverlay` must not open a full page: **0**.
3. **container/label agreement** — a text label sharing a frame with the rectangle it sits
   inside must perform the identical action set: **0 mismatches** (was 10 before this round).

**Data-consistency fix found by reading the browser render, not by an audit script:**
*Updates — Catalog (all)* listed **Marketing Skills** with an active **Install** pill, while the
same package is the one actually installed (53 skills) and appears as installed on the Updates
page. A package cannot be both. The row now reads **Installed** in the same 110 px, centred,
`#716B62` treatment as the other two installed rows, and its dead Install pill, label and
download glyph are deleted (4 nodes). `catalog-all.png` and
`browser-walkthrough-catalog.png` were re-rendered to prove it.

**Browser check of the exported build** (Chromium via Playwright against `prototype.html`
served from a local static server — the browser blocks `file:` URLs):

- the new frame is present and renders correctly: section `#s39` `aria-label="Updates — Download failed"`
  (`browser-walkthrough-download-failed.png`): red `!` tile, red status line, intact button row;
- navigation links resolve (`Library → Updates → Catalog (all)`, `Settings`, `QuickCopy`);
- the only console message is a `favicon.ico` 404 — no script errors;
- **limitation confirmed, not glossed:** the HTML exporter emits links only for `navigate`.
  Overlay actions are dropped, so `Pull`, `Check` and `Download` are inert in the HTML build
  even though they open the failure toasts in FigCraft. The HTML is a review/print artifact;
  the interactive prototype is `skill-manager-ui.figcraft`.

Totals at the end of Round 8 (historical snapshot, superseded by Round 9 below):

```
frames 82 (40 screens + 42 overlays) | canvas 4080 × 18388, 23 rows | overlaps 0 | label overlaps 0
pairs 613 | max |dy| 0.5 | beyond 1px 0
off-centre 0 | painted-behind 0 | occluded 0 | text_overlaps 0 | outside 0 | dups 0
interactions 510 | actions 515 | dead dests 0 | wrong affordance 0 | label mismatches 0
unreachable frames 3 (documented design references / data-dependent empty state)
contrast failures 9 (all WCAG-exempt) | small targets 8 (all child glyphs, not controls)
```

## Round-9 verification (reference page, state reachability, strict re-audit, final polish)

**Reference sheets moved out of the app prototype.** `Logo & Brand` (336) and its label (335),
`Icon Library` (397) and its label (396) were moved with `object.moveToPage` to a new page
**`Design reference`** (6109). Page 1 now holds app UI only; `prototype.html` exports 81
frames from page 1 alone. The packed-grid canvas is 4080 × 18388 with 23 rows and two hollows
where the reference sheets previously sat; 0 overlaps.

**Every app frame reachable.** `Library — Empty` (2433) is entered from Settings via the last
project row's **Remove** (1860) → `Overlay — LastProjectRemoved` (6110; pill 6111, Undo 6114)
→ pill 6111 closes the overlay and navigates to 2433. Undo closes the overlay back to
Settings. `Library — Empty` inbound = [6111]. Reachability sweep over page-1 frames:
**0 unreachable**.

**Audit tooling preserved in the repository.** The earlier scripts lived in `/tmp` and were
lost when the temporary directory was wiped; the checks now live in
`design/figcraft/audit.py`:

```
figcraft-cli convert design/figcraft/skill-manager-ui.figcraft /tmp/opencode/doc.json
python3 design/figcraft/audit.py /tmp/opencode/doc.json
```

It measures containment, text-box overlaps, duplicates, paint-order occlusion, vertical
box-centring of labels inside interactive controls, WCAG contrast, target size, dead
destinations, affordance type (`navigate` vs `openOverlay`), container/label action
agreement, canvas overlaps and frame reachability. Visibility rules: fills at opacity 0 are
transparent hit areas, not paint; the target-size check flags interactive nodes under
24 × 24 px that are not covered by a larger interactive control. The label-centring rule
checks vertical centring only (horizontal position is padding-driven by design) and skips
non-centred inline sub-actions such as a toast's right-aligned `Undo`.

**Defects found by the strict re-audit and fixed** (applied with `node.set` /
`proto.interaction.*` / `node.create`, saved, then all PNGs re-exported):

| Defect | Nodes | Fix |
|---|---|---|
| `Delete` collection text at 3.01:1 (`#9A9489` on white, interactive) | 1878 (Settings) | destructive ink `#C81E3A` (5.67:1), matching `Remove` and batch `Clear` |
| Disabled primary buttons: white on `#A9CFF5`, 1.62:1 (`Save & copy image`, `Select`) | 3235/3236 (Snap — No capture yet), 3373/3374 (File chooser — Choose skill source folder) | neutral disabled style `#F0EEE9` with `#716B62` ink (4.55:1), matching the other disabled controls in the same frames |
| `Today, 02:15` caption 4.496:1 on selected-row tint `#E3EEFC` (below 4.5) | 3285, 4202 | `#6F6A62` ink (4.57:1), same grey as neighbouring secondary labels |
| Forward chevrons `›` at 3.01:1, inconsistent with the back glyph `#6F6A62` | 3247, 3326, 3383, 4174 | `#6F6A62` (5.37:1) across all four chooser frames |
| File-chooser back/forward glyphs 3.5 px above the 32 px button centre | 3245, 3247, 3324, 3326, 3381, 3383, 4172, 4174 | y 163 → 166.5 (button centre 176); measured offset 0 |
| Disabled **Select** in a chooser showing “No folder selected” still navigated away as if a folder were chosen | 3373 | interaction removed — an insensitive GTK control does not activate, and the status line already states why it is disabled. (The muted controls in *Snap — No capture yet* keep their explanatory toast `No capture yet — capture the screen first.`, box 5239, which states the cause.) |
| 14 × 14 batch star and 18 × 18 task checkboxes were the only hit areas | 1604 (Library), 2070/2072/2075 (Settings) | added transparent 24 × 24 hit rects 6115–6118 (`#FFFFFF` at opacity 0) carrying the same overlay actions; the old glyph interactions were removed. Visual PNGs are unchanged (crop-verified: star and checkboxes render identically) |

**Final verification output** (`figcraft-cli convert` then `python3 design/figcraft/audit.py /tmp/opencode/doc.json`, exit 0):

```
pages 2 | page1 frames 81 (37 screens + 44 overlays) | labels 30
outside frame 0
text overlaps 0
duplicates 0
painted behind 0
alignment pairs 347 | max|d| 0.0 | beyond 1px 0
low contrast 0
small targets 0
dead dests 0 | wrong affordance 0 | label mismatches 0
canvas overlaps 0
unreachable 0 []
interactions 511 | actions 517
```

**Exports.** After the final save: all 83 frame PNGs (81 page-1 frames + `logo.png` and
`icons.png` from `Design reference`) and `prototype.html` (81 frames) were re-exported from
the saved file; every one is newer than `skill-manager-ui.figcraft`. The two
`browser-walkthrough-*.png` captures remain the earlier Playwright renders of the catalog and
download-failed frames (those frames were not changed this round).

Current totals after Round 9:

```
frames 81 on page 1 (37 screens + 44 overlays) + 2 reference sheets on page 6109 | labels 30
canvas 4080 × 18388 (23 rows) | overlaps 0 | label overlaps 0
alignment pairs 347 | max |dy| 0.0 | beyond 1px 0
outside 0 | painted-behind 0 | occluded 0 | text_overlaps 0 | dups 0
low contrast 0 | small targets 0 (24 px rule) | unreachable 0
interactions 511 | actions 517 | dead dests 0 | wrong affordance 0 | label mismatches 0
exports: 83 PNGs + prototype.html newer than the saved file
```

## Round-10 verification (missing states modelled, label/bar hygiene)

The last three documented state gaps were designed into the prototype, the copy was put on
the action-prefixed pattern, and a label-placement defect that the earlier audits did not
measure was found and corrected.

**1. Per-row package pull error** (`Updates — Pull failed`, 5557). The failure now lives on the
package row that failed: the `anthropics/skills` row has a `#FDF2F2` surface, its name moves
up 4 px, and its metadata line becomes a two-line inline error in the error ink `#C81E3A`
(5.18:1): *“Pull failed: local changes would be overwritten. Commit or discard them, then
try again.”* The page-level status line no longer repeats the paragraph; it reads
*“Pull failed for anthropics/skills — details in the package row.”* The `Pull` action on the
row still opens `Overlay — PullFailed` (5847), which returns here.

**2. Action-prefix error copy.** Error text now starts with the action that failed, matching
`Pull failed`, `Install failed`, `Remove failed` and `Download failed`:

| Node | Frame / overlay | Text |
|---|---|---|
| 5774 | Updates — Check failed | `Check failed: connection timed out. Check your connection and try again.` |
| 5856 | Overlay — CheckFailed | `Check failed: connection timed out.` |
| 5872 | Snap — copy failed | `Copy failed: clipboard unavailable.` (the caption 5926 keeps the explanation; status box widened 240 → 420 so it stays one line) |
| 6105 | Overlay — WatchingUnavailable | `File watching failed: inotify watch limit reached` |

**3. Persistent watching-off indicator** (new frame `Settings — Watching off`, 6119,
1280 × 1472). A 48 px banner sits directly under the header (full width, `#FCE7E7` surface,
`#DEDAD3` bottom rule, red `!` disc, 14 px text at 12.0:1): *“File watching is off — new
skills appear after you rescan a project.”* It is the durable signal after the
`WatchingUnavailable` toast is dismissed; the copy points at the per-project `Rescan` buttons
that already exist in the frame. The frame is a copy of `Settings` (231) with all 228 content
layers shifted +48 px (verified layer-by-layer by name/x/y/width/height — 0 unmatched), the
frame height +48 px, scrollbar track/thumb moved with the content, and the nav `Settings` pill
retargeted to `scrollTo` 6119. `Overlay — WatchingUnavailable` pill 6104 now closes the
overlay and navigates to 6119 (was 231), so the state is reachable:
Add Project… → chooser Open → WatchingUnavailable toast → dismiss → Settings · Watching off.
Reachability sweep: 0 unreachable.

**4. Label and label-bar hygiene** (new `check_labels` in `audit.py`). Labels are the page-1
canvas annotations; the check enforces the convention *label at (frame.x+16, frame.y−36), bar
at (label.x−16, label.y+2)* and fails on any orphan or mismatched label, bar or frame. The
audit found:

- 2 stale labels: `03 — Settings` (230) sat above `Updates — Pull failed` after Settings was
  moved in an earlier packing pass; `20 — Overlays · State-specific toasts` (3449) sat over
  empty canvas after the reference sheets moved to page 6109. Both removed.
- 27 label bars from earlier packings — 25 were at old frame x positions with no label next
  to them (e.g. `label bar L` at 1360,924, `label bar D/E` for the moved reference sheets),
  one was hidden, and several had no bar at all. All 27 removed and 29 bars created from the
  label positions; labels renumbered 01–29 with names matching their frames (the hidden
  toast label 3440 is now visible as `18 — Overlay · Toast (copied)`).

**Final verification output** (`figcraft-cli convert design/figcraft/skill-manager-ui.figcraft /tmp/opencode/doc.json`
then `python3 design/figcraft/audit.py /tmp/opencode/doc.json`, exit 0):

```
pages 2 | page1 frames 82 (38 screens + 44 overlays) | labels 29
labels 29 | label bars 29 | label/bar/frame mismatches 0
outside frame 0
text overlaps 0
duplicates 0
painted behind 0
alignment pairs 383 | max|d| 0.0 | beyond 1px 0
low contrast 0
small targets 0
dead dests 0 | wrong affordance 0 | label mismatches 0
canvas overlaps 0
unreachable 0 []
interactions 560 | actions 566
```

**Exports.** After the final save all 84 frame PNGs (82 page-1 frames including the new
`settings-watching-off.png`, plus `logo.png` and `icons.png` from `Design reference`) and
`prototype.html` (82 frames, 8.93 MB) were re-exported from the saved file; 0 PNGs are older
than `skill-manager-ui.figcraft`. Hidden layers: 3 (the superseded status glyph vectors).
The changed frames were inspected as rendered PNG crops: pull-failed row, check-failed copy,
snap copy-failed status, watching toast, and the new Settings frame top/bottom.

**Code follow-ups — implemented in Round 11 (see below):** the per-row package pull error,
the persistent watching-off `AdwBanner`, and the action-prefix error strings are now in
`crates/sm-ui`; the prototype and the app emit the same copy.

**Still open:**

- Moderated usability testing on T1–T19 (script above) still needs ~5 target users or their
  session results; no participant channel exists in this sandbox and no participant data has
  been invented.
- The HTML export still drops overlays/transitions (tool limitation; `.figcraft` is the
  interactive prototype).

Current totals after Round 10:

```
frames 82 on page 1 (38 screens + 44 overlays) + 2 reference sheets on page 6109 | labels 29 | bars 29
canvas 4080 × 19720 (23 rows; Settings — Watching off shares the last row) | overlaps 0 | label overlaps 0
alignment pairs 383 | max |dy| 0.0 | beyond 1px 0 | label/bar/frame mismatches 0
outside 0 | painted-behind 0 | occluded 0 | text_overlaps 0 | dups 0
low contrast 0 | small targets 0 (24 px rule) | unreachable 0
interactions 560 | actions 566 | dead dests 0 | wrong affordance 0 | label mismatches 0
exports: 84 PNGs + prototype.html (82 frames) newer than the saved file
hidden layers 3 (superseded status glyph vectors)
```

## Round-11 verification (`sm-ui` now ships the modelled failure states)

The three code follow-ups logged in Round 10 were implemented so the real app matches the
prototype, plus the last stray copy string in the prototype was brought onto the same
action-prefix pattern.

**1. Per-row package pull error** (`crates/sm-ui/src/updates.rs`)

- `Updates` keeps `row_errors: BTreeMap<String, String>` (line 514), pruned by
  `refresh_packages` to installed package ids.
- `package_row_widget` (line 627) takes `row_error: Option<&str>`: when present the row gets
  the `sm-row-error` surface class and its detail line is replaced by the wrapped
  `sm-package-error` label (`.sm-row-error { background-color: alpha(@error_color, 0.08); }`,
  `.sm-package-error { color: @error_color; }` in `theme.rs:36-37`, named colours only).
- `UpdatesMsg::PullPackage` (line 1091): a failure stores `pull_row_error(&error)` on the row,
  sets the page status to `pull_row_summary(&name)` (`Pull failed for {name} — details in the
  package row.`), refreshes the list, and toasts the detailed `Pull failed: …` line
  (`pull_row_error`, `pull_row_summary` at lines 210/217). Success clears the row error;
  `CheckPackage`/`RemovePackage`/`PackageEditSave` success also clear it.
- Pure tests: `updates::tests::action_prefixed_failure_copy`.

**2. Persistent watching-off banner** (`crates/sm-ui/src/app.rs`)

- `WATCHING_OFF_BANNER` (line 251): `File watching is off — new skills appear after you
  rescan a project.`, matching the prototype banner title; `watcher_failure_toast` (line 256)
  emits `File watching failed: {error}` (replaces `File watching unavailable: …`).
- `App` holds `watcher_banner: adw::Banner`, created at line 780 and added as the second top
  bar after the header bar (line 854, verified against libadwaita 1.5 source: `add_top_bar`
  appends to the top box, so it renders directly below the header).
- `show_watcher_banner` (line 383) reveals it on startup failure, rebuild failure and watcher
  disconnect, hides it on a successful rebuild, and puts the concrete error in the banner
  tooltip. Startup and rebuild errors still toast (one-shot event) while the banner carries
  the durable state (GNOME HIG: don't rely on notifications alone).
- Pure tests: `app::tests::watcher_failure_copy_and_banner`.

**3. Action-prefix error copy**

- `updates.rs`: `action_error(prefix, error)` helper (line 205) used by
  `update_check_status` (`Check failed: …`), `download_status` (`Download failed: …`),
  `package_update_status` (`Check failed: …`), and the `PullPackage` / `CheckPackage` /
  `InstallPackage` / `InstallCatalog` / `InstallNpxClicked` / `RemovePackage` error arms
  (`Pull failed` / `Check failed` / `Install failed` / `Remove failed`).
- `library.rs`: new pure `snap_save_status` (line 231) used at line 1487:
  `Saved to {path} and copied.` unchanged; failure is now
  `Copy failed: {error} — saved to {path}` (action first, saved location kept).
- Prototype: overlay 5857 toast text 5861 (the one string Round 10 missed) updated from
  `Saved to ~/snapshots/snap.png — copy failed: wl-copy not found` to
  `Copy failed: wl-copy not found — saved to ~/snapshots/snap.png` and re-exported.

**Verification evidence.** `bash testing/build-ui.sh` in `skillmanager-ui:ubuntu24.04`
(Ubuntu 24.04, GTK 4.14.5, libadwaita 1.5.0, Rust 1.99.1):

```
cargo fmt -p sm-ui -- --check                      -> exit 0
cargo test -p sm-ui                                -> 150 passed; 0 failed
cargo clippy -p sm-ui --all-targets -- -D warnings -> Finished clean
PASS: sm-ui compiles and its (headless, pure-logic) tests pass
```

The four new/changed unit tests (`action_prefixed_failure_copy`,
`watcher_failure_copy_and_banner`, `snap_save_status_prefers_the_failing_action` and the
updated expectation tests) pass. Re-export after the final prototype save: 84 PNGs incl.
`toast-capturefailed.png`, `prototype.html` 82 frames / 8,925,430 bytes; audit re-run exit 0
with the same totals as Round 10 (frames 82, labels 29, bars 29, mismatches 0, outside 0,
text overlaps 0, duplicates 0, painted behind 0, alignment pairs 383 max 0.0, low contrast 0,
small targets 0, dead dests 0, wrong affordance 0, label mismatches 0, canvas overlaps 0,
unreachable 0, interactions 560, actions 566).

### Round-11b — real GUI verification (container Xvfb, no host display touched)

- **Build:** `cargo build -p skill-manager --features gui` inside
  `skillmanager-ui:ubuntu24.04` (target named volume) succeeded.
- **Bug found and fixed during launch:** `skill-manager --activate settings|updates` was
  rejected by GApplication (`Unknown option --activate`) because `RelmApp::run` passes the
  process args to GTK. `sm_ui::run` now calls `.with_args(vec![argv0])` in
  `crates/sm-ui/src/lib.rs` so sm-app's clap parse + `InitialAction` mapping is the single
  owner of CLI flags. Verified real launches open Settings and Updates respectively.
- **Scenario A — watching-off banner:** seeded throwaway XDG home with one project whose
  root does not exist, launched `--activate settings`. Real AdwBanner renders directly under
  the header with the exact copy `File watching is off — new skills appear after you rescan
  a project.`; the one-shot toast reads `File watching failed: watch notify error: No path
  was found.`. Pixel samples: banner surface `#BFD7F3`, text `#262B31` → **9.66:1**;
  toast text 8.36:1. Window 1200 × 793, no clipping/overlap. Note: this is libadwaita 1.5's
  default info-styled `AdwBanner` (no warning variant / leading `!` disc); the prototype's
  `#FCE7E7` warning tint remains a visual-restyle follow-up, while the trigger, placement,
  copy and persistence match.
  Screenshot: `runtime-settings-watching-off.png`.
- **Scenario B — inline per-row pull error:** seeded a real local git bare origin + package
  clone under the throwaway data dir with an upstream commit and a conflicting local
  modification, inserted the packages row, launched `--activate updates`, and clicked the
  real `Pull` button. Row `conflict-pkg` gains the error surface; its detail line is
  replaced by the wrapped error `Pull failed: storage error: git pull failed (exit
  Some(1)): 43 main -> origin/main`; the page status reads `Pull failed for conflict-pkg —
  details in the package row.`; the toast carries the detailed line. Pixel samples: row
  surface `#FAEDEE`, error text `#C01C28` → **5.36:1**; no clipping at 1200 × 760; other
  rows unaffected.
  Screenshot: `runtime-updates-pull-failed.png`.
- **Re-run gate after fix:** `bash testing/build-ui.sh` exit 0 (fmt clean, 150 passed /
  0 failed, clippy `-D warnings` clean).

## Bounds

- Catalog is now **complete**: all 7 real catalog entries in frame “Updates — Catalog (all)”,
  linked from both Updates frames’ “Available packages” headings.
- Long lists are now **rendered complete from the real database** (53 skills in the
  installed Marketing Skills package, queried read-only): Library list across 8 scroll
  frames (7 rows/page, scrollbar + pagination), QuickCopy list across 5 frames
  (12 rows/page, every Copy button wired), clipboard history complete at 0 entries
  (dedicated empty-state frame; contents never read). Demo frames show representative
  subsets with captions (“Showing 6 of 53…”, “Showing 3 of 53 skills — list scrolls”).
- Native GTK file-dialog frames (16–18) are representative of the system dialogs; exact chrome is OS-provided.
- HTML prototype export drops overlays/transitions (tool limitation, measured in the browser
  walkthrough above: 3 overlay hops absent in HTML, all present in the FigCraft graph); FigCraft retains them.
- No participant usability testing was possible in this sandbox (see availability statement above);
  validation is expert-heuristic + automated browser walkthrough + programmatic audits.
  Bounds audit after fixes: **0 out-of-frame nodes, 0 visible text-box overlaps across all 71 frames; 0 hidden layers.**
  Symbol-alignment pass: glyph centroids measured per node from the PNGs against exact
  container rects (520 pairs); 88 nodes corrected individually (text glyphs sit ~6px
  above node-box centers in some batches, vector glyphs offset by path bbox), then
  nav-label overshoots reverted after crop comparison (all nav labels uniform again);
  toast content blocks shifted +5px to true centre (crop-verified against the user
  screenshot); remaining geometry flags are intentional internal icon parts — slider
  tracks, copy squares, camera bump, smiley. *(Superseded by the Round-4 pass above:
  ink-centroid reading was unreliable; box-centre geometry is the standing rule, and the
  smiley turned out to be a real 5 px misalignment, now fixed.)*

### Round-12 — Design system implemented in the real GTK app (crates/sm-ui)

The FigCraft redesign is now implemented in the shipping Rust/GTK views using only the
adaptive named-colour stylesheet (`crates/sm-ui/src/theme.rs`; no hex in widget CSS) and a
shared helper module (`crates/sm-ui/src/ui_kit.rs`: avatar tiles/initials/classes, icon
badges/buttons, section headings, cards). All views and newly restyled dialogs were
verified by building `--features gui` inside the Ubuntu 24.04 container and screenshotting
the real app under Xvfb (`skillmanager-gui-verify:24.04-rsvg`; `librsvg2-common` added to
the throwaway verify image so Adwaita symbolic icons rasterise).

**Implemented surfaces**

| Surface | Source | Verified screenshot(s) |
| :--- | :--- | :--- |
| Shell: 1280×800 window, brand block, pill nav with selected state, banner | `app.rs`, `theme.rs`, `ui_kit.rs` | `final-library.png`, `final-settings.png`, `library-dark.png` |
| Updates: hero badge/version/CTA, package/catalog cards, icon actions, notification dots, inline status, tooltip | `updates.rs` | `final-updates.png`, `final-updates-lower.png`, `shot-library.png` (prior) |
| QuickCopy: skills cards with avatar/selected accent, format pills, commands chips, deploy row, status panel, history | `quick_copy.rs` | `final-quickcopy.png`, `final-library.png` (post-icon-fix `shot-quickcopy.png`) |
| Settings: two-column cards (Projects/Skill sources, Collections/Appearance), Keyboard Shortcuts, Project Tasks + Diagnostics | `settings.rs` | `final-settings.png`, `final-settings-lower.png`, `settings-dark.png` |
| Library split view: Search/filter pills, virtualised avatar rows + star state, grouped headers, multi-select batch bar, inspector header/meta/content card/references/annotations/actions | `library.rs` | `final-library.png`, `library-grouped.png`, `library-multiselect.png`, `library-dark.png` |
| Library empty + no-match states: full-pane empty inventory, centered no-match state with **Clear search & filters** action (new `ClearSearchFilters` message resets query, toggles, project/collection filters and rebuilds) | `library.rs` | `library-emptypage3.png`, `library-nomatch2.png`, `library-cleared.png` |
| Dialogs: Edit command, Edit package, Snap to Project (opaque card surface, field labels, equal action buttons, framed preview, crop hint) | `quick_copy.rs`, `updates.rs`, `library.rs` | `dialog-command.png`, `dialog-package.png`, `final-snap.png` |
| Dark scheme sanity: all surfaces/text/cards follow adaptive named colours | `theme.rs` | `library-dark.png`, `settings-dark.png` |

**Verification evidence**

- `cargo fmt -p sm-ui` -> formatted clean; `bash testing/build-ui.sh` in
  `skillmanager-ui:ubuntu24.04` (GTK 4.14.5, libadwaita 1.5):
  - `cargo fmt -p sm-ui -- --check` -> exit 0
  - `cargo test -p sm-ui` -> **152 passed; 0 failed** (1 doc-test ignored)
  - `cargo clippy -p sm-ui --all-targets -- -D warnings` -> Finished clean
  - `PASS: sm-ui compiles and its (headless, pure-logic) tests pass`
- `cargo build -p skill-manager --features gui` -> exit 0.
- Live Xvfb checks (throwaway HOME seeded with 10 skills / 3 projects / commands /
  collections / tasks / history; no host desktop touched):
  - Library selected row + inspector preview + annotations, grouping (Design/Development
    headers), multi-select (2 selected -> batch bar "2 skills selected / Star all /
    Archive / Copy references / Clear"), search no-match -> Clear restores 9 skills.
  - QuickCopy 3-row skills viewport with page scroll, Deploy Copy/Symlink toggles, command
    chips with remove buttons, status panel, history.
  - Settings top cards + scrolled lower half (Keyboard Shortcuts reset/rebind rows, Project
    Tasks, Diagnostics metadata + Copy/Export).
  - Updates top + scrolled Available packages (7 catalog rows).
  - Edit command + Edit package dialogs via real clicks; Snap to Project dialog launched
    with `--activate snap`.
- **Outstanding:** moderated participant usability testing (T1–T19, ~5 participants) has
  not run; no participant channel exists in this environment. Do not treat the automated
  and screenshot verification above as participant evidence.
