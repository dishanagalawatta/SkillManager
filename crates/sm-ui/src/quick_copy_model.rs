//! View-model types for the QuickCopy page (lane 04c, spec F3).
//!
//! QuickCopy is the fast path: pick a project, pick a client format,
//! copy a skill reference in per-client syntax. The view is driven by
//! the small [`QuickCopySource`] trait defined here (mirroring the
//! Library's `LibrarySource` pattern): the production implementation
//! is `crate::store_source::StoreQuickCopySource` (Store-backed reads,
//! `copy()` delegating to the injected `ClipboardPort`);
//! [`InMemoryQuickCopySource`] remains the DEMO fake for tests/dev.
//!
//! Everything here is pure data/logic (no GTK objects, no real
//! clipboard), so it is fully unit-testable headless.

use std::collections::BTreeMap;

use sm_core::formats::{ClientKind, format_reference};

/// One project in the QuickCopy project dropdown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuickProjectRow {
    pub id: String,
    pub name: String,
}

impl QuickProjectRow {
    pub fn new(id: &str, name: &str) -> Self {
        Self {
            id: id.to_string(),
            name: name.to_string(),
        }
    }
}

/// One copyable skill row under the selected project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuickSkillRow {
    pub id: String,
    pub name: String,
    pub canonical_path: String,
    /// Owning project id (string form), if any.
    pub project_id: Option<String>,
}

impl QuickSkillRow {
    pub fn new(id: &str, name: &str, canonical_path: &str) -> Self {
        Self {
            id: id.to_string(),
            name: name.to_string(),
            canonical_path: canonical_path.to_string(),
            project_id: None,
        }
    }

    pub fn with_project(mut self, project_id: &str) -> Self {
        self.project_id = Some(project_id.to_string());
        self
    }
}

/// Repo-wide sync summary for one project (Deploy overview).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SyncSummary {
    /// Owning project id (string form; empty in pure-helper tests).
    pub project_id: String,
    pub project_name: String,
    /// Names of stale skills (all of them; the UI caps the listing).
    pub stale_names: Vec<String>,
    pub up_to_date: usize,
    pub missing: usize,
}

impl SyncSummary {
    pub fn stale_count(&self) -> usize {
        self.stale_names.len()
    }
}

/// Fold one project's surgical-sync entries into a summary. Pure.
pub fn summarize_sync(project_name: &str, entries: &[sm_core::git_sync::SyncEntry]) -> SyncSummary {
    use sm_core::git_sync::SyncAction;
    let mut summary = SyncSummary {
        project_id: String::new(),
        project_name: project_name.to_string(),
        stale_names: Vec::new(),
        up_to_date: 0,
        missing: 0,
    };
    for entry in entries {
        match entry.action {
            SyncAction::UpToDate => summary.up_to_date += 1,
            SyncAction::Stale => summary.stale_names.push(entry.skill.name.clone()),
            SyncAction::MissingDest => summary.missing += 1,
        }
    }
    summary
}

/// Stale skill names for display, capped at `cap` with a trailing
/// ellipsis marker when truncated. Pure.
pub fn sync_stale_names_text(names: &[String], cap: usize) -> String {
    if names.len() <= cap {
        names.join(", ")
    } else {
        format!("{}…", names[..cap].join(", "))
    }
}

/// Friendly pull outcome from before/after short HEADs. Pure.
pub fn pull_status_text(before: Option<&str>, after: Option<&str>) -> String {
    match (before, after) {
        (Some(b), Some(a)) if b != a => format!("Updated {b} → {a}"),
        (Some(b), _) => format!("Already up to date ({b})"),
        (None, Some(a)) => format!("Updated → {a}"),
        (None, None) => "Already up to date.".to_string(),
    }
}

/// One-line repo-wide headline for the status line/toast. Pure.
pub fn sync_overview_headline(summaries: &[SyncSummary]) -> String {
    let stale: usize = summaries.iter().map(SyncSummary::stale_count).sum();
    let up_to_date: usize = summaries.iter().map(|s| s.up_to_date).sum();
    let missing: usize = summaries.iter().map(|s| s.missing).sum();
    format!(
        "Checked {} project(s): {stale} stale, {up_to_date} up to date, {missing} not deployed.",
        summaries.len()
    )
}

