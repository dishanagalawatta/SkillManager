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
}

impl QuickSkillRow {
    pub fn new(id: &str, name: &str, canonical_path: &str) -> Self {
        Self {
            id: id.to_string(),
            name: name.to_string(),
            canonical_path: canonical_path.to_string(),
        }
    }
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
        }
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
        Ok(())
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
            s("commit-messages"),
            s("shell-aliases"),
            s("git-config-helpers"),
        ],
    );
    map.insert(
        "monorepo".to_string(),
        vec![s("code-review"), s("test-runner"), s("release-notes")],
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
