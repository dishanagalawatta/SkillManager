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

### Round-13 — Deep audit against `crates/sm-ui`: missing states, dropdowns, toasts and wiring added

The FigCraft file was compared screen-by-screen against the shipping GTK views
(`settings.rs`, `quick_copy.rs`/`quick_copy_model.rs`, `library.rs`/`library_model.rs`,
`updates.rs`, `app.rs`). Labels may differ; every semantic state and action surfaced by the
app is now represented in the design.

**New screens (4, all 1280-wide full pages):**

| ID | Frame | Coverage added |
|---|---|---|
| 6482 | Settings — Portal unavailable | Portal guidance text (`On this Ubuntu version … add: Name 'SkillManager Snap', Command 'skill-manager --activate snap'.`), diagnostics `Shortcuts portal unavailable`, guidance tap → portal toast |
| 6753 | Settings — Skill source added | `~/Documents/shared-skills` row with Rescan/Remove pills, footer `3 projects · 58 skills`, diagnostics `58` skills / portal available |
| 7030 | QuickCopy — Symlink mode | Symlink selected in Deploy row, caption `Mode: symlink skills into the project instead of copying files. Deploy applies the choice.`, Copy pill navigates back to 2105 |
| 7210 | Library — Compact rows | Tighter Library rows, selected rows still show the accent bar, footer `53 skills` + `Show all skills`, Compact rows toggle target |

**New overlays (20):**

- 14 state toasts: 6425 ProjectAdded (`Project added: dotfiles (indexed 5 skills).`),
  6429 SourceAdded, 6433 SourceRescan, 6437 SourceRemoved, 6441 AppearanceSet,
  6445 AccentSet, 6449 CollectionMemberRemoved, 6453 CommandEdited,
  6457 PackageUpdated, 6461 PackageInstalled, 6465 NpxInstalled,
  6469 ReportSaved, 6473 HotkeysUnavailable, 6478 RebindCancelled.
- 6 dropdowns: 7405 Appearance (System/Light/Dark), 7413 Accent (10 colours),
  7428 Collection select (`Default` only — the Settings selector is not the Library filter),
  7436 Project select (3 projects, no `All projects` — distinct from filter 4107),
  7444 Command select, 7451 Deploy skill.

**Copy / stale-node corrections:** 1650 and 2999 → `53 skills`; 3447 → `53 skills · 3 projects`;
3875 and 4058 → `2 skills`; 3472 → `Indexed 53 skills.`; legacy detail nodes 5284–5287 deleted.

**Interaction wiring completed:** detail dropdowns 5268/5271/5274 → 4107/4116/4124; Settings
controls in 231 and 6119; QuickCopy controls in 2105; Snap controls in 2540/5869; file-chooser
accept buttons → new toasts/screens; dialog confirm actions → toasts; Updates install buttons;
Rebind cancel → `RebindCancelled`; Compact rows toggle → 7210. Labels inside interactive
rectangles were auto-centred to the 1 px vertical rule; the new compact-library chevrons
(7388–7390) were moved to y 316/444/568 to clear row text.

**Visual QA fixes (found by rendered-PNG inspection of the new/changed frames):**

- Settings 231, 6482, 6753: rebind footnote changed to one line (width 520, y 1134) and no
  longer clips the card bottom; Database row moved y 1358 → 1354 to clear the Copy/Export
  buttons; the first SYSTEM-WIDE row gained its missing `Rebind` and `Reset` labels
  (new nodes 7458–7463, appended after their control rectangles).
- QuickCopy 2105, 7030: scrollbar track/thumb moved x 1216 → 1224 so it clears the skill-row
  `Copy` pills; 7030 Deploy mode pills now follow the selected/unselected style of 2105
  (`Copy` white with outline, `Symlink` filled).
- Archived library rows keep the intentional 0.55 opacity; long row subtitles ellipsize at
  400 px exactly as the existing standard Library rows already do.

**Final verification output** (`figcraft-cli convert design/figcraft/skill-manager-ui.figcraft /tmp/opencode/doc.json`
then `python3 design/figcraft/audit.py /tmp/opencode/doc.json`, exit 0):

```
pages 2 | page1 frames 106 (42 screens + 64 overlays) | labels 29
labels 29 | label bars 29 | label/bar/frame mismatches 0
outside frame 0
text overlaps 0
duplicates 0
painted behind 0
alignment pairs 567 | max|d| 0.0 | beyond 1px 0
low contrast 0
small targets 0
dead dests 0 | wrong affordance 0 | label mismatches 0
canvas overlaps 0
unreachable 0 []
interactions 792 | actions 819
```

**Exports.** After the final save: 31 new/changed frame PNGs (4 new screens +
`settings.png`, `library.png`, `library-starred.png`, `library-search.png`,
`detail-nopreview.png`, `quickcopy.png`, `toast-rescan.png`, plus 20 new overlay PNGs:
`toast-projectadded.png`, `toast-sourceadded.png`, `toast-sourcerescan.png`,
`toast-sourceremoved.png`, `toast-appearanceset.png`, `toast-accentset.png`,
`toast-collectionmemberremoved.png`, `toast-commandedited.png`, `toast-packageupdated.png`,
`toast-packageinstalled.png`, `toast-npxinstalled.png`, `toast-reportsaved.png`,
`toast-hotkeysunavailable.png`, `toast-rebindcancelled.png`, `toast-appearancedropdown.png`,
`toast-accentdropdown.png`, `toast-collectionselect.png`, `toast-projectselect.png`,
`toast-commandselect.png`, `toast-deployskill.png`) and `prototype.html` (106 frames,
11,213,502 bytes) were re-exported from the saved file. Rendered verification of the fixed
Settings/QuickCopy frames confirmed the footnote, Database spacing, portal labels, scrollbar
clearance and mode-pill styling are clean.

**Known bounds:** `prototype.html` still drops overlays/scroll-to actions (tool limitation;
the `.figcraft` graph contains all 106 frames and all 792 interactions). Moderated usability
testing remains outstanding.

Current totals after Round 13:

```
frames 106 on page 1 (42 screens + 64 overlays) + 2 reference sheets on page 6109 | labels 29 | bars 29
canvas adds 4 screens at y 20248 and 20 overlays on rows y 21772 / 21972 / 22172 | overlaps 0
alignment pairs 567 | max |dy| 0.0 | beyond 1px 0 | label/bar/frame mismatches 0
outside 0 | painted-behind 0 | text_overlaps 0 | dups 0
low contrast 0 | small targets 0 (24 px rule) | unreachable 0
interactions 792 | actions 819 | dead dests 0 | wrong affordance 0 | label mismatches 0
exports: 31 new/changed PNGs + prototype.html (106 frames) newer than the saved file
```

### Round-14 — Exhaustive source-to-design verification (all `crates/sm-ui` views)

Round 13 claimed coverage by screen/state category. This round re-verified it properly:
a per-view inventory of **every** user-visible control, state and status/toast string in
`app.rs`, `library.rs`/`library_model.rs`, `quick_copy.rs`/`quick_copy_model.rs`/
`commands_model.rs`, `settings.rs`/`settings_model.rs`/`tasks_model.rs`, and
`updates.rs` (plus Snap/Edit dialogs and file choosers), cross-checked against the texts
of a fresh `figcraft-cli convert` of the saved design, then fixed everything found.

