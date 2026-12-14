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

use sm_domain::{ClipboardPort, DomainError, DomainResult};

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
}

impl LibraryRow {
    pub fn new(
        id: &str,
        name: &str,
        description: &str,
        path: &str,
        starred: bool,
        archived: bool,
    ) -> Self {
        Self {
            id: id.to_string(),
            name: name.to_string(),
            description: description.to_string(),
            path: path.to_string(),
            starred,
            archived,
        }
    }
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
}

impl InMemoryLibrarySource {
    pub fn new(rows: Vec<LibraryRow>) -> Self {
        Self { rows }
    }

    /// The demo seed set used by the running app until the integrator step.
    pub fn demo() -> Self {
        Self::new(demo_rows())
    }
}

impl Default for InMemoryLibrarySource {
    fn default() -> Self {
        Self::demo()
    }
}

impl LibrarySource for InMemoryLibrarySource {
    fn rows(&self) -> Vec<LibraryRow> {
        self.rows.clone()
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

/// DEMO seed rows (see [`InMemoryLibrarySource`]).
pub fn demo_rows() -> Vec<LibraryRow> {
    fn r(slug: &str, description: &str, starred: bool, archived: bool) -> LibraryRow {
        LibraryRow::new(
            slug,
            slug,
            description,
            &format!("~/.agents/skills/{slug}/SKILL.md"),
            starred,
            archived,
        )
    }

    vec![
        r(
            "pdf-processing",
            "Extract, merge and summarise PDF documents.",
            true,
            false,
        ),
        r(
            "web-research",
            "Search the web and summarise sources with citations.",
            true,
            false,
        ),
        r(
            "code-review",
            "Review diffs for bugs, style and missing tests.",
            false,
            false,
        ),
        r(
            "commit-messages",
            "Write clear Conventional Commits messages from a diff.",
            false,
            false,
        ),
        r(
            "documentation-writing",
            "Draft READMEs and runbooks from the code itself.",
            false,
            false,
        ),
        r(
            "spreadsheet-analysis",
            "Clean CSV files and build pivot summaries.",
            false,
            false,
        ),
        r(
            "image-generation",
            "Generate and edit images from text prompts.",
            true,
            false,
        ),
        r(
            "terminal-automation",
            "Script repeatable shell workflows safely.",
            false,
            false,
        ),
        r(
            "data-cleaning",
            "Normalise messy datasets before analysis.",
            false,
            false,
        ),
        r(
            "presentation-builder",
            "Turn an outline into a slide deck.",
            false,
            false,
        ),
        r(
            "email-drafting",
            "Draft polite, concise email replies.",
            false,
            false,
        ),
        r(
            "legacy-web-scraper",
            "Scrape legacy HTML pages that have no API.",
            false,
            true,
        ),
        r(
            "old-ci-scripts",
            "Maintain retired CI shell scripts.",
            false,
            true,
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
            ),
            LibraryRow::new(
                "b",
                "csv-cleaner",
                "Clean CSV files",
                "~/skills/csv-cleaner/SKILL.md",
                false,
                false,
            ),
            LibraryRow::new(
                "c",
                "old-scraper",
                "",
                "~/archive/old-scraper/SKILL.md",
                false,
                true,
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
}
