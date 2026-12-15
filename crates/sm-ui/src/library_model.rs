//! View-model types for the Library page (lane 04b, spec F1/F2).
//!
//! The view is driven by the small [`LibrarySource`] trait defined here
//! instead of talking to `sm-store` directly. The production
//! implementation is `crate::store_source::StoreLibrarySource` (mapping
//! `sm_domain::SkillMeta` + `sm_domain::UserSkillState` onto
//! [`LibraryRow`]); [`InMemoryLibrarySource`] remains a clearly-marked
//! DEMO fake for tests/dev.
//!
//! Everything in this module is pure data/logic (no GTK objects), so it is
//! fully unit-testable headless.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use sm_domain::{ClipboardPort, Collection, DomainError, DomainResult, OpenerPort};

/// One row of the Library list / inspector.
///
/// `id` is an opaque string at this layer: the real Store-backed source
/// below the integrator step uses the `SkillId` string form; the demo
/// source uses readable slugs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryRow {
    pub id: String,
    pub name: String,
    pub description: String,
    pub path: String,
    pub starred: bool,
    pub archived: bool,
    /// Owning project display name (inspector metadata), if any.
    pub project_name: Option<String>,
    /// Skill version from frontmatter, if declared.
    pub version: Option<String>,
    /// Skill tags from frontmatter (may be empty).
    pub tags: Vec<String>,
    /// Frontmatter `category:` (empty = uncategorised).
    pub category: String,
    /// Owning project id (string form), if any — the project filter key.
    pub project_id: Option<String>,
}

impl LibraryRow {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: &str,
        name: &str,
        description: &str,
        path: &str,
        starred: bool,
        archived: bool,
        project_name: Option<&str>,
        version: Option<&str>,
        tags: Vec<&str>,
        category: &str,
        project_id: Option<&str>,
    ) -> Self {
        Self {
            id: id.to_string(),
            name: name.to_string(),
            description: description.to_string(),
            path: path.to_string(),
            starred,
            archived,
            project_name: project_name.map(str::to_string),
            version: version.map(str::to_string),
            tags: tags.iter().map(|t| t.to_string()).collect(),
            category: category.to_string(),
            project_id: project_id.map(str::to_string),
        }
    }
}

/// One collection in the Library filter dropdown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CollectionRow {
    pub id: String,
    pub name: String,
}

impl CollectionRow {
    pub fn new(id: &str, name: &str) -> Self {
        Self {
            id: id.to_string(),
            name: name.to_string(),
        }
    }
}

/// Pure mapping: domain collections -> dropdown rows, sorted by name
/// (id tiebreak).
pub fn collection_rows(collections: &[Collection]) -> Vec<CollectionRow> {
    let mut rows: Vec<CollectionRow> = collections
        .iter()
        .map(|c| CollectionRow {
            id: c.id.to_string(),
            name: c.name.clone(),
        })
        .collect();
    rows.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.id.cmp(&b.id)));
    rows
}

/// Data source for the Library view.
///
/// Production implementation: `crate::store_source::StoreLibrarySource`
/// (Store-backed; injected via `crate::run`). Tests/dev may use
/// [`InMemoryLibrarySource`]. Note the trait deliberately has no
/// `Result`: implementations swallow backing-store errors into no-ops
/// (documented at the Store-backed implementation).
pub trait LibrarySource {
    /// All rows currently known, in display order.
    fn rows(&self) -> Vec<LibraryRow>;

    /// Set the starred flag for one row. Unknown ids are ignored.
    fn set_starred(&mut self, id: &str, starred: bool);

    /// Set the archived flag for one row. Unknown ids are ignored.
    fn set_archived(&mut self, id: &str, archived: bool);

    /// Preview body text for the inspector "Contents" section:
    /// the skill file's markdown body with frontmatter stripped and
    /// truncated (see [`preview_body`]). `None` when unknown/unreadable.
    fn skill_body(&self, id: &str) -> Option<String>;

    /// Skill names referenced inside `id`'s file content (see
    /// `sm_core::references::referenced_skill_names`), in first-seen
    /// order. Unknown/unreadable ids yield an empty list.
    fn references_for(&self, id: &str) -> Vec<String>;

    /// All collections, in dropdown display order (sorted by name).
    fn collections(&self) -> Vec<CollectionRow>;

    /// Restrict `rows()` to skills belonging to projects in the
    /// collection `id` (`None` = no filter / all collections).
    /// Unknown/invalid ids yield an empty row list.
    fn set_collection_filter(&mut self, id: Option<String>);

    /// `(project_id, project_name, project_path)` triples for the
    /// snap dialog's project dropdown (path = save target), sorted
    /// by name. (The path element is required to write the snap.)
    fn project_options(&self) -> Vec<(String, String, String)>;

    /// Display texts of one skill's stored annotations (see
    /// [`annotation_texts`]). Unknown ids yield an empty list.
    fn annotations_for(&self, id: &str) -> Vec<String>;

    /// Append an annotation (trimmed, non-empty) to one skill,
    /// preserving its starred/archived flags and the existing
    /// annotations JSON shape (see the Store impl's rule).
    fn add_annotation(&mut self, id: &str, text: &str) -> Result<(), String>;

    /// Remove the annotation at DISPLAY index `index` (see
    /// [`annotation_texts`]). Out-of-range indexes are an error.
    fn remove_annotation(&mut self, id: &str, index: usize) -> Result<(), String>;

    /// Record a successful text copy in the clipboard history
    /// (best-effort; failures are swallowed by implementations).
    fn record_history(&self, text: &str);
}

/// Inspector preview: strip leading YAML frontmatter (`---` fences)
/// when a closing fence exists, then truncate to 4000 chars.
/// Content without (complete) frontmatter passes through unchanged
/// apart from truncation. Pure — unit-tested headless.
pub fn preview_body(content: &str) -> String {
    let body = match content
        .strip_prefix("---\n")
        .or_else(|| content.strip_prefix("---\r\n"))
    {
        Some(rest) => {
            let mut offset = 0;
            let mut closing_end = None;
            for line in rest.split_inclusive('\n') {
                offset += line.len();
                if line.trim() == "---" {
                    closing_end = Some(offset);
                    break;
                }
            }
            match closing_end {
                Some(end) => &rest[end..],
                None => content,
            }
        }
        None => content,
    };
    body.chars().take(4000).collect()
}

/// Indices of the rows matching `query`: case-insensitive substring over
/// name + path + description. An empty (or whitespace-only) query matches
/// every row. Pure function — the view rebuilds its filtered `ListStore`
/// subset from these indices on every keystroke.
pub fn filter_rows(rows: &[LibraryRow], query: &str) -> Vec<usize> {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return (0..rows.len()).collect();
    }
    rows.iter()
        .enumerate()
        .filter(|(_, row)| {
            row.name.to_lowercase().contains(&needle)
                || row.path.to_lowercase().contains(&needle)
                || row.description.to_lowercase().contains(&needle)
        })
        .map(|(index, _)| index)
        .collect()
}

/// Sort order for the Library list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SortMode {
    #[default]
    Name,
    Path,
    Project,
}

/// Map a sort dropdown index (0=Name, 1=Path, 2=Project) to a mode.
/// Pure.
pub fn sort_mode_from_index(index: u32) -> SortMode {
    match index {
        1 => SortMode::Path,
        2 => SortMode::Project,
        _ => SortMode::Name,
    }
}