**Verbatim text corrections in existing frames**

- Settings: Diagnostics `Database` value `skills.db` → `skill-manager.db` (all 4 frames);
  invented caption `Changes apply immediately` → real appearance caption
  `System follows your GNOME light/dark appearance. Shortcut: Ctrl+T cycles.`;
  invented Projects footer `3 projects · 53/58 skills` deleted; `Font set to the system
  default.` (a string the code never produces) → `Font set to Ubuntu Sans.`
- QuickCopy: phantom symlink-mode caption in 7030 → the code's single static caption
  `Mode: copy files or symlink them into the project. Deploy applies the choice.`;
  invented `Skill:`/`Project:` dropdown prefixes removed; generic `Command created.` /
  `Added to command.` → `Created command 'Release checklist'.` /
  `Added seo-audit to Opening workflow.`; `Checked 1 project:` → `Checked 1 project(s):`
- Library: inspector meta `· Updated 12 Dec 2026` suffix (not in code) removed;
  bare tags → `Tags: seo, audit, growth`; closed Sort field `Sort: Name` → `Name`;
  References per-file rows + `Copy` buttons + `2 files` count (not in code) → the code's
  single joined label `references/technical-seo.md, references/on-page-and-content.md`;
  `Revealed in Files.` → `Revealed: ~/sm/Marketing_Skills/skills/seo-audit/SKILL.md`;
  generic `Copied to clipboard` → `Copied: ~/.agents/skills/brainstorming`
- Updates/Snap: `Removed.` toasts carried an invented **Undo** action (no `Undo` exists
  in `crates/sm-ui`) — removed; npx row detail `npx · 18 skills` → `— · 18 skills`
  (code renders the missing version as `—`); Snap save caption →
  `Saved to ~/Projects/27-SkillManager/skill-manager/snapshots/snap.png and copied.`;
  copy-failed status → `Copy failed: clipboard unavailable — saved to ~/snapshots/snap.png`;
  invented `Crop:` labels, `Capture to enable saving` and destination-path captions deleted

**Structural fixes**

- Settings accent control was drawn as swatch circles + a colour-names line; the code
  control is a dropdown. Swatches removed in all 4 Settings frames and replaced with a
  real dropdown field (`System`, wired to `Overlay — Accent dropdown`), whose selected
  row was also wrong (Blue) — now `System` selected in 7413.
- Settings `Projects` subtitle (`Folders indexed automatically. Their skills appear in
  the Library under the project name.`) was absent in every frame — added under the title.
- Edit-package dialog gained its missing `Source URL` caption; Edit-command dialog gained
  the `Icon (emoji or text)` caption (rows shifted +16 px to fit).
- Catalog frame (3562) descriptions/bylines were invented prose; replaced with the real
  `BUILTIN_CATALOG` entries from `crates/sm-domain/src/catalog.rs` (descriptions widened
  to 980 px), `Featured` badges, `7 packages · featured first` caption and `← Updates`
  back pill deleted (code: one scroll page, featured-first ordering only). Main-page
  bounded rows now carry the real `by {author} · {tags}` bylines.
- Snap pre-capture dialog (3193) omitted the Paste button (always enabled in code) — added;
  its `Width`/`Height` crop labels were squeezed into 14 px boxes and rendered as stacked
  fragments — widened to 36/40 px (found by rendered-PNG inspection, then re-verified clean).
- Variant exemplars distributed across the existing clone frames: `Go to Library`/`Alt+2`
  non-armed row (6753, previously armed in all frames), appearance closed value `Light`
  and filled font value `Monospace` (6482), Compact-rows OFF switch (6119),
  no-match footer `0 skills` (2750).