/// Full repo-wide overview text: one headline per project, with the
/// stale skill names (capped at 5) listed under projects that have
/// any. Pure.
pub fn sync_overview_text(summaries: &[SyncSummary]) -> String {
    let mut lines: Vec<String> = Vec::new();
    for summary in summaries {
        lines.push(sync_summary_text(summary));
        if !summary.stale_names.is_empty() {
            lines.push(format!(
                "  Stale: {}",
                sync_stale_names_text(&summary.stale_names, 5)
            ));
        }
    }
    lines.join("\n")
}

/// Headline line for a project summary. Pure.
pub fn sync_summary_text(summary: &SyncSummary) -> String {
    format!(
        "{}: {} stale, {} up to date, {} not deployed",
        summary.project_name,
        summary.stale_count(),
        summary.up_to_date,
        summary.missing
    )
}

/// Data source for the QuickCopy view.
///
/// `copy` returns the error verbatim-displayable by the view's status
/// line (production wiring maps `ClipboardPort` errors to `String` via
/// `Display`). Implementations must never be exercised against a real
/// clipboard in tests — use the in-memory fake.
pub trait QuickCopySource {
    /// All projects, in dropdown display order.
    fn projects(&self) -> Vec<QuickProjectRow>;

    /// Skills belonging to `project_id` (unknown id -> empty).
    fn skills_for(&self, project_id: &str) -> Vec<QuickSkillRow>;

    /// Copy `text` (a formatted skill reference) to the clipboard.
    fn copy(&mut self, text: &str) -> Result<(), String>;

    /// Every skill across all projects (deploy picker), de-duplicated
    /// by id, in source order.
    fn all_skills(&self) -> Vec<QuickSkillRow>;

    /// Deploy one skill into a project (copy or symlink).
    /// Returns the destination path display string.
    fn deploy(&mut self, skill_id: &str, project_id: &str, symlink: bool)
    -> Result<String, String>;

    /// Sync status of one skill in one project, as display text
    /// (see [`sync_status_text`]).
    fn check_sync(&self, skill_id: &str, project_id: &str) -> Result<String, String>;

    /// Repo-wide sync overview: one summary per project (sorted by
    /// project name in implementations).
    fn sync_summaries(&self) -> Vec<SyncSummary>;

    /// Git-pull one project: returns friendly status text
    /// (`"Updated aaa → bbb"` / `"Already up to date (…)"`), or an
    /// error (`"not a git repository"` when the project has no
    /// `.git`).
    fn pull_project(&mut self, project_id: &str) -> Result<String, String>;

    /// Recent clipboard-history entries, newest first (at most
    /// `limit`).
    fn history(&self, limit: usize) -> Vec<HistoryRow>;

    /// Copy a history entry's text to the clipboard again (and
    /// record it anew, refreshing its recency).
    fn copy_history_text(&mut self, text: &str) -> Result<(), String>;

    /// Forget every history entry.
    fn clear_history(&mut self);
}

/// One clipboard-history row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryRow {
    pub text: String,
    /// Unix seconds.
    pub created_at: i64,
}

/// Format unix seconds as UTC `HH:MM` (manual arithmetic — no
/// chrono dependency; local offset is NOT applied, noted). Pure.
pub fn format_time(secs: i64) -> String {
    let day = secs.rem_euclid(86_400);
    format!("{:02}:{:02}", day / 3600, (day % 3600) / 60)
}

/// One-line history preview: first line, trimmed, ellipsised after
/// 60 chars. Pure.
pub fn history_preview(text: &str) -> String {
    let first = text.lines().next().unwrap_or("").trim();
    if first.chars().count() <= 60 {
        first.to_string()
    } else {
        let mut out: String = first.chars().take(60).collect();
        out.push('…');
        out
    }
}

/// One recorded fake deploy (see [`InMemoryQuickCopySource::deploys`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeployRecord {
    pub skill_id: String,
    pub project_id: String,
    pub symlink: bool,
}

/// Map a core sync verdict to its status-line sentence. Pure.
pub fn sync_status_text(action: sm_core::git_sync::SyncAction) -> &'static str {
    match action {
        sm_core::git_sync::SyncAction::UpToDate => "Up to date.",
        sm_core::git_sync::SyncAction::Stale => "Stale — deploy to refresh.",
        sm_core::git_sync::SyncAction::MissingDest => "Not deployed yet.",
    }
}

