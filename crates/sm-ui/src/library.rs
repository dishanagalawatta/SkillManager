//! Library page (lane 04b, spec F1/F2): searchable virtualised skill list
//! plus an inspector pane, driven by a [`crate::library_model::LibrarySource`].
//!
//! Layout: heading, `GtkSearchEntry`, then a horizontal split —
//! `GtkListView` (virtualised; rows show a star indicator when starred, a
//! bold-ish name and an ellipsised path/description line; archived rows
//! carry the `sm-archived` CSS class) beside an inspector card (name,
//! monospace path, wrapped description, Star/Archive toggles).
//!
//! Model approach: the component keeps the full row set
//! (`Rc<RefCell<Vec<LibraryRow>>>`, shared with the factory bind closure)
//! and the `gio::ListStore` holds only the filtered subset as
//! `StringObject(id)` items. Rebuilding that subset on each keystroke is
//! fine at this scale; the integrator step swaps the subset rebuild for a
//! `GtkFilter`/`GtkCustomFilter` over the real Store rows if inventories
//! grow large.
//!
//! Star/Archive toggles call the injected source's mutators and
//! splice-refresh the one affected row. In production the source is
//! the Store-backed `store_source::StoreLibrarySource`, so the mutators
//! are durable `UserSkillState` writes with no widget changes; tests
//! and dev runs can inject the in-memory demo fake instead.
//! The Library is the project-agnostic skill store: rows from every
//! project and source in one list, with no project filter or scope.
//! Reference copying lives in QuickCopy (lane 04c), where the
//! per-client format picker is; bringing a skill into a project
//! (Deploy: copy or symlink its files in) lives here, via the
//! inspector/batch Deploy actions.

use std::cell::{Cell, RefCell};
use std::collections::{HashSet, VecDeque};
use std::rc::Rc;
use std::sync::Arc;

use gtk4::prelude::*;
use relm4::adw::prelude::*;
use relm4::prelude::*;

use sm_domain::{ClipboardPort, OpenerPort};

use crate::library_model::{
    HEADER_ID_PREFIX, LibraryFilterState, LibraryRow, LibrarySource, SnapSource,
    apply_library_filters, batch_bar_visible, batch_count_text, batch_star_state, grouped_rows,
    secondary_text, sort_mode_from_index, write_snap,
};
use crate::ui_kit::{apply_avatar, avatar_tile};

/// Initialisation payload: the data source the view reads through,
/// plus the clipboard the Snap dialog writes captured images to.
/// Production passes a Store-backed source and the Wayland clipboard.
pub struct LibraryInit {
    pub source: Box<dyn LibrarySource>,
    pub clipboard: Arc<dyn ClipboardPort>,
    pub snap: Arc<dyn SnapSource>,
    /// Initial compact-rows density (persisted setting).
    pub compact_rows: bool,
    /// Opens/reveals skill files in the desktop file manager.
    pub opener: Arc<dyn OpenerPort>,
}

#[derive(Debug)]
pub enum LibraryMsg {
    /// Search text changed (also sent, empty, when Esc clears the entry).
    SearchChanged(String),
    /// `GtkSingleSelection` moved (keyboard or pointer); `None` = no row.
    SelectRow(Option<String>),
    /// Multi-selection changed: non-header row ids, in display order
    /// (empty = nothing selected). The inspector shows the first.
    SelectionChanged(Vec<String>),
    /// Batch bar: star every selected skill.
    BatchStarAll,
    /// Batch bar: archive every selected skill.
    BatchArchive,
    /// Batch bar: bring every selected skill into a chosen project.
    BatchDeploy,
    /// Batch bar: clear the whole selection.
    BatchClear,
    /// Inspector "Reveal in Files" clicked.
    RevealInFiles,
    /// Inspector "Deploy…" clicked: open the bring-to-project dialog
    /// for the selected skill.
    InspectorDeploy,
    /// Density changed in Settings (compact rows on/off).
    SetCompactRows(bool),
    /// Split collapsed state changed (window narrowed/widened).
    SplitCollapsedChanged(bool),
    /// Content-page Back button clicked (return to the list).
    BackToList,
    /// Category header activated: toggle its collapse (session-only).
    ToggleCategory(String),
    /// Inspector "Add" annotation clicked (reads the entry).
    AddAnnotationClicked,
    /// One annotation row's Remove clicked (display index).
    RemoveAnnotation(usize),
    /// Inspector Star toggle flipped to the carried value.
    StarToggled(bool),
    /// Inspector Archive toggle flipped to the carried value.
    ArchiveToggled(bool),
    /// Re-read rows from the source and rebuild (sent by the shell on
    /// navigating back to Library, so skills indexed while on another
    /// page — e.g. Settings add-project — appear without a restart).
    Refresh,
    /// Empty-state "Open Settings" button clicked — forwarded to the
    /// shell as [`LibraryOutput::GoToSettings`].
    GoToSettingsClicked,
    /// Collections dropdown changed (`None` = all collections).
    CollectionSelected(Option<String>),
    /// "Starred only" filter toggle flipped.
    StarredOnlyToggled(bool),
    /// "Show archived" filter toggle flipped.
    ArchivedToggled(bool),
    /// Sort dropdown changed (index into Name/Path).
    SortSelected(u32),
    /// "Group by category" toggle flipped.
    GroupByToggled(bool),
    /// Grab keyboard focus for the search entry (Ctrl+F).
    FocusSearch,
    /// Clear the search entry + query (global Esc fallback).
    ClearSearch,
    /// Clear the search query and every active filter control.
    ClearSearchFilters,
    /// Open the snap dialog. The Snap entry point lives in QuickCopy
    /// (snap-to-project is project-based); the shell forwards QuickCopy's
    /// request (and the global snap hotkey / `--activate snap`) here,
    /// since this component owns the snap service wiring.
    OpenSnapDialog,
    /// Deploy dialog: target project dropdown changed (index into
    /// the dialog's project options).
    DeployProjectChanged(u32),
    /// Deploy dialog: Copy/Symlink pill changed (`true` = symlink).
    DeployModeChanged(bool),
    /// Deploy dialog: "Deploy" button clicked.
    DeployConfirmClicked,
    /// Deploy dialog: "Cancel" button clicked.
    DeployCancelClicked,
    /// Snap dialog was closed (Close button, WM close): clear the
    /// stored snap window slot so the next open builds a fresh dialog.
    SnapClosed,
}

/// What the Library asks the shell to do. Forwarded in `app.rs` to a
/// page switch, keeping navigation ownership in the shell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LibraryOutput {
    GoToSettings,
    /// Transient confirmation/result shown as an app-level toast
    /// (in addition to the inspector status line).
    Toast(String),
}

/// Pure inspector snapshot for one row (or the empty state). Split out of
/// the component so the label/toggle derivation is unit-testable headless.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct InspectorSnapshot {
    pub name: String,
    pub path: String,
    pub description: String,
    pub starred: bool,
    pub archived: bool,
    pub star_label: String,
    pub archive_label: String,
    /// Display string for the metadata block ("—" when absent).
    pub version: String,
    pub tags: String,
}

/// Inspector Contents text: the fetched body verbatim, or the
/// placeholder when there is no usable body. Pure seam so the
/// fetch-on-every-sync behaviour is testable headless.
pub fn inspector_body_text(body: Option<String>) -> String {
    body.filter(|text| !text.trim().is_empty())
        .unwrap_or_else(|| "No preview available.".to_string())
}

/// The one body-fetch used by every inspector sync path (init,
/// selection change, search rebuild, Refresh): read the selected
/// skill's preview from the source and map it through
/// [`inspector_body_text`]. Init computes it **before** widget
/// construction so the watched Contents label is born with the real
/// preview — a post-`view_output!` field mutation alone never
/// reaches the widget (no `update()` runs to refresh `#[watch]`
/// props, and the auto-selected first row emits no SelectRow).
pub fn fetch_inspector_body(source: &dyn LibrarySource, selected_id: Option<&str>) -> String {
    inspector_body_text(selected_id.and_then(|id| source.skill_body(id)))
}

/// Inspector References line: comma-joined names (empty when none,
/// which hides the section). Pure.
pub fn references_text(names: &[String]) -> String {
    names.join(", ")
}

/// Inspector meta line: the skill version only (the Library store is
/// project-agnostic — no origin project label). Empty (which hides
/// the label) when the version is absent. Pure.
pub fn inspector_meta_text(version: &str) -> String {
    if version.is_empty() || version == "—" {
        String::new()
    } else {
        format!("v{version}")
    }
}

/// Status line after a Library deploy run (single or batch). Pure.
pub fn deploy_status_text(
    ok: usize,
    total: usize,
    project_name: &str,
    dest: Option<&str>,
    first_error: Option<&str>,
) -> String {
    match first_error {
        // Design's Deployed overlay shows the destination path for the
        // single-skill case ("Deployed: ~/.dotfiles/brainstorming").
        None if total == 1 => match dest {
            Some(dest) => format!("Deployed: {dest}"),
            None => format!("Deployed to {project_name}."),
        },
        None => format!("Deployed {ok} skills to {project_name}."),
        Some(error) if total == 1 => format!("Deploy failed: {error}"),
        Some(error) => {
            format!("Deployed {ok} of {total} skills to {project_name} — first failure: {error}")
        }
    }
}

/// Status line for a reveal attempt. Pure.
pub fn reveal_status(path: &str, result: &Result<(), String>) -> String {
    match result {
        Ok(()) => format!("Revealed: {path}"),
        Err(error) => format!("Reveal failed: {error}"),
    }
}

pub fn snapshot_for(row: Option<&LibraryRow>) -> InspectorSnapshot {
    match row {
        Some(row) => InspectorSnapshot {
            name: row.name.clone(),
            path: row.path.clone(),
            description: row.description.clone(),
            starred: row.starred,
            archived: row.archived,
            star_label: if row.starred {
                "Starred".to_string()
            } else {
                "Star".to_string()
            },
            archive_label: if row.archived {
                "Archived".to_string()
            } else {
                "Archive".to_string()
            },
            version: row.version.clone().unwrap_or_else(|| "—".to_string()),
            tags: if row.tags.is_empty() {
                "—".to_string()
            } else {
                row.tags.join(", ")
            },
        },
        None => InspectorSnapshot {
            star_label: "Star".to_string(),
            archive_label: "Archive".to_string(),
            ..InspectorSnapshot::default()
        },
    }
}

/// Status line after "Save & copy image": the failing action is named
/// first (`Copy failed: …`) while keeping where the capture was
/// saved. Pure.
pub fn snap_save_status<E: std::fmt::Display>(
    written: &std::path::Path,
    copied: Result<(), E>,
) -> String {
    match copied {
        Ok(()) => format!("Saved to {} and copied.", written.display()),
        Err(error) => format!("Copy failed: {error} — saved to {}", written.display()),
    }
}

/// Empty-state line for the list pane, or `None` when rows are showing.
///
/// An empty inventory (`total == 0`, e.g. a fresh install before any
/// discovery/add-project flow has run — that flow comes in a later
/// lane) reads "No skills found yet."; a non-empty inventory whose
/// current filter matches nothing reads "No skills match your
/// search.". Pure function of the two counts.
pub fn empty_state_text(total: usize, filtered: usize) -> Option<&'static str> {
    if filtered > 0 {
        None
    } else if total == 0 {
        Some("No skills found yet.")
    } else {
        Some("No skills match your search.")
    }
}

/// Whether the inspector card should be on screen: only with an
/// active selection. No selection (including the empty-inventory
/// state, where the big empty-state block owns the width) hides the
/// card entirely so the list expands into the space. Pure predicate
/// behind the card's `#[watch]` visibility.
pub fn inspector_visible(selected_id: Option<&str>) -> bool {
    selected_id.is_some()
}

/// What a display-list row represents (factory bind decision:
/// header rows hide tile/star/detail; skill rows show them).
/// Pure — unit-tested.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisplayRowKind {
    Header,
    Skill,
}

pub fn row_kind(id: &str) -> DisplayRowKind {
    if id.starts_with(HEADER_ID_PREFIX) {
        DisplayRowKind::Header
    } else {
        DisplayRowKind::Skill
    }
}

/// Aspect-fit rect `(x, y, w, h)` of an `img_w×img_h` image centred
/// in an `area_w×area_h` widget allocation (GtkPicture keeps aspect
/// ratio, letterboxing the remainder). Pure.
pub fn fit_rect(area_w: f64, area_h: f64, img_w: i32, img_h: i32) -> (f64, f64, f64, f64) {
    if area_w <= 0.0 || area_h <= 0.0 || img_w <= 0 || img_h <= 0 {
        return (0.0, 0.0, 0.0, 0.0);
    }
    let scale = (area_w / img_w as f64).min(area_h / img_h as f64);
    let w = img_w as f64 * scale;
    let h = img_h as f64 * scale;
    ((area_w - w) / 2.0, (area_h - h) / 2.0, w, h)
}

/// Map a widget point to image fractions (0..1, clamped), accounting
/// for the letterboxed [`fit_rect`]. Pure.
pub fn widget_point_to_fraction(
    px: f64,
    py: f64,
    area_w: f64,
    area_h: f64,
    img_w: i32,
    img_h: i32,
) -> (f64, f64) {
    let (x, y, w, h) = fit_rect(area_w, area_h, img_w, img_h);
    if w <= 0.0 || h <= 0.0 {
        return (0.0, 0.0);
    }
    (
        ((px - x) / w).clamp(0.0, 1.0),
        ((py - y) / h).clamp(0.0, 1.0),
    )
}

/// Normalised fractional rect between two fraction points. Pure.
pub fn fraction_rect_between(a: (f64, f64), b: (f64, f64)) -> (f64, f64, f64, f64) {
    let x = a.0.min(b.0);
    let y = a.1.min(b.1);
    (x, y, (a.0 - b.0).abs(), (a.1 - b.1).abs())
}

/// Mutable snap-dialog edit state shared by the dialog's closures:
/// the CURRENT image bytes/dims (post-crop/redact buffers replace
/// these, and Save uses them) plus redaction rects as fractions of
/// the current image dims. Cropping resets rects (fractions would
/// otherwise point at the wrong pixels); redaction keeps dims.
struct SnapEditState {
    bytes: Option<Vec<u8>>,
    width: i32,
    height: i32,
    rects: Vec<(f64, f64, f64, f64)>,
    drag: Option<(f64, f64, f64, f64)>,
    drag_start_frac: Option<(f64, f64)>,
    drag_start_widget: Option<(f64, f64)>,
    /// Decoded current buffer (kept in step on capture/crop/redact)
    /// for pixel picking.
    rgba: Option<image::RgbaImage>,
    /// Colour picked from the preview, if any.
    picked: Option<(u8, u8, u8)>,
    /// Runtime CSS provider driving the swatch background (replaced
    /// per pick; removed on reset).
    swatch_provider: Option<gtk4::CssProvider>,
}

/// Decode PNG bytes to RGBA for pixel picking (None on failure —
/// picking then quietly does nothing). Pure.
fn decode_rgba(bytes: &[u8]) -> Option<image::RgbaImage> {
    image::load_from_memory(bytes)
        .ok()
        .map(|img| img.to_rgba8())
}

/// Pure selection restoration for a rebuilt display list: keep the
/// previously selected row when it is still visible, else fall back
/// to the first visible *skill* row (category headers are never
/// selectable), else `None`. Returns the position within `display`.
/// Shared by search/filter rebuilds and `Refresh`.
pub fn restored_position(display: &[LibraryRow], selected_id: Option<&str>) -> Option<usize> {
    if let Some(id) = selected_id
        && !id.starts_with(HEADER_ID_PREFIX)
        && let Some(position) = display.iter().position(|r| r.id == id)
    {
        return Some(position);
    }
    display
        .iter()
        .position(|r| !r.id.starts_with(HEADER_ID_PREFIX))
}