/// Toggle/sort filter state for the Library list (query text and the
/// source-side collection filter are applied separately).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LibraryFilterState {
    pub starred_only: bool,
    /// Archived rows hidden unless true (the P2 behavior change:
    /// previously archived rows showed dimmed; now opt-in shown).
    pub show_archived: bool,
    pub project_filter: Option<String>,
    pub sort_mode: SortMode,
    pub group_by_category: bool,
}

/// Apply query + filter state to rows: case-insensitive substring
/// search (same semantics as [`filter_rows`]), then starred /
/// archived / project filters, then the requested sort. Pure —
/// the view layer adds category header rows on top when grouping
/// (see [`grouped_rows`]).
pub fn apply_library_filters(
    rows: &[LibraryRow],
    query: &str,
    filters: &LibraryFilterState,
) -> Vec<LibraryRow> {
    let needle = query.trim().to_lowercase();
    let mut out: Vec<LibraryRow> = rows
        .iter()
        .filter(|row| {
            needle.is_empty()
                || row.name.to_lowercase().contains(&needle)
                || row.path.to_lowercase().contains(&needle)
                || row.description.to_lowercase().contains(&needle)
        })
        .filter(|row| !filters.starred_only || row.starred)
        .filter(|row| filters.show_archived || !row.archived)
        .filter(|row| {
            filters
                .project_filter
                .as_ref()
                .is_none_or(|pid| row.project_id.as_deref() == Some(pid.as_str()))
        })
        .cloned()
        .collect();
    match filters.sort_mode {
        SortMode::Name => out.sort_by(|a, b| {
            a.name
                .to_lowercase()
                .cmp(&b.name.to_lowercase())
                .then_with(|| a.path.cmp(&b.path))
        }),
        SortMode::Path => out.sort_by(|a, b| a.path.cmp(&b.path)),
        SortMode::Project => out.sort_by(|a, b| {
            a.project_name
                .as_deref()
                .unwrap_or("")
                .to_lowercase()
                .cmp(&b.project_name.as_deref().unwrap_or("").to_lowercase())
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        }),
    }
    out
}

/// Id prefix marking synthetic category header rows in the grouped
/// list (never a real skill id).
pub const HEADER_ID_PREFIX: &str = "__header__:";