/// Build the reference string for `skill` in `client`'s syntax by
/// delegating to `sm_core::formats::format_reference`. Pure.
pub fn reference_for(skill: &QuickSkillRow, client: ClientKind) -> String {
    format_reference(&skill.name, &skill.canonical_path, client)
}

/// Pill index -> client kind, over [`ClientKind::ALL`] order.
/// Out-of-range indices yield `None` (never panic, never guess).
pub fn client_from_index(index: usize) -> Option<ClientKind> {
    ClientKind::ALL.get(index).copied()
}

/// Client kind -> pill index, over [`ClientKind::ALL`] order.
pub fn index_of_client(client: ClientKind) -> usize {
    ClientKind::ALL
        .iter()
        .position(|kind| *kind == client)
        .expect("every ClientKind is in ALL")
}

/// Embedded brand logo for a format pill (see `assets/clients/`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClientLogo {
    /// 96×96 RGBA PNG bytes (embedded at compile time).
    pub bytes: &'static [u8],
    /// Marks rendered in white (Codex/Cursor/OpenCode) need a dark
    /// chip background to be visible; brand-coloured marks sit on
    /// transparent.
    pub dark_chip: bool,
}

const LOGO_CLAUDE: &[u8] = include_bytes!("../assets/clients/claude.png");
const LOGO_CODEX: &[u8] = include_bytes!("../assets/clients/codex.png");
const LOGO_CURSOR: &[u8] = include_bytes!("../assets/clients/cursor.png");
const LOGO_OPENCODE: &[u8] = include_bytes!("../assets/clients/opencode.png");
const LOGO_GEMINI: &[u8] = include_bytes!("../assets/clients/gemini.png");
const LOGO_ANTIGRAVITY: &[u8] = include_bytes!("../assets/clients/antigravity.png");

/// The embedded logo for a client kind. Pure (byte constants only).
pub fn client_logo(client: ClientKind) -> ClientLogo {
    match client {
        ClientKind::ClaudeCode => ClientLogo {
            bytes: LOGO_CLAUDE,
            dark_chip: false,
        },
        ClientKind::Codex => ClientLogo {
            bytes: LOGO_CODEX,
            dark_chip: true,
        },
        ClientKind::Cursor => ClientLogo {
            bytes: LOGO_CURSOR,
            dark_chip: true,
        },
        ClientKind::OpenCode => ClientLogo {
            bytes: LOGO_OPENCODE,
            dark_chip: true,
        },
        ClientKind::GeminiCli => ClientLogo {
            bytes: LOGO_GEMINI,
            dark_chip: false,
        },
        ClientKind::Antigravity => ClientLogo {
            bytes: LOGO_ANTIGRAVITY,
            dark_chip: false,
        },
    }
}

/// Status-line text for a copy attempt: `Copied: <reference>` on
/// success, the error string verbatim on failure. Pure.
pub fn copy_status_for(result: &Result<(), String>, reference: &str) -> String {
    match result {
        Ok(()) => format!("Copied: {reference}"),
        Err(error) => error.clone(),
    }
}

/// DEMO ONLY — in-memory [`QuickCopySource`] fake for lane 04c.
///
/// Seeded with 2 projects and 3 skills each (realistic paths). `copy`
/// records every successfully copied text (see [`Self::copied_texts`]);
/// `fail_copies_with` scripts a verbatim failure for status-line tests.
pub struct InMemoryQuickCopySource {
    projects: Vec<QuickProjectRow>,
    skills_by_project: BTreeMap<String, Vec<QuickSkillRow>>,
    copied: Vec<String>,
    deploys: Vec<DeployRecord>,
    fail_with: Option<String>,
    /// Newest-first clipboard history (mirrors the store's 50 cap).
    history: Vec<HistoryRow>,
    /// Project ids passed to `pull_project`, in order.
    pulls: Vec<String>,
}

impl InMemoryQuickCopySource {
    pub fn new(
        projects: Vec<QuickProjectRow>,
        skills_by_project: BTreeMap<String, Vec<QuickSkillRow>>,
    ) -> Self {
        Self {
            projects,
            skills_by_project,
            copied: Vec::new(),
            deploys: Vec::new(),
            fail_with: None,
            history: Vec::new(),
            pulls: Vec::new(),
        }
    }