**39 new overlays** (canvas rows from y 22852, x step 710; new missing outcome/state strings,
each wired from its triggering control — alternate outcomes of one control are exemplified
across clone frames or chained from a sibling toast's pill, the established convention):

- Settings (13): NoProjectSelected, NoCollectionSelected, NoCollectionProjectSelected,
  RemovedCollection, ShortcutCaptured (`Go to Updates set to Alt+5.`), ResetAllShortcuts,
  CompactOff, CopiedSnapCommand (`Copied: skill-manager --activate snap`), CopyFailed,
  FontReset, CouldNotSaveReport, FolderChooserFailed, NotAFolder
- QuickCopy (11): UpToDate, StaleStatus, NotDeployedYet, NothingToCheck, NothingToDeploy,
  NoSkillSelected, NoCommandSelected, PullUpdated, PullAlreadyUpToDate, CommandNameEmpty,
  RemovedFromCommand (new 24 px hit rect on the chip ✕)
- Library/Snap (10): AlreadyStarred, CopiedReferences, RevealFailed, LibraryUpdated
  (watcher-notice toast, wired from the 6119 banner), PasteSent, NoSnapProject,
  DrawRectFirst, PickColourFirst, CaptureDisplayFailed, CollapsedCategories
  (`Design`/`Development`/`Uncategorised` with `›` chevrons — collapsed group headers
  and the uncategorised fallback, previously unmodelled)
- Updates (5): PackageRemoved, InstalledFromUrl (`Installed 12 skills.` — URL installs
  were wired to the catalog-pattern toast), PackageUpdateAvailable, PackageUpToDate,
  PackageNameEmpty (chained from the PackageUpdated toast)
- Also rewired: member-remove buttons → `Removed {project} from {collection}.` overlay,
  catalog `Install` pills → `Installed {name} ({n} skills).` toast (were navigating to
  Library), generic outcome toasts → verbatim templates (`Added task '…'.`,
  `Created collection '…'.`, `Added {skill} to {command}.`, `Reset to Alt+1.`,
  `Indexed 53 skills for skill-manager.`, `Appearance set to dark.`,
  `Downloaded SkillManager.deb — open it from Downloads to install`)

**Final verification output** (`figcraft-cli convert design/figcraft/skill-manager-ui.figcraft /tmp/opencode/doc14.json`
then `python3 design/figcraft/audit.py /tmp/opencode/doc14.json`, exit 0):

```
pages 2 | page1 frames 145 (42 screens + 103 overlays) | labels 29
labels 29 | label bars 29 | label/bar/frame mismatches 0
outside frame 0
text overlaps 0
duplicates 0
painted behind 0
alignment pairs 577 | max|d| 0.5 | beyond 1px 0
low contrast 0
small targets 0
dead dests 0 | wrong affordance 0 | label mismatches 0
canvas overlaps 0
unreachable 0 []
interactions 824 | actions 858
```

**Exports.** After the final save: 78 frame PNGs (39 changed existing frames incl. all
Settings/Library/QuickCopy/Snap/dialog/Updates frames touched above, plus 39 new overlay
PNGs `toast-<slug>.png`) and `prototype.html` (145 frames, 11,978,123 bytes) re-exported
from the saved file. Rendered-PNG inspection of settings, catalog, library, snap-empty,
both edit dialogs, collapsed-categories, accent dropdown, copied/removed toasts and
no-match frames: clean after the Width/Height label fix.

**Coverage bounds (verified, deliberate)**

- **Tooltips and accessible names are not modelled** in any frame (FigCraft frames have
  no hover/screen-reader text layer). Every visible label, placeholder and status string
  is modelled; tooltip/accessible strings were inventoried during this audit (e.g.
  `Copy reference for {name}`, `Remove annotation: …`, `Project to copy skills from`)
  but have no frame representation.
- **Status-line channel:** several pages show outcomes in a pinned status revealer
  (status-only in code, no toast). The design represents those outcome strings as toast
  overlays — the string and trigger are covered, the channel differs.
- **Internal validation passthroughs** (`invalid project id: …`, `unknown shortcut
  action: …`, `source already added: …`, `could not determine home directory`, …) surface
  verbatim in code status lines. The design represents the failure channel with sample
  failure overlays (CopyFailed included this round), not one frame per internal string.
- **Scroll lists** are represented as paginated frames (Library 1/8–8/8, QuickCopy 1/5–5/5,
  catalog bounded rows + `See all 7 ›` → full catalog); the code scrolls single lists.
- **Narrow-window collapsed split** (`Back`/`Details` inspector-only state) is not modelled:
  all design frames are the 1280 px window.
- **Blank-in-code empty states** (Settings Projects/Collections/Members/Tasks and the
  QuickCopy skill list render empty lists with no placeholder text) are not framed —
  there is no copy to model; populated cards represent the components. The Library
  empty-inventory state does have copy and is framed (2433).
- Dead code strings (`Page::placeholder()`, the period variant of `No skills found yet.`,
  batch-bar 0/1-skill singulars) are unreachable in the app and not modelled.
- Code-side bugs noted during the audit (not design gaps): npx Pull/Check tooltips in
  `updates.rs:721/739` are overwritten by the accessible-labelled tooltip, so the intended
  strings at :717/:735 never display (the design's NpxNote overlay merges them);
  the Export-report chooser silently swallows non-dismissed save errors
  (`settings.rs` ~2058) although `Could not save report: …` exists for write failures.
- `prototype.html` still drops overlays/scroll-to actions (tool limitation; the
  `.figcraft` graph contains all 145 frames and 824 interactions).

Current totals after Round 14:

```
frames 145 on page 1 (42 screens + 103 overlays) + 2 reference sheets on page 6109 | labels 29 | bars 29
canvas adds 39 overlays on rows y 22852..23852 | overlaps 0
alignment pairs 577 | max |dy| 0.5 | beyond 1px 0 | label/bar/frame mismatches 0
outside 0 | painted-behind 0 | text_overlaps 0 | dups 0
low contrast 0 | small targets 0 (24 px rule) | unreachable 0
interactions 824 | actions 858 | dead dests 0 | wrong affordance 0 | label mismatches 0
exports: 78 PNGs + prototype.html (145 frames) newer than the saved file
```

### Round-15 — QuickCopy-owned copy actions removed from Library; Compact rows gets a Library card

Reported issue: settings/controls that belong to QuickCopy were sitting in
the Library section, and a Library-only setting sat in the wrong Settings
card. Fixed in code (`crates/sm-ui`) and mirrored here:

- **Library frames** (3 Main Window, 2876 Detail · No preview, 3741 Starred
  only, 3929 Search, 7210 Compact rows): inspector **Copy reference** button
  (rect + copy icon pair + label + interaction) and batch-bar **Copy
  references** deleted. Remaining footer buttons re-flowed to the original
  584→1256 span (Reveal/Star/Archive/Remove widened, icons/labels shifted
  with their rects); batch **Star all / Archive / Clear** re-spread across
  the freed bar width (Archive x 284→340, Clear back to its right-anchored
  x468). Reference copying now exists only in QuickCopy frames, where the
  per-client format pills are.
- **Overlay — CopiedReferences (7564) deleted**: its only inbound trigger
  was the Library batch button, so the audit flagged it unreachable.
  Canvas row y 23452 closed up (RevealFailed/LibraryUpdated shifted left
  one slot); `toast-copiedreferences.png` removed.
- **Settings frames** (231, 6119 Watching off, 6482 Portal unavailable,
  6753 Skill source added): **Compact rows** group (label, caption, toggle
  track/knob, CompactOn/CompactOff wiring preserved) moved out of the
  Appearance card into a new **Library** card directly below it (same card
  style: `#FFFFFF` fill, `#DEDAD3` stroke, radius 14), title + the row only
  — matching the GTK card. The Appearance footnote caption moved inside
  the Appearance card under Font (box narrowed 556→532 px so its
  right-aligned ink ends 24 px inside the card edge, not on the border);
  Keyboard Shortcuts and below shifted
  down 68 px, scrollbar track extended, frames grew 68 px. ON exemplar in
  231/6482/6753, OFF in 6119, as before.

**Final verification output** (`figcraft-cli convert design/figcraft/skill-manager-ui.figcraft /tmp/opencode/doc15.json`
then `python3 design/figcraft/audit.py /tmp/opencode/doc15.json`, exit 0):

```
pages 2 | page1 frames 144 (42 screens + 102 overlays) | labels 29
labels 29 | label bars 29 | label/bar/frame mismatches 0
outside frame 0
text overlaps 0
duplicates 0
painted behind 0
alignment pairs 574 | max|d| 0.5 | beyond 1px 0
low contrast 0
small targets 0
dead dests 0 | wrong affordance 0 | label mismatches 0
canvas overlaps 0
unreachable 0 []
interactions 815 | actions 849
```

**Exports.** After the final save: 10 frame PNGs re-exported (`library.png`,
`detail-nopreview.png`, `library-starred.png`, `library-search.png`,
`library-nomatch.png`, `library-compact.png`, `settings.png`,
`settings-watching-off.png`, `settings-portal-unavailable.png`,
`settings-source-added.png`) and `prototype.html` (144 frames,
11,948,720 bytes) regenerated via `file.exportPrototypeHtml`. Rendered
verification of frames 3, 231, 2876, 3741, 3929, 6119 and 7210 confirmed
the re-flowed Library footer/batch bar and the new Library card (toggle
ON in 231, OFF in 6119); a zoomed crop confirmed the Appearance caption
now clears the card border.

Current totals after Round 15:

```
frames 144 on page 1 (42 screens + 102 overlays) + 2 reference sheets on page 6109 | labels 29 | bars 29
alignment pairs 574 | max|d| 0.5 | beyond 1px 0 | label/bar/frame mismatches 0
outside 0 | painted-behind 0 | text_overlaps 0 | dups 0
low contrast 0 | small targets 0 (24 px rule) | unreachable 0
interactions 815 | actions 849 | dead dests 0 | wrong affordance 0 | label mismatches 0
exports: 10 PNGs + prototype.html (144 frames, 11,948,720 bytes) newer than the saved file
```

### Round-16 — Library is a project-agnostic store; Bring to project (Deploy) dialog

The Library no longer browses by project. Project browsing ties are cut and
the way to put a store skill into a project is the new bring-to-project
action, mirrored here from the decided strings:

- **Library frames** (3 Main Window, 2876 Detail · No preview, 3741 Starred
  only, 3929 Search, 2750 No match, 7210 Compact rows): the **All projects**
  filter dropdown (rect + label + chevron: e.g. 1594/1595/5526 in frame 3)
  is deleted in all six. The Sort and All-collections fields shift left and
  widen to fill the freed span (156→240 px each in the split-view frames,
  right edge unchanged at x516 within the pane; in the centred no-match row
  160/220→296 px each, right edge unchanged at 1070). Heights, labels,
  chevron-in-field positions and the Sort/Collection overlay wiring are
  preserved; no Library control points at the deleted project filter any
  more.
- **Inspector meta line** (1659, 3006, 3884, 4067, 7349): the
  package/project segment is stripped — `Marketing Skills · v2.3.1` (and the
  dated Search variant) now reads `v2.3.1` only, matching the code.
- **Inspector footer** (3, 2876, 3741, 3929, 7210; 2750 has no inspector):
  a filled suggested **Deploy…** button (new rects 7658/7660/7662/7664/7666
  + labels 7659/7661/7663/7665/7667, #0073E5, radius 9, 110×36 at x584) is
  the first footer button, in the slot the pre-Round-15 Copy-reference
  button occupied. Reveal in Files / Starred / Archive / Remove keep the
  584→1256 span with Deploy… included at natural widths (Reveal x706 w150,
  Starred x868 w124, Archive x1004 w116, Remove x1132 w124; icons and
  labels shifted with their rects).
- **Batch bar** (3 and 7210): **Deploy to project…** (new texts 7668, 7669)
  sits between Archive and Clear; Star all x180, Archive x262, Deploy to
  project… x334, Clear right-anchored at x468 as after Round 15.
- **Overlays:** `Overlay — Project dropdown` (4107) is deleted entirely —
  all four inbound filter rects (1594, 5268, 2862, 7294) were deleted with
  the filters, so nothing pointed at it. It was the last frame of canvas
  row y9248, so no neighbour shifts. In `Overlay — Sort dropdown` (4116)
  only the **Project** option row (4123) is deleted; Name/Path remain.
  `Overlay — Collection dropdown` (4124) is unchanged.
- **Library list frames** (4213–4570): captions strip the
  `· Marketing Skills package` suffix, ranges unchanged
  (`Rows 1–7 of 53`, … `Rows 50–53 of 53`).
- **Library — Empty (2433):** body (2529) now reads `Add a project or skill
  source in Settings and SkillManager will index its SKILL.md files.`
  (box widened 620→740 px, recentred, still one line).
- **Settings frames** (231, 6119, 6482, 6753): Projects subtitle
  (7627/7631/7635/7639) now reads `Folders indexed automatically. Their
  skills appear in the Library store.`; the Skill sources card body
  (1869/6222/6585/6856) now reads `Folders scanned for skills without a
  project. Their skills appear in the Library store.`
- **New frame `Dialog — Bring to project` (7670, 900×560 at canvas
  4060,6728 on the Edit Command row):** cloned from Dialog — Edit Package
  (2602) so it keeps the established dialog look (#ECEAE5 frame, ghost
  backdrop, white 480×302 dialog surface with shadow). Heading
  `Bring to project`, skills caption `seo-audit`, `Project` label above a
  closed dropdown showing `dotfiles` with chevron, `Copy` (selected pill) /
  `Symlink` pills, the caption `Mode: copy files or symlink them into the
  project. Deploy applies the choice.`, and `Deploy` (primary) / `Cancel`
  buttons. The Copy/Symlink pills are a static exemplar with Copy selected,
  matching the 7030 convention. Wiring: every inspector Deploy… (rect and
  label) and both batch Deploy to project… controls navigate to 7670; the
  dialog's project field (7675) opens `Overlay — Project select` (7436);
  Deploy (7681) opens `Overlay — Deployed` (3485); Cancel (7679)
  navigates back to Library (3). Snap frames and the QuickCopy Deploy
  section are untouched.

**Final verification output** (`figcraft-cli convert design/figcraft/skill-manager-ui.figcraft /tmp/opencode/doc16.json`
then `python3 design/figcraft/audit.py /tmp/opencode/doc16.json`, exit 0):

```
pages 2 | page1 frames 144 (43 screens + 101 overlays) | labels 29
labels 29 | label bars 29 | label/bar/frame mismatches 0
outside frame 0
text overlaps 0
duplicates 0
painted behind 0
alignment pairs 573 | max|d| 0.5 | beyond 1px 0
low contrast 0
small targets 0
dead dests 0 | wrong affordance 0 | label mismatches 0
canvas overlaps 0
unreachable 0 []
interactions 821 | actions 855
```

**Exports.** After the final save: 12 frame PNGs re-exported (`library.png`,
`library-starred.png`, `library-search.png`, `library-nomatch.png`,
`library-compact.png`, `detail-nopreview.png`, `settings.png`,
`settings-watching-off.png`, `settings-portal-unavailable.png`,
`settings-source-added.png`, `library-empty.png`, plus the new
`dialog-bring-to-project.png`) and `prototype.html` (144 frames,
11,930,621 bytes) regenerated via `file.exportPrototypeHtml`; all 13 are
newer than the saved file. Rendered verification of frames 3, 231, 2750,
2876, 7210, 2433 and the new dialog confirmed the widened filter row, the
Deploy… footer button and batch spread, the `v2.3.1`-only meta line, the
new Settings copy and the dialog layout (project dropdown `dotfiles`,
Copy selected, mode caption on one line).

Current totals after Round 16:

```
frames 144 on page 1 (43 screens + 101 overlays) + 2 reference sheets on page 6109 | labels 29 | bars 29
alignment pairs 573 | max|d| 0.5 | beyond 1px 0 | label/bar/frame mismatches 0
outside 0 | painted-behind 0 | text_overlaps 0 | dups 0
low contrast 0 | small targets 0 (24 px rule) | unreachable 0
interactions 821 | actions 855 | dead dests 0 | wrong affordance 0 | label mismatches 0
exports: 12 PNGs incl. dialog-bring-to-project.png + prototype.html (144 frames, 11,931,065 bytes) newer than the saved file
```

### Round-17 — "Show all skills" pill removed from Library frames

Reported issue (on `library.png`): "why there is a show all skill button
here? obviously in library it should show all skills in the library?"

- **Rationale:** The Library list already shows all skills — in the real app
  the list scrolls and the footer is a count label only (`footer_text` =
  "{} skills" in `crates/sm-ui/src/library.rs`; the app has no such button).
  The pill was a prototype-only navigation affordance to the paginated
  All-skills frames 4213–4570 (`Library — All skills 1/8` … `8/8`). Those
  frames stay reachable without it: the `53 skills` footer texts (1650 in
  frame 3, 7344 in 7210, 2999 elsewhere) also navigate to 4213, and neither
  the frames nor those footer texts (or their interactions) were touched.
- **Nodes deleted (exactly 4, confirmed in the live document via
  `node.find`/`node.get` before deletion):** in frame 3 `Library — Main
  Window`, rectangle 5254 `show all skills pill` (170×32 at x24 y758) and
  text 5255 `show all skills label` ("Show all skills"); in frame 7210
  `Library — Compact rows`, rectangle 7392 `show all skills pill` (170×32
  at x24 y758) and text 7393 `show all skills label` ("Show all skills").
  Each carried one `onClick` navigate interaction to frame 4213. A
  before/after diff of the converted JSON confirms nothing else changed:
  the only common nodes that differ are frames 3 and 7210, and only in
  their `children` lists (5254/5255 and 7392/7393 removed respectively).
  No other node, layout, or interaction was changed.

**Final verification output** (`figcraft-cli convert design/figcraft/skill-manager-ui.figcraft /tmp/opencode/sm-showall/doc-after.json`
then `python3 design/figcraft/audit.py /tmp/opencode/sm-showall/doc-after.json`, exit 0):

```
pages 2 | page1 frames 144 (43 screens + 101 overlays) | labels 29
labels 29 | label bars 29 | label/bar/frame mismatches 0
outside frame 0
text overlaps 0
duplicates 0
painted behind 0
alignment pairs 571 | max|d| 0.5 | beyond 1px 0
low contrast 0
small targets 0
dead dests 0 | wrong affordance 0 | label mismatches 0
canvas overlaps 0
unreachable 0 []
interactions 817 | actions 851
```

**Exports.** After the final save: 2 frame PNGs re-exported
(`library.png`, 105,348 bytes, 1336×856; `library-compact.png`, 103,671
bytes, 1336×856) and `prototype.html` (144 frames, 11,920,727 bytes)
regenerated via `file.exportPrototypeHtml`. `catalog-all.png` was not
regenerated: it is the export of frame 3562 `Updates — Catalog (all)`
(available-packages list), contains no thumbnails of frames 3/7210, and is
therefore unaffected by this change. Rendered verification of frames 3
and 7210 confirmed the pill is gone, the small grey `53 skills` footer
remains at the bottom-left of the list pane in both, and the rest of the
layout (list, inspector, Deploy…/Reveal in Files/Starred/Archive/Remove
footer buttons) is unchanged.

Current totals after Round 17:

```
frames 144 on page 1 (43 screens + 101 overlays) + 2 reference sheets on page 6109 | labels 29 | bars 29
alignment pairs 571 | max|d| 0.5 | beyond 1px 0 | label/bar/frame mismatches 0
outside 0 | painted-behind 0 | text_overlaps 0 | dups 0
low contrast 0 | small targets 0 (24 px rule) | unreachable 0
interactions 817 | actions 851 | dead dests 0 | wrong affordance 0 | label mismatches 0
exports: 2 PNGs (library.png, library-compact.png) + prototype.html (144 frames, 11,920,727 bytes) newer than the saved file
```

### Round-18 — Correction: Round-17 redone from the unsaved multi-page version

Round-17 was applied wrongly: headlessly (`figcraft-cli run --in …`) to the
last-saved file on disk, without first saving the document that was open in
the FigCraft app. The open window held unsaved edits — a reorganization of
the single `Page 1` (202 top-level nodes) into nine named pages — and the
tab subsequently reloaded the Round-17 disk version, dropping that
reorganization from the window. Round-17's clean audit was true of the file
it wrote, but that file was not the current design.

- **Recovery source:** FigCraft's recovery autosave
  `~/.config/FigCraft/Recovery/751348/1.figcraft` (00:10, 503,818 bytes,
  md5 `7c9f043feb4294eb0b50d838f1f9637d`) still held the unsaved version.
  Preserved copies: `design/figcraft/skill-manager-ui.UNSAVED-RECOVERY.figcraft`
  (untracked, md5-identical) and
  `/tmp/opencode/sm-showall/skill-manager-ui-UNsaved-recovery-751348.figcraft`.
- **Unsaved edits vs saved HEAD** (converted-JSON diff): +8 page nodes
  7695–7702 (`02 · QuickCopy`, `03 · Settings`, `04 · Updates`, `05 · Snap`,
  `06 · Dialogs & File Choosers`, `07 · Overlays — Toasts`,
  `08 · Overlays — Pickers`, `09 · Notes & Labels`), page 1 renamed
  `01 · Library`, the 202 top-level nodes redistributed
  15/8/4/6/3/7/90/11/58 across the nine pages, 203 nodes changed in
  `parent`/`transform`/`name` only — zero content changes. The pill nodes
  were still present.
- **Redo:** the official file is now the recovery version with only the
  four Round-17 nodes deleted (5254/5255 in frame 3, 7392/7393 in frame
  7210). Converted-JSON diffs prove it: recovery → official removes exactly
  `[5254, 5255, 7392, 7393]` (only frames 3/7210 `children` differ);
  HEAD → official is −4 pill nodes, +8 pages, and the reorganization above.
  Official file: 535,986 bytes, md5
  `a7a57c4af03f043936dfddf2ef3454cf`. The app tab reloaded it from disk and
  is clean (`dirty: false`, 10 pages incl. Design reference, frame 3 has
  137 children, node 5254 absent) — window and disk are back in sync.
- **Exports:** `library.png` (105,348 bytes) and `library-compact.png`
  (103,671 bytes) re-exported from the merged file (sizes unchanged from
  Round-17). `prototype.html` could not be regenerated from the merged
  file: `file.exportPrototypeHtml` exports one page (`page?` defaults to
  the current page) and from the merged file produced only the 15 frames
  of `01 · Library`, leaving links to other pages out. The 144-frame
  prototype (11,920,727 bytes, pill links absent) was therefore restored
  from the pre-reorganization single-page pill-removed source (backed up
  at `/tmp/opencode/sm-showall/skill-manager-ui-pillremoved-singlepage.figcraft`,
  md5 `c349df8cffda4dc3ea7ef447a8eab51e`). A multi-page prototype export
  workflow is a follow-up for when the page reorganization is adopted.
- **Audit:** `audit.py` assumes all frames live on page 1, so on the merged
  file it now reads only `01 · Library`: `pages 10 | page1 frames 15 … dead
  dests 647 | label mismatches 27 … alignment pairs 95 | interactions 817 |
  actions 851` (exit 0). The degradation is the single-page assumption —
  frames/destinations on pages 02–09 are not read — not new defects: vs the
  same audit on the recovery version (821/855, 97 pairs), the delta is
  exactly the pill removal. Updating `audit.py` to read all pages is a
  follow-up; until then the Round-16/17 zero-count totals describe the
  pre-reorganization layout only.

Current totals after Round 18:

```
frames 144 across pages 01–09 (43 screens + 101 overlays) + 2 reference sheets on page 6109
interactions 817 | actions 851 | pill nodes 0
exports: library.png + library-compact.png from merged file; prototype.html 144 frames / 11,920,727 bytes from pre-reorg single-page source (see above)
recovery copy preserved: design/figcraft/skill-manager-ui.UNSAVED-RECOVERY.figcraft (untracked)
```

### Round-19 — Internal document name restored to `skill-manager-ui`

The Round-18 merged file was first saved to `skill-manager-ui-merged.figcraft`,
and `file.save` stamps the document's internal `name` from the target
basename — so the official file (and its app tab) carried the internal name
`skill-manager-ui-merged` despite the on-disk filename being correct.
Fixed by renaming the document back in the app (`file.rename`, tab undo
history: "Rename file"), delivering the renamed document's save
(`file.saveAs {data: true}` → `skill-manager-ui.figcraft`, 714,656 base64
chars = 535,992 bytes) and clearing the tab's unsaved flag
(`file.markSaved` → `saved: true`). The delivered bytes are the official
file now: 535,992 bytes, md5 `01d25e555a756d3ad85f550d1b3d7952`, internal
name `skill-manager-ui` (`figcraft-cli info` agrees). Converted-JSON diff
vs the Round-18 merged file: top-level `name` only — nodes identical.
App tab verified clean afterwards: name `skill-manager-ui`, `dirty: false`,
path `design/figcraft/skill-manager-ui.figcraft`, nine named pages intact.
The Round-18 md5 above (`a7a57c4a…`) is superseded by this one; all other
Round-18 content stands.

### Round-20 — Deep audit: design vs. real app UI (plan)

Method: full inventory both sides — app controls/labels/states extracted
from `crates/sm-ui/src` (exact literals, interactive vs plain `GtkLabel`),
design frames/elements/interactions extracted from the converted FigCraft
JSON (146 frames, 817 interactions at audit start) — then reconciled
item by item. Safety precondition (Round-18 lesson): app tab verified
clean (`dirty: false`, name/path correct) before any edit; pre-audit file
backed up to `/tmp/opencode/sm-audit2/skill-manager-ui.before-audit2.figcraft`
(md5 `71063bf0…`, includes the user's 00:22 footer-text resize, which is
part of the base). The class of defect hunted is the Round-17 one:
design elements that look clickable or carry click actions but are plain
labels (or absent) in the app, dead controls in the design, wrong
destinations, and app states/controls the design misrepresents.

| # | Sev | Finding (evidence) | Fix |
|---|---|---|---|
| F1 | HIGH | Inspector **Remove** pill+label in 5 Library frames (5363/5365, 5366/5368, 5369/5371, 5372/5374, 7397/7398) → toast 3473. App inspector footer has exactly Deploy…/Reveal in Files/Star/Archive (`library.rs:2554-2594`); only Remove in Library is per-annotation. | Delete all 10 nodes. Toast 3473 stays for real package/source removes. |
| F2 | HIGH | Phantom **See all / show all** texts: QuickCopy 3558/3559/7205/7206, Updates 5250/5700/5845. No such strings/controls in app (grep = 0; QuickCopy history is an inline panel, catalog an inline section). | Delete the 7 text nodes. |
| F3 | HIGH | **Invisible footer links**: `53 skills` labels 1650/2999/7344 navigate to All-skills sheets; app footer is a plain label (`library.rs:762`). | Strip interactions, keep labels. |
| F4 | MED | Click actions on plain text: `Available packages` headings (1798/3176/5683/5828/6055), watch-banner rect+text (6420/6424, frame 6119), `Global shortcuts…` paragraphs (2026/6285). App: section heading, `AdwBanner`, guidance label — all non-interactive. | Strip interactions, keep visuals. Toasts 6103/7572/6473 become documented reference orphans. |
| F5 | MED | **Ctrl+F hint** texts inside Library search field (5330/5331/5332/7396). App `GtkSearchEntry` has placeholder+tooltip only (`library.rs:2123-2135`); the shortcut exists but is unlabelled. (Settings binding labels `Ctrl+F` are real and stay.) | Delete the 4 hint nodes. |
| F6 | MED | **Dead dropdowns** in some frames: Library 3741 (3856/3859) & 3929 (4045/4048) sort/collection rects unwired (wired in other frames); Snap frames 3193 (3232) & 5869 (5919) project dropdown unwired. | Wire copies of the wired counterparts (→4116/4124, →7436). |
| F7 | MED | **Dead emoji cells** (2724–2747, frame 2615) in the modelled-expanded emoji popover; button label `Pick emoji` lacks the glyph the app button carries (`😀 Pick emoji`). | Wire cells with the button's closeOverlay interaction; fix label text. |
| F8 | MED | Skill-row exemplar rects **navigate to the Search frame** (1613/2980/7309) or Main (3862). App row activation only selects the row. | Strip row-rect interactions (rects stay as row backgrounds). |
| F9 | MED | **Snap button destination inconsistent**: frames 3/7210 → 3193 (fresh dialog), other Library frames → 2540 (captured state). | Unify 2845/2972/3837/4025 to 3193. |
| F10 | MED | **Collapsed-categories popover** frame 7616 + chevron hit rect 7649 (7210 only). App collapses category headers inline, no popover/toast. | Delete hit rect and frame 7616 subtree. |
| F11 | MED | File-chooser sidebar/back/forward hops change dialog *purpose* (e.g. Downloads → Search frame; Home → project chooser). Native chooser sidebar switches folders within the same dialog (Bounds: representative frames). | Strip sidebar-text and back/forward rect interactions in 3241/3320/3377 + 4171 (4168); keep search/view/NoForward wiring. |
| F12 | MED | **Missing confirmation**: Settings project Remove pills (3 per Settings frame, destinations split 3473/6110) skip the app's `Remove project?` alert dialog (`settings.rs:256-289`); sources/packages correctly have none. | New frame `Dialog — Remove project confirmation` (cloned from 7670 shell, AdwAlertDialog copy); wire project-row Remove rects to it, Cancel → Settings 231, destructive Remove → toast 6110. |
| F13 | LOW | Settings frame 231 shows **Compact rows switch ON** (orange track 1922, knob 1923 at x1190); app default OFF (6119 shows OFF correctly). | 231: track fill + knob x from 6119 OFF counterparts. |
| F14 | LOW | Archived/Group toggles in preview frames 3/7210 navigate to no-preview frame 2876 (filter toggles don't blank the preview). | Point 1588/1591/7289/7292 to 3929 (all-off *with* preview); residual multi-toggle exemplar limitation documented, not rebuilt. |
| F15 | MED | Content-completeness sheets (All-skills 4213–4570, QuickCopy All-skills 4605–5073, Clipboard history 5129, Catalog 3562) reachable only via the F2/F3 phantom links. | Move all 15 frames to Design reference page 6109 (test move on a temp copy first; fallback: keep in place + audit exemption). Internal sheet links stay. |
| F16 | MED | Tooling assumes single-page file: `audit.py` reads page 1 only (15 frames, 647 false dead dests on the current file); `file.exportPrototypeHtml` exports one page only. | Orchestrator lane after design locks: multi-page `audit.py`; full prototype via flattened-temp export. |

Verified correctly already (no change): `SKILL.md` chip, catalog
`Installed`, package `Update` badge are plain labels in both app and
design (non-interactive, pill-styled in both); row stars are decorative
in both (the 6 star interactions are toggle-icon parts, by design);
accent list (System + 9), sort options (Name/Path), version `1.0.0`,
toast formats (e.g. `Starred {n} skills.`, `Compact rows on.`), field
labels and captions spot-checked exact against `crates/sm-ui` literals;
toast-card click-to-dismiss and toggle-to-state-frame navigation are
prototype mechanics, kept and documented here. Frame 3 showing
Archived+Group ON is an internally consistent non-default exemplar
(defaults are shown in 2876/3929/2750) — documented, not rebuilt.

**Round-20 results (implemented).** Safety gate passed first (app tab
clean, correct name/path; pre-edit backup md5 `71063bf0…` at
`/tmp/opencode/sm-audit2/backup-before-round20-impl.figcraft`). All edits
were made on a copy via `figcraft-cli run` (`edit.delete`,
`edit.duplicate`, `node.set`, `node.reparent`, `proto.interaction.*` —
each command type tested on one node and convert-verified before mass
application), validated by converted-JSON diff, then installed under the
correct basename so the internal name stayed `skill-manager-ui`. F15
moves use `node.reparent` (`node.set` has no `parent` key — verified by
refusal on a scratch copy).

- **Nodes:** 5,834 → 5,807. Removed 37: F1 **15** nodes (the plan's 10
  rects/labels plus 5 trash-icon vectors 1710/3031/5367/5370/7403 the
  plan missed — deleting only rect+label left a floating trash glyph,
  caught in the first export and fixed), F2 7 texts, F5 4 hints, F10
  hit rect 7649 + frame 7616 subtree (10). Added 10: new dialog frame
  7703 subtree. Changed: 59 interaction strips/redests, 30 wiring adds
  (F6 6 + F7 24 emoji cells), F12 settings rects 12, F13 switch fill/x,
  F15 moves 15 (parent+transform), page/frame `children` lists; 141
  further nodes differ only in `vectorRef` indexing after the icon
  deletions (payloads verified identical, rendering unchanged).
- **F12 dialog:** frame 7703 `Dialog — Remove project confirmation`
  (page 06, cloned from 7670; card 480×190) with `Remove project?`,
  body `“dotfiles” will be removed and its indexed skills will disappear
  from the Library.`, Cancel → Settings 231, destructive Remove →
  toast 6110. Project-row Remove rects rewired to it in all four
  Settings frames (231: 1842/1851/1860, 6119: 6195/6204/6213, 6482:
  6558/6567/6576, 6753: 6829/6838/6847; source pill 7028 untouched).
- **F15:** all 15 completeness sheets now on Design reference (6109),
  stacked from y9000; internal sheet links kept. App tab reloaded the
  installed file clean (`dirty: false`, correct name/path; new frame
  present, phantom nodes absent) — checked after install, not assumed.
- **Exports:** `library.png`, `detail-nopreview.png`, `library-starred.png`,
  `library-search.png`, `library-compact.png`, `quickcopy.png`,
  `quickcopy-symlink.png`, `packages.png`, `settings.png`,
  `dialog-edit-command.png` re-exported; new `dialog-remove-project.png`.
  `prototype.html` (144 sections, 11,900,358 bytes, no phantom strings)
  was regenerated by flattening a *temp* copy (all 144 app frames
  reparented onto page 1, export, discard temp) because
  `file.exportPrototypeHtml` only exports one page — the official
  multi-page file is untouched by that step.
- **Tooling (F16):** `audit.py` rewritten multi-page (frames from all
  pages except Design reference; per-page canvas overlaps; label/bar
  pairing by page with Notes-grid offset and index-page exemption;
  reachability exemptions {6103, 7572, 6473, 2876} — 2876 became
  unreachable when F14 redirected its only inbound toggles, kept as a
  documented state exemplar). Final audit on the converted ROUND-20 file
  (exit 0): `pages 10 | frames 129 (29 screens + 100 overlays, excl.
  reference) | labels 31 — mismatches 0, indexed 29 | outside 0 | text
  overlaps 0 | duplicates 0 | painted behind 0 | alignment pairs 507 max
  0.5 beyond 0 | low contrast 0 | small targets 0 | dead dests 0 | wrong
  affordance 0 | label mismatches 0 | canvas overlaps 0 | unreachable 0 |
  interactions 797 | actions 831`. Official file md5
  `9eb19ec281e88d89170dd98338ec2269` (523,883 bytes).
- **Retained user edit (flagged, not overridden):** footer label 1650
  sits at the sidebar's bottom-right (x454) from a pre-audit edit in the
  app; the app's footer label is left-aligned (`library.rs:2320-2329`).
  Left exactly as placed — restore to the left margin if that alignment
  was incidental.

Current totals after Round 20:

```
frames 129 on pages 01–08 (29 screens + 100 overlays) + 15 completeness sheets + 2 reference sheets on page 6109 | labels 31 | bars 29
alignment pairs 507 | max|d| 0.5 | beyond 1px 0 | label/bar/frame mismatches 0 (29 indexed on Notes page)
outside 0 | painted-behind 0 | text_overlaps 0 | dups 0
low contrast 0 | small targets 0 (24 px rule) | unreachable 0 (4 documented exemptions)
interactions 797 | actions 831 | dead dests 0 | wrong affordance 0 | label mismatches 0
exports: 10 PNGs re-exported + dialog-remove-project.png (new) + flattened 144-frame prototype.html (11,900,358 bytes)
official file md5 9eb19ec281e88d89170dd98338ec2269 (523,883 bytes), internal name skill-manager-ui
```

### Round-21 — Snap button moved from Library to QuickCopy (design + code)

Decision (user): the Snap button is project-based, so it belongs in
QuickCopy, not the Library store. The design edit was made in the
FigCraft app and was **unsaved** when this round started (`dirty: true`);
per the Round-18 protocol it was preserved first — recovery snapshot
`~/.config/FigCraft/Recovery/785071/1.figcraft` (00:40, md5
`e40fb6ada230d1ac848feef38dc40904`, copied to
`/tmp/opencode/sm-snapmove/recovery-snapshot.figcraft`) — and installed
from that snapshot (CLI save under the correct basename, `versions/`
entry stripped to match the repo's `document.json`+`thumbnail.png`
convention; converted nodes verified identical to the snapshot).
Official file was 312,953 bytes, md5 `fad53968aaff51de1cd60c38f6fd39da`
(identical document content), since re-saved by the app itself to
524,944 bytes, md5 `68656f1f8cdeebb4f94dba7e31988cb0` — the only node
delta is footer label 1650's transform shifting 1 px (453,776); audit
totals unchanged (799/833, all zero checks);
app tab saved clean via the delivered-save flow (`dirty: false`).

Design changes (converted-JSON diff vs Round-20, the complete delta):
- Removed snap button groups (rect + camera bump/body/lens + label,
  5 nodes each) from all 6 Library frames; added the same groups at
  (1116,72) 124×36 in QuickCopy frames 2105/7030 and the reference
  sheets 4605–5073/5129, wired `navigate → 3193` (fresh Snap dialog).
  Skills-count captions in 2105/7030 shifted x1030 → x890 to clear it.
- Snap dialog Close buttons (2597/3196/3237/5924) and frame 5869's
  Paste button (5914) retargeted `navigate 3 → 2105` (dialog now opens
  from QuickCopy). No other node changed.
- Audit on the final file (exit 0): frames 129 (29+100, excl. reference),
  alignment pairs 503, interactions 799 | actions 833, all other checks 0,
  unreachable 0 (same 4 exemptions).
- Exports re-run: `library*.png` (6), `quickcopy.png`,
  `quickcopy-symlink.png`, `quickcopy-list-1..5.png`, `quickcopy-history.png`;
  `prototype.html` regenerated full 144-frame via the flattened-temp
  method (11,910,255 bytes).

Code mirror (`crates/sm-ui`): Snap button removed from the Library
heading row (`library.rs`); identical button added to the QuickCopy
heading row after the count caption (`quick_copy.rs`, new
`QuickCopyMsg::OpenSnapClicked` → `QuickCopyOutput::OpenSnap`); the
shell forwards it (`AppMsg::OpenSnap`) to the Library component's
existing `LibraryMsg::OpenSnapDialog` — the same sender path the global
Snap hotkey and `--activate snap` already used, so the dialog
implementation and its snap-service wiring stay where they are.
Verified: container gate `testing/build-ui.sh` PASS (156 sm-ui tests,
clippy `-D warnings`, fmt clean); real app under Xvfb in-container
(screenshots `testing/smoke-snapmove-*.png`): Library heading has no
Snap button, QuickCopy heading shows Snap beside the count caption,
and clicking it opens the Snap to Project dialog end-to-end.

## 2026-12-20 — TLA+ backport round (code alignment, no design change)

The FigCraft co-design was backported into a verified TLA+ model
(`design/tla/`, track `conductor/tracks/tla-codesign-backport/`, ADR-0053):
scripted inventory (833 actions), bounded TLC safety suites, 31/31 frame
reachability probes, abstract toast/rebind liveness — all green, evidence
in `design/tla/evidence/README.md`. No design nodes changed this round
(canonical `.figcraft` byte-identical; audit.py baseline unchanged:
129 frames, 799 interactions, 833 actions, all defect counters 0).

Code aligned to the verified design (`crates/sm-ui`):
- Updates: npx Pull/Check pills are clickable again (were insensitive);
  handlers short-circuit via pure `package_action_guard` and report the
  design's NpxNote text as a toast. Drift D-NPX-01 closed (test:
  `package_action_guard_short_circuits_npx_pull_and_check`).
- Library deploy, QuickCopy edit-command and Updates edit-package dialogs:
  WM-close now clears the stored window/status slots via
  `connect_close_request` (dialog-closed state is slot-free in the model).
  Drift D-DIALOG-01 closed.
Verified: `bash testing/build-ui.sh` PASS (157 sm-ui tests, clippy
`-D warnings`, fmt clean); host `cargo test --workspace --exclude sm-ui`
and clippy exit 0. No layout/visibility/text changes, so no frame
re-exports or screenshots this round (rule 9 direction B N/A, recorded
in `design/tla/TRACEABILITY.md`). Open drifts for later slices: D-SNAP-01
(single Snap instance), D-TOAST-01 (toast queue semantics), D-GUARDCOPY-01
(guard-message copy vs toast frames).

### Addendum — same day, slices S1/S5 (code alignment, no design change)

- Snap-to-Project is now single-instance in code (`snap_window` slot in
  Library; reopen presents the existing dialog; any close clears the
  slot) matching the model's one-modal Snap. Drift D-SNAP-01 closed.
- Toasts now replace rather than queue (`App::current_toast` dismissed
  before adding the next), matching the single-overlay design model.
  Drift D-TOAST-01 closed.
- Guard-copy audit vs toast-frame texts: all matched verbatim except
  NpxNote, now the design's single combined sentence in code. Guard-copy
  drift resolved (one code-only guard string has no design frame: "No
  project to deploy into.").
Verified: `bash testing/build-ui.sh` PASS (157 sm-ui tests, clippy, fmt);
`bash testing/wayland-smoke.sh` PASS with screenshots inspected
(Library renders seeded skills; missing icon glyphs are the container
icon theme). Rapid-toast and double-open-Snap sequences were not
visually driven by the smoke harness — pinned by model inspection +
gates, listed as screenshot TODOs in design/tla/TRACEABILITY.md.

### Addendum 2 — same day, copy-outcome conformance (slices S2/S3/S6)

All 100 overlay texts extracted from the converted design JSON and
compared with code strings. Fixes (code only, design unchanged):
annotation-add and task-toggle now report "Annotation added." /
"Task updated." (were silent); Library single-skill deploy now reads
"Deployed: <dest>" per the Deployed frame (batch/partial forms kept —
no design counterexample frames). Everything else matched verbatim or
by template pattern, incl. Library empty/no-match panes and the
Updates hero "You're up to date.". Drift D-FEEDBACK-01 closed.
Verified: container gate PASS (157 tests), host tests/clippy/fmt exit
0. Toast texts are programmatic-verbatim vs frames; visual driving
remains TODO as recorded above.

### Addendum 3 — same day, toast-emission sweep + Snap visual (closeout)

- ~19 settings/quick-copy success/guard arms now emit the toast their
  design overlay specifies (see D-FEEDBACK-02 in
  `design/tla/TRACEABILITY.md`); folder-pick failures and compact
  toggles toast too. S8 file-chooser parity resolved as not-drift
  (D-CHOOSER-01): GTK dialogs differ from the mock frames only in
  chrome, outcomes match.
- Snap visual drive (headless sway, real binary): `--activate snap`
  shows exactly the Snap dialog + main window; compositor kill of the
  dialog (real close request) returns to one window; screenshot
  inspected — dialog renders correctly with capture-gated disabled
  states. Observation (pre-existing, not from this track): at sway's
  tiled ~50% width the Height crop spinner clips at the dialog's
  right edge; worth a future responsive-layout round.
- Closeout gates (settled state): TLC all suites OK, audit.py 0
  defects, container PASS (157 tests), Wayland smoke PASS, host
  test/clippy/fmt exit 0. Track archived; rapid-toast visual sequence
  remains the one undriven TODO (code-inspection pinned).

### Addendum 4 — same day, rapid-toast visual drive (residual closed)

Real binary in headless sway, seeded project watched: two rapid
modifications of a watched SKILL.md. Inspected frames
(`testing/smoke-toast-1-first.png`, `-2-second.png`, `-3-after-timeout.png`):
exactly one "Library updated" pill after each modification (no
stacking), pill cleanly rendered bottom-centre, and no toast after
the timeout elapsed. Replacement mechanism remains pinned in code
(`show_toast` dismisses the current toast); the drive proves the
live single-toast lifecycle. No code or design changes this round.

### Addendum 5 — same day, Snap narrow-width clipping investigated (no change)

The Height crop spinner clipping observed in the sway Snap screenshot
is a tiling artefact: headless output 1280x720 -> 640px tile, below
the dialog's GTK minimum width (crop row: 4 label+spin pairs at
design width 76px each + Apply crop, natural width ~650px+). Desktop
WMs honour GtkWindow minimum size, so the dialog cannot be shrunk
into clipping there. No code or design change: a two-row layout would
diverge from the FigCraft Snap frame (single row ending x=770/1280)
for a tiling-only scenario. Revisit only via a design round if
narrow-window support becomes a requirement. Recorded in
`design/tla/TRACEABILITY.md` (S5 final-pass note).