/// Insert category header rows: stable-sort by (category, name) and
/// emit a `__header__:<category>` row before each category run
/// (empty category labels as "Uncategorised"). Pure.
pub fn grouped_rows(
    rows: &[LibraryRow],
    collapsed: &std::collections::HashSet<String>,
) -> Vec<LibraryRow> {
    // Sort by display label ("" -> "Uncategorised", which sorts last
    // alphabetically among typical category names).
    fn display_category(row: &LibraryRow) -> String {
        if row.category.trim().is_empty() {
            "Uncategorised".to_string()
        } else {
            row.category.clone()
        }
    }
    let mut sorted: Vec<LibraryRow> = rows.to_vec();
    sorted.sort_by(|a, b| {
        display_category(a)
            .to_lowercase()
            .cmp(&display_category(b).to_lowercase())
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    let mut out = Vec::with_capacity(sorted.len() + 4);
    let mut current: Option<String> = None;
    for row in sorted {
        let category = if row.category.trim().is_empty() {
            "Uncategorised".to_string()
        } else {
            row.category.clone()
        };
        if current.as_deref() != Some(category.as_str()) {
            out.push(LibraryRow {
                id: format!("{HEADER_ID_PREFIX}{category}"),
                name: category.clone(),
                description: String::new(),
                path: String::new(),
                starred: false,
                archived: false,
                project_name: None,
                version: None,
                tags: Vec::new(),
                category: category.clone(),
                project_id: None,
            });
            current = Some(category.clone());
        }
        // Collapsed categories keep their header row but hide their
        // skills (session-only collapse state, keyed by display
        // category name).
        if !collapsed.contains(&category) {
            out.push(row);
        }
    }
    out
}

/// The ellipsised secondary line shown under a row's name:
/// `path — description` when a description exists, else just the path.
pub fn secondary_text(row: &LibraryRow) -> String {
    if row.description.trim().is_empty() {
        row.path.clone()
    } else {
        format!("{} — {}", row.path, row.description)
    }
}

/// Batch-bar star state: `true` only when every given row is starred
/// (the empty set is never "all starred"). Pure.
pub fn batch_star_state(rows: &[LibraryRow]) -> bool {
    !rows.is_empty() && rows.iter().all(|row| row.starred)
}

/// Batch-bar selection count line. Pure.
pub fn batch_count_text(count: usize) -> String {
    match count {
        0 => "No skills selected".to_string(),
        1 => "1 skill selected".to_string(),
        n => format!("{n} skills selected"),
    }
}

/// Whether the multi-select batch bar should show: only for a genuine
/// multi-selection (single-select behaviour is unchanged). Pure.
pub fn batch_bar_visible(count: usize) -> bool {
    count > 1
}

/// DEMO ONLY — in-memory [`LibrarySource`] fake for lane 04b.
///
/// Seeded with realistic demo rows (starred/archived mix) so the real
/// Library view can be exercised without a database. Production injects
/// `crate::store_source::StoreLibrarySource` instead (see `crate::run`);
/// this fake remains for tests/dev.
pub struct InMemoryLibrarySource {
    rows: Vec<LibraryRow>,
    bodies: std::collections::BTreeMap<String, String>,
    /// Seeded reference lists by row id (demo/test affordance).
    references: std::collections::BTreeMap<String, Vec<String>>,
    collections: Vec<CollectionRow>,
    /// Demo membership by collection id -> project *names* (the fake
    /// rows carry names, not project ids — see `demo()`).
    collection_project_names: std::collections::BTreeMap<String, Vec<String>>,
    collection_filter: Option<String>,
    /// Display-text annotations by row id (demo/test affordance).
    annotations: std::collections::BTreeMap<String, Vec<String>>,
    /// Texts passed to `record_history`, in order (test affordance).
    recorded_copies: Mutex<Vec<String>>,
}

impl InMemoryLibrarySource {
    pub fn new(rows: Vec<LibraryRow>) -> Self {
        Self {
            rows,
            bodies: std::collections::BTreeMap::new(),
            references: std::collections::BTreeMap::new(),
            collections: Vec::new(),
            collection_project_names: std::collections::BTreeMap::new(),
            collection_filter: None,
            annotations: std::collections::BTreeMap::new(),
            recorded_copies: Mutex::new(Vec::new()),
        }
    }

    /// Seed display annotations for `id` (test/dev affordance).
    pub fn set_annotations_for(&mut self, id: &str, texts: Vec<String>) {
        self.annotations.insert(id.to_string(), texts);
    }

    /// Every text recorded via `record_history`, in order.
    pub fn recorded_copies(&self) -> Vec<String> {
        self.recorded_copies
            .lock()
            .expect("recorded copies mutex poisoned")
            .clone()
    }

    /// Seed the reference list returned for `id` (test/dev affordance).
    pub fn set_references_for(&mut self, id: &str, references: Vec<String>) {
        self.references.insert(id.to_string(), references);
    }

    /// The demo seed set used by the running app until the integrator step.
    /// Seeds a deterministic preview body per demo skill, one demo
    /// collection ("demo-favourites" -> the dotfiles project's skills),
    /// and demo project options for the snap dialog.
    pub fn demo() -> Self {
        let mut source = Self::new(demo_rows());
        for row in &source.rows {
            source.bodies.insert(
                row.id.clone(),
                format!(
                    "# {}\n\nDemo preview body for {}.\n\n{}",
                    row.name, row.name, row.description
                ),
            );
        }
        source.references.insert(
            "pdf-processing".to_string(),
            vec![
                "web-research".to_string(),
                "documentation-writing".to_string(),
            ],
        );
        source.references.insert(
            "code-review".to_string(),
            vec!["commit-messages".to_string()],
        );
        source.annotations.insert(
            "pdf-processing".to_string(),
            vec!["Check the merge order with legal.".to_string()],
        );
        source.collections = vec![CollectionRow::new("demo-favourites", "Favourites")];
        source
            .collection_project_names
            .insert("demo-favourites".to_string(), vec!["dotfiles".to_string()]);
        source
    }
}

impl Default for InMemoryLibrarySource {
    fn default() -> Self {
        Self::demo()
    }
}

impl LibrarySource for InMemoryLibrarySource {
    fn rows(&self) -> Vec<LibraryRow> {
        match &self.collection_filter {
            None => self.rows.clone(),
            Some(collection_id) => {
                let Some(allowed) = self.collection_project_names.get(collection_id) else {
                    return Vec::new();
                };
                self.rows
                    .iter()
                    .filter(|row| {
                        row.project_name
                            .as_ref()
                            .is_some_and(|name| allowed.contains(name))
                    })
                    .cloned()
                    .collect()
            }
        }
    }

    fn set_starred(&mut self, id: &str, starred: bool) {
        if let Some(row) = self.rows.iter_mut().find(|row| row.id == id) {
            row.starred = starred;
        }
    }

    fn set_archived(&mut self, id: &str, archived: bool) {
        if let Some(row) = self.rows.iter_mut().find(|row| row.id == id) {
            row.archived = archived;
        }
    }

    fn skill_body(&self, id: &str) -> Option<String> {
        self.bodies.get(id).cloned()
    }

    fn references_for(&self, id: &str) -> Vec<String> {
        self.references.get(id).cloned().unwrap_or_default()
    }

    fn collections(&self) -> Vec<CollectionRow> {
        self.collections.clone()
    }

    fn set_collection_filter(&mut self, id: Option<String>) {
        self.collection_filter = id;
    }

    fn project_options(&self) -> Vec<(String, String, String)> {
        demo_project_options()
    }

    fn annotations_for(&self, id: &str) -> Vec<String> {
        self.annotations.get(id).cloned().unwrap_or_default()
    }

    fn add_annotation(&mut self, id: &str, text: &str) -> Result<(), String> {
        let text = text.trim();
        if text.is_empty() {
            return Err("Annotation must not be empty.".to_string());
        }
        if !self.rows.iter().any(|row| row.id == id) {
            return Err(format!("skill not found: {id}"));
        }
        self.annotations
            .entry(id.to_string())
            .or_default()
            .push(text.to_string());
        Ok(())
    }

    fn remove_annotation(&mut self, id: &str, index: usize) -> Result<(), String> {
        let Some(texts) = self.annotations.get_mut(id) else {
            return Err("annotation index out of range".to_string());
        };
        if index >= texts.len() {
            return Err("annotation index out of range".to_string());
        }
        texts.remove(index);
        Ok(())
    }

    fn record_history(&self, text: &str) {
        self.recorded_copies
            .lock()
            .expect("recorded copies mutex poisoned")
            .push(text.to_string());
    }
}

/// Demo `(project_id, project_name, project_path)` triples for the
/// snap dialog (ideally matching the demo rows' project names).
pub fn demo_project_options() -> Vec<(String, String, String)> {
    vec![
        (
            "demo-dotfiles".to_string(),
            "dotfiles".to_string(),
            "/home/tester/dotfiles".to_string(),
        ),
        (
            "demo-monorepo".to_string(),
            "monorepo".to_string(),
            "/home/tester/monorepo".to_string(),
        ),
    ]
}

/// Recording [`ClipboardPort`] fake for tests (never touches the real
/// clipboard). Successful `set_text` calls are captured in order;
/// `failing` scripts every call to return an error carrying the given
/// message (surfaced via `Display` as `platform unavailable: <msg>`).
#[derive(Debug, Default)]
pub struct FakeClipboard {
    // Mutex (not RefCell): ClipboardPort is Send + Sync.
    texts: Mutex<Vec<String>>,
    fail_with: Option<String>,
}

impl FakeClipboard {
    pub fn new() -> Self {
        Self::default()
    }

    /// A fake whose every `set_text` fails with `message`.
    pub fn failing(message: &str) -> Self {
        Self {
            texts: Mutex::new(Vec::new()),
            fail_with: Some(message.to_string()),
        }
    }

    /// Every successfully set text, in order.
    pub fn texts(&self) -> Vec<String> {
        self.texts
            .lock()
            .expect("FakeClipboard mutex poisoned")
            .clone()
    }
}

impl ClipboardPort for FakeClipboard {
    fn set_text(&self, text: &str) -> DomainResult<()> {
        if let Some(message) = &self.fail_with {
            return Err(DomainError::PlatformUnavailable(message.clone()));
        }
        self.texts
            .lock()
            .expect("FakeClipboard mutex poisoned")
            .push(text.to_string());
        Ok(())
    }

    fn set_image_png(&self, _png_bytes: &[u8]) -> DomainResult<()> {
        Err(DomainError::PlatformUnavailable(
            "FakeClipboard does not support images".to_string(),
        ))
    }
}

/// Recording [`OpenerPort`] fake for tests (never spawns `xdg-open`).
/// Successful calls are captured in order; `failing` scripts every
/// call to fail with the given message (surfaced via `Display`).
#[derive(Debug, Default)]
pub struct FakeOpener {
    revealed: Mutex<Vec<PathBuf>>,
    opened: Mutex<Vec<PathBuf>>,
    fail_with: Option<String>,
}

impl FakeOpener {
    pub fn new() -> Self {
        Self::default()
    }

    /// A fake whose every call fails with `message`.
    pub fn failing(message: &str) -> Self {
        Self {
            fail_with: Some(message.to_string()),
            ..Self::default()
        }
    }

    pub fn revealed(&self) -> Vec<PathBuf> {
        self.revealed
            .lock()
            .expect("FakeOpener mutex poisoned")
            .clone()
    }

    pub fn opened(&self) -> Vec<PathBuf> {
        self.opened
            .lock()
            .expect("FakeOpener mutex poisoned")
            .clone()
    }

    fn record(&self, paths: &Mutex<Vec<PathBuf>>, path: &Path) -> DomainResult<()> {
        if let Some(message) = &self.fail_with {
            return Err(DomainError::PlatformUnavailable(message.clone()));
        }
        paths
            .lock()
            .expect("FakeOpener mutex poisoned")
            .push(path.to_path_buf());
        Ok(())
    }
}

impl OpenerPort for FakeOpener {
    fn open_path(&self, path: &Path) -> DomainResult<()> {
        self.record(&self.opened, path)
    }

    fn reveal(&self, path: &Path) -> DomainResult<()> {
        self.record(&self.revealed, path)
    }
}

/// Snap-to-Project capture/paste operations for the Library snap
/// dialog. Production impl (`crate::store_source::StoreSnapSource`)
/// delegates to the injected `ScreenshotPort` (portal) and
/// `PastePort` (ydotool via the platform input guard); tests use
/// [`FakeSnapSource`] — never a real screenshot or keystroke.
pub trait SnapSource: Send + Sync {
    /// Capture the full screen as PNG bytes.
    fn capture_png(&self) -> Result<Vec<u8>, String>;

    /// Capture a user-selected region (compositor interactive UI
    /// where supported) as PNG bytes.
    fn capture_region_png(&self) -> Result<Vec<u8>, String>;

    /// Paste into the currently focused window (platform-guarded).
    fn paste(&self) -> Result<(), String>;
}

/// Recording [`SnapSource`] fake for tests (never touches the real
/// screen or input). Script failures with `failing_capture` /
/// `failing_paste`; inspect `capture_count` / `paste_count`.
#[derive(Debug)]
pub struct FakeSnapSource {
    png: Vec<u8>,
    region_png: Vec<u8>,
    capture_error: Option<String>,
    region_error: Option<String>,
    paste_error: Option<String>,
    captures: Mutex<usize>,
    region_captures: Mutex<usize>,
    pastes: Mutex<usize>,
}

impl FakeSnapSource {
    pub fn new(png: Vec<u8>) -> Self {
        Self {
            region_png: png.clone(),
            png,
            capture_error: None,
            region_error: None,
            paste_error: None,
            captures: Mutex::new(0),
            region_captures: Mutex::new(0),
            pastes: Mutex::new(0),
        }
    }

    /// Region captures return distinct bytes (and can fail on their own).
    pub fn with_region_png(mut self, png: Vec<u8>) -> Self {
        self.region_png = png;
        self
    }

    pub fn set_region_error(&mut self, message: &str) {
        self.region_error = Some(message.to_string());
    }

    /// Every capture fails with `message` verbatim.
    pub fn failing_capture(message: &str) -> Self {
        Self {
            capture_error: Some(message.to_string()),
            ..Self::new(Vec::new())
        }
    }

    pub fn set_paste_error(&mut self, message: &str) {
        self.paste_error = Some(message.to_string());
    }

    pub fn capture_count(&self) -> usize {
        *self.captures.lock().expect("FakeSnapSource mutex poisoned")
    }

    pub fn region_capture_count(&self) -> usize {
        *self
            .region_captures
            .lock()
            .expect("FakeSnapSource mutex poisoned")
    }

    pub fn paste_count(&self) -> usize {
        *self.pastes.lock().expect("FakeSnapSource mutex poisoned")
    }
}

impl SnapSource for FakeSnapSource {
    fn capture_png(&self) -> Result<Vec<u8>, String> {
        *self.captures.lock().expect("FakeSnapSource mutex poisoned") += 1;
        match &self.capture_error {
            Some(error) => Err(error.clone()),
            None => Ok(self.png.clone()),
        }
    }

    fn capture_region_png(&self) -> Result<Vec<u8>, String> {
        *self
            .region_captures
            .lock()
            .expect("FakeSnapSource mutex poisoned") += 1;
        if let Some(error) = &self.capture_error {
            return Err(error.clone());
        }
        match &self.region_error {
            Some(error) => Err(error.clone()),
            None => Ok(self.region_png.clone()),
        }
    }

    fn paste(&self) -> Result<(), String> {
        *self.pastes.lock().expect("FakeSnapSource mutex poisoned") += 1;
        match &self.paste_error {
            Some(error) => Err(error.clone()),
            None => Ok(()),
        }
    }
}

/// Destination path for a snap saved into a project:
/// `<project>/.skillmanager/snaps/snap-<unix_secs>.png`.
pub fn snap_path(project_path: &std::path::Path, unix_secs: u64) -> std::path::PathBuf {
    project_path
        .join(".skillmanager")
        .join("snaps")
        .join(format!("snap-{unix_secs}.png"))
}

/// Clamp a crop rectangle into image bounds: size clamped to
/// `[1, image]`, origin clamped so the rect stays inside. Degenerate
/// image dims (<= 0) yield `(0, 0, 1, 1)`. Pure.
pub fn clamp_crop(img_w: i32, img_h: i32, x: i32, y: i32, w: i32, h: i32) -> (i32, i32, i32, i32) {
    if img_w <= 0 || img_h <= 0 {
        return (0, 0, 1, 1);
    }
    let w = w.clamp(1, img_w);
    let h = h.clamp(1, img_h);
    let x = x.clamp(0, img_w - w);
    let y = y.clamp(0, img_h - h);
    (x, y, w, h)
}

/// Decode PNG bytes, crop to `crop` (clamped via [`clamp_crop`]),
/// and re-encode as PNG. Pure (in-memory; `image` crate).
pub fn crop_image(bytes: &[u8], crop: (i32, i32, i32, i32)) -> Result<Vec<u8>, String> {
    let img = image::load_from_memory(bytes).map_err(|e| format!("could not decode image: {e}"))?;
    let (x, y, w, h) = clamp_crop(
        img.width() as i32,
        img.height() as i32,
        crop.0,
        crop.1,
        crop.2,
        crop.3,
    );
    let cropped = img.crop_imm(
        x.max(0) as u32,
        y.max(0) as u32,
        w.max(1) as u32,
        h.max(1) as u32,
    );
    encode_png(&cropped)
}

/// Apply black-fill redactions to PNG bytes: each rect `(x, y, w, h)`
/// in pixels is clamped into bounds and filled opaque black.
/// Pure (in-memory; `image` crate).
pub fn apply_redactions(bytes: &[u8], rects: &[(i32, i32, i32, i32)]) -> Result<Vec<u8>, String> {
    let img = image::load_from_memory(bytes)
        .map_err(|e| format!("could not decode image: {e}"))?
        .to_rgba8();
    let (img_w, img_h) = (img.width() as i32, img.height() as i32);
    let mut out = img;
    for &(x, y, w, h) in rects {
        let (cx, cy, cw, ch) = clamp_crop(img_w, img_h, x, y, w, h);
        for py in cy.max(0)..(cy + ch.max(1)) {
            for px in cx.max(0)..(cx + cw.max(1)) {
                out.put_pixel(px as u32, py as u32, image::Rgba([0, 0, 0, 255]));
            }
        }
    }
    encode_png(&image::DynamicImage::ImageRgba8(out))
}

/// Colour-isolation preview transform: pixels whose channels are
/// ALL within `tolerance` of `target` stay unchanged; every other
/// pixel is blended 75% toward its own grey value
/// (`g = 0.299r + 0.587g + 0.114b`, `out = 25%·orig + 75%·grey`).
/// Alpha is preserved. Pure (in-memory; `image` crate).
pub fn isolate_color(bytes: &[u8], target: (u8, u8, u8), tolerance: u8) -> Result<Vec<u8>, String> {
    let mut img = image::load_from_memory(bytes)
        .map_err(|e| format!("could not decode image: {e}"))?
        .to_rgba8();
    let tol = i32::from(tolerance);
    for pixel in img.pixels_mut() {
        let [r, g, b, a] = pixel.0;
        let within = (i32::from(r) - i32::from(target.0)).abs() <= tol
            && (i32::from(g) - i32::from(target.1)).abs() <= tol
            && (i32::from(b) - i32::from(target.2)).abs() <= tol;
        if !within {
            let grey = (0.299 * f64::from(r) + 0.587 * f64::from(g) + 0.114 * f64::from(b))
                .round()
                .clamp(0.0, 255.0) as u8;
            let blend = |orig: u8| (0.25 * f64::from(orig) + 0.75 * f64::from(grey)).round() as u8;
            *pixel = image::Rgba([blend(r), blend(g), blend(b), a]);
        }
    }
    encode_png(&image::DynamicImage::ImageRgba8(img))
}

/// Display text for one stored annotation value, if it has one:
/// `String` -> itself (blank strings yield `None` — they are not
/// displayable rows); `Object` -> its `"text"` string field, else
/// `"label"`, else its compact JSON form; anything else -> compact
/// JSON. Pure.
fn annotation_item_text(item: &serde_json::Value) -> Option<String> {
    match item {
        serde_json::Value::String(text) => {
            if text.trim().is_empty() {
                None
            } else {
                Some(text.clone())
            }
        }
        serde_json::Value::Object(map) => {
            if let Some(text) = map.get("text").and_then(|v| v.as_str()) {
                Some(text.to_string())
            } else if let Some(label) = map.get("label").and_then(|v| v.as_str()) {
                Some(label.to_string())
            } else {
                Some(item.to_string())
            }
        }
        serde_json::Value::Null => None,
        other => Some(other.to_string()),
    }
}

/// Indices (into a JSON array) of the items that produce display
/// rows, in order. Removal indexes the DISPLAY list, so it must map
/// back through these indices. Pure.
pub fn annotation_display_indices(value: &serde_json::Value) -> Vec<usize> {
    match value {
        serde_json::Value::Array(items) => items
            .iter()
            .enumerate()
            .filter_map(|(index, item)| annotation_item_text(item).map(|_| index))
            .collect(),
        _ => Vec::new(),
    }
}

/// Display texts for a stored annotations JSON value. Rules:
/// array -> per-item texts (see [`annotation_item_text`], blanks
/// skipped); a bare object/string (legacy single-annotation shapes)
/// -> its single text when displayable; anything else -> empty.
/// Pure — the inspector renders exactly this list, and removal
/// indexes it (via [`annotation_display_indices`]).
pub fn annotation_texts(value: &serde_json::Value) -> Vec<String> {
    match value {
        serde_json::Value::Array(items) => items.iter().filter_map(annotation_item_text).collect(),
        other => annotation_item_text(other).into_iter().collect(),
    }
}

fn encode_png(img: &image::DynamicImage) -> Result<Vec<u8>, String> {
    let mut encoded: Vec<u8> = Vec::new();
    img.write_to(
        &mut std::io::Cursor::new(&mut encoded),
        image::ImageFormat::Png,
    )
    .map_err(|e| format!("could not encode image: {e}"))?;
    Ok(encoded)
}

/// Convert a fractional rect (0..1 of image dims) to pixel
/// `(x, y, w, h)` for an image of `img_w × img_h`, clamped into
/// bounds with a 1px minimum size. Pure.
pub fn fraction_rect_to_px(
    rect: (f64, f64, f64, f64),
    img_w: i32,
    img_h: i32,
) -> (i32, i32, i32, i32) {
    let (fx, fy, fw, fh) = rect;
    let x = (fx * img_w as f64).round() as i32;
    let y = (fy * img_h as f64).round() as i32;
    let w = (fw * img_w as f64).round() as i32;
    let h = (fh * img_h as f64).round() as i32;
    clamp_crop(img_w, img_h, x, y, w, h)
}

/// Write `bytes` as a snap under `project_path` (creating
/// `.skillmanager/snaps/` as needed). Returns the written path.
pub fn write_snap(
    project_path: &std::path::Path,
    bytes: &[u8],
    unix_secs: u64,
) -> std::io::Result<std::path::PathBuf> {
    let path = snap_path(project_path, unix_secs);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&path, bytes)?;
    Ok(path)
}

/// DEMO seed rows (see [`InMemoryLibrarySource`]).
pub fn demo_rows() -> Vec<LibraryRow> {
    #[allow(clippy::too_many_arguments)]
    fn r(
        slug: &str,
        description: &str,
        starred: bool,
        archived: bool,
        project: Option<&str>,
        version: Option<&str>,
        tags: Vec<&str>,
        category: &str,
    ) -> LibraryRow {
        let project_id = project.map(|name| format!("demo-{name}"));
        LibraryRow::new(
            slug,
            slug,
            description,
            &format!("~/.agents/skills/{slug}/SKILL.md"),
            starred,
            archived,
            project,
            version,
            tags,
            category,
            project_id.as_deref(),
        )
    }

    vec![
        r(
            "pdf-processing",
            "Extract, merge and summarise PDF documents.",
            true,
            false,
            Some("dotfiles"),
            Some("1.2.0"),
            vec!["pdf", "documents"],
            "Documents",
        ),
        r(
            "web-research",
            "Search the web and summarise sources with citations.",
            true,
            false,
            Some("monorepo"),
            None,
            vec!["research"],
            "Research",
        ),
        r(
            "code-review",
            "Review diffs for bugs, style and missing tests.",
            false,
            false,
            Some("monorepo"),
            Some("2.0.0"),
            vec!["git", "quality"],
            "Engineering",
        ),
        r(
            "commit-messages",
            "Write clear Conventional Commits messages from a diff.",
            false,
            false,
            Some("dotfiles"),
            None,
            vec![],
            "Engineering",
        ),
        r(
            "documentation-writing",
            "Draft READMEs and runbooks from the code itself.",
            false,
            false,
            Some("monorepo"),
            Some("0.9.0"),
            vec!["docs"],
            "Writing",
        ),
        r(
            "spreadsheet-analysis",
            "Clean CSV files and build pivot summaries.",
            false,
            false,
            None,
            None,
            vec!["csv", "data"],
            "Data",
        ),
        r(
            "image-generation",
            "Generate and edit images from text prompts.",
            true,
            false,
            Some("dotfiles"),
            Some("3.1.0"),
            vec!["images"],
            "Media",
        ),
        r(
            "terminal-automation",
            "Script repeatable shell workflows safely.",
            false,
            false,
            Some("dotfiles"),
            None,
            vec!["shell"],
            "Engineering",
        ),
        r(
            "data-cleaning",
            "Normalise messy datasets before analysis.",
            false,
            false,
            Some("monorepo"),
            None,
            vec!["data"],
            "Data",
        ),
        r(
            "presentation-builder",
            "Turn an outline into a slide deck.",
            false,
            false,
            None,
            None,
            vec![],
            "Documents",
        ),
        r(
            "email-drafting",
            "Draft polite, concise email replies.",
            false,
            false,
            Some("dotfiles"),
            None,
            vec!["writing"],
            "Writing",
        ),
        r(
            "legacy-web-scraper",
            "Scrape legacy HTML pages that have no API.",
            false,
            true,
            None,
            Some("0.1.0"),
            vec!["legacy"],
            "Legacy",
        ),
        r(
            "old-ci-scripts",
            "Maintain retired CI shell scripts.",
            false,
            true,
            Some("monorepo"),
            None,
            vec![],
            "Legacy",
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Vec<LibraryRow> {
        vec![
            LibraryRow::new(
                "a",
                "PDF Tools",
                "Merge documents",
                "~/skills/pdf-tools/SKILL.md",
                true,
                false,
                Some("dotfiles"),
                Some("1.0.0"),
                vec!["pdf"],
                "Documents",
                Some("demo-dotfiles"),
            ),
            LibraryRow::new(
                "b",
                "csv-cleaner",
                "Clean CSV files",
                "~/skills/csv-cleaner/SKILL.md",
                false,
                false,
                None,
                None,
                vec![],
                "Data",
                None,
            ),
            LibraryRow::new(
                "c",
                "old-scraper",
                "",
                "~/archive/old-scraper/SKILL.md",
                false,
                true,
                None,
                None,
                vec![],
                "",
                None,
            ),
        ]
    }

    #[test]
    fn demo_seed_has_starred_and_archived_mix() {
        let rows = InMemoryLibrarySource::demo().rows();
        assert!(
            rows.len() >= 12,
            "expected ~12 demo rows, got {}",
            rows.len()
        );
        assert!(rows.iter().any(|r| r.starred), "demo needs a starred row");
        assert!(
            rows.iter().any(|r| r.archived),
            "demo needs an archived row"
        );
        assert!(rows.iter().any(|r| !r.starred && !r.archived));
        let mut ids: Vec<&str> = rows.iter().map(|r| r.id.as_str()).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), rows.len(), "demo ids must be unique");
        for row in &rows {
            assert!(!row.name.is_empty() && !row.path.is_empty());
        }
    }

    #[test]
    fn filter_empty_query_matches_all() {
        let rows = fixture();
        assert_eq!(filter_rows(&rows, ""), vec![0, 1, 2]);
        // Whitespace-only counts as empty.
        assert_eq!(filter_rows(&rows, "   "), vec![0, 1, 2]);
    }

    #[test]
    fn filter_is_case_insensitive_over_all_fields() {
        let rows = fixture();
        // Name, mixed case on both sides.
        assert_eq!(filter_rows(&rows, "pdf"), vec![0]);
        assert_eq!(filter_rows(&rows, "PDF TOOLS"), vec![0]);
        // Path.
        assert_eq!(filter_rows(&rows, "ARCHIVE/OLD"), vec![2]);
        // Description.
        assert_eq!(filter_rows(&rows, "csv files"), vec![1]);
        assert_eq!(filter_rows(&rows, "Merge"), vec![0]);
    }

    #[test]
    fn filter_no_match_and_empty_rows() {
        let rows = fixture();
        assert!(filter_rows(&rows, "does-not-exist").is_empty());
        assert!(filter_rows(&[], "anything").is_empty());
        assert!(filter_rows(&[], "").is_empty());
    }

    #[test]
    fn mutators_flip_flags_and_ignore_unknown_ids() {
        let mut source = InMemoryLibrarySource::new(fixture());
        source.set_starred("b", true);
        source.set_archived("a", true);
        let rows = source.rows();
        assert!(rows[1].starred);
        assert!(rows[0].archived);
        // Unknown id: no panic, no change.
        source.set_starred("missing", true);
        source.set_archived("missing", true);
        assert_eq!(source.rows(), rows);
    }

    #[test]
    fn secondary_text_joins_path_and_description() {
        let rows = fixture();
        assert_eq!(
            secondary_text(&rows[0]),
            "~/skills/pdf-tools/SKILL.md — Merge documents"
        );
        // No description -> path only.
        assert_eq!(secondary_text(&rows[2]), "~/archive/old-scraper/SKILL.md");
    }

    #[test]
    fn fake_clipboard_records_texts_and_scripts_errors() {
        let clipboard = FakeClipboard::new();
        clipboard.set_text("/some/path/SKILL.md").unwrap();
        clipboard.set_text("/demo-skill").unwrap();
        assert_eq!(
            clipboard.texts(),
            ["/some/path/SKILL.md".to_string(), "/demo-skill".to_string()]
        );

        let failing = FakeClipboard::failing("wl-copy exited 1");
        let error = failing.set_text("/never").unwrap_err();
        assert!(
            error.to_string().contains("wl-copy exited 1"),
            "scripted message must survive in Display: {error}"
        );
        assert!(failing.texts().is_empty());
    }

    #[test]
    fn preview_body_strips_frontmatter() {
        let content = "---\nname: demo\ndescription: Demo skill.\n---\n# Demo\n\nBody text.\n";
        assert_eq!(preview_body(content), "# Demo\n\nBody text.\n");
        // CRLF fences work too.
        let crlf = "---\r\nname: demo\r\n---\r\nBody\r\n";
        assert_eq!(preview_body(crlf), "Body\r\n");
    }

    #[test]
    fn preview_body_passthrough_without_complete_frontmatter() {
        assert_eq!(preview_body("# Just markdown\n"), "# Just markdown\n");
        // Unclosed frontmatter: returned whole (never swallowed).
        let unclosed = "---\nname: demo\ndescription: never closed\n";
        assert_eq!(preview_body(unclosed), unclosed);
        assert_eq!(preview_body(""), "");
    }

    #[test]
    fn preview_body_truncates_to_4000_chars() {
        let long = "a".repeat(5000);
        let preview = preview_body(&long);
        assert_eq!(preview.chars().count(), 4000);
        // Truncation counts chars, not bytes (multi-byte safe).
        let unicode = "é".repeat(4500);
        assert_eq!(preview_body(&unicode).chars().count(), 4000);
    }

    #[test]
    fn demo_fake_skill_body_roundtrip() {
        let source = InMemoryLibrarySource::demo();
        let body = source.skill_body("pdf-processing").unwrap();
        assert!(body.contains("pdf-processing"), "body was: {body}");
        assert!(source.skill_body("no-such-skill").is_none());
        // Plain `new` sources have no bodies.
        let bare = InMemoryLibrarySource::new(fixture());
        assert!(bare.skill_body("a").is_none());
    }

    #[test]
    fn fake_collection_filter_narrows_to_member_projects() {
        let mut source = InMemoryLibrarySource::demo();
        let all = source.rows();
        assert!(all.len() >= 12);

        let collections = source.collections();
        assert_eq!(collections.len(), 1);
        assert_eq!(collections[0].id, "demo-favourites");

        source.set_collection_filter(Some("demo-favourites".to_string()));
        let filtered = source.rows();
        assert!(!filtered.is_empty() && filtered.len() < all.len());
        assert!(
            filtered
                .iter()
                .all(|r| r.project_name.as_deref() == Some("dotfiles")),
            "favourites = dotfiles project skills only"
        );

        // Unknown collection -> empty; clearing restores everything.
        source.set_collection_filter(Some("no-such-collection".to_string()));
        assert!(source.rows().is_empty());
        source.set_collection_filter(None);
        assert_eq!(source.rows().len(), all.len());

        // Project options for the snap dialog.
        assert_eq!(source.project_options(), demo_project_options());
    }

    #[test]
    fn collection_rows_sort_by_name() {
        use sm_domain::{Collection, CollectionId};
        let collections = vec![
            Collection {
                id: CollectionId::new(),
                name: "zeta".to_string(),
            },
            Collection {
                id: CollectionId::new(),
                name: "alpha".to_string(),
            },
        ];
        let rows = collection_rows(&collections);
        assert_eq!(
            rows.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(),
            ["alpha", "zeta"]
        );
        assert!(collection_rows(&[]).is_empty());
    }

    #[test]
    fn snap_path_shape_and_write_snap_roundtrip() {
        use std::path::{Path, PathBuf};
        assert_eq!(
            snap_path(Path::new("/proj"), 42),
            PathBuf::from("/proj/.skillmanager/snaps/snap-42.png")
        );

        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let root =
            std::env::temp_dir().join(format!("sm-ui-snap-write-{}-{nanos}", std::process::id()));
        let written = write_snap(&root, b"\x89PNG-fake", 7).unwrap();
        assert_eq!(written, snap_path(&root, 7));
        assert_eq!(
            std::fs::read(&written).unwrap().as_slice(),
            b"\x89PNG-fake".as_slice()
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn fake_snap_source_records_and_scripts_errors() {
        let fake = FakeSnapSource::new(vec![1, 2, 3]);
        assert_eq!(fake.capture_png().unwrap(), vec![1, 2, 3]);
        fake.paste().unwrap();
        assert_eq!(fake.capture_count(), 1);
        assert_eq!(fake.paste_count(), 1);

        let failing = FakeSnapSource::failing_capture("portal dismissed");
        assert_eq!(failing.capture_png().unwrap_err(), "portal dismissed");
        assert_eq!(failing.capture_count(), 1);

        let mut paste_failing = FakeSnapSource::new(vec![]);
        paste_failing.set_paste_error("ydotool unavailable");
        assert_eq!(paste_failing.paste().unwrap_err(), "ydotool unavailable");
        assert_eq!(paste_failing.paste_count(), 1);
    }

    fn filter_fixture() -> Vec<LibraryRow> {
        vec![
            LibraryRow::new(
                "a",
                "alpha",
                "First",
                "/zeta/alpha/SKILL.md",
                true,
                false,
                Some("dotfiles"),
                None,
                vec![],
                "Engineering",
                Some("p1"),
            ),
            LibraryRow::new(
                "b",
                "beta",
                "Second",
                "/alpha/beta/SKILL.md",
                false,
                false,
                Some("monorepo"),
                None,
                vec![],
                "Data",
                Some("p2"),
            ),
            LibraryRow::new(
                "c",
                "gamma",
                "Third",
                "/mid/gamma/SKILL.md",
                false,
                true,
                Some("dotfiles"),
                None,
                vec![],
                "Engineering",
                Some("p1"),
            ),
            LibraryRow::new(
                "d",
                "delta",
                "Fourth",
                "/mid/delta/SKILL.md",
                true,
                true,
                None,
                None,
                vec![],
                "",
                None,
            ),
        ]
    }

    fn names(rows: &[LibraryRow]) -> Vec<&str> {
        rows.iter().map(|r| r.name.as_str()).collect()
    }

    #[test]
    fn apply_filters_defaults_hide_archived() {
        let rows = filter_fixture();
        // Default state: archived hidden (P2 behavior change),
        // name sort.
        let out = apply_library_filters(&rows, "", &LibraryFilterState::default());
        assert_eq!(names(&out), ["alpha", "beta"]);
    }

    #[test]
    fn apply_filters_starred_project_and_archived_toggle() {
        let rows = filter_fixture();
        let starred = LibraryFilterState {
            starred_only: true,
            show_archived: true,
            ..Default::default()
        };
        assert_eq!(
            names(&apply_library_filters(&rows, "", &starred)),
            ["alpha", "delta"]
        );

        let by_project = LibraryFilterState {
            show_archived: true,
            project_filter: Some("p1".to_string()),
            ..Default::default()
        };
        assert_eq!(
            names(&apply_library_filters(&rows, "", &by_project)),
            ["alpha", "gamma"]
        );

        let archived_shown = LibraryFilterState {
            show_archived: true,
            ..Default::default()
        };
        assert_eq!(apply_library_filters(&rows, "", &archived_shown).len(), 4);
    }

    #[test]
    fn apply_filters_query_and_sort_modes() {
        let rows = filter_fixture();
        let all = LibraryFilterState {
            show_archived: true,
            ..Default::default()
        };
        // Query still applies first (substring over name/path/desc).
        assert_eq!(
            names(&apply_library_filters(&rows, "second", &all)),
            ["beta"]
        );
        assert_eq!(
            names(&apply_library_filters(&rows, "MID", &all)),
            ["delta", "gamma"]
        );

        let by_path = LibraryFilterState {
            sort_mode: SortMode::Path,
            ..all.clone()
        };
        assert_eq!(
            names(&apply_library_filters(&rows, "", &by_path)),
            ["beta", "delta", "gamma", "alpha"],
            "path order: /alpha/... /mid/delta /mid/gamma /zeta/..."
        );

        let by_project = LibraryFilterState {
            sort_mode: SortMode::Project,
            ..all.clone()
        };
        assert_eq!(
            names(&apply_library_filters(&rows, "", &by_project)),
            ["delta", "alpha", "gamma", "beta"],
            "no-project first, then project name (dotfiles: alpha,gamma), then monorepo"
        );

        assert_eq!(sort_mode_from_index(0), SortMode::Name);
        assert_eq!(sort_mode_from_index(1), SortMode::Path);
        assert_eq!(sort_mode_from_index(2), SortMode::Project);
        assert_eq!(sort_mode_from_index(99), SortMode::Name);
    }

    #[test]
    fn grouped_rows_inserts_category_headers() {
        let rows = filter_fixture();
        let grouped = grouped_rows(&rows, &std::collections::HashSet::new());
        let ids: Vec<&str> = grouped.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "__header__:Data",
                "b",
                "__header__:Engineering",
                "a",
                "c",
                "__header__:Uncategorised",
                "d",
            ]
        );
        // Header rows carry the category display name.
        assert_eq!(grouped[0].name, "Data");
        assert_eq!(grouped[2].name, "Engineering");
        assert_eq!(grouped[5].name, "Uncategorised");
        assert!(grouped_rows(&[], &std::collections::HashSet::new()).is_empty());
    }

    #[test]
    fn grouped_rows_collapsed_categories_hide_skills_keep_headers() {
        let rows = filter_fixture();
        let collapsed: std::collections::HashSet<String> =
            ["Engineering".to_string(), "Uncategorised".to_string()]
                .into_iter()
                .collect();
        let grouped = grouped_rows(&rows, &collapsed);
        let ids: Vec<&str> = grouped.iter().map(|r| r.id.as_str()).collect();
        // Data header + beta remain; Engineering/Uncategorised headers remain, skills hidden.
        assert_eq!(
            ids,
            [
                "__header__:Data",
                "b",
                "__header__:Engineering",
                "__header__:Uncategorised"
            ]
        );

        // Unknown collapsed names change nothing.
        let none: std::collections::HashSet<String> = ["Nope".to_string()].into_iter().collect();
        assert_eq!(
            grouped_rows(&rows, &none).len(),
            grouped_rows(&rows, &std::collections::HashSet::new()).len()
        );
    }

    #[test]
    fn batch_helpers_star_state_count_and_visibility() {
        let rows = filter_fixture(); // a starred, b plain, c/d plain
        assert!(!batch_star_state(&[]));
        assert!(!batch_star_state(&rows));
        assert!(batch_star_state(&rows[..1]));
        assert!(!batch_star_state(&rows[1..2]));
        assert_eq!(batch_count_text(0), "No skills selected");
        assert_eq!(batch_count_text(1), "1 skill selected");
        assert_eq!(batch_count_text(7), "7 skills selected");
        assert!(!batch_bar_visible(0));
        assert!(!batch_bar_visible(1));
        assert!(batch_bar_visible(2));
    }

    #[test]
    fn fake_references_via_source_trait() {
        let mut source = InMemoryLibrarySource::new(filter_fixture());
        assert!(source.references_for("a").is_empty());
        source.set_references_for("a", vec!["beta-skill".to_string()]);
        assert_eq!(source.references_for("a"), ["beta-skill"]);
        assert!(source.references_for("missing").is_empty());
        // Demo seed carries references for the screenshot/demo rows.
        let demo = InMemoryLibrarySource::demo();
        assert_eq!(
            demo.references_for("pdf-processing"),
            ["web-research", "documentation-writing"]
        );
    }

    fn synthetic_png(width: u32, height: u32) -> Vec<u8> {
        let mut img = image::RgbaImage::new(width, height);
        for (x, y, pixel) in img.enumerate_pixels_mut() {
            *pixel = image::Rgba([(x * 20) as u8, (y * 30) as u8, 128, 255]);
        }
        let mut bytes: Vec<u8> = Vec::new();
        image::DynamicImage::ImageRgba8(img)
            .write_to(
                &mut std::io::Cursor::new(&mut bytes),
                image::ImageFormat::Png,
            )
            .unwrap();
        bytes
    }

    #[test]
    fn clamp_crop_bounds_and_minimums() {
        assert_eq!(clamp_crop(100, 50, 10, 5, 40, 20), (10, 5, 40, 20));
        // Oversize clamps to full frame, origin to 0.
        assert_eq!(clamp_crop(100, 50, 10, 5, 999, 999), (0, 0, 100, 50));
        // Origin past the edge slides back so the rect fits.
        assert_eq!(clamp_crop(100, 50, 90, 45, 40, 20), (60, 30, 40, 20));
        // Negative origin + zero size -> 1px minimum at 0.
        assert_eq!(clamp_crop(100, 50, -5, -1, 0, 0), (0, 0, 1, 1));
        assert_eq!(clamp_crop(0, 0, 5, 5, 5, 5), (0, 0, 1, 1));
    }

    #[test]
    fn crop_and_redact_on_synthetic_image() {
        let png = synthetic_png(8, 4);

        let cropped = crop_image(&png, (2, 1, 4, 2)).unwrap();
        let decoded = image::load_from_memory(&cropped).unwrap();
        assert_eq!((decoded.width(), decoded.height()), (4, 2));
        // Top-left pixel is the source pixel at (2, 1): r=40, g=30.
        let px = decoded.to_rgba8().get_pixel(0, 0).0;
        assert_eq!(px, [40, 30, 128, 255]);

        // Out-of-bounds crop clamps instead of failing.
        let clamped = crop_image(&png, (100, 100, 100, 100)).unwrap();
        let decoded = image::load_from_memory(&clamped).unwrap();
        assert_eq!((decoded.width(), decoded.height()), (8, 4));

        // Redaction: inside rect black, outside unchanged.
        let redacted = apply_redactions(&png, &[(2, 1, 3, 2)]).unwrap();
        let decoded = image::load_from_memory(&redacted).unwrap().to_rgba8();
        assert_eq!(decoded.get_pixel(2, 1).0, [0, 0, 0, 255]);
        assert_eq!(decoded.get_pixel(4, 2).0, [0, 0, 0, 255]);
        assert_eq!(
            decoded.get_pixel(5, 1).0,
            [100, 30, 128, 255],
            "outside rect unchanged"
        );
        assert_eq!(decoded.get_pixel(0, 0).0, [0, 0, 128, 255]);

        // Empty rect list round-trips dimensions; garbage input errors.
        let untouched = apply_redactions(&png, &[]).unwrap();
        let decoded = image::load_from_memory(&untouched).unwrap();
        assert_eq!((decoded.width(), decoded.height()), (8, 4));
        assert!(crop_image(b"not a png", (0, 0, 1, 1)).is_err());
        assert!(apply_redactions(b"junk", &[(0, 0, 1, 1)]).is_err());

        // Fraction -> pixel conversion clamps into bounds.
        assert_eq!(
            fraction_rect_to_px((0.25, 0.25, 0.5, 0.5), 8, 4),
            (2, 1, 4, 2)
        );
        assert_eq!(
            fraction_rect_to_px((0.9, 0.9, 0.5, 0.5), 8, 4),
            (4, 2, 4, 2)
        );
    }

    #[test]
    fn isolate_color_keeps_close_greys_the_rest() {
        // 4x1: target, within tolerance, far colour, near-grey.
        let mut img = image::RgbaImage::new(4, 1);
        img.put_pixel(0, 0, image::Rgba([200, 40, 40, 255]));
        img.put_pixel(1, 0, image::Rgba([190, 50, 55, 255]));
        img.put_pixel(2, 0, image::Rgba([40, 40, 220, 255]));
        img.put_pixel(3, 0, image::Rgba([90, 90, 90, 128]));
        let mut bytes: Vec<u8> = Vec::new();
        image::DynamicImage::ImageRgba8(img)
            .write_to(
                &mut std::io::Cursor::new(&mut bytes),
                image::ImageFormat::Png,
            )
            .unwrap();

        let isolated = isolate_color(&bytes, (200, 40, 40), 48).unwrap();
        let decoded = image::load_from_memory(&isolated).unwrap().to_rgba8();
        // Exact target unchanged; within-tolerance unchanged.
        assert_eq!(decoded.get_pixel(0, 0).0, [200, 40, 40, 255]);
        assert_eq!(decoded.get_pixel(1, 0).0, [190, 50, 55, 255]);
        // Far pixel: 25% original + 75% grey(0.299*40+0.587*40+0.114*220 = 60.5 -> 61):
        // r: .25*40+.75*61 = 55.75 -> 56; g same 56; b: .25*220+.75*61 = 100.75 -> 101.
        assert_eq!(decoded.get_pixel(2, 0).0, [56, 56, 101, 255]);
        // Grey pixel: grey value == itself, stays; alpha preserved.
        assert_eq!(decoded.get_pixel(3, 0).0, [90, 90, 90, 128]);

        assert!(isolate_color(b"junk", (0, 0, 0), 48).is_err());
    }

    #[test]
    fn annotation_texts_shapes_and_display_indices() {
        use serde_json::json;
        // Array of objects/strings: text wins, label fallback, blanks skipped.
        let value = json!([
            {"text": "first", "created_at": 1},
            "second",
            {"label": "third"},
            {"points": [1, 2]},
            "",
            42,
            null
        ]);
        assert_eq!(
            annotation_texts(&value),
            ["first", "second", "third", "{\"points\":[1,2]}", "42"]
        );
        // Display indices map back to array positions (blank/null skipped).
        assert_eq!(annotation_display_indices(&value), [0, 1, 2, 3, 5]);

        // Legacy bare object / string shapes.
        assert_eq!(annotation_texts(&json!({"text": "legacy"})), ["legacy"]);
        assert_eq!(annotation_texts(&json!("bare string")), ["bare string"]);
        assert_eq!(
            annotation_texts(&json!({"points": []})),
            ["{\"points\":[]}"]
        );
        assert_eq!(annotation_texts(&json!(null)), Vec::<String>::new());
        assert_eq!(annotation_texts(&json!([])), Vec::<String>::new());
        assert_eq!(
            annotation_display_indices(&json!({"text": "x"})),
            Vec::<usize>::new()
        );
    }

    #[test]
    fn fake_annotations_and_record_history() {
        let mut source = InMemoryLibrarySource::demo();
        assert_eq!(
            source.annotations_for("pdf-processing"),
            ["Check the merge order with legal."]
        );
        source
            .add_annotation("pdf-processing", "  Second note  ")
            .unwrap();
        assert_eq!(source.annotations_for("pdf-processing")[1], "Second note");
        assert!(source.add_annotation("pdf-processing", " ").is_err());
        assert!(source.add_annotation("no-such", "x").is_err());
        source.remove_annotation("pdf-processing", 0).unwrap();
        assert_eq!(source.annotations_for("pdf-processing"), ["Second note"]);
        assert!(source.remove_annotation("pdf-processing", 5).is_err());

        source.record_history("/copied/path");
        assert_eq!(source.recorded_copies(), ["/copied/path".to_string()]);
    }

    #[test]
    fn fake_opener_records_and_scripts_errors() {
        let opener = FakeOpener::new();
        opener.reveal(Path::new("/x/y/SKILL.md")).unwrap();
        opener.open_path(Path::new("/x/y")).unwrap();
        assert_eq!(opener.revealed(), [PathBuf::from("/x/y/SKILL.md")]);
        assert_eq!(opener.opened(), [PathBuf::from("/x/y")]);

        let failing = FakeOpener::failing("xdg-open not found");
        let error = failing.reveal(Path::new("/x")).unwrap_err();
        assert!(error.to_string().contains("xdg-open not found"), "{error}");
        assert!(failing.revealed().is_empty());
    }
}