    /// Every project id passed to `pull_project`, in order.
    pub fn pulls(&self) -> &[String] {
        &self.pulls
    }

    fn record_history_text(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() as i64);
        self.history.insert(
            0,
            HistoryRow {
                text: text.to_string(),
                created_at: secs,
            },
        );
        self.history.truncate(50);
    }

    /// The demo seed set used by dev runs until the integrator wires
    /// the Store-backed source + `ClipboardPort` delegation.
    pub fn demo() -> Self {
        Self::new(demo_projects(), demo_skills())
    }

    /// Script every subsequent `copy` to fail with `message` verbatim
    /// (records nothing). Test/dev affordance for the status line.
    pub fn fail_copies_with(&mut self, message: &str) {
        self.fail_with = Some(message.to_string());
    }

    /// Every text successfully copied so far, in order.
    pub fn copied_texts(&self) -> &[String] {
        &self.copied
    }

    /// Every deploy recorded so far, in order.
    pub fn deploys(&self) -> &[DeployRecord] {
        &self.deploys
    }
}

impl Default for InMemoryQuickCopySource {
    fn default() -> Self {
        Self::demo()
    }
}

impl QuickCopySource for InMemoryQuickCopySource {
    fn projects(&self) -> Vec<QuickProjectRow> {
        self.projects.clone()
    }

    fn skills_for(&self, project_id: &str) -> Vec<QuickSkillRow> {
        self.skills_by_project
            .get(project_id)
            .cloned()
            .unwrap_or_default()
    }

    fn copy(&mut self, text: &str) -> Result<(), String> {
        if let Some(error) = &self.fail_with {
            return Err(error.clone());
        }
        self.copied.push(text.to_string());
        self.record_history_text(text);
        Ok(())
    }

    fn history(&self, limit: usize) -> Vec<HistoryRow> {
        self.history.iter().take(limit).cloned().collect()
    }

    fn copy_history_text(&mut self, text: &str) -> Result<(), String> {
        self.copy(text)
    }

    fn clear_history(&mut self) {
        self.history.clear();
    }

    fn all_skills(&self) -> Vec<QuickSkillRow> {
        let mut seen = std::collections::BTreeSet::new();
        let mut out = Vec::new();
        for skills in self.skills_by_project.values() {
            for skill in skills {
                if seen.insert(skill.id.clone()) {
                    out.push(skill.clone());
                }
            }
        }
        out
    }

    fn deploy(
        &mut self,
        skill_id: &str,
        project_id: &str,
        symlink: bool,
    ) -> Result<String, String> {
        self.deploys.push(DeployRecord {
            skill_id: skill_id.to_string(),
            project_id: project_id.to_string(),
            symlink,
        });
        Ok(format!("/{project_id}/.agents/skills/{skill_id}"))
    }

    fn check_sync(&self, _skill_id: &str, _project_id: &str) -> Result<String, String> {
        Ok("Up to date (demo)".to_string())
    }

    fn pull_project(&mut self, project_id: &str) -> Result<String, String> {
        self.pulls.push(project_id.to_string());
        Ok("Already up to date (demo)".to_string())
    }

    fn sync_summaries(&self) -> Vec<SyncSummary> {
        vec![
            SyncSummary {
                project_id: "dotfiles".to_string(),
                project_name: "dotfiles".to_string(),
                stale_names: vec!["old-ci-scripts".to_string()],
                up_to_date: 2,
                missing: 1,
            },
            SyncSummary {
                project_id: "monorepo".to_string(),
                project_name: "monorepo".to_string(),
                stale_names: Vec::new(),
                up_to_date: 3,
                missing: 0,
            },
        ]
    }
}

/// DEMO seed projects (see [`InMemoryQuickCopySource`]).
pub fn demo_projects() -> Vec<QuickProjectRow> {
    vec![
        QuickProjectRow::new("dotfiles", "dotfiles"),
        QuickProjectRow::new("monorepo", "monorepo"),
    ]
}