/// Escape `&`, `<`, `>` for Pango markup. Pure.
fn escape_markup(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Inline markdown-lite for one non-code segment: `**bold**` ->
/// `<b>…</b>`. Input must already be markup-escaped.
fn inline_markup(escaped: &str) -> String {
    let mut out = String::with_capacity(escaped.len());
    let mut rest = escaped;
    while let Some(start) = rest.find("**") {
        out.push_str(&rest[..start]);
        match rest[start + 2..].find("**") {
            Some(end) => {
                out.push_str("<b>");
                out.push_str(&rest[start + 2..start + 2 + end]);
                out.push_str("</b>");
                rest = &rest[start + 2 + end + 2..];
            }
            None => {
                out.push_str(&rest[start..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

/// Inline processing for one source line (already split by the
/// caller for code spans): backtick spans become `<tt>…</tt>` with
/// their content escaped but otherwise untouched; the rest gets
/// escaping + `**bold**`.
fn line_to_markup(line: &str) -> String {
    let mut out = String::new();
    for (index, segment) in line.split('`').enumerate() {
        if index % 2 == 1 {
            out.push_str("<tt>");
            out.push_str(&escape_markup(segment));
            out.push_str("</tt>");
        } else {
            out.push_str(&inline_markup(&escape_markup(segment)));
        }
    }
    out
}

/// Markdown-lite -> Pango markup for the inspector Contents label:
/// `#`/`##`/`###` headings become scaled bold lines, fenced code
/// blocks (```) render as literal `<tt>` lines with no markup
/// interpretation, `- ` bullets become `• `, `**bold**` and
/// `` `code` `` inline. All other text is markup-escaped first, so
/// raw HTML in skill files stays literal. Pure.
pub fn markdown_to_markup(text: &str) -> String {
    let mut lines: Vec<String> = Vec::new();
    let mut in_fence = false;
    for line in text.lines() {
        if line.trim_start().starts_with("```") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            lines.push(format!("<tt>{}</tt>", escape_markup(line)));
            continue;
        }
        if let Some(heading) = line.strip_prefix("### ") {
            lines.push(format!("<b>{}</b>", line_to_markup(heading)));
        } else if let Some(heading) = line.strip_prefix("## ") {
            lines.push(format!(
                "<span size='large'><b>{}</b></span>",
                line_to_markup(heading)
            ));
        } else if let Some(heading) = line.strip_prefix("# ") {
            lines.push(format!(
                "<span size='x-large'><b>{}</b></span>",
                line_to_markup(heading)
            ));
        } else if let Some(item) = line.strip_prefix("- ") {
            lines.push(format!("• {}", line_to_markup(item)));
        } else {
            lines.push(line_to_markup(line));
        }
    }
    lines.join("\n")
}

pub struct Library {
    source: Box<dyn LibrarySource>,
    clipboard: Arc<dyn ClipboardPort>,
    snap: Arc<dyn SnapSource>,
    opener: Arc<dyn OpenerPort>,
    /// Kept for the snap dialog's transient parent lookup.
    search_entry: gtk4::SearchEntry,
    /// Full row set, shared with the list factory's bind closure so rows
    /// always render the latest starred/archived state.
    rows: Rc<RefCell<Vec<LibraryRow>>>,
    query: String,
    /// Display rows currently shown (post-filter, incl. synthetic
    /// category headers when grouping); the ListStore mirrors these ids.
    filtered_rows: Vec<LibraryRow>,
    filter: LibraryFilterState,
    selected_id: Option<String>,
    /// All selected skill ids (display order, headers excluded).
    /// `selected_id` is the first of these (the inspector subject).
    selected_ids: Vec<String>,
    /// Batch-bar count line (see `batch_count_text`).
    batch_text: String,
    /// Filtered subset only (`StringObject` per row id) — see module docs.
    store: gtk4::gio::ListStore,
    selection: gtk4::MultiSelection,
    // Inspector snapshot fields, watched by the view.
    inspector_name: String,
    inspector_path: String,
    inspector_description: String,
    inspector_starred: bool,
    inspector_archived: bool,
    star_label: String,
    archive_label: String,
    inspector_version: String,
    inspector_tags: String,
    /// Version-only metadata line for the inspector header (empty
    /// hides the label).
    inspector_meta: String,
    /// "Tags: …" caption line (empty when the skill has no tags).
    inspector_tags_line: String,
    /// Sidebar footer count.
    footer_text: String,
    /// Inspector avatar tile (retinted on selection change).
    inspector_avatar: gtk4::Label,
    /// Preview body for the selected skill (fetched on selection
    /// change only — see `sync_inspector`).
    inspector_body: String,
    /// Pango-markup rendering of `inspector_body` (markdown-lite).
    inspector_markup: String,
    /// Inspector References line (empty hides the section).
    inspector_references: String,
    /// Display texts of the selected skill's annotations.
    inspector_annotations: Vec<String>,
    /// Inspector annotations list + entry (imperative, refilled by
    /// `sync_inspector`); sender kept for the refill.
    annotations_list: gtk4::ListBox,
    list_view: gtk4::ListView,
    compact_rows: bool,
    compact_cell: Rc<Cell<bool>>,
    /// Adaptive split handle (assigned from the view after
    /// `view_output!`, like the search entry).
    split_view: adw::NavigationSplitView,
    /// Mirror of the split's collapsed state (drives the content
    /// header's Back button visibility via #[watch]).
    split_collapsed: bool,
    /// Collapsed category display names (shared with the factory
    /// bind for chevron state; session-only, not persisted).
    collapsed_categories: Rc<RefCell<HashSet<String>>>,
    annotation_entry: gtk4::Entry,
    input_sender: relm4::Sender<LibraryMsg>,
    copy_status: String,
    /// Icon+label toggles built imperatively (bindings have no
    /// always-show-image on ToggleButton); synced in `sync_inspector`.
    star_toggle: gtk4::ToggleButton,
    archive_toggle: gtk4::ToggleButton,
    star_text: gtk4::Label,
    archive_text: gtk4::Label,
    /// Filter controls kept for `ClearSearchFilters` reset.
    starred_toggle: gtk4::ToggleButton,
    archived_toggle: gtk4::ToggleButton,
    group_toggle: gtk4::ToggleButton,
    collections_dropdown: gtk4::DropDown,
    /// Bring-to-project dialog state: the open window plus the skill
    /// ids, target options/index and Copy/Symlink mode it was opened
    /// with (all edited via `Deploy*` messages).
    deploy_window: Option<gtk4::Window>,
    /// Snap-to-Project dialog window while open (single instance, as
    /// in the design's modal model; cleared on any close path).
    snap_window: Option<gtk4::Window>,
    deploy_skills: Vec<String>,
    deploy_projects: Vec<(String, String, String)>,
    deploy_project_idx: usize,
    deploy_symlink: bool,
    // Programmatic `#[watch] set_active` flips on the inspector toggles
    // emit `toggled` just like a user click. Queues of expected echo
    // values let `update` tell echoes (ignore) from genuine clicks
    // (apply). See `sync_inspector`.
    expected_star_echoes: VecDeque<bool>,
    expected_archive_echoes: VecDeque<bool>,
}

impl Library {
    fn row_by_id(&self, id: &str) -> Option<LibraryRow> {
        self.rows.borrow().iter().find(|r| r.id == id).cloned()
    }

    fn selected_row(&self) -> Option<LibraryRow> {
        self.selected_id
            .as_deref()
            .and_then(|id| self.row_by_id(id))
    }

    /// Current empty-state line (see [`empty_state_text`]), computed
    /// from the live row/filter counts so the label text and visibility
    /// both track search edits and inventory changes via `#[watch]`.
    fn empty_state(&self) -> Option<&'static str> {
        empty_state_text(self.rows.borrow().len(), self.visible_skill_count())
    }

    /// Number of real skill rows in the current display list
    /// (category headers excluded) — the "filtered" count.
    fn visible_skill_count(&self) -> usize {
        self.filtered_rows
            .iter()
            .filter(|r| !r.id.starts_with(HEADER_ID_PREFIX))
            .count()
    }

    /// True when the inventory itself is empty (big empty state with
    /// the Open Settings action replaces the list pane).
    fn show_empty_inventory(&self) -> bool {
        self.rows.borrow().is_empty()
    }

    /// True when the inventory is non-empty but the filter matches
    /// nothing (small text-only line under the list).
    fn show_no_match(&self) -> bool {
        !self.rows.borrow().is_empty() && self.visible_skill_count() == 0
    }

    /// Inspector card visibility (see [`inspector_visible`]).
    fn show_inspector(&self) -> bool {
        inspector_visible(self.selected_id.as_deref())
    }

    /// Batch bar visibility (genuine multi-selection only).
    fn show_batch_bar(&self) -> bool {
        batch_bar_visible(self.selected_ids.len())
    }

    fn sync_batch_text(&mut self) {
        self.batch_text = batch_count_text(self.selected_ids.len());
    }

    /// Live rows for the current selection (unknown ids skipped).
    fn batch_rows(&self) -> Vec<LibraryRow> {
        self.selected_ids
            .iter()
            .filter_map(|id| self.row_by_id(id))
            .collect()
    }

    /// Refresh the inspector snapshot fields from the selected row.
    ///
    /// `programmatic_echo` is true for selection/search-driven syncs: if a
    /// toggle field flips, the following widget refresh will emit a
    /// `toggled` echo carrying the new value, so record it as expected.
    /// Genuine-toggle handling passes false because the user already
    /// flipped the widget — the watch refresh sets the same value back
    /// and emits nothing.
    fn sync_inspector(&mut self, programmatic_echo: bool) {
        let snapshot = snapshot_for(self.selected_row().as_ref());
        if programmatic_echo {
            if snapshot.starred != self.inspector_starred {
                self.expected_star_echoes.push_back(snapshot.starred);
            }
            if snapshot.archived != self.inspector_archived {
                self.expected_archive_echoes.push_back(snapshot.archived);
            }
        }
        self.inspector_name = snapshot.name;
        self.inspector_path = snapshot.path;
        self.inspector_description = snapshot.description;
        self.inspector_starred = snapshot.starred;
        self.inspector_archived = snapshot.archived;
        self.star_label = snapshot.star_label;
        self.archive_label = snapshot.archive_label;
        self.inspector_version = snapshot.version;
        self.inspector_tags = snapshot.tags;
        self.inspector_meta = inspector_meta_text(&self.inspector_version);
        self.inspector_tags_line = if self.inspector_tags == "—" {
            String::new()
        } else {
            format!("Tags: {}", self.inspector_tags)
        };
        apply_avatar(&self.inspector_avatar, &self.inspector_name);
        // Drive the imperative icon+label toggles. Programmatic
        // set_active flips emit `toggled` exactly like the old
        // #[watch] path — the echo queues above already account for
        // them (push happens before this point on programmatic syncs).
        self.star_toggle.set_active(self.inspector_starred);
        self.star_text.set_text(&self.star_label);
        self.star_toggle
            .update_property(&[gtk4::accessible::Property::Label(self.star_label.as_str())]);
        self.archive_toggle.set_active(self.inspector_archived);
        self.archive_text.set_text(&self.archive_label);
        self.archive_toggle
            .update_property(&[gtk4::accessible::Property::Label(
                self.archive_label.as_str(),
            )]);
        // Preview body: recomputed from the same single source of
        // truth on EVERY sync (init construction, selection change,
        // search rebuild, Refresh) via `fetch_inspector_body`.
        self.inspector_body = fetch_inspector_body(&*self.source, self.selected_id.as_deref());
        self.inspector_markup = markdown_to_markup(&self.inspector_body);
        // References: same single-source recompute on every sync.
        let references = match &self.selected_id {
            Some(id) => self.source.references_for(id),
            None => Vec::new(),
        };
        self.inspector_references = references_text(&references);
        // Annotations: same single-source recompute + list refill.
        self.inspector_annotations = match &self.selected_id {
            Some(id) => self.source.annotations_for(id),
            None => Vec::new(),
        };
        let annotations = self.inspector_annotations.clone();
        fill_annotations(&self.annotations_list, &annotations, &self.input_sender);
    }

    fn refresh_rows(&mut self) {
        *self.rows.borrow_mut() = self.source.rows();
    }

    /// Rebuild the ListStore subset after a search change, restoring the
    /// selection to the same row when visible, else the first visible row.
    ///
    /// Uses one whole-range `splice` so the selection position survives
    /// whenever it still points inside the new subset (no transient
    /// INVALID selection, no inspector flicker).
    fn rebuild_store(&mut self) {
        let old_len = self.store.n_items();
        let display = {
            let rows = self.rows.borrow();
            let filtered = apply_library_filters(&rows, &self.query, &self.filter);
            if self.filter.group_by_category {
                grouped_rows(&filtered, &self.collapsed_categories.borrow())
            } else {
                filtered
            }
        };
        let items: Vec<gtk4::StringObject> = display
            .iter()
            .map(|row| gtk4::StringObject::new(&row.id))
            .collect();
        self.store.splice(0, old_len, &items);

        // Restore the multi-selection: previously selected skill ids
        // that are still visible, else the single restored row (the
        // pre-multi-selection behaviour). Headers are never restored.
        let mut desired_ids: Vec<String> = self
            .selected_ids
            .iter()
            .filter(|id| {
                display
                    .iter()
                    .any(|r| &r.id == *id && !r.id.starts_with(HEADER_ID_PREFIX))
            })
            .cloned()
            .collect();
        if desired_ids.is_empty()
            && let Some(pos) = restored_position(&display, self.selected_id.as_deref())
        {
            desired_ids.push(display[pos].id.clone());
        }
        self.selected_id = desired_ids.first().cloned();
        self.selected_ids = desired_ids.clone();
        self.filtered_rows = display;
        self.footer_text = format!("{} skills", self.visible_skill_count());

        self.selection.unselect_all();
        for id in &desired_ids {
            if let Some(pos) = self.filtered_rows.iter().position(|r| &r.id == id) {
                self.selection.select_item(pos as u32, false);
            }
        }
        self.sync_batch_text();
    }

    /// Re-bind one visible row in place (star/archived changed) without
    /// disturbing the selection.
    fn refresh_visible_row(&self, id: &str) {
        let visible = self.filtered_rows.iter().position(|r| r.id == id);
        if let Some(pos) = visible {
            let item = gtk4::StringObject::new(id);
            self.store.splice(pos as u32, 1, &[item]);
        }
    }

    fn set_starred(&mut self, starred: bool) {
        if self.expected_star_echoes.front() == Some(&starred) {
            self.expected_star_echoes.pop_front();
            self.sync_inspector(false);
            return;
        }
        let Some(id) = self.selected_id.clone() else {
            return;
        };
        let Some(row) = self.row_by_id(&id) else {
            return;
        };
        if row.starred == starred {
            // Echo from initial widget construction or a selection sync.
            self.sync_inspector(false);
            return;
        }
        // Durable when the injected source is Store-backed (production);
        // session-local only under the in-memory demo fake (tests/dev).
        self.source.set_starred(&id, starred);
        self.refresh_rows();
        self.refresh_visible_row(&id);
        self.sync_inspector(false);
    }

    fn set_archived(&mut self, archived: bool) {
        if self.expected_archive_echoes.front() == Some(&archived) {
            self.expected_archive_echoes.pop_front();
            self.sync_inspector(false);
            return;
        }
        let Some(id) = self.selected_id.clone() else {
            return;
        };
        let Some(row) = self.row_by_id(&id) else {
            return;
        };
        if row.archived == archived {
            self.sync_inspector(false);
            return;
        }
        // See `set_starred` re: durability of the injected source.
        self.source.set_archived(&id, archived);
        self.refresh_rows();
        self.refresh_visible_row(&id);
        self.sync_inspector(false);
    }

    /// Build and show the modal "Snap to Project" dialog. All widget
    /// state (captured bytes, chosen project, status) is local to the
    /// dialog closures — the Library model only lends its snap
    /// source, clipboard, project options, and parent window.
    /// Bring-to-project dialog: target project dropdown + Copy/Symlink
    /// mode pills for `self.deploy_skills`. All edits route through
    /// `Deploy*` messages; the confirm handler runs the deploys.
    fn open_deploy_dialog(&mut self, sender: &ComponentSender<Self>) {
        let options = self.source.project_options();
        if options.is_empty() {
            self.copy_status = "No project to deploy into.".to_string();
            let _ = sender.output(LibraryOutput::Toast(self.copy_status.clone()));
            return;
        }
        self.deploy_projects = options.clone();
        self.deploy_project_idx = 0;
        self.deploy_symlink = false;

        let parent = self
            .list_view
            .root()
            .and_then(|root| root.downcast::<gtk4::Window>().ok());

        let window = gtk4::Window::new();
        window.set_title(Some("Bring to project"));
        window.set_modal(true);
        window.set_default_size(480, 300);
        window.add_css_class("sm-dialog-window");
        if let Some(parent) = &parent {
            window.set_transient_for(Some(parent));
            window.set_destroy_with_parent(true);
        }

        let content = gtk4::Box::new(gtk4::Orientation::Vertical, 12);
        content.add_css_class("sm-dialog-surface");

        let heading = gtk4::Label::new(Some("Bring to project"));
        heading.set_xalign(0.0);
        heading.add_css_class("title-2");
        content.append(&heading);

        let skills_caption = if self.deploy_skills.len() == 1 {
            self.row_by_id(&self.deploy_skills[0])
                .map(|row| row.name)
                .unwrap_or_else(|| self.deploy_skills[0].clone())
        } else {
            format!("{} skills selected", self.deploy_skills.len())
        };
        let skills_label = gtk4::Label::new(Some(&skills_caption));
        skills_label.set_xalign(0.0);
        skills_label.add_css_class("sm-page-subtitle");
        content.append(&skills_label);

        let project_caption = gtk4::Label::new(Some("Project"));
        project_caption.set_xalign(0.0);
        project_caption.add_css_class("sm-field-label");
        content.append(&project_caption);

        let labels: Vec<String> = options.iter().map(|(_, name, _)| name.clone()).collect();
        let label_refs: Vec<&str> = labels.iter().map(|s| s.as_str()).collect();
        let string_list = gtk4::StringList::new(&label_refs);
        let dropdown = gtk4::DropDown::builder()
            .model(&string_list)
            .selected(0)
            .build();
        dropdown.update_property(&[gtk4::accessible::Property::Label("Deploy target project")]);
        dropdown.set_tooltip_text(Some("Project to deploy into"));
        {
            let dropdown_sender = sender.input_sender().clone();
            dropdown.connect_notify(Some("selected"), move |dropdown, _param| {
                dropdown_sender.emit(LibraryMsg::DeployProjectChanged(dropdown.selected()));
            });
        }
        content.append(&dropdown);

        let pills_box = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
        let copy_pill = gtk4::ToggleButton::new();
        copy_pill.set_label("Copy");
        copy_pill.add_css_class("sm-format-button");
        copy_pill.add_css_class("sm-pill-selected");
        copy_pill.set_active(true);
        copy_pill.set_tooltip_text(Some("Deploy as a copy"));
        {
            let copy_sender = sender.input_sender().clone();
            copy_pill.connect_toggled(move |btn| {
                if btn.is_active() {
                    btn.add_css_class("sm-pill-selected");
                    copy_sender.emit(LibraryMsg::DeployModeChanged(false));
                } else {
                    btn.remove_css_class("sm-pill-selected");
                }
            });
        }
        let symlink_pill = gtk4::ToggleButton::new();
        symlink_pill.set_label("Symlink");
        symlink_pill.add_css_class("sm-format-button");
        symlink_pill.set_group(Some(&copy_pill));
        symlink_pill.set_tooltip_text(Some("Deploy as a symlink to the source"));
        {
            let symlink_sender = sender.input_sender().clone();
            symlink_pill.connect_toggled(move |btn| {
                if btn.is_active() {
                    btn.add_css_class("sm-pill-selected");
                    symlink_sender.emit(LibraryMsg::DeployModeChanged(true));
                } else {
                    btn.remove_css_class("sm-pill-selected");
                }
            });
        }
        pills_box.append(&copy_pill);
        pills_box.append(&symlink_pill);
        content.append(&pills_box);

        let mode_caption = gtk4::Label::new(Some(
            "Mode: copy files or symlink them into the project. Deploy applies the choice.",
        ));
        mode_caption.set_xalign(0.0);
        mode_caption.set_wrap(true);
        mode_caption.add_css_class("caption");
        mode_caption.add_css_class("sm-page-subtitle");
        content.append(&mode_caption);

        let cancel_button = gtk4::Button::new();
        cancel_button.set_label("Cancel");
        cancel_button.add_css_class("sm-outline");
        cancel_button.set_hexpand(true);
        {
            let cancel_sender = sender.input_sender().clone();
            cancel_button.connect_clicked(move |_| {
                cancel_sender.emit(LibraryMsg::DeployCancelClicked);
            });
        }
        let deploy_button = gtk4::Button::new();
        deploy_button.set_label("Deploy");
        deploy_button.add_css_class("suggested-action");
        deploy_button.set_hexpand(true);
        {
            let deploy_sender = sender.input_sender().clone();
            deploy_button.connect_clicked(move |_| {
                deploy_sender.emit(LibraryMsg::DeployConfirmClicked);
            });
        }
        let action_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
        action_row.set_margin_top(6);
        action_row.append(&cancel_button);
        action_row.append(&deploy_button);
        content.append(&action_row);

        window.set_child(Some(&content));
        // WM close must behave like Cancel (clear the stored window
        // and pending skills); otherwise a stale closed window stays
        // in the slot. Returning false lets GTK complete the close.
        {
            let close_sender = sender.input_sender().clone();
            window.connect_close_request(move |_| {
                close_sender.emit(LibraryMsg::DeployCancelClicked);
                gtk4::glib::Propagation::Proceed
            });
        }
        self.deploy_window = Some(window.clone());
        window.present();
    }

    fn open_snap_dialog(&mut self, sender: &ComponentSender<Self>) {
        // Single instance (design modal): reopening while open just
        // presents the existing dialog instead of stacking a new one.
        if let Some(window) = &self.snap_window {
            window.present();
            return;
        }
        let output_sender = sender.output_sender().clone();
        fn set_status(label: &gtk4::Label, text: &str) {
            label.set_text(text);
            label.set_visible(!text.is_empty());
        }

        let parent = self
            .search_entry
            .root()
            .and_then(|root| root.downcast::<gtk4::Window>().ok());

        let window = gtk4::Window::new();
        window.set_title(Some("Snap to Project"));
        window.set_modal(true);
        window.set_default_size(900, 680);
        window.add_css_class("sm-dialog-window");
        if let Some(parent) = &parent {
            window.set_transient_for(Some(parent));
            window.set_destroy_with_parent(true);
        }

        let content = gtk4::Box::new(gtk4::Orientation::Vertical, 12);
        content.add_css_class("sm-dialog-surface");

        let heading = gtk4::Label::new(Some("Snap to Project"));
        heading.set_xalign(0.0);
        heading.add_css_class("title-2");
        content.append(&heading);

        let placeholder = gtk4::Label::new(Some("No capture yet"));
        placeholder.set_halign(gtk4::Align::Center);
        placeholder.set_valign(gtk4::Align::Center);
        placeholder.set_vexpand(true);
        placeholder.add_css_class("sm-page-subtitle");

        let picture = gtk4::Picture::new();
        picture.set_visible(false);
        picture.set_content_fit(gtk4::ContentFit::Contain);
        picture.set_hexpand(true);
        picture.set_vexpand(true);

        // Framed preview surface: placeholder until a capture lands,
        // then the picture + redaction drawing layer.
        let preview = gtk4::Overlay::new();
        preview.add_css_class("sm-placeholder-card");
        preview.set_hexpand(true);
        preview.set_vexpand(true);
        preview.set_size_request(-1, 240);
        preview.set_child(Some(&placeholder));

        // Shared edit state (see SnapEditState): current bytes/dims
        // + fractional redaction rects, read by every closure below.
        let edit_state: Rc<RefCell<SnapEditState>> = Rc::new(RefCell::new(SnapEditState {
            bytes: None,
            width: 0,
            height: 0,
            rects: Vec::new(),
            drag: None,
            drag_start_frac: None,
            drag_start_widget: None,
            rgba: None,
            picked: None,
            swatch_provider: None,
        }));

        // Status line (created early: shared by the capture / crop /
        // redact / inspector closures below).
        let status = gtk4::Label::new(None);
        status.set_xalign(0.0);
        status.set_wrap(true);
        status.set_selectable(true);
        status.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        status.set_visible(false);
        content.append(&status);

        // --- Image inspector widgets + shared closures ---
        // The swatch background is set per pick through a runtime
        // CssProvider with an rgb() string built here — a runtime
        // inline-style mechanism, distinct from theme.rs's static
        // stylesheet (whose no-hex invariant covers `css()` only).
        let swatch = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
        swatch.add_css_class("sm-picked-swatch");
        swatch.set_size_request(28, 28);
        swatch.set_valign(gtk4::Align::Center);
        swatch.set_tooltip_text(Some("Picked colour"));
        let picked_label = gtk4::Label::new(Some("No colour picked"));
        picked_label.set_xalign(0.0);
        picked_label.set_hexpand(true);
        picked_label.add_css_class("caption");
        picked_label.add_css_class("sm-page-subtitle");
        let isolate_button = gtk4::ToggleButton::new();
        isolate_button.set_label("Isolate colour");
        isolate_button.set_sensitive(false);
        isolate_button.set_tooltip_text(Some(
            "Preview only: keep colours near the picked one, grey out the rest",
        ));
        isolate_button.add_css_class("sm-outline");

        let refresh_isolate_preview: Rc<dyn Fn()> = {
            let state = Rc::clone(&edit_state);
            let picture = picture.clone();
            let status = status.clone();
            let isolate_button = isolate_button.clone();
            Rc::new(move || {
                let (bytes, picked) = {
                    let s = state.borrow();
                    (s.bytes.clone(), s.picked)
                };
                let Some(bytes) = bytes else {
                    return;
                };
                if !isolate_button.is_active() {
                    if let Err(error) = refresh_picture(&picture, &bytes) {
                        set_status(&status, &error);
                    }
                    return;
                }
                let Some(target) = picked else {
                    return;
                };
                match crate::library_model::isolate_color(&bytes, target, 48) {
                    Ok(preview) => {
                        if let Err(error) = refresh_picture(&picture, &preview) {
                            set_status(&status, &error);
                        }
                    }
                    Err(error) => set_status(&status, &error),
                }
            })
        };

        let preview_only_label =
            gtk4::Label::new(Some("Preview only — Save uses the un-isolated image."));
        preview_only_label.set_xalign(0.0);
        preview_only_label.set_visible(false);
        preview_only_label.add_css_class("caption");
        preview_only_label.add_css_class("sm-page-subtitle");

        {
            let state = Rc::clone(&edit_state);
            let status = status.clone();
            let isolate_button = isolate_button.clone();
            let caption = preview_only_label.clone();
            let refresh_isolate_preview = Rc::clone(&refresh_isolate_preview);
            isolate_button.connect_toggled(move |btn| {
                if btn.is_active() && state.borrow().picked.is_none() {
                    set_status(&status, "Pick a colour on the preview first.");
                    btn.set_active(false);
                    return;
                }
                caption.set_visible(btn.is_active());
                refresh_isolate_preview();
            });
        }

        let reset_inspector: Rc<dyn Fn()> = {
            let state = Rc::clone(&edit_state);
            let picked_label = picked_label.clone();
            let isolate_button = isolate_button.clone();
            Rc::new(move || {
                {
                    let mut s = state.borrow_mut();
                    s.picked = None;
                    if let Some(provider) = s.swatch_provider.take()
                        && let Some(display) = gtk4::gdk::Display::default()
                    {
                        gtk4::style_context_remove_provider_for_display(&display, &provider);
                    }
                }
                picked_label.set_text("No colour picked");
                // Fires the toggled handler (inactive branch hides
                // the caption and refreshes the true buffer).
                isolate_button.set_active(false);
            })
        };

        let apply_pick: Rc<dyn Fn((f64, f64))> = {
            let state = Rc::clone(&edit_state);
            let picked_label = picked_label.clone();
            let isolate_button = isolate_button.clone();
            let refresh_isolate_preview = Rc::clone(&refresh_isolate_preview);
            Rc::new(move |frac: (f64, f64)| {
                let (img_w, img_h) = {
                    let s = state.borrow();
                    (s.width, s.height)
                };
                if img_w <= 0 || img_h <= 0 {
                    return;
                }
                let (px, py, _, _) = crate::library_model::fraction_rect_to_px(
                    (frac.0, frac.1, 0.0, 0.0),
                    img_w,
                    img_h,
                );
                let x = px.clamp(0, img_w - 1) as u32;
                let y = py.clamp(0, img_h - 1) as u32;
                let colour = {
                    let s = state.borrow();
                    s.rgba
                        .as_ref()
                        .and_then(|img| img.get_pixel_checked(x, y).map(|p| p.0))
                };
                let Some([r, g, b, _alpha]) = colour else {
                    return;
                };
                {
                    let mut s = state.borrow_mut();
                    s.picked = Some((r, g, b));
                    if let Some(old) = s.swatch_provider.take()
                        && let Some(display) = gtk4::gdk::Display::default()
                    {
                        gtk4::style_context_remove_provider_for_display(&display, &old);
                    }
                    let provider = gtk4::CssProvider::new();
                    provider.load_from_string(&format!(
                        ".sm-picked-swatch {{ background-color: rgb({r}, {g}, {b}); }}"
                    ));
                    if let Some(display) = gtk4::gdk::Display::default() {
                        gtk4::style_context_add_provider_for_display(
                            &display,
                            &provider,
                            gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
                        );
                    }
                    s.swatch_provider = Some(provider);
                }
                picked_label.set_text(&format!("#{r:02X}{g:02X}{b:02X} · RGB({r}, {g}, {b})"));
                if isolate_button.is_active() {
                    refresh_isolate_preview();
                }
            })
        };

        let inspector_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
        inspector_row.append(&swatch);
        inspector_row.append(&picked_label);
        inspector_row.append(&isolate_button);
        content.append(&inspector_row);
        content.append(&preview_only_label);

        // Redaction drawing layer over the picture.
        let draw_area = gtk4::DrawingArea::new();
        draw_area.set_hexpand(true);
        draw_area.set_vexpand(true);
        {
            let state = Rc::clone(&edit_state);
            draw_area.set_draw_func(move |_area, cr, width, height| {
                let state = state.borrow();
                if state.width <= 0 || state.height <= 0 {
                    return;
                }
                let (fx, fy, fw, fh) =
                    fit_rect(width as f64, height as f64, state.width, state.height);
                if fw <= 0.0 || fh <= 0.0 {
                    return;
                }
                let mut all: Vec<(f64, f64, f64, f64)> = state.rects.clone();
                if let Some(drag) = state.drag {
                    all.push(drag);
                }
                for (rx, ry, rw, rh) in all {
                    cr.rectangle(fx + rx * fw, fy + ry * fh, rw * fw, rh * fh);
                    cr.set_source_rgba(0.0, 0.0, 0.0, 0.35);
                    let _ = cr.fill_preserve();
                    cr.set_source_rgba(1.0, 0.25, 0.25, 0.95);
                    cr.set_line_width(2.0);
                    let _ = cr.stroke();
                }
            });
        }
        {
            let state = Rc::clone(&edit_state);
            let area_for_gesture = draw_area.clone();
            let gesture = gtk4::GestureDrag::new();
            {
                let state = Rc::clone(&state);
                let area = area_for_gesture.clone();
                gesture.connect_drag_begin(move |_gesture, start_x, start_y| {
                    let (img_w, img_h) = {
                        let s = state.borrow();
                        (s.width, s.height)
                    };
                    if img_w <= 0 || img_h <= 0 {
                        return; // nothing captured yet — no marks/picks
                    }
                    let frac = widget_point_to_fraction(
                        start_x,
                        start_y,
                        area.width() as f64,
                        area.height() as f64,
                        img_w,
                        img_h,
                    );
                    let mut s = state.borrow_mut();
                    s.drag_start_frac = Some(frac);
                    s.drag_start_widget = Some((start_x, start_y));
                    s.drag = Some((frac.0, frac.1, 0.0, 0.0));
                    area.queue_draw();
                });
            }
            {
                let state = Rc::clone(&state);
                let area = area_for_gesture.clone();
                gesture.connect_drag_update(move |_gesture, offset_x, offset_y| {
                    let mut s = state.borrow_mut();
                    let (Some(start_frac), Some((start_wx, start_wy))) =
                        (s.drag_start_frac, s.drag_start_widget)
                    else {
                        return;
                    };
                    let frac = widget_point_to_fraction(
                        start_wx + offset_x,
                        start_wy + offset_y,
                        area.width() as f64,
                        area.height() as f64,
                        s.width,
                        s.height,
                    );
                    s.drag = Some(fraction_rect_between(start_frac, frac));
                    drop(s);
                    area.queue_draw();
                });
            }
            {
                let state = Rc::clone(&state);
                let area = area_for_gesture;
                let apply_pick = Rc::clone(&apply_pick);
                gesture.connect_drag_end(move |_gesture, _offset_x, _offset_y| {
                    let (pushed, pick_at) = {
                        let mut s = state.borrow_mut();
                        let start = s.drag_start_frac;
                        let small_drag = s
                            .drag
                            .is_some_and(|rect| rect.2 <= 0.004 || rect.3 <= 0.004);
                        let mut pushed = false;
                        if let Some(rect) = s.drag.take()
                            && rect.2 > 0.004
                            && rect.3 > 0.004
                        {
                            s.rects.push(rect);
                            pushed = true;
                        }
                        s.drag_start_frac = None;
                        s.drag_start_widget = None;
                        // A press+release without a real drag is a click:
                        // pick the colour under the start point.
                        let pick_at = if !pushed && small_drag { start } else { None };
                        (pushed, pick_at)
                    };
                    let _ = pushed;
                    if let Some(frac) = pick_at {
                        apply_pick(frac);
                    }
                    area.queue_draw();
                });
            }
            draw_area.add_controller(gesture);
        }

        let overlay = gtk4::Overlay::new();
        overlay.set_child(Some(&picture));
        overlay.add_overlay(&draw_area);
        overlay.set_visible(false);
        overlay.set_hexpand(true);
        overlay.set_vexpand(true);
        preview.add_overlay(&overlay);
        content.append(&preview);

        // Crop spinboxes (X/Y/Width/Height px, full-frame on capture).
        fn crop_spin(accessible: &str, tooltip: &str) -> gtk4::SpinButton {
            let adjustment = gtk4::Adjustment::new(0.0, 0.0, 100_000.0, 1.0, 10.0, 0.0);
            let spin = gtk4::SpinButton::new(Some(&adjustment), 1.0, 0);
            spin.set_width_chars(5);
            spin.set_tooltip_text(Some(tooltip));
            spin.update_property(&[gtk4::accessible::Property::Label(accessible)]);
            spin
        }
        let crop_x = crop_spin("Crop x", "Crop left edge in pixels");
        let crop_y = crop_spin("Crop y", "Crop top edge in pixels");
        let crop_w = crop_spin("Crop width", "Crop width in pixels");
        let crop_h = crop_spin("Crop height", "Crop height in pixels");
        let crop_button = gtk4::Button::new();
        crop_button.set_label("Apply crop");
        crop_button.add_css_class("sm-outline");
        crop_button.set_sensitive(false);
        crop_button.set_tooltip_text(Some("Crop the capture to the entered region"));
        let redact_button = gtk4::Button::new();
        redact_button.set_label("Redact marks");
        redact_button.add_css_class("sm-outline");
        redact_button.set_sensitive(false);
        redact_button.set_tooltip_text(Some("Fill every drawn rectangle with black"));
        let clear_marks_button = gtk4::Button::new();
        clear_marks_button.set_label("Clear marks");
        clear_marks_button.add_css_class("sm-outline");
        clear_marks_button.set_sensitive(false);
        clear_marks_button.set_tooltip_text(Some("Remove all drawn rectangles"));

        let crop_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
        for (caption, spin) in [
            ("X", &crop_x),
            ("Y", &crop_y),
            ("Width", &crop_w),
            ("Height", &crop_h),
        ] {
            let caption_label = gtk4::Label::new(Some(caption));
            caption_label.add_css_class("caption");
            caption_label.add_css_class("sm-page-subtitle");
            crop_row.append(&caption_label);
            crop_row.append(spin);
        }
        crop_row.append(&crop_button);
        content.append(&crop_row);

        let redact_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
        redact_row.append(&redact_button);
        redact_row.append(&clear_marks_button);
        content.append(&redact_row);

        let save_button = gtk4::Button::new();
        save_button.set_label("Save & copy image");
        save_button.set_sensitive(false);
        save_button.set_tooltip_text(Some("Save the capture into the project and copy it"));

        /// Refresh the picture from the current edit-state bytes.
        fn refresh_picture(picture: &gtk4::Picture, bytes: &[u8]) -> Result<(), String> {
            let texture = gtk4::gdk::Texture::from_bytes(&gtk4::glib::Bytes::from(bytes))
                .map_err(|e| format!("Could not display capture: {e}"))?;
            picture.set_paintable(Some(&texture));
            Ok(())
        }

        let capture_button = gtk4::Button::new();
        capture_button.set_label("Capture screen");
        capture_button.add_css_class("sm-outline");
        capture_button.set_tooltip_text(Some("Capture the full screen as a PNG"));
        let region_button = gtk4::Button::new();
        region_button.set_label("Capture region…");
        region_button.add_css_class("sm-outline");
        region_button.set_tooltip_text(Some("Capture a selected region of the screen"));
        {
            // Shared post-capture pipeline for full-screen and region
            // captures: preview + crop/redact/inspector enablement.
            let apply_result: Rc<dyn Fn(Result<Vec<u8>, String>)> = {
                let picture = picture.clone();
                let placeholder = placeholder.clone();
                let overlay = overlay.clone();
                let status = status.clone();
                let save_button = save_button.clone();
                let crop_button = crop_button.clone();
                let redact_button = redact_button.clone();
                let clear_marks_button = clear_marks_button.clone();
                let isolate_button = isolate_button.clone();
                let crop_x = crop_x.clone();
                let crop_y = crop_y.clone();
                let crop_w = crop_w.clone();
                let crop_h = crop_h.clone();
                let draw_area = draw_area.clone();
                let state = Rc::clone(&edit_state);
                let reset_inspector = Rc::clone(&reset_inspector);
                let output_sender = output_sender.clone();
                Rc::new(move |result: Result<Vec<u8>, String>| match result {
                    Ok(bytes) => {
                        match gtk4::gdk::Texture::from_bytes(&gtk4::glib::Bytes::from(&bytes[..])) {
                            Ok(texture) => {
                                let (tw, th) = (texture.width(), texture.height());
                                picture.set_paintable(Some(&texture));
                                picture.set_visible(true);
                                overlay.set_visible(true);
                                placeholder.set_visible(false);
                                save_button.set_sensitive(true);
                                crop_button.set_sensitive(true);
                                redact_button.set_sensitive(true);
                                clear_marks_button.set_sensitive(true);
                                isolate_button.set_sensitive(true);
                                crop_x.set_value(0.0);
                                crop_y.set_value(0.0);
                                crop_w.set_value(tw as f64);
                                crop_h.set_value(th as f64);
                                {
                                    let mut s = state.borrow_mut();
                                    s.rgba = decode_rgba(&bytes);
                                    s.bytes = Some(bytes);
                                    s.width = tw;
                                    s.height = th;
                                    s.rects.clear();
                                    s.drag = None;
                                    s.drag_start_frac = None;
                                    s.drag_start_widget = None;
                                }
                                reset_inspector();
                                draw_area.queue_draw();
                                set_status(&status, "Capture ready.");
                            }
                            Err(error) => {
                                let text = format!("Could not display capture: {error}");
                                set_status(&status, &text);
                                output_sender.emit(LibraryOutput::Toast(text));
                            }
                        }
                    }
                    Err(error) => {
                        set_status(&status, &error);
                        output_sender.emit(LibraryOutput::Toast(error));
                    }
                })
            };
            {
                let snap = Arc::clone(&self.snap);
                let apply_result = Rc::clone(&apply_result);
                capture_button.connect_clicked(move |_| {
                    apply_result(snap.capture_png());
                });
            }
            {
                let snap = Arc::clone(&self.snap);
                region_button.connect_clicked(move |_| {
                    apply_result(snap.capture_region_png());
                });
            }
        }

        // Apply crop: replaces the current buffer, resets marks.
        {
            let picture = picture.clone();
            let status = status.clone();
            let crop_x = crop_x.clone();
            let crop_y = crop_y.clone();
            let crop_w = crop_w.clone();
            let crop_h = crop_h.clone();
            let draw_area = draw_area.clone();
            let state = Rc::clone(&edit_state);
            let reset_inspector = Rc::clone(&reset_inspector);
            crop_button.connect_clicked(move |_| {
                let (bytes, img_w, img_h) = {
                    let s = state.borrow();
                    (s.bytes.clone(), s.width, s.height)
                };
                let Some(bytes) = bytes else {
                    set_status(&status, "No capture yet — capture the screen first.");
                    return;
                };
                let requested = (
                    crop_x.value() as i32,
                    crop_y.value() as i32,
                    crop_w.value() as i32,
                    crop_h.value() as i32,
                );
                let clamped = crate::library_model::clamp_crop(
                    img_w,
                    img_h,
                    requested.0,
                    requested.1,
                    requested.2,
                    requested.3,
                );
                match crate::library_model::crop_image(&bytes, requested) {
                    Ok(new_bytes) => {
                        if let Err(error) = refresh_picture(&picture, &new_bytes) {
                            set_status(&status, &error);
                            return;
                        }
                        let decoded = decode_rgba(&new_bytes);
                        {
                            let mut s = state.borrow_mut();
                            s.rgba = decoded;
                            s.bytes = Some(new_bytes);
                            s.width = clamped.2;
                            s.height = clamped.3;
                            s.rects.clear();
                            s.drag = None;
                            s.drag_start_frac = None;
                            s.drag_start_widget = None;
                        }
                        reset_inspector();
                        crop_x.set_value(0.0);
                        crop_y.set_value(0.0);
                        crop_w.set_value(clamped.2 as f64);
                        crop_h.set_value(clamped.3 as f64);
                        draw_area.queue_draw();
                        set_status(&status, &format!("Cropped to {}×{}.", clamped.2, clamped.3));
                    }
                    Err(error) => set_status(&status, &error),
                }
            });
        }

        // Redact: black-fill every drawn rect in the current buffer.
        {
            let picture = picture.clone();
            let status = status.clone();
            let draw_area = draw_area.clone();
            let state = Rc::clone(&edit_state);
            let reset_inspector = Rc::clone(&reset_inspector);
            redact_button.connect_clicked(move |_| {
                let (bytes, rects_px) = {
                    let s = state.borrow();
                    let px: Vec<(i32, i32, i32, i32)> = s
                        .rects
                        .iter()
                        .map(|r| crate::library_model::fraction_rect_to_px(*r, s.width, s.height))
                        .collect();
                    (s.bytes.clone(), px)
                };
                let Some(bytes) = bytes else {
                    set_status(&status, "No capture yet — capture the screen first.");
                    return;
                };
                if rects_px.is_empty() {
                    set_status(&status, "Draw a rectangle on the image first.");
                    return;
                }
                match crate::library_model::apply_redactions(&bytes, &rects_px) {
                    Ok(new_bytes) => {
                        if let Err(error) = refresh_picture(&picture, &new_bytes) {
                            set_status(&status, &error);
                            return;
                        }
                        let decoded = decode_rgba(&new_bytes);
                        {
                            let mut s = state.borrow_mut();
                            s.rgba = decoded;
                            s.bytes = Some(new_bytes);
                            s.rects.clear();
                            s.drag = None;
                        }
                        reset_inspector();
                        draw_area.queue_draw();
                        set_status(&status, "Redactions applied.");
                    }
                    Err(error) => set_status(&status, &error),
                }
            });
        }

        // Clear marks: drop drawn rects (image untouched).
        {
            let status = status.clone();
            let draw_area = draw_area.clone();
            let state = Rc::clone(&edit_state);
            clear_marks_button.connect_clicked(move |_| {
                {
                    let mut s = state.borrow_mut();
                    s.rects.clear();
                    s.drag = None;
                    s.drag_start_frac = None;
                    s.drag_start_widget = None;
                }
                draw_area.queue_draw();
                set_status(&status, "Marks cleared.");
            });
        }

        // Project dropdown (id, name, path triples from the source).
        let options = self.source.project_options();
        let dropdown = {
            let labels: Vec<String> = options.iter().map(|(_, name, _)| name.clone()).collect();
            let label_refs: Vec<&str> = labels.iter().map(|s| s.as_str()).collect();
            let string_list = gtk4::StringList::new(&label_refs);
            let dropdown = gtk4::DropDown::builder()
                .model(&string_list)
                .selected(0)
                .build();
            dropdown.update_property(&[gtk4::accessible::Property::Label("Snap project")]);
            dropdown.set_tooltip_text(Some("Project to save the snap into"));
            dropdown
        };

        {
            let state = Rc::clone(&edit_state);
            let clipboard = Arc::clone(&self.clipboard);
            let dropdown = dropdown.clone();
            let status = status.clone();
            let options = options.clone();
            let output_sender = output_sender.clone();
            save_button.connect_clicked(move |_| {
                let Some(bytes) = state.borrow().bytes.clone() else {
                    set_status(&status, "No capture yet — capture the screen first.");
                    return;
                };
                let Some((_, _, path)) = options.get(dropdown.selected() as usize).cloned() else {
                    set_status(&status, "No project selected to save into.");
                    return;
                };
                let unix_secs = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                let text = match write_snap(std::path::Path::new(&path), &bytes, unix_secs) {
                    Ok(written) => snap_save_status(&written, clipboard.set_image_png(&bytes)),
                    Err(error) => error.to_string(),
                };
                set_status(&status, &text);
                output_sender.emit(LibraryOutput::Toast(text));
            });
        }

        let paste_button = gtk4::Button::new();
        paste_button.set_label("Paste into focused window");
        paste_button.add_css_class("sm-outline");
        paste_button.set_tooltip_text(Some("Paste the clipboard into the focused window"));
        {
            let snap = Arc::clone(&self.snap);
            let status = status.clone();
            let output_sender = output_sender.clone();
            paste_button.connect_clicked(move |_| {
                let text = match snap.paste() {
                    Ok(()) => "Paste sent to the focused window.".to_string(),
                    Err(error) => error,
                };
                set_status(&status, &text);
                output_sender.emit(LibraryOutput::Toast(text));
            });
        }

        let close_button = gtk4::Button::new();
        close_button.set_label("Close");
        close_button.add_css_class("sm-outline");
        {
            let window = window.clone();
            close_button.connect_clicked(move |_| window.close());
        }

        let capture_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
        capture_row.append(&capture_button);
        capture_row.append(&region_button);
        capture_row.append(&paste_button);
        content.append(&capture_row);

        let project_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
        let project_caption = gtk4::Label::new(Some("Project"));
        project_caption.add_css_class("caption");
        project_caption.add_css_class("sm-page-subtitle");
        project_row.append(&project_caption);
        project_row.append(&dropdown);
        content.append(&project_row);

        let action_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
        save_button.set_hexpand(true);
        close_button.set_size_request(96, -1);
        action_row.append(&save_button);
        action_row.append(&close_button);
        content.append(&action_row);

        let hint = gtk4::Label::new(Some(
            "Redactions are applied to the saved image. Isolate is preview-only.",
        ));
        hint.set_xalign(0.0);
        hint.set_wrap(true);
        hint.add_css_class("caption");
        hint.add_css_class("sm-page-subtitle");
        content.append(&hint);

        window.set_child(Some(&content));
        // Any close path (Close button, WM close) clears the slot so
        // the next open builds a fresh dialog with fresh edit state.
        {
            let closed_sender = sender.input_sender().clone();
            window.connect_close_request(move |_| {
                closed_sender.emit(LibraryMsg::SnapClosed);
                gtk4::glib::Propagation::Proceed
            });
        }
        self.snap_window = Some(window.clone());
        window.present();
    }
}

/// (Re)fill the inspector annotations list: wrapped text + a
/// labelled Remove button per row (display index carried in the
/// message; removal re-syncs the inspector afterwards).
fn fill_annotations(list: &gtk4::ListBox, texts: &[String], sender: &relm4::Sender<LibraryMsg>) {
    while let Some(child) = list.first_child() {
        list.remove(&child);
    }
    for (index, text) in texts.iter().enumerate() {
        let content = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
        content.set_margin_start(4);
        content.set_margin_end(4);
        content.set_margin_top(4);
        content.set_margin_bottom(4);

        let label = gtk4::Label::new(Some(text));
        label.set_xalign(0.0);
        label.set_hexpand(true);
        label.set_wrap(true);
        content.append(&label);

        let remove_button = gtk4::Button::new();
        remove_button.set_label("Remove");
        remove_button.add_css_class("sm-link-destructive");
        remove_button.set_valign(gtk4::Align::Center);
        let accessible = format!(
            "Remove annotation: {}",
            text.chars().take(40).collect::<String>()
        );
        remove_button.set_tooltip_text(Some(&accessible));
        remove_button.update_property(&[gtk4::accessible::Property::Label(&accessible)]);
        let remove_sender = sender.clone();
        remove_button.connect_clicked(move |_| {
            remove_sender.emit(LibraryMsg::RemoveAnnotation(index));
        });
        content.append(&remove_button);

        let row = gtk4::ListBoxRow::new();
        row.set_child(Some(&content));
        list.append(&row);
    }
}

/// Which inspector toggle a [`labelled_toggle`] click belongs to.
#[derive(Clone, Copy)]
enum ToggleKind {
    Star,
    Archive,
}

/// Build an icon+label toggle row (child box: decorative icon +
/// watched-equivalent text label). Returns the button and its label
/// so `sync_inspector` can drive both imperatively. Checkbox
/// accessible role (persistent state switch, as before).
fn labelled_toggle(
    icon_name: &str,
    label: &str,
    tooltip: &str,
    kind: ToggleKind,
    sender: &relm4::Sender<LibraryMsg>,
) -> (gtk4::ToggleButton, gtk4::Label) {
    let button = gtk4::ToggleButton::new();
    let content = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    let image = gtk4::Image::from_icon_name(icon_name);
    image.set_valign(gtk4::Align::Center);
    image.set_accessible_role(gtk4::AccessibleRole::Presentation);
    let text = gtk4::Label::new(Some(label));
    text.set_xalign(0.0);
    text.set_hexpand(true);
    content.append(&image);
    content.append(&text);
    button.set_child(Some(&content));
    button.set_tooltip_text(Some(tooltip));
    button.set_accessible_role(gtk4::AccessibleRole::Checkbox);
    button.update_property(&[gtk4::accessible::Property::Label(label)]);
    let toggle_sender = sender.clone();
    button.connect_toggled(move |btn| {
        toggle_sender.emit(match kind {
            ToggleKind::Star => LibraryMsg::StarToggled(btn.is_active()),
            ToggleKind::Archive => LibraryMsg::ArchiveToggled(btn.is_active()),
        });
    });
    (button, text)
}

/// Build the virtualised list: factory rows (star indicator + name +
/// ellipsised detail), single-selection model and the initial store.
/// Adapted from the removed 04a spike (`spike_list.rs`), which proved
/// this path against the 24.04 headers.
/// Enforce collapsed state from the toplevel window allocation
/// (< 1000px collapses). `allocation()` is deprecated since GTK
/// 4.12 but remains the only binding-level read of the actual
/// allocated size (width() returns the requested minimum) — hence
/// the targeted allow.
fn build_list_view(
    rows: Rc<RefCell<Vec<LibraryRow>>>,
    collapsed: Rc<RefCell<HashSet<String>>>,
    compact: Rc<Cell<bool>>,
    display: &[LibraryRow],
) -> (gtk4::ListView, gtk4::MultiSelection, gtk4::gio::ListStore) {
    let store = gtk4::gio::ListStore::new::<gtk4::StringObject>();
    for row in display {
        store.append(&gtk4::StringObject::new(&row.id));
    }

    let factory = gtk4::SignalListItemFactory::new();

    factory.connect_setup(|_factory, item| {
        let list_item = item
            .downcast_ref::<gtk4::ListItem>()
            .expect("factory item is a GtkListItem");

        let row_box = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
        row_box.add_css_class("sk-row");
        row_box.set_margin_start(12);
        row_box.set_margin_end(12);
        row_box.set_margin_top(10);
        row_box.set_margin_bottom(10);

        let star = gtk4::Image::from_icon_name("starred-symbolic");
        star.set_visible(false);
        star.add_css_class("sm-row-star");
        star.set_valign(gtk4::Align::Center);
        // Decorative only: the row name/details carry the meaning.
        star.set_accessible_role(gtk4::AccessibleRole::Presentation);

        // Leading avatar tile (initials; retinted on every bind so
        // recycled rows follow the row's name).
        let tile = gtk4::Label::new(None);
        tile.add_css_class("sm-avatar");
        tile.set_valign(gtk4::Align::Center);
        tile.set_halign(gtk4::Align::Center);
        tile.set_size_request(36, 36);
        tile.set_accessible_role(gtk4::AccessibleRole::Presentation);

        let text_box = gtk4::Box::new(gtk4::Orientation::Vertical, 2);
        text_box.set_hexpand(true);

        let name_label = gtk4::Label::new(None);
        name_label.set_xalign(0.0);
        name_label.set_hexpand(true);
        name_label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        name_label.add_css_class("sm-skill-name");

        let detail_label = gtk4::Label::new(None);
        detail_label.set_xalign(0.0);
        detail_label.set_hexpand(true);
        detail_label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        detail_label.add_css_class("sm-skill-detail");

        text_box.append(&name_label);
        text_box.append(&detail_label);
        // Collapse chevron (headers only; hidden on skill binds).
        let chevron = gtk4::Image::from_icon_name("pan-down-symbolic");
        chevron.set_visible(false);
        chevron.set_valign(gtk4::Align::Center);
        chevron.set_accessible_role(gtk4::AccessibleRole::Presentation);
        row_box.append(&chevron);
        row_box.append(&tile);
        row_box.append(&text_box);
        row_box.append(&star);

        list_item.set_child(Some(&row_box));
    });

    factory.connect_bind(move |_factory, item| {
        let list_item = item
            .downcast_ref::<gtk4::ListItem>()
            .expect("factory item is a GtkListItem");
        let Some(object) = list_item.item() else {
            return;
        };
        let Some(id_object) = object.downcast_ref::<gtk4::StringObject>() else {
            return;
        };
        let id = id_object.string().to_string();

        let Some(row_box) = list_item
            .child()
            .and_then(|child| child.downcast::<gtk4::Box>().ok())
        else {
            return;
        };
        // Density (compact setting): imperative margins/size-request
        // are set per bind from the shared flag (CSS alone loses to
        // programmatic margins), so toggling + rebuild rebinds visibly.
        let compact_now = compact.get();
        row_box.set_margin_top(if compact_now { 2 } else { 10 });
        row_box.set_margin_bottom(if compact_now { 2 } else { 10 });

        // Child order (see setup): [chevron, icon tile, text box, star image].
        let Some(chevron) = row_box
            .first_child()
            .and_then(|child| child.downcast::<gtk4::Image>().ok())
        else {
            return;
        };
        let Some(tile) = chevron
            .next_sibling()
            .and_then(|child| child.downcast::<gtk4::Label>().ok())
        else {
            return;
        };
        let Some(text_box) = tile
            .next_sibling()
            .and_then(|child| child.downcast::<gtk4::Box>().ok())
        else {
            return;
        };
        let Some(star) = text_box
            .next_sibling()
            .and_then(|child| child.downcast::<gtk4::Image>().ok())
        else {
            return;
        };
        let Some(name_label) = text_box
            .first_child()
            .and_then(|child| child.downcast::<gtk4::Label>().ok())
        else {
            return;
        };
        let Some(detail_label) = name_label
            .next_sibling()
            .and_then(|child| child.downcast::<gtk4::Label>().ok())
        else {
            return;
        };

        // Category header rows (grouping mode): dim caption, no
        // tile/star/detail. Factory widgets are RECYCLED between
        // binds, so every branch resets visibility/classes both ways
        // (header hides the whole tile box — hiding only its icon
        // left an empty pale tile square on headers).
        if let DisplayRowKind::Header = row_kind(&id) {
            let header_name = id.strip_prefix(HEADER_ID_PREFIX).unwrap_or("");
            chevron.set_visible(true);
            chevron.set_icon_name(Some(if collapsed.borrow().contains(header_name) {
                "pan-end-symbolic"
            } else {
                "pan-down-symbolic"
            }));
            name_label.set_text(header_name);
            detail_label.set_text("");
            star.set_visible(false);
            tile.set_visible(false);
            name_label.add_css_class("sm-metadata-label");
            row_box.add_css_class("sm-group-header");
            row_box.remove_css_class("sm-row-selected");
            row_box.remove_css_class("sm-archived");
            return;
        }

        let Some(row) = rows.borrow().iter().find(|r| r.id == id).cloned() else {
            return;
        };
        chevron.set_visible(false);
        tile.set_size_request(
            if compact_now { 28 } else { 36 },
            if compact_now { 28 } else { 36 },
        );
        apply_avatar(&tile, &row.name);
        tile.set_visible(true);
        name_label.remove_css_class("sm-metadata-label");
        row_box.remove_css_class("sm-group-header");
        name_label.set_text(&row.name);
        detail_label.set_text(&secondary_text(&row));
        star.set_visible(true);
        if row.starred {
            star.add_css_class("sm-row-star-on");
        } else {
            star.remove_css_class("sm-row-star-on");
        }
        // Selected-row accent (soft bg + left bar via theme class).
        // GtkListView rebinds on selection change, so this tracks it.
        if list_item.is_selected() {
            row_box.add_css_class("sm-row-selected");
        } else {
            row_box.remove_css_class("sm-row-selected");
        }
        if row.archived {
            row_box.add_css_class("sm-archived");
        } else {
            row_box.remove_css_class("sm-archived");
        }
    });

    let selection = gtk4::MultiSelection::new(store.clone().into());
    let list_view = gtk4::ListView::new(Some(selection.clone()), Some(factory));
    // Stock GtkListView keyboard navigation (arrows/Home/End/PageUp/Down)
    // once focused; make sure it can take focus.
    list_view.set_focusable(true);
    (list_view, selection, store)
}

#[relm4::component(pub)]
impl SimpleComponent for Library {
    type Init = LibraryInit;
    type Input = LibraryMsg;
    type Output = LibraryOutput;

    view! {
        #[root]
        // The split IS the page root: an intermediate GtkBox would
        // allocate it its summed natural minimum (sidebar+content)
        // and clip right-edge controls at narrow widths.
        adw::NavigationSplitView {
            set_focusable: true,
            #[watch]
            set_show_content: !model.show_empty_inventory(),

                #[watch]
                set_sidebar_width_fraction: if model.show_empty_inventory() { 1.0 } else { 0.4 },
                #[watch]
                set_min_sidebar_width: if model.show_empty_inventory() { 0.0 } else { 340.0 },
                #[watch]
                set_max_sidebar_width: if model.show_empty_inventory() { 4000.0 } else { 480.0 },

                #[wrap(Some)]
                set_sidebar = &adw::NavigationPage {
                    set_title: "Skills",

                    #[wrap(Some)]
                    set_child = &adw::ToolbarView {
                        add_top_bar = &adw::HeaderBar {
                            set_show_title: false,
                            // Nested pane: never render window controls
                            // (the shell header owns decorations).
                            set_decoration_layout: Some(""),
                        },

                        #[wrap(Some)]
                        set_content = &gtk::Box {
                            set_orientation: gtk::Orientation::Vertical,
                            set_spacing: 8,
                            set_margin_all: 12,
            gtk::Box {
                set_orientation: gtk::Orientation::Horizontal,
                set_spacing: 12,

                gtk::Label {
                    set_label: "Library",
                    set_xalign: 0.0,
                    add_css_class: "title-1",
                },
            },

            gtk::Box {
                set_orientation: gtk::Orientation::Horizontal,
                set_spacing: 8,
                #[watch]
                set_visible: !model.show_empty_inventory(),

                #[name(search_entry)]
                gtk::SearchEntry {
                    add_css_class: "sm-search-entry",
                    set_hexpand: true,
                    set_size_request: (140, -1),
                    set_placeholder_text: Some("Search skills…"),
                    set_tooltip_text: Some("Search by name, path or description. Esc clears."),
                    connect_search_changed[sender] => move |entry| {
                        sender.input(LibraryMsg::SearchChanged(entry.text().to_string()));
                    },
                    connect_stop_search[sender] => move |entry| {
                        entry.set_text("");
                        sender.input(LibraryMsg::SearchChanged(String::new()));
                    },
                },

            },

            // Filters in two deterministic rows (wrap-safe at
            // narrow widths; toggles first, selects second).
            gtk::Box {
                set_orientation: gtk::Orientation::Vertical,
                set_spacing: 8,
                #[watch]
                set_visible: !model.show_empty_inventory(),

                gtk::Box {
                    set_orientation: gtk::Orientation::Horizontal,
                    set_spacing: 8,

                    #[local_ref]
                    starred_toggle -> gtk::ToggleButton {},
                    #[local_ref]
                    archived_toggle -> gtk::ToggleButton {},
                    #[local_ref]
                    group_toggle -> gtk::ToggleButton {},
                },
                gtk::Box {
                    set_orientation: gtk::Orientation::Horizontal,
                    set_spacing: 8,

                    #[local_ref]
                    sort_dropdown -> gtk::DropDown {},
                    #[local_ref]
                    collections_dropdown -> gtk::DropDown {},
                },
            },


                gtk::Box {
                    set_orientation: gtk::Orientation::Vertical,
                    set_spacing: 8,
                    set_hexpand: true,

                    gtk::ScrolledWindow {
                        set_vexpand: true,
                        set_hexpand: true,
                        set_min_content_width: 0,
                        #[watch]
                        set_visible: !model.show_empty_inventory() && !model.show_no_match(),
                        #[local_ref]
                        list_view -> gtk::ListView {}
                    },

            // Multi-select batch bar (shown only for >1 selection).
            gtk::Revealer {
                set_transition_type: gtk::RevealerTransitionType::SlideUp,
                set_transition_duration: 200,
                #[watch]
                set_reveal_child: model.show_batch_bar(),

                #[wrap(Some)]
                set_child = &gtk::FlowBox {
                    set_selection_mode: gtk::SelectionMode::None,
                    set_column_spacing: 8,
                    set_row_spacing: 8,
                    set_homogeneous: false,
                    add_css_class: "sm-batch-bar",

                    gtk::Label {
                        #[watch]
                        set_label: &model.batch_text,
                        set_xalign: 0.0,
                        add_css_class: "sm-skill-name",
                    },
                    gtk::Button {
                        set_label: "Star all",
                        add_css_class: "flat",
                        set_tooltip_text: Some("Star every selected skill"),
                        connect_clicked[sender] => move |_| {
                            sender.input(LibraryMsg::BatchStarAll);
                        },
                    },
                    gtk::Button {
                        set_label: "Archive",
                        add_css_class: "flat",
                        set_tooltip_text: Some("Archive every selected skill"),
                        connect_clicked[sender] => move |_| {
                            sender.input(LibraryMsg::BatchArchive);
                        },
                    },
                    gtk::Button {
                        set_label: "Deploy to project…",
                        add_css_class: "flat",
                        set_tooltip_text: Some("Bring the selected skills into a project"),
                        connect_clicked[sender] => move |_| {
                            sender.input(LibraryMsg::BatchDeploy);
                        },
                    },
                    gtk::Button {
                        set_label: "Clear",
                        add_css_class: "sm-link-destructive",
                        set_tooltip_text: Some("Clear the selection"),
                        connect_clicked[sender] => move |_| {
                            sender.input(LibraryMsg::BatchClear);
                        },
                    },
                },
            },

                    // Empty-inventory state (fresh install): icon +
                    // title + guidance + action. The no-match-below
                    // state stays a small text line.
                    gtk::Box {
                        set_orientation: gtk::Orientation::Vertical,
                        set_spacing: 10,
                        set_halign: gtk::Align::Center,
                        set_valign: gtk::Align::Center,
                        set_hexpand: true,
                        set_vexpand: true,
                        #[watch]
                        set_visible: model.show_empty_inventory(),

                        #[local_ref]
                        empty_icon -> gtk::Image {},

                        gtk::Label {
                            set_label: "No skills found yet",
                            set_halign: gtk::Align::Center,
                            add_css_class: "title-2",
                        },
                        gtk::Label {
                            set_label: "Add a project or skill source in Settings and SkillManager will index its SKILL.md files.",
                            set_halign: gtk::Align::Center,
                            set_wrap: true,
                            add_css_class: "sm-page-subtitle",
                        },
                        gtk::Button {
                            set_label: "Open Settings",
                            set_halign: gtk::Align::Center,
                            add_css_class: "suggested-action",
                            set_tooltip_text: Some("Open Settings to add a project or skill source"),
                            connect_clicked[sender] => move |_| {
                                sender.input(LibraryMsg::GoToSettingsClicked);
                            },
                        },
                    },

                    gtk::Box {
                        set_orientation: gtk::Orientation::Vertical,
                        set_spacing: 8,
                        set_halign: gtk::Align::Center,
                        set_valign: gtk::Align::Center,
                        set_hexpand: true,
                        set_vexpand: true,
                        #[watch]
                        set_visible: model.show_no_match(),

                        gtk::Image {
                            set_icon_name: Some("edit-find-symbolic"),
                            set_pixel_size: 40,
                            add_css_class: "sm-empty-icon",
                        },
                        gtk::Label {
                            #[watch]
                            set_label: model.empty_state().unwrap_or(""),
                            set_wrap: true,
                            set_halign: gtk::Align::Center,
                            add_css_class: "title-3",
                        },
                        gtk::Label {
                            set_label: "Try a different search or clear the filters.",
                            set_wrap: true,
                            set_halign: gtk::Align::Center,
                            add_css_class: "sm-page-subtitle",
                        },
                        gtk::Button {
                            set_label: "Clear search & filters",
                            set_halign: gtk::Align::Center,
                            set_margin_top: 4,
                            add_css_class: "suggested-action",
                            set_tooltip_text: Some("Reset the search box and all filters"),
                            connect_clicked[sender] => move |_| {
                                sender.input(LibraryMsg::ClearSearchFilters);
                            },
                        },
                    },

                    gtk::Label {
                        #[watch]
                        set_label: &model.footer_text,
                        #[watch]
                        set_visible: !model.show_empty_inventory(),
                        set_xalign: 0.0,
                        set_margin_start: 4,
                        add_css_class: "caption",
                        add_css_class: "sm-page-subtitle",
                    },
                },

                            },
                        },
                    },

                #[wrap(Some)]
                set_content = &adw::NavigationPage {
                    set_title: "Details",

                    #[wrap(Some)]
                    set_child = &adw::ToolbarView {
                        add_top_bar = &adw::HeaderBar {
                            set_show_title: false,
                            set_decoration_layout: Some(""),
                            pack_start = &gtk::Button {
                                #[watch]
                                set_visible: model.split_collapsed,
                                set_tooltip_text: Some("Back to the skills list"),
                                connect_clicked[sender] => move |_| {
                                    sender.input(LibraryMsg::BackToList);
                                },
                                #[wrap(Some)]
                                set_child = &gtk::Box {
                                    set_orientation: gtk::Orientation::Horizontal,
                                    set_spacing: 6,

                                    gtk::Image {
                                        set_icon_name: Some("go-previous-symbolic"),
                                        set_valign: gtk::Align::Center,
                                        set_accessible_role: gtk::AccessibleRole::Presentation,
                                    },
                                    gtk::Label {
                                        set_label: "Back",
                                    },
                                },
                            },
                        },
                        #[wrap(Some)]
                        set_content = &gtk::ScrolledWindow {
                            set_vexpand: true,
                            set_hexpand: true,
                            // Native collapse breakpoint lever: split
                            // collapses below sidebar-min (340) +
                            // content-min (260) = 600px of split width,
                            // so a ~700px window (452px of split after
                            // the app sidebar) lands on the list page.
                            set_min_content_width: 260,

                // Inspector card: only exists visually with a
                // selection (hidden otherwise — the list expands, and
                // in the empty-inventory state the empty-state block
                // owns the full width).
                adw::Bin {
                    set_hexpand: true,
                    #[watch]
                    set_visible: model.show_inspector(),
                    #[wrap(Some)]
                    set_child = &gtk::Box {
                        set_orientation: gtk::Orientation::Vertical,
                        set_spacing: 12,
                        set_margin_start: 24,
                        set_margin_end: 24,
                        set_margin_top: 20,
                        set_margin_bottom: 24,

                        gtk::Box {
                            set_orientation: gtk::Orientation::Vertical,
                            set_spacing: 14,
                            #[watch]
                            set_visible: model.selected_id.is_some(),

                            // Header: avatar + name/description/meta.
                            gtk::Box {
                                set_orientation: gtk::Orientation::Horizontal,
                                set_spacing: 12,

                                #[local_ref]
                                inspector_tile -> gtk::Label {},

                                gtk::Box {
                                    set_orientation: gtk::Orientation::Vertical,
                                    set_spacing: 3,
                                    set_hexpand: true,

                                    gtk::Label {
                                        #[watch]
                                        set_label: &model.inspector_name,
                                        set_xalign: 0.0,
                                        set_wrap: true,
                                        add_css_class: "sm-inspector-title",
                                    },
                                    gtk::Label {
                                        #[watch]
                                        set_label: &model.inspector_description,
                                        #[watch]
                                        set_visible: !model.inspector_description.is_empty(),
                                        set_xalign: 0.0,
                                        set_wrap: true,
                                        add_css_class: "caption",
                                        add_css_class: "sm-page-subtitle",
                                    },
                                    gtk::Label {
                                        #[watch]
                                        set_label: &model.inspector_meta,
                                        #[watch]
                                        set_visible: !model.inspector_meta.is_empty(),
                                        set_xalign: 0.0,
                                        set_ellipsize: gtk::pango::EllipsizeMode::End,
                                        add_css_class: "caption",
                                        add_css_class: "sm-metadata-label",
                                    },
                                    gtk::Label {
                                        #[watch]
                                        set_label: &model.inspector_tags_line,
                                        #[watch]
                                        set_visible: !model.inspector_tags_line.is_empty(),
                                        set_xalign: 0.0,
                                        set_ellipsize: gtk::pango::EllipsizeMode::End,
                                        add_css_class: "caption",
                                        add_css_class: "sm-page-subtitle",
                                    },
                                },
                            },

                            gtk::Label {
                                #[watch]
                                set_label: &model.inspector_path,
                                set_xalign: 0.0,
                                set_wrap: true,
                                set_selectable: true,
                                add_css_class: "sm-skill-detail",
                                add_css_class: "caption",
                            },

                            // Contents heading + file chip.
                            gtk::Box {
                                set_orientation: gtk::Orientation::Horizontal,
                                set_spacing: 8,

                                gtk::Label {
                                    set_label: "Contents",
                                    set_xalign: 0.0,
                                    set_hexpand: true,
                                    add_css_class: "sm-section-heading",
                                },
                                gtk::Label {
                                    set_label: "SKILL.md",
                                    set_valign: gtk::Align::Center,
                                    add_css_class: "caption",
                                    add_css_class: "sm-file-chip",
                                },
                            },
                            gtk::Box {
                                add_css_class: "sm-content-card",
                                set_orientation: gtk::Orientation::Vertical,

                                gtk::ScrolledWindow {
                                    set_max_content_height: 190,
                                    set_propagate_natural_height: true,
                                    gtk::Label {
                                        #[watch]
                                        set_markup: &model.inspector_markup,
                                        set_xalign: 0.0,
                                        set_wrap: true,
                                        set_justify: gtk::Justification::Left,
                                        set_selectable: true,
                                    },
                                },
                            },

                            // References (hidden when empty).
                            gtk::Box {
                                set_orientation: gtk::Orientation::Vertical,
                                set_spacing: 4,
                                #[watch]
                                set_visible: !model.inspector_references.is_empty(),

                                gtk::Label {
                                    set_label: "References",
                                    set_xalign: 0.0,
                                    add_css_class: "sm-section-heading",
                                },
                                gtk::Label {
                                    #[watch]
                                    set_label: &model.inspector_references,
                                    set_xalign: 0.0,
                                    set_wrap: true,
                                    set_selectable: true,
                                },
                            },

                            // Annotations.
                            gtk::Label {
                                set_label: "Annotations",
                                set_xalign: 0.0,
                                add_css_class: "sm-section-heading",
                            },
                            #[local_ref]
                            annotations_box -> gtk::ListBox {},
                            gtk::Box {
                                set_orientation: gtk::Orientation::Horizontal,
                                set_spacing: 8,

                                #[local_ref]
                                annotation_entry -> gtk::Entry {},
                                gtk::Button {
                                    set_label: "Add",
                                    add_css_class: "sm-outline",
                                    set_tooltip_text: Some("Add the entered text as an annotation"),
                                    connect_clicked[sender] => move |_| {
                                        sender.input(LibraryMsg::AddAnnotationClicked);
                                    },
                                },
                            },
                        },

                        // Bottom action bar.
                        gtk::Box {
                            set_orientation: gtk::Orientation::Vertical,
                            set_spacing: 8,
                            #[watch]
                            set_visible: model.selected_id.is_some(),

                            gtk::FlowBox {
                                set_selection_mode: gtk::SelectionMode::None,
                                set_column_spacing: 8,
                                set_row_spacing: 8,
                                set_homogeneous: false,

                                gtk::Button {
                                    set_label: "Deploy…",
                                    add_css_class: "suggested-action",
                                    set_tooltip_text: Some("Bring this skill into a project"),
                                    connect_clicked[sender] => move |_| {
                                        sender.input(LibraryMsg::InspectorDeploy);
                                    },
                                },
                                gtk::Button {
                                    add_css_class: "sm-outline",
                                    set_tooltip_text: Some("Show this skill in the file manager"),
                                    connect_clicked[sender] => move |_| {
                                        sender.input(LibraryMsg::RevealInFiles);
                                    },
                                    #[wrap(Some)]
                                    set_child = &gtk::Box {
                                        set_orientation: gtk::Orientation::Horizontal,
                                        set_spacing: 6,
                                        set_halign: gtk::Align::Center,

                                        gtk::Image {
                                            set_icon_name: Some("folder-symbolic"),
                                            set_valign: gtk::Align::Center,
                                            set_accessible_role: gtk::AccessibleRole::Presentation,
                                        },
                                        gtk::Label {
                                            set_label: "Reveal in Files",
                                        },
                                    },
                                },
                                #[local_ref]
                                star_toggle -> gtk::ToggleButton {},
                                #[local_ref]
                                archive_toggle -> gtk::ToggleButton {},
                            },

                            gtk::Label {
                                #[watch]
                                set_label: &model.copy_status,
                                #[watch]
                                set_visible: !model.copy_status.is_empty(),
                                set_xalign: 0.0,
                                set_wrap: true,
                                add_css_class: "sm-page-subtitle",
                            },
                        },
                    },
                },
            },
            },
            },
        }
    }

    fn init(
        init: Self::Init,
        root: Self::Root,
        sender: ComponentSender<Self>,
    ) -> ComponentParts<Self> {
        let initial_rows = init.source.rows();
        let initial_filter = LibraryFilterState::default();
        let filtered_rows = apply_library_filters(&initial_rows, "", &initial_filter);
        let selected_id = filtered_rows.first().map(|r| r.id.clone());
        let snapshot = snapshot_for(
            selected_id
                .as_deref()
                .and_then(|id| initial_rows.iter().find(|r| r.id == id)),
        );

        let rows = Rc::new(RefCell::new(initial_rows));
        let collapsed_categories: Rc<RefCell<HashSet<String>>> =
            Rc::new(RefCell::new(HashSet::new()));
        let compact_cell: Rc<Cell<bool>> = Rc::new(Cell::new(init.compact_rows));
        let (list_view, selection, store) = build_list_view(
            rows.clone(),
            Rc::clone(&collapsed_categories),
            Rc::clone(&compact_cell),
            &filtered_rows,
        );
        if init.compact_rows {
            list_view.add_css_class("sm-compact");
        }

        // Collections filter dropdown: index 0 = "All collections".
        let collections = init.source.collections();
        let collections_dropdown_widget = {
            let mut labels = vec!["All collections".to_string()];
            labels.extend(collections.iter().map(|c| c.name.clone()));
            let label_refs: Vec<&str> = labels.iter().map(|s| s.as_str()).collect();
            let string_list = gtk4::StringList::new(&label_refs);
            let dropdown = gtk4::DropDown::builder()
                .model(&string_list)
                .selected(0)
                .build();
            let dropdown_collections = collections.clone();
            let dropdown_sender = sender.input_sender().clone();
            dropdown.connect_notify(Some("selected"), move |dropdown, _param| {
                let index = dropdown.selected() as usize;
                let selected = if index == 0 {
                    None
                } else {
                    dropdown_collections.get(index - 1).map(|c| c.id.clone())
                };
                dropdown_sender.emit(LibraryMsg::CollectionSelected(selected));
            });
            dropdown.set_size_request(120, -1);
            dropdown.update_property(&[gtk4::accessible::Property::Label("Collection filter")]);
            dropdown.set_tooltip_text(Some("Filter by collection"));
            dropdown
        };

        // Filter controls row widgets (imperative, like the toggles).
        let starred_toggle_widget = {
            let button = gtk4::ToggleButton::new();
            let content = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
            let image = gtk4::Image::from_icon_name("starred-symbolic");
            image.set_valign(gtk4::Align::Center);
            image.set_accessible_role(gtk4::AccessibleRole::Presentation);
            content.append(&image);
            content.append(&gtk4::Label::new(Some("Starred")));
            button.set_child(Some(&content));
            button.set_accessible_role(gtk4::AccessibleRole::Checkbox);
            button.update_property(&[gtk4::accessible::Property::Label("Starred only")]);
            button.add_css_class("sm-pill");
            button.set_tooltip_text(Some("Show starred skills only"));
            let toggle_sender = sender.input_sender().clone();
            button.connect_toggled(move |btn| {
                toggle_sender.emit(LibraryMsg::StarredOnlyToggled(btn.is_active()));
            });
            button
        };
        let archived_toggle_widget = {
            let button = gtk4::ToggleButton::new();
            let content = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
            let image = gtk4::Image::from_icon_name("folder-symbolic");
            image.set_valign(gtk4::Align::Center);
            image.set_accessible_role(gtk4::AccessibleRole::Presentation);
            content.append(&image);
            content.append(&gtk4::Label::new(Some("Archived")));
            button.set_child(Some(&content));
            button.set_accessible_role(gtk4::AccessibleRole::Checkbox);
            button.update_property(&[gtk4::accessible::Property::Label("Show archived")]);
            button.add_css_class("sm-pill");
            button.set_tooltip_text(Some("Show archived skills"));
            let toggle_sender = sender.input_sender().clone();
            button.connect_toggled(move |btn| {
                toggle_sender.emit(LibraryMsg::ArchivedToggled(btn.is_active()));
            });
            button
        };
        let sort_dropdown_widget = {
            let string_list = gtk4::StringList::new(&["Name", "Path"]);
            let dropdown = gtk4::DropDown::builder()
                .model(&string_list)
                .selected(0)
                .build();
            let dropdown_sender = sender.input_sender().clone();
            dropdown.connect_notify(Some("selected"), move |dropdown, _param| {
                dropdown_sender.emit(LibraryMsg::SortSelected(dropdown.selected()));
            });
            dropdown.set_size_request(85, -1);
            dropdown.update_property(&[gtk4::accessible::Property::Label("Sort by")]);
            dropdown.set_tooltip_text(Some("Sort skills by"));
            dropdown
        };
        let group_toggle_widget = {
            let button = gtk4::ToggleButton::new();
            button.set_label("Group by category");
            button.set_accessible_role(gtk4::AccessibleRole::Checkbox);
            button.update_property(&[gtk4::accessible::Property::Label("Group by category")]);
            button.add_css_class("sm-pill");
            button.set_tooltip_text(Some("Group skills under category headings"));
            let toggle_sender = sender.input_sender().clone();
            button.connect_toggled(move |btn| {
                toggle_sender.emit(LibraryMsg::GroupByToggled(btn.is_active()));
            });
            button
        };

        let (star_toggle_widget, star_text_widget) = labelled_toggle(
            "starred-symbolic",
            &snapshot.star_label,
            "Star or unstar this skill",
            ToggleKind::Star,
            sender.input_sender(),
        );
        // No archive glyph in Adwaita; folder ("file away") is the
        // closest honest metaphor.
        let (archive_toggle_widget, archive_text_widget) = labelled_toggle(
            "folder-symbolic",
            &snapshot.archive_label,
            "Archive or restore this skill",
            ToggleKind::Archive,
            sender.input_sender(),
        );
        star_toggle_widget.add_css_class("sm-outline");
        star_toggle_widget.add_css_class("sm-star-toggle");
        archive_toggle_widget.add_css_class("sm-outline");

        // Born-with-correct-preview: compute BEFORE `view_output!`
        // constructs the watched Contents label (see
        // `fetch_inspector_body`). A post-construction sync alone
        // never reaches the widget — no update() runs to refresh the
        // #[watch] when the auto-selected first row emits nothing.
        let initial_inspector_body = fetch_inspector_body(&*init.source, selected_id.as_deref());
        let initial_inspector_markup = markdown_to_markup(&initial_inspector_body);
        // Born-with-correct references + batch text, same reason.
        let initial_references = references_text(
            &selected_id
                .as_deref()
                .map(|id| init.source.references_for(id))
                .unwrap_or_default(),
        );
        let initial_annotations = selected_id
            .as_deref()
            .map(|id| init.source.annotations_for(id))
            .unwrap_or_default();
        let annotations_list_widget = gtk4::ListBox::new();
        annotations_list_widget.set_selection_mode(gtk4::SelectionMode::None);
        fill_annotations(
            &annotations_list_widget,
            &initial_annotations,
            sender.input_sender(),
        );
        let annotation_entry_widget = gtk4::Entry::new();
        annotation_entry_widget.set_placeholder_text(Some("Add an annotation…"));
        annotation_entry_widget.set_hexpand(true);
        annotation_entry_widget
            .update_property(&[gtk4::accessible::Property::Label("New annotation")]);
        annotation_entry_widget.set_tooltip_text(Some("Annotation text for the selected skill"));
        let initial_selected_ids: Vec<String> = selected_id.iter().cloned().collect();
        let initial_batch_text = batch_count_text(initial_selected_ids.len());
        let initial_meta = inspector_meta_text(&snapshot.version);
        let initial_tags_line = if snapshot.tags == "—" {
            String::new()
        } else {
            format!("Tags: {}", snapshot.tags)
        };
        let initial_footer_text = format!("{} skills", filtered_rows.len());
        let inspector_tile_widget = avatar_tile(&snapshot.name, 48);
        inspector_tile_widget.add_css_class("sm-avatar-large");

        let mut model = Library {
            source: init.source,
            clipboard: init.clipboard,
            snap: init.snap,
            opener: init.opener,
            // Replaced with the real search entry after `view_output!`.
            search_entry: gtk4::SearchEntry::new(),
            rows,
            query: String::new(),
            filtered_rows,
            filter: initial_filter,
            selected_id,
            selected_ids: initial_selected_ids,
            batch_text: initial_batch_text,
            store,
            selection,
            inspector_name: snapshot.name,
            inspector_path: snapshot.path,
            inspector_description: snapshot.description,
            inspector_starred: snapshot.starred,
            inspector_archived: snapshot.archived,
            star_label: snapshot.star_label,
            archive_label: snapshot.archive_label,
            inspector_version: snapshot.version,
            inspector_tags: snapshot.tags,
            inspector_meta: initial_meta,
            inspector_tags_line: initial_tags_line,
            footer_text: initial_footer_text,
            inspector_avatar: inspector_tile_widget.clone(),
            // Computed before construction (see `fetch_inspector_body`
            // on `init` above): the watched Contents label is born
            // with the real preview, not the placeholder.
            inspector_body: initial_inspector_body,
            inspector_markup: initial_inspector_markup,
            inspector_references: initial_references,
            inspector_annotations: initial_annotations,
            annotations_list: annotations_list_widget.clone(),
            list_view: list_view.clone(),
            compact_rows: init.compact_rows,
            compact_cell: Rc::clone(&compact_cell),
            split_view: adw::NavigationSplitView::new(),
            split_collapsed: false,
            collapsed_categories: Rc::clone(&collapsed_categories),
            annotation_entry: annotation_entry_widget.clone(),
            input_sender: sender.input_sender().clone(),
            copy_status: String::new(),
            star_toggle: star_toggle_widget.clone(),
            archive_toggle: archive_toggle_widget.clone(),
            star_text: star_text_widget.clone(),
            archive_text: archive_text_widget.clone(),
            starred_toggle: starred_toggle_widget.clone(),
            archived_toggle: archived_toggle_widget.clone(),
            group_toggle: group_toggle_widget.clone(),
            collections_dropdown: collections_dropdown_widget.clone(),
            deploy_window: None,
            snap_window: None,
            deploy_skills: Vec::new(),
            deploy_projects: Vec::new(),
            deploy_project_idx: 0,
            deploy_symlink: false,
            expected_star_echoes: VecDeque::new(),
            expected_archive_echoes: VecDeque::new(),
        };

        // Selection -> message. Read through the selection's own model
        // so the closure captures only the (Send) message sender.
        // Category headers are filtered here: they may toggle in the
        // widget, but they never enter the selection ids (counts,
        // batch ops and the inspector all key off skill ids only).
        let selection_sender = sender.input_sender().clone();
        model
            .selection
            .connect_selection_changed(move |selection, _position, _n_items| {
                let mut ids: Vec<String> = Vec::new();
                if let Some(list_model) = selection.model() {
                    for position in 0..list_model.n_items() {
                        if !selection.is_selected(position) {
                            continue;
                        }
                        if let Some(id) = list_model
                            .item(position)
                            .and_then(|item| item.downcast::<gtk4::StringObject>().ok())
                            .map(|id_object| id_object.string().to_string())
                            && !id.starts_with(HEADER_ID_PREFIX)
                        {
                            ids.push(id);
                        }
                    }
                }
                selection_sender.emit(LibraryMsg::SelectionChanged(ids));
            });

        // Row activation (Enter/Space/double-click): category headers
        // toggle their collapse; skill rows keep selection behaviour.
        {
            let activated_sender = sender.input_sender().clone();
            model
                .list_view
                .connect_activate(move |list_view, position| {
                    let Some(id) = list_view
                        .model()
                        .and_then(|list_model| list_model.item(position))
                        .and_then(|item| item.downcast::<gtk4::StringObject>().ok())
                        .map(|id_object| id_object.string().to_string())
                    else {
                        return;
                    };
                    if let Some(category) = id.strip_prefix(HEADER_ID_PREFIX) {
                        activated_sender.emit(LibraryMsg::ToggleCategory(category.to_string()));
                    }
                });
        }

        // Imperative decorative widgets (empty-state icon) handed to
        // the view via #[local_ref].
        let empty_icon_widget = gtk4::Image::from_icon_name("folder-open-symbolic");
        empty_icon_widget.add_css_class("sm-empty-icon");
        empty_icon_widget.set_pixel_size(64);
        empty_icon_widget.set_halign(gtk4::Align::Center);
        empty_icon_widget.set_accessible_role(gtk4::AccessibleRole::Presentation);

        let list_view = &list_view;
        let inspector_tile = &inspector_tile_widget;
        let empty_icon = &empty_icon_widget;
        let star_toggle = &star_toggle_widget;
        let archive_toggle = &archive_toggle_widget;
        let annotations_box = &annotations_list_widget;
        let annotation_entry = &annotation_entry_widget;
        let collections_dropdown = &collections_dropdown_widget;
        let starred_toggle = &starred_toggle_widget;
        let archived_toggle = &archived_toggle_widget;
        let sort_dropdown = &sort_dropdown_widget;
        let group_toggle = &group_toggle_widget;
        let widgets = view_output!();
        model.search_entry = widgets.search_entry.clone();
        model.split_view = root.clone();
        model.split_collapsed = model.split_view.is_collapsed();
        {
            let collapsed_sender = sender.input_sender().clone();
            model.split_view.connect_collapsed_notify(move |split| {
                collapsed_sender.emit(LibraryMsg::SplitCollapsedChanged(split.is_collapsed()));
            });
            // Collapse enforcement poll: the split's native
            // breakpoint does not trigger on initial allocation at
            // narrow widths (verified in-container), so below
            // 1000px of WINDOW width we collapse manually; the
            // equality guard avoids feedback. Landing on collapse
            // also un-pushes content (selection re-pushes it).
        }

        // Accessibility (GTK 4.14 GtkAccessible API): the search entry has
        // no visible label, so give it one explicitly; the inspector
        // toggles are persistent state switches, so expose checkbox
        // semantics (their visible Star/Archive text remains the
        // accessible name). The Copy button carries visible text, which
        // GTK uses as its accessible name automatically.
        widgets
            .search_entry
            .update_property(&[gtk4::accessible::Property::Label("Search skills")]);
        // (Star/Archive checkbox roles are set in `labelled_toggle`.)

        // Pre-select the first row so the inspector opens populated
        // (subject to the empty-library case, where the placeholder shows).
        if let Some(pos) = restored_position(&model.filtered_rows, model.selected_id.as_deref()) {
            model.selection.select_item(pos as u32, false);
            model.sync_inspector(true);
        }

        ComponentParts { model, widgets }
    }

    fn update(&mut self, msg: Self::Input, sender: ComponentSender<Self>) {
        match msg {
            LibraryMsg::SearchChanged(query) => {
                self.query = query;
                self.copy_status.clear();
                self.rebuild_store();
                self.sync_inspector(true);
            }
            LibraryMsg::SelectRow(id) => {
                // Category headers are never selectable: ignore the
                // selection event entirely (inspector untouched).
                if id
                    .as_deref()
                    .is_some_and(|i| i.starts_with(HEADER_ID_PREFIX))
                {
                    return;
                }
                self.selected_id = id.filter(|id| self.row_by_id(id).is_some());
                self.selected_ids = self.selected_id.iter().cloned().collect();
                self.sync_batch_text();
                self.copy_status.clear();
                self.sync_inspector(true);
            }
            LibraryMsg::SelectionChanged(ids) => {
                // Headers already filtered by the signal extraction;
                // re-check against live rows for safety. The inspector
                // shows the FIRST selected skill (display order).
                let new_ids: Vec<String> = ids
                    .into_iter()
                    .filter(|id| !id.starts_with(HEADER_ID_PREFIX) && self.row_by_id(id).is_some())
                    .collect();
                // Rebuild echoes carry the ids rebuild_store already
                // restored: keep the status line those paths set.
                let ids_changed = new_ids != self.selected_ids;
                if ids_changed {
                    self.copy_status.clear();
                    self.selected_ids = new_ids;
                    self.selected_id = self.selected_ids.first().cloned();
                }
                self.sync_batch_text();
                self.sync_inspector(true);
                // Collapsed (narrow): a genuine selection change
                // pushes the inspector page. Rebuild echoes (same
                // ids) and header activations never push.
                if ids_changed && self.split_collapsed && self.selected_id.is_some() {
                    self.split_view.set_show_content(true);
                }
            }
            LibraryMsg::BatchStarAll => {
                let rows = self.batch_rows();
                if rows.is_empty() {
                    self.copy_status = "No skills selected.".to_string();
                } else if batch_star_state(&rows) {
                    self.copy_status = "All selected skills are already starred.".to_string();
                } else {
                    let count = rows.len();
                    for row in &rows {
                        self.source.set_starred(&row.id, true);
                    }
                    self.refresh_rows();
                    self.rebuild_store();
                    self.copy_status = format!("Starred {count} skills.");
                }
                self.sync_inspector(true);
                let _ = sender.output(LibraryOutput::Toast(self.copy_status.clone()));
            }
            LibraryMsg::BatchArchive => {
                let rows = self.batch_rows();
                if rows.is_empty() {
                    self.copy_status = "No skills selected.".to_string();
                } else {
                    let count = rows.len();
                    for row in &rows {
                        self.source.set_archived(&row.id, true);
                    }
                    self.refresh_rows();
                    self.rebuild_store();
                    self.copy_status = format!("Archived {count} skills.");
                }
                self.sync_inspector(true);
                let _ = sender.output(LibraryOutput::Toast(self.copy_status.clone()));
            }
            LibraryMsg::BatchClear => {
                self.selection.unselect_all();
                self.selected_ids.clear();
                self.selected_id = None;
                self.sync_batch_text();
                self.copy_status.clear();
                self.sync_inspector(true);
            }
            LibraryMsg::RevealInFiles => {
                if let Some(row) = self.selected_row() {
                    let result = self
                        .opener
                        .reveal(std::path::Path::new(&row.path))
                        .map_err(|e| e.to_string());
                    self.copy_status = reveal_status(&row.path, &result);
                }
                let _ = sender.output(LibraryOutput::Toast(self.copy_status.clone()));
            }
            LibraryMsg::AddAnnotationClicked => {
                if let Some(id) = self.selected_id.clone() {
                    let text = self.annotation_entry.text().to_string();
                    match self.source.add_annotation(&id, &text) {
                        Ok(()) => {
                            self.annotation_entry.set_text("");
                            self.copy_status = "Annotation added.".to_string();
                            let _ = sender.output(LibraryOutput::Toast(self.copy_status.clone()));
                        }
                        Err(error) => self.copy_status = error,
                    }
                    self.sync_inspector(true);
                }
            }
            LibraryMsg::RemoveAnnotation(index) => {
                if let Some(id) = self.selected_id.clone() {
                    match self.source.remove_annotation(&id, index) {
                        Ok(()) => self.copy_status.clear(),
                        Err(error) => self.copy_status = error,
                    }
                    self.sync_inspector(true);
                }
            }
            LibraryMsg::SetCompactRows(compact) => {
                self.compact_rows = compact;
                self.compact_cell.set(compact);
                if compact {
                    self.list_view.add_css_class("sm-compact");
                } else {
                    self.list_view.remove_css_class("sm-compact");
                }
                // Rebind visible rows so the per-bind margins/tile
                // sizes follow the new density immediately.
                self.rebuild_store();
                self.sync_inspector(true);
            }
            LibraryMsg::SplitCollapsedChanged(collapsed) => {
                self.split_collapsed = collapsed;
            }
            LibraryMsg::BackToList => {
                self.split_view.set_show_content(false);
            }
            LibraryMsg::ToggleCategory(category) => {
                {
                    let mut collapsed = self.collapsed_categories.borrow_mut();
                    if !collapsed.remove(&category) {
                        collapsed.insert(category);
                    }
                }
                self.copy_status.clear();
                self.rebuild_store();
                self.sync_inspector(true);
            }
            LibraryMsg::StarToggled(starred) => self.set_starred(starred),
            LibraryMsg::ArchiveToggled(archived) => self.set_archived(archived),
            LibraryMsg::GoToSettingsClicked => {
                let _ = sender.output(LibraryOutput::GoToSettings);
            }
            LibraryMsg::CollectionSelected(collection_id) => {
                self.source.set_collection_filter(collection_id);
                self.copy_status.clear();
                self.refresh_rows();
                self.rebuild_store();
                self.sync_inspector(true);
            }
            LibraryMsg::StarredOnlyToggled(enabled) => {
                self.filter.starred_only = enabled;
                self.copy_status.clear();
                self.rebuild_store();
                self.sync_inspector(true);
            }
            LibraryMsg::ArchivedToggled(enabled) => {
                self.filter.show_archived = enabled;
                self.copy_status.clear();
                self.rebuild_store();
                self.sync_inspector(true);
            }
            LibraryMsg::SortSelected(index) => {
                self.filter.sort_mode = sort_mode_from_index(index);
                self.copy_status.clear();
                self.rebuild_store();
                self.sync_inspector(true);
            }
            LibraryMsg::GroupByToggled(enabled) => {
                self.filter.group_by_category = enabled;
                self.copy_status.clear();
                self.rebuild_store();
                self.sync_inspector(true);
            }
            LibraryMsg::FocusSearch => {
                self.search_entry.grab_focus();
            }
            LibraryMsg::ClearSearch => {
                self.search_entry.set_text("");
                self.query.clear();
                self.copy_status.clear();
                self.rebuild_store();
                self.sync_inspector(true);
            }
            LibraryMsg::ClearSearchFilters => {
                // Reset search + every filter control. Programmatic
                // widget changes echo their own messages; those arms
                // are idempotent against the state reset here.
                self.search_entry.set_text("");
                self.starred_toggle.set_active(false);
                self.archived_toggle.set_active(false);
                self.group_toggle.set_active(false);
                if self.collections_dropdown.selected() != 0 {
                    self.collections_dropdown.set_selected(0);
                }
                self.source.set_collection_filter(None);
                self.query.clear();
                self.filter.starred_only = false;
                self.filter.show_archived = false;
                self.filter.group_by_category = false;
                self.copy_status.clear();
                self.refresh_rows();
                self.rebuild_store();
                self.sync_inspector(true);
            }
            LibraryMsg::InspectorDeploy => {
                if let Some(id) = self.selected_id.clone() {
                    self.deploy_skills = vec![id];
                    self.open_deploy_dialog(&sender);
                }
            }
            LibraryMsg::BatchDeploy => {
                if self.selected_ids.is_empty() {
                    self.copy_status = "No skills selected.".to_string();
                    let _ = sender.output(LibraryOutput::Toast(self.copy_status.clone()));
                } else {
                    self.deploy_skills = self.selected_ids.clone();
                    self.open_deploy_dialog(&sender);
                }
            }
            LibraryMsg::DeployProjectChanged(index) => {
                self.deploy_project_idx = index as usize;
            }
            LibraryMsg::DeployModeChanged(symlink) => {
                self.deploy_symlink = symlink;
            }
            LibraryMsg::DeployCancelClicked => {
                if let Some(window) = self.deploy_window.take() {
                    window.close();
                }
                self.deploy_skills.clear();
            }
            LibraryMsg::DeployConfirmClicked => {
                if let Some(window) = self.deploy_window.take() {
                    window.close();
                }
                let skills = std::mem::take(&mut self.deploy_skills);
                if let Some((project_id, project_name, _)) =
                    self.deploy_projects.get(self.deploy_project_idx).cloned()
                {
                    let symlink = self.deploy_symlink;
                    let mut ok = 0_usize;
                    let mut first_error: Option<String> = None;
                    let mut dest: Option<String> = None;
                    for skill_id in &skills {
                        match self.source.deploy(skill_id, &project_id, symlink) {
                            Ok(deployed_to) => {
                                ok += 1;
                                dest = Some(deployed_to);
                            }
                            Err(error) => {
                                if first_error.is_none() {
                                    first_error = Some(error);
                                }
                            }
                        }
                    }
                    self.copy_status = deploy_status_text(
                        ok,
                        skills.len(),
                        &project_name,
                        dest.as_deref(),
                        first_error.as_deref(),
                    );
                    let _ = sender.output(LibraryOutput::Toast(self.copy_status.clone()));
                    self.refresh_rows();
                    self.rebuild_store();
                    self.sync_inspector(true);
                }
            }
            LibraryMsg::OpenSnapDialog => self.open_snap_dialog(&sender),
            LibraryMsg::SnapClosed => {
                self.snap_window.take();
            }
            LibraryMsg::Refresh => {
                // Same path as a search rebuild (rows re-read from the
                // source first): selection restoration and the
                // toggle-echo queues behave exactly as for SearchChanged.
                self.refresh_rows();
                self.copy_status.clear();
                self.rebuild_store();
                self.sync_inspector(true);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(starred: bool, archived: bool) -> LibraryRow {
        LibraryRow::new(
            "id-1",
            "pdf-processing",
            "Extract text from PDFs.",
            "~/.agents/skills/pdf-processing/SKILL.md",
            starred,
            archived,
            Some("dotfiles"),
            Some("1.2.0"),
            vec!["pdf", "docs"],
            "Documents",
            Some("demo-dotfiles"),
        )
    }

    #[test]
    fn snapshot_for_selected_row_labels_toggles_by_state() {
        let snap = snapshot_for(Some(&row(true, false)));
        assert_eq!(snap.name, "pdf-processing");
        assert_eq!(snap.path, "~/.agents/skills/pdf-processing/SKILL.md");
        assert_eq!(snap.description, "Extract text from PDFs.");
        assert_eq!(snap.star_label, "Starred");
        assert_eq!(snap.archive_label, "Archive");
        assert!(snap.starred && !snap.archived);
        // Metadata display strings (version only — no project label).
        assert_eq!(snap.version, "1.2.0");
        assert_eq!(inspector_meta_text(&snap.version), "v1.2.0");
        assert_eq!(snap.tags, "pdf, docs");

        let snap = snapshot_for(Some(&row(false, true)));
        assert_eq!(snap.star_label, "Star");
        assert_eq!(snap.archive_label, "Archived");
        assert!(!snap.starred && snap.archived);

        // Absent metadata renders as the em-dash placeholder.
        let bare = LibraryRow::new(
            "id-2",
            "bare",
            "",
            "/bare/SKILL.md",
            false,
            false,
            None,
            None,
            vec![],
            "",
            None,
        );
        let snap = snapshot_for(Some(&bare));
        assert_eq!(snap.version, "—");
        assert_eq!(inspector_meta_text(&snap.version), "");
        assert_eq!(snap.tags, "—");
    }

    #[test]
    fn snapshot_for_no_selection_is_the_placeholder_state() {
        let snap = snapshot_for(None);
        assert!(snap.name.is_empty() && snap.path.is_empty());
        assert!(!snap.starred && !snap.archived);
        // Toggle labels stay non-empty even with nothing selected, so the
        // controls never render an empty accessible name.
        assert_eq!(snap.star_label, "Star");
        assert_eq!(snap.archive_label, "Archive");
    }

    #[test]
    fn inspector_body_text_fallbacks_and_passthrough() {
        assert_eq!(inspector_body_text(None), "No preview available.");
        assert_eq!(
            inspector_body_text(Some(String::new())),
            "No preview available."
        );
        assert_eq!(
            inspector_body_text(Some("   \n ".to_string())),
            "No preview available."
        );
        assert_eq!(
            inspector_body_text(Some("# Title\n\nBody.\n".to_string())),
            "# Title\n\nBody.\n"
        );
    }

    #[test]
    fn init_body_seam_returns_preview_for_auto_selected_first_row() {
        // Regression seam for the initial-selection Contents defect:
        // the old code constructed the model with the placeholder and
        // only mutated `inspector_body` in a post-`view_output!` init
        // sync — but Relm4 refreshes #[watch] props only after
        // update(), and the auto-selected row 0 emits no SelectRow,
        // so the placeholder stayed on screen forever. The fixed
        // init path computes the body BEFORE construction via
        // `fetch_inspector_body`; simulate exactly that here.
        let source = crate::library_model::InMemoryLibrarySource::demo();
        let rows = source.rows();
        let first_id = rows.first().map(|r| r.id.as_str());
        let body = fetch_inspector_body(&source, first_id);
        assert!(
            body.contains("Demo preview body"),
            "init-selected preview must be real, not placeholder: {body}"
        );
        assert_ne!(body, "No preview available.");

        // Selection-change path (same fn): second row, distinct body.
        let second_id = rows.get(1).map(|r| r.id.as_str());
        let body2 = fetch_inspector_body(&source, second_id);
        assert!(body2.contains("Demo preview body"), "body was: {body2}");
        assert_ne!(body, body2);

        // No selection -> placeholder (init with empty inventory).
        assert_eq!(fetch_inspector_body(&source, None), "No preview available.");
    }

    #[test]
    fn snap_save_status_prefers_the_failing_action() {
        let path = std::path::Path::new("/tmp/snap.png");
        assert_eq!(
            snap_save_status(path, Ok::<(), String>(())),
            "Saved to /tmp/snap.png and copied."
        );
        assert_eq!(
            snap_save_status(path, Err::<(), &str>("wl-copy not found")),
            "Copy failed: wl-copy not found — saved to /tmp/snap.png"
        );
    }

    #[test]
    fn inspector_meta_is_version_only_and_hides_when_absent() {
        assert_eq!(inspector_meta_text("1.2.0"), "v1.2.0");
        assert_eq!(inspector_meta_text("—"), "");
        assert_eq!(inspector_meta_text(""), "");
    }

    #[test]
    fn deploy_status_text_covers_single_batch_and_failures() {
        assert_eq!(
            deploy_status_text(
                1,
                1,
                "dotfiles",
                Some("/home/u/.dotfiles/brainstorming"),
                None
            ),
            "Deployed: /home/u/.dotfiles/brainstorming"
        );
        assert_eq!(
            deploy_status_text(1, 1, "dotfiles", None, None),
            "Deployed to dotfiles."
        );
        assert_eq!(
            deploy_status_text(3, 3, "dotfiles", None, None),
            "Deployed 3 skills to dotfiles."
        );
        assert_eq!(
            deploy_status_text(0, 1, "dotfiles", None, Some("destination exists")),
            "Deploy failed: destination exists"
        );
        assert_eq!(
            deploy_status_text(2, 3, "dotfiles", None, Some("boom")),
            "Deployed 2 of 3 skills to dotfiles — first failure: boom"
        );
    }

    #[test]
    fn empty_state_text_empty_inventory() {
        // Fresh install / nothing discovered yet: no search involved.
        assert_eq!(empty_state_text(0, 0), Some("No skills found yet."));
    }

    #[test]
    fn empty_state_text_no_match_when_filtered_out() {
        // Inventory exists but the current filter matches nothing.
        assert_eq!(
            empty_state_text(12, 0),
            Some("No skills match your search.")
        );
    }

    #[test]
    fn empty_state_text_none_when_results_exist() {
        assert_eq!(empty_state_text(12, 1), None);
        assert_eq!(empty_state_text(12, 12), None);
    }

    #[test]
    fn inspector_visible_only_with_selection() {
        assert!(inspector_visible(Some("any-id")));
        assert!(!inspector_visible(None));
        // Empty inventory is exactly the None case: no selection can
        // exist, so the card stays hidden and the empty-state block
        // owns the full width.
        assert!(!inspector_visible(None));
    }

    fn skill(id: &str) -> LibraryRow {
        LibraryRow::new(id, id, "", "/x", false, false, None, None, vec![], "", None)
    }

    fn header(category: &str) -> LibraryRow {
        LibraryRow {
            id: format!("{HEADER_ID_PREFIX}{category}"),
            name: category.to_string(),
            description: String::new(),
            path: String::new(),
            starred: false,
            archived: false,
            project_name: None,
            version: None,
            tags: Vec::new(),
            category: category.to_string(),
            project_id: None,
        }
    }

    #[test]
    fn row_kind_classifies_headers_and_skills() {
        assert_eq!(row_kind("__header__:Data"), DisplayRowKind::Header);
        assert_eq!(row_kind("__header__:"), DisplayRowKind::Header);
        assert_eq!(row_kind("alpha-skill"), DisplayRowKind::Skill);
        assert_eq!(row_kind(""), DisplayRowKind::Skill);
        // Prefix only counts at the start (factory bind contract).
        assert_eq!(row_kind("x__header__:Data"), DisplayRowKind::Skill);
    }

    #[test]
    fn restored_position_keeps_visible_selection() {
        let display = vec![skill("a"), skill("c")];
        assert_eq!(restored_position(&display, Some("c")), Some(1));
        assert_eq!(restored_position(&display, Some("a")), Some(0));
    }

    #[test]
    fn restored_position_falls_back_to_first_visible_skill_skipping_headers() {
        let display = vec![header("Data"), skill("b"), header("Eng"), skill("c")];
        // Selected row filtered out (or never selected) -> first skill.
        assert_eq!(restored_position(&display, Some("a")), Some(1));
        assert_eq!(restored_position(&display, None), Some(1));
        // A header id is never a valid restored selection.
        assert_eq!(
            restored_position(&display, Some("__header__:Data")),
            Some(1)
        );
    }

    #[test]
    fn restored_position_none_when_nothing_visible() {
        let display = vec![skill("a")];
        assert_eq!(restored_position(&[], Some("a")), None);
        assert_eq!(restored_position(&[header("Data")], Some("a")), None);
        assert_eq!(restored_position(&display, None), Some(0));
    }

    #[test]
    fn references_text_and_reveal_status() {
        assert_eq!(references_text(&[]), "");
        assert_eq!(
            references_text(&["alpha".to_string(), "beta".to_string()]),
            "alpha, beta"
        );
        assert_eq!(
            reveal_status("/x/SKILL.md", &Ok(())),
            "Revealed: /x/SKILL.md"
        );
        assert_eq!(
            reveal_status("/x", &Err("nope".to_string())),
            "Reveal failed: nope"
        );
    }

    #[test]
    fn fit_rect_and_fraction_mapping() {
        // Wide image in square area: letterboxed top/bottom.
        assert_eq!(fit_rect(200.0, 200.0, 100, 50), (0.0, 50.0, 200.0, 100.0));
        // Tall image: letterboxed left/right.
        assert_eq!(fit_rect(200.0, 200.0, 50, 100), (50.0, 0.0, 100.0, 200.0));
        assert_eq!(fit_rect(0.0, 100.0, 50, 100), (0.0, 0.0, 0.0, 0.0));
        assert_eq!(fit_rect(100.0, 100.0, 0, 0), (0.0, 0.0, 0.0, 0.0));

        // Centre of the fitted image -> (0.5, 0.5).
        assert_eq!(
            widget_point_to_fraction(100.0, 100.0, 200.0, 200.0, 100, 50),
            (0.5, 0.5)
        );
        // Letterbox area clamps to the edge.
        assert_eq!(
            widget_point_to_fraction(100.0, 10.0, 200.0, 200.0, 100, 50),
            (0.5, 0.0)
        );
        assert_eq!(
            widget_point_to_fraction(999.0, 999.0, 200.0, 200.0, 100, 50),
            (1.0, 1.0)
        );

        let rect = fraction_rect_between((0.8, 0.2), (0.2, 0.6));
        assert!((rect.0 - 0.2).abs() < 1e-9 && (rect.1 - 0.2).abs() < 1e-9);
        assert!((rect.2 - 0.6).abs() < 1e-9 && (rect.3 - 0.4).abs() < 1e-9);
    }

    #[test]
    fn markdown_to_markup_headings_bold_code_bullets() {
        let input =
            "# Title\n## Sub\n### Minor\nSome **bold** and `code` here.\n- first\n- second\n";
        let out = markdown_to_markup(input);
        assert!(
            out.contains("<span size='x-large'><b>Title</b></span>"),
            "{out}"
        );
        assert!(
            out.contains("<span size='large'><b>Sub</b></span>"),
            "{out}"
        );
        assert!(out.contains("<b>Minor</b>"), "{out}");
        assert!(
            out.contains("Some <b>bold</b> and <tt>code</tt> here."),
            "{out}"
        );
        assert!(out.contains("• first"), "{out}");
        assert!(out.contains("• second"), "{out}");
    }

    #[test]
    fn markdown_to_markup_fences_pass_through_untouched() {
        // Markup-looking content inside fences stays literal (escaped).
        let input = "```\n**not bold** <b>x</b> `y`\n```\nafter **bold**\n";
        let out = markdown_to_markup(input);
        assert!(
            out.contains("<tt>**not bold** &lt;b&gt;x&lt;/b&gt; `y`</tt>"),
            "{out}"
        );
        assert!(out.contains("after <b>bold</b>"), "{out}");
        assert!(
            !out.contains("not bold</b>"),
            "fence content must not bold: {out}"
        );
    }

    #[test]
    fn markdown_to_markup_escapes_html() {
        let out = markdown_to_markup("<script>alert(1)</script> & done\n");
        assert_eq!(out, "&lt;script&gt;alert(1)&lt;/script&gt; &amp; done");
        assert!(!out.contains("<script>"));
    }
}
