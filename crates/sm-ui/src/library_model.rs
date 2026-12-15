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

use std::sync::Mutex;

use sm_domain::{ClipboardPort, Collection, DomainError, DomainResult};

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
pub fn grouped_rows(rows: &[LibraryRow]) -> Vec<LibraryRow> {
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
            current = Some(category);
        }
        out.push(row);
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

/// DEMO ONLY — in-memory [`LibrarySource`] fake for lane 04b.
///
/// Seeded with realistic demo rows (starred/archived mix) so the real
/// Library view can be exercised without a database. Production injects
/// `crate::store_source::StoreLibrarySource` instead (see `crate::run`);
/// this fake remains for tests/dev.
pub struct InMemoryLibrarySource {
    rows: Vec<LibraryRow>,
    bodies: std::collections::BTreeMap<String, String>,
    collections: Vec<CollectionRow>,
    /// Demo membership by collection id -> project *names* (the fake
    /// rows carry names, not project ids — see `demo()`).
    collection_project_names: std::collections::BTreeMap<String, Vec<String>>,
    collection_filter: Option<String>,
}

impl InMemoryLibrarySource {
    pub fn new(rows: Vec<LibraryRow>) -> Self {
        Self {
            rows,
            bodies: std::collections::BTreeMap::new(),
            collections: Vec::new(),
            collection_project_names: std::collections::BTreeMap::new(),
            collection_filter: None,
        }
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

    fn collections(&self) -> Vec<CollectionRow> {
        self.collections.clone()
    }

    fn set_collection_filter(&mut self, id: Option<String>) {
        self.collection_filter = id;
    }

    fn project_options(&self) -> Vec<(String, String, String)> {
        demo_project_options()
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

/// Snap-to-Project capture/paste operations for the Library snap
/// dialog. Production impl (`crate::store_source::StoreSnapSource`)
/// delegates to the injected `ScreenshotPort` (portal) and
/// `PastePort` (ydotool via the platform input guard); tests use
/// [`FakeSnapSource`] — never a real screenshot or keystroke.
pub trait SnapSource: Send + Sync {
    /// Capture the full screen as PNG bytes.
    fn capture_png(&self) -> Result<Vec<u8>, String>;

    /// Paste into the currently focused window (platform-guarded).
    fn paste(&self) -> Result<(), String>;
}

/// Recording [`SnapSource`] fake for tests (never touches the real
/// screen or input). Script failures with `failing_capture` /
/// `failing_paste`; inspect `capture_count` / `paste_count`.
#[derive(Debug)]
pub struct FakeSnapSource {
    png: Vec<u8>,
    capture_error: Option<String>,
    paste_error: Option<String>,
    captures: Mutex<usize>,
    pastes: Mutex<usize>,
}

impl FakeSnapSource {
    pub fn new(png: Vec<u8>) -> Self {
        Self {
            png,
            capture_error: None,
            paste_error: None,
            captures: Mutex::new(0),
            pastes: Mutex::new(0),
        }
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
        let grouped = grouped_rows(&rows);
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
        assert!(grouped_rows(&[]).is_empty());
    }
}