/// DEMO seed skills keyed by project id (see [`InMemoryQuickCopySource`]).
pub fn demo_skills() -> BTreeMap<String, Vec<QuickSkillRow>> {
    fn s(slug: &str) -> QuickSkillRow {
        QuickSkillRow::new(slug, slug, &format!("~/.agents/skills/{slug}/SKILL.md"))
    }

    let mut map = BTreeMap::new();
    map.insert(
        "dotfiles".to_string(),
        vec![
            s("commit-messages").with_project("dotfiles"),
            s("shell-aliases").with_project("dotfiles"),
            s("git-config-helpers").with_project("dotfiles"),
        ],
    );
    map.insert(
        "monorepo".to_string(),
        vec![
            s("code-review").with_project("monorepo"),
            s("test-runner").with_project("monorepo"),
            s("release-notes"),
        ],
    );
    map
}

#[cfg(test)]
mod tests {
    use super::*;

    fn skill() -> QuickSkillRow {
        QuickSkillRow::new(
            "demo",
            "demo-skill",
            "/home/tester/.agents/skills/demo-skill/SKILL.md",
        )
    }

    #[test]
    fn reference_for_delegates_per_client_syntax() {
        let skill = skill();
        let path = "/home/tester/.agents/skills/demo-skill/SKILL.md";
        assert_eq!(reference_for(&skill, ClientKind::ClaudeCode), path);
        assert_eq!(reference_for(&skill, ClientKind::Cursor), path);
        assert_eq!(
            reference_for(&skill, ClientKind::Codex),
            "[$demo-skill](/home/tester/.agents/skills/demo-skill/SKILL.md)"
        );
        assert_eq!(reference_for(&skill, ClientKind::OpenCode), "/demo-skill");
        assert_eq!(
            reference_for(&skill, ClientKind::Antigravity),
            "/demo-skill"
        );
        assert_eq!(
            reference_for(&skill, ClientKind::GeminiCli),
            "@/home/tester/.agents/skills/demo-skill/SKILL.md"
        );
    }

    #[test]
    fn client_index_mapping_round_trips_and_bounds() {
        for (index, kind) in ClientKind::ALL.iter().enumerate() {
            assert_eq!(client_from_index(index), Some(*kind));
            assert_eq!(index_of_client(*kind), index);
        }
        assert_eq!(client_from_index(0), Some(ClientKind::ClaudeCode));
        assert_eq!(client_from_index(ClientKind::ALL.len()), None);
        assert_eq!(client_from_index(usize::MAX), None);
    }

    #[test]
    fn copy_status_success_and_verbatim_error() {
        assert_eq!(
            copy_status_for(&Ok(()), "/some/path/SKILL.md"),
            "Copied: /some/path/SKILL.md"
        );
        assert_eq!(
            copy_status_for(&Err("wl-copy exited 1".to_string()), "/ignored"),
            "wl-copy exited 1"
        );
    }

    #[test]
    fn demo_seed_projects_and_skills() {
        let source = InMemoryQuickCopySource::demo();
        let projects = source.projects();
        assert_eq!(projects.len(), 2);
        for project in &projects {
            let skills = source.skills_for(&project.id);
            assert!(
                (3..=4).contains(&skills.len()),
                "project {} should have 3-4 demo skills, got {}",
                project.id,
                skills.len()
            );
            for skill in &skills {
                assert!(!skill.name.is_empty() && !skill.canonical_path.is_empty());
            }
        }
        assert!(source.skills_for("no-such-project").is_empty());
    }

    #[test]
    fn demo_copy_records_texts_in_order() {
        let mut source = InMemoryQuickCopySource::demo();
        source.copy("/first").unwrap();
        source.copy("[$second](/path)").unwrap();
        assert_eq!(source.copied_texts().len(), 2);
        assert_eq!(source.copied_texts()[0], "/first");
        assert_eq!(source.copied_texts()[1], "[$second](/path)");
    }

    #[test]
    fn demo_copy_scripted_failure_records_nothing() {
        let mut source = InMemoryQuickCopySource::demo();
        source.fail_copies_with("clipboard unavailable (demo)");
        assert_eq!(
            source.copy("/never").unwrap_err(),
            "clipboard unavailable (demo)"
        );
        assert!(source.copied_texts().is_empty());
    }

    #[test]
    fn client_logo_covers_all_six_clients() {
        // Every client has embedded, non-trivial PNG bytes.
        for kind in ClientKind::ALL {
            let logo = client_logo(kind);
            assert!(
                logo.bytes.len() > 100,
                "{kind:?} logo suspiciously small: {} bytes",
                logo.bytes.len()
            );
            // PNG magic signature.
            assert_eq!(&logo.bytes[0..4], b"\x89PNG", "{kind:?} not a PNG");
        }
        // Dark-chip set is exactly the white-recolored marks.
        assert!(!client_logo(ClientKind::ClaudeCode).dark_chip);
        assert!(client_logo(ClientKind::Codex).dark_chip);
        assert!(client_logo(ClientKind::Cursor).dark_chip);
        assert!(client_logo(ClientKind::OpenCode).dark_chip);
        assert!(!client_logo(ClientKind::GeminiCli).dark_chip);
        assert!(!client_logo(ClientKind::Antigravity).dark_chip);
        let dark_count = ClientKind::ALL
            .iter()
            .filter(|kind| client_logo(**kind).dark_chip)
            .count();
        assert_eq!(dark_count, 3);
        // Logos are distinct assets per client.
        let mut samples: Vec<&[u8]> = ClientKind::ALL
            .iter()
            .map(|k| client_logo(*k).bytes)
            .collect();
        samples.sort_unstable();
        samples.dedup();
        assert_eq!(samples.len(), 6);
    }

    #[test]
    fn sync_status_text_maps_every_action() {
        use sm_core::git_sync::SyncAction;
        assert_eq!(sync_status_text(SyncAction::UpToDate), "Up to date.");
        assert_eq!(
            sync_status_text(SyncAction::Stale),
            "Stale — deploy to refresh."
        );
        assert_eq!(
            sync_status_text(SyncAction::MissingDest),
            "Not deployed yet."
        );
    }

    #[test]
    fn summarize_sync_counts_actions_and_names_stale() {
        use sm_core::git_sync::{SyncAction, SyncEntry};
        use sm_domain::{SkillId, SkillMeta};
        use std::path::PathBuf;

        fn entry(name: &str, action: SyncAction) -> SyncEntry {
            SyncEntry {
                skill: SkillMeta {
                    id: SkillId::new(),
                    canonical_path: PathBuf::from(format!("/src/{name}/SKILL.md")),
                    name: name.to_string(),
                    description: String::new(),
                    project_id: None,
                    version: None,
                    tags: Vec::new(),
                    category: String::new(),
                },
                source_dir: PathBuf::from(format!("/src/{name}")),
                dest_dir: PathBuf::from(format!("/dst/{name}")),
                action,
            }
        }

        let entries = vec![
            entry("alpha", SyncAction::UpToDate),
            entry("beta", SyncAction::Stale),
            entry("gamma", SyncAction::Stale),
            entry("delta", SyncAction::MissingDest),
        ];
        let summary = summarize_sync("proj", &entries);
        assert_eq!(summary.project_name, "proj");
        assert_eq!(summary.stale_names, ["beta", "gamma"]);
        assert_eq!(summary.stale_count(), 2);
        assert_eq!(summary.up_to_date, 1);
        assert_eq!(summary.missing, 1);
        assert_eq!(
            sync_summary_text(&summary),
            "proj: 2 stale, 1 up to date, 1 not deployed"
        );
        // Empty plan -> zeroed summary, no panic.
        let empty = summarize_sync("zero", &[]);
        assert_eq!(empty.stale_count(), 0);
        assert_eq!(empty.up_to_date + empty.missing, 0);
    }

    #[test]
    fn sync_overview_text_caps_stale_listing_and_headline_totals() {
        let many: Vec<String> = (0..7).map(|i| format!("skill-{i}")).collect();
        let summaries = vec![
            SyncSummary {
                project_id: "dotfiles".to_string(),
                project_name: "dotfiles".to_string(),
                stale_names: many,
                up_to_date: 2,
                missing: 1,
            },
            SyncSummary {
                project_id: "monorepo".to_string(),
                project_name: "monorepo".to_string(),
                stale_names: Vec::new(),
                up_to_date: 3,
                missing: 0,
            },
        ];
        let text = sync_overview_text(&summaries);
        assert!(text.contains("dotfiles: 7 stale, 2 up to date, 1 not deployed"));
        // Capped at 5 names + ellipsis; skill-5/6 not listed.
        assert!(
            text.contains("skill-0, skill-1, skill-2, skill-3, skill-4…"),
            "{text}"
        );
        assert!(!text.contains("skill-5"), "{text}");
        assert!(text.contains("monorepo: 0 stale, 3 up to date, 0 not deployed"));
        assert_eq!(
            sync_overview_headline(&summaries),
            "Checked 2 project(s): 7 stale, 5 up to date, 1 not deployed."
        );
        assert_eq!(sync_stale_names_text(&[], 5), "");
        assert_eq!(sync_stale_names_text(&["a".to_string()], 5), "a");
    }

    #[test]
    fn history_helpers_format_time_and_preview() {
        assert_eq!(format_time(0), "00:00");
        assert_eq!(format_time(3_661), "01:01");
        assert_eq!(format_time(86_399), "23:59");
        assert_eq!(format_time(86_400 + 3_600), "01:00");
        assert_eq!(format_time(-1), "23:59");
        assert_eq!(format_time(1_700_000_000), "22:13");

        assert_eq!(history_preview("one line"), "one line");
        assert_eq!(history_preview("first\nsecond\n"), "first");
        assert_eq!(history_preview("  padded  \nrest"), "padded");
        assert_eq!(history_preview(""), "");
        let long = "x".repeat(70);
        let previewed = history_preview(&long);
        assert_eq!(previewed.chars().count(), 61);
        assert!(previewed.ends_with('…'));
    }

    #[test]
    fn fake_history_records_newest_first_and_caps() {
        let mut source = InMemoryQuickCopySource::demo();
        assert!(source.history(10).is_empty());
        source.copy("/first").unwrap();
        source.copy("/second\nmultiline").unwrap();
        let history = source.history(10);
        assert_eq!(history.len(), 2);
        assert_eq!(history[0].text, "/second\nmultiline", "newest first");
        assert_eq!(history[1].text, "/first");
        assert_eq!(source.history(1).len(), 1);

        // Re-copying a history entry records it anew at the front.
        source.copy_history_text("/first").unwrap();
        assert_eq!(source.history(10)[0].text, "/first");

        // Failed copies record nothing.
        source.fail_copies_with("nope");
        assert!(source.copy("/never").is_err());
        assert_eq!(source.history(10)[0].text, "/first");

        source.clear_history();
        assert!(source.history(10).is_empty());

        // 50-entry cap mirrors the store.
        let mut capped = InMemoryQuickCopySource::demo();
        for i in 0..55 {
            capped.copy(&format!("entry-{i}")).unwrap();
        }
        let history = capped.history(100);
        assert_eq!(history.len(), 50);
        assert_eq!(history[0].text, "entry-54");
        assert_eq!(history[49].text, "entry-5");
    }

    #[test]
    fn pull_status_text_covers_outcomes_and_fake_records() {
        assert_eq!(
            pull_status_text(Some("a1b2c3d"), Some("d4e5f6a")),
            "Updated a1b2c3d → d4e5f6a"
        );
        assert_eq!(
            pull_status_text(Some("a1b2c3d"), Some("a1b2c3d")),
            "Already up to date (a1b2c3d)"
        );
        assert_eq!(
            pull_status_text(Some("a1b2c3d"), None),
            "Already up to date (a1b2c3d)"
        );
        assert_eq!(pull_status_text(None, Some("d4e5f6a")), "Updated → d4e5f6a");
        assert_eq!(pull_status_text(None, None), "Already up to date.");

        let mut source = InMemoryQuickCopySource::demo();
        assert_eq!(
            source.pull_project("dotfiles").unwrap(),
            "Already up to date (demo)"
        );
        assert_eq!(source.pulls(), ["dotfiles".to_string()]);
    }

    #[test]
    fn fake_all_skills_deploy_and_check_sync() {
        let mut source = InMemoryQuickCopySource::demo();
        let all = source.all_skills();
        // 3 dotfiles + 3 monorepo demo skills, ids unique.
        assert_eq!(all.len(), 6);
        let mut ids: Vec<&str> = all.iter().map(|s| s.id.as_str()).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), 6);

        assert_eq!(
            source.check_sync("commit-messages", "dotfiles").unwrap(),
            "Up to date (demo)"
        );

        let dest = source.deploy("commit-messages", "dotfiles", true).unwrap();
        assert_eq!(dest, "/dotfiles/.agents/skills/commit-messages");
        assert_eq!(source.deploys().len(), 1);
        assert_eq!(source.deploys()[0].skill_id, "commit-messages");
        assert_eq!(source.deploys()[0].project_id, "dotfiles");
        assert!(source.deploys()[0].symlink);
    }
}
