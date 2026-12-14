//! Store-backed [`LibrarySource`], [`QuickCopySource`],
//! `SettingsSource` and `TasksSource` — the production wiring for the
//! Library, QuickCopy and Settings pages (integrator follow-ups to
//! lanes 04b/04c/04d). `StoreSettingsSource` also implements the
//! Updates page's tiny `UpdatesSource` trait.
//!
//! `rows()` joins the `sm-domain` skill inventory (`SkillMeta`) with
//! per-skill user state (`UserSkillState`, which carries the
//! starred/archived flags; annotations are owned by other features and
//! ignored by this view). The mutators read-modify-write the state row
//! so flipping one flag preserves the other flag and any annotations.
//!
//! Error policy (deliberate): [`LibrarySource`] has no `Result` in its
//! signature, so store errors are swallowed — `rows()` yields an empty
//! list and the mutators become no-ops on failure (as they already are
//! for unknown/invalid ids). If the integrator later wants failures
//! surfaced in the UI, revisit the trait with a `Result`-returning
//! variant; do not change the signature silently (see lane report).

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use sm_core::{new_task, normalize_sorts, toggle_done};
use sm_domain::{
    ClipboardPort, Project, ProjectId, ProjectRepo, SkillId, SkillMeta, SkillRepo, TaskId,
    TaskRepo, UserSkillState,
};

use crate::library_model::{LibraryRow, LibrarySource};
use crate::quick_copy_model::{QuickCopySource, QuickProjectRow, QuickSkillRow};
use crate::settings_model::{
    ProjectRow, SettingsSource, app_version_string, project_rows as settings_project_rows,
    validate_project_input,
};
use crate::tasks_model::{TaskRow, TasksSource, task_rows};
use crate::updates::UpdatesSource;

/// Pure join of inventory + user state into display rows.
///
/// `states` is keyed by `SkillId` string form; a skill with no entry
/// gets the default state (unstarred, unarchived). Display order is
/// sorted by name, with path as a deterministic tiebreak.
pub fn rows_from(
    metas: &[SkillMeta],
    states: &BTreeMap<String, UserSkillState>,
) -> Vec<LibraryRow> {
    let mut rows: Vec<LibraryRow> = metas
        .iter()
        .map(|meta| {
            let state = states.get(&meta.id.to_string());
            LibraryRow {
                id: meta.id.to_string(),
                name: meta.name.clone(),
                description: meta.description.clone(),
                path: meta.canonical_path.display().to_string(),
                starred: state.is_some_and(|s| s.starred),
                archived: state.is_some_and(|s| s.archived),
            }
        })
        .collect();
    rows.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.path.cmp(&b.path)));
    rows
}

/// [`LibrarySource`] backed by a shared `sm-store` handle.
///
/// The caller (today: whoever invokes `crate::run` in `sm-app` once it
/// wires the GUI) opens the `Store` and passes `Arc::new(store)`.
pub struct StoreLibrarySource {
    store: Arc<sm_store::Store>,
}

impl StoreLibrarySource {
    pub fn new(store: Arc<sm_store::Store>) -> Self {
        Self { store }
    }

    /// Read-modify-write one flag on the skill's state row, preserving
    /// the other flag and the annotations JSON untouched.
    ///
    /// Invalid (unparseable) ids, store read errors and store write
    /// errors are all no-ops — see the module-level error policy.
    fn set_flag(&self, id: &str, starred: Option<bool>, archived: Option<bool>) {
        let Ok(uuid) = uuid::Uuid::parse_str(id) else {
            return;
        };
        let skill_id = SkillId(uuid);
        let Ok(mut state) = self.store.skill_state(skill_id) else {
            return;
        };
        if let Some(starred) = starred {
            state.starred = starred;
        }
        if let Some(archived) = archived {
            state.archived = archived;
        }
        // Intentionally swallowed (trait has no Result) — see module docs.
        let _ = self.store.set_skill_state(&state);
    }
}

impl LibrarySource for StoreLibrarySource {
    fn rows(&self) -> Vec<LibraryRow> {
        let Ok(metas) = self.store.list_skills(None) else {
            return Vec::new();
        };
        let mut states = BTreeMap::new();
        for meta in &metas {
            if let Ok(state) = self.store.skill_state(meta.id) {
                states.insert(meta.id.to_string(), state);
            }
        }
        rows_from(&metas, &states)
    }

    fn set_starred(&mut self, id: &str, starred: bool) {
        self.set_flag(id, Some(starred), None);
    }

    fn set_archived(&mut self, id: &str, archived: bool) {
        self.set_flag(id, None, Some(archived));
    }
}

/// Pure mapping: domain projects -> QuickCopy dropdown rows, sorted
/// by name (id tiebreak). Display order for the project dropdown.
pub fn project_rows(projects: &[Project]) -> Vec<QuickProjectRow> {
    let mut rows: Vec<QuickProjectRow> = projects
        .iter()
        .map(|project| QuickProjectRow {
            id: project.id.to_string(),
            name: project.name.clone(),
        })
        .collect();
    rows.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.id.cmp(&b.id)));
    rows
}

/// Pure mapping: inventory rows -> QuickCopy skill rows, sorted by
/// name (canonical path tiebreak).
pub fn skill_rows(metas: &[SkillMeta]) -> Vec<QuickSkillRow> {
    let mut rows: Vec<QuickSkillRow> = metas
        .iter()
        .map(|meta| QuickSkillRow {
            id: meta.id.to_string(),
            name: meta.name.clone(),
            canonical_path: meta.canonical_path.display().to_string(),
        })
        .collect();
    rows.sort_by(|a, b| {
        a.name
            .cmp(&b.name)
            .then_with(|| a.canonical_path.cmp(&b.canonical_path))
    });
    rows
}

/// [`QuickCopySource`] backed by a shared `sm-store` handle plus the
/// injected clipboard (production: `WlClipboard` from `sm-platform`,
/// handed in by the caller — `sm-ui` never depends on `sm-platform`).
///
/// Error policy mirrors [`StoreLibrarySource`]: store failures yield
/// empty lists (invalid/unknown project ids included); `copy` errors
/// are the exception — they surface verbatim via the trait's
/// `Result<(), String>` so the view's status line can show them.
pub struct StoreQuickCopySource {
    store: Arc<sm_store::Store>,
    clipboard: Arc<dyn ClipboardPort>,
}

impl StoreQuickCopySource {
    pub fn new(store: Arc<sm_store::Store>, clipboard: Arc<dyn ClipboardPort>) -> Self {
        Self { store, clipboard }
    }
}

impl QuickCopySource for StoreQuickCopySource {
    fn projects(&self) -> Vec<QuickProjectRow> {
        match self.store.list_projects() {
            Ok(projects) => project_rows(&projects),
            Err(_) => Vec::new(),
        }
    }

    fn skills_for(&self, project_id: &str) -> Vec<QuickSkillRow> {
        let Ok(uuid) = uuid::Uuid::parse_str(project_id) else {
            return Vec::new();
        };
        match self.store.list_skills(Some(ProjectId(uuid))) {
            Ok(metas) => skill_rows(&metas),
            Err(_) => Vec::new(),
        }
    }

    fn copy(&mut self, text: &str) -> Result<(), String> {
        // The trait takes `&mut self` but `ClipboardPort::set_text`
        // takes `&self` (implementations own their synchronization),
        // so no interior mutability is needed here.
        self.clipboard.set_text(text).map_err(|e| e.to_string())
    }
}

/// [`SettingsSource`] backed by a shared `sm-store` handle.
///
/// `portal_available` is probed by `sm-app` composition (via
/// `sm-platform`); this crate never probes the desktop itself.
/// Read errors yield an empty project list (same documented policy
/// as the other sources); write errors surface verbatim.
pub struct StoreSettingsSource {
    store: Arc<sm_store::Store>,
    portal_available: bool,
}

impl StoreSettingsSource {
    pub fn new(store: Arc<sm_store::Store>, portal_available: bool) -> Self {
        Self {
            store,
            portal_available,
        }
    }

    /// Index one project's skills via core discovery+upsert.
    /// Returns the indexed count; errors surface as `Display` text.
    fn refresh_project(&self, project: &Project) -> Result<usize, String> {
        let home =
            dirs::home_dir().ok_or_else(|| "could not determine home directory".to_string())?;
        let cwd = std::env::current_dir().map_err(|e| e.to_string())?;
        sm_core::refresh_project_skills(&*self.store, project, &home, &cwd)
            .map(|report| report.indexed)
            .map_err(|e| e.to_string())
    }
}

impl SettingsSource for StoreSettingsSource {
    fn projects(&self) -> Vec<ProjectRow> {
        match self.store.list_projects() {
            Ok(projects) => settings_project_rows(&projects),
            Err(_) => Vec::new(),
        }
    }

    fn add_project(&mut self, name: &str, path: &str) -> Result<usize, String> {
        validate_project_input(name, path).map_err(str::to_string)?;
        let name = name.trim().to_string();
        let project = Project {
            id: ProjectId::new(),
            name: name.clone(),
            path: PathBuf::from(path.trim()),
            alias: None,
        };
        // Insert failure: nothing was added — surface verbatim.
        self.store
            .insert_project(&project)
            .map_err(|e| e.to_string())?;
        // Insert succeeded: index now. A refresh failure does NOT
        // roll back the insert (the project exists and Rescan can
        // retry the idempotent upserts) — say exactly that.
        self.refresh_project(&project)
            .map_err(|e| format!("added '{name}' but indexing failed: {e} — use Rescan to retry"))
    }

    fn rescan_project(&mut self, id: &str) -> Result<usize, String> {
        let project_id = parse_project_id(id)?;
        let project = self.store.project(project_id).map_err(|e| e.to_string())?;
        self.refresh_project(&project)
    }

    fn remove_project(&mut self, id: &str) -> Result<(), String> {
        let project_id = parse_project_id(id)?;
        self.store
            .delete_project(project_id)
            .map_err(|e| e.to_string())
    }

    fn global_shortcuts_portal_available(&self) -> bool {
        self.portal_available
    }

    fn app_version(&self) -> String {
        app_version_string()
    }
}

/// The Updates page reads the version through this tiny trait; the
/// same Store-backed settings source satisfies both (composition
/// constructs two instances over one shared `Arc<Store>`).
impl UpdatesSource for StoreSettingsSource {
    fn app_version(&self) -> String {
        app_version_string()
    }
}

/// [`TasksSource`] backed by a shared `sm-store` handle, with task
/// rules (`new_task` / `toggle_done` / `normalize_sorts`) from
/// `sm-core`. Read errors yield empty lists; write errors surface
/// verbatim.
pub struct StoreTasksSource {
    store: Arc<sm_store::Store>,
}

impl StoreTasksSource {
    pub fn new(store: Arc<sm_store::Store>) -> Self {
        Self { store }
    }
}

impl TasksSource for StoreTasksSource {
    fn projects(&self) -> Vec<ProjectRow> {
        match self.store.list_projects() {
            Ok(projects) => settings_project_rows(&projects),
            Err(_) => Vec::new(),
        }
    }

    fn tasks_for(&self, project_id: &str) -> Vec<TaskRow> {
        let Ok(project_id) = parse_project_id(project_id) else {
            return Vec::new();
        };
        match self.store.tasks_for_project(project_id) {
            Ok(mut tasks) => {
                normalize_sorts(&mut tasks);
                task_rows(&tasks)
            }
            Err(_) => Vec::new(),
        }
    }

    fn add_task(&mut self, project_id: &str, title: &str) -> Result<(), String> {
        let project_id = parse_project_id(project_id)?;
        let task = new_task(project_id, title).map_err(|e| e.to_string())?;
        self.store.insert_task(&task).map_err(|e| e.to_string())
    }

    fn toggle_task(&mut self, id: &str) -> Result<(), String> {
        let task_id = parse_task_id(id)?;
        // TaskRepo has no by-id getter: locate the task across
        // projects (project counts are small), flip via core rules,
        // write back.
        let projects = self.store.list_projects().map_err(|e| e.to_string())?;
        for project in &projects {
            let mut tasks = self
                .store
                .tasks_for_project(project.id)
                .map_err(|e| e.to_string())?;
            if let Some(task) = tasks.iter_mut().find(|t| t.id == task_id) {
                toggle_done(task);
                return self.store.update_task(task).map_err(|e| e.to_string());
            }
        }
        Err(format!("task not found: {id}"))
    }
}

fn parse_project_id(id: &str) -> Result<ProjectId, String> {
    uuid::Uuid::parse_str(id)
        .map(ProjectId)
        .map_err(|_| format!("invalid project id: {id}"))
}

fn parse_task_id(id: &str) -> Result<TaskId, String> {
    uuid::Uuid::parse_str(id)
        .map(TaskId)
        .map_err(|_| format!("invalid task id: {id}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library_model::FakeClipboard;
    use sm_domain::SkillUpsert;
    use std::path::PathBuf;

    fn meta(name: &str, id: SkillId, path: &str, description: &str) -> SkillMeta {
        SkillMeta {
            id,
            canonical_path: PathBuf::from(path),
            name: name.to_string(),
            description: description.to_string(),
            project_id: None,
        }
    }

    fn state(skill_id: SkillId, starred: bool, archived: bool) -> UserSkillState {
        UserSkillState {
            skill_id,
            starred,
            archived,
            annotations: "null".parse().unwrap(),
        }
    }

    #[test]
    fn rows_from_joins_states_sorts_by_name_and_defaults_missing() {
        let alpha_id = SkillId::new();
        let mid_id = SkillId::new();
        let zeta_id = SkillId::new();

        // Deliberately unsorted input; zeta has no state entry at all.
        let metas = vec![
            meta("zeta", zeta_id, "/skills/zeta/SKILL.md", "Last one."),
            meta("alpha", alpha_id, "/skills/alpha/SKILL.md", "First one."),
            meta("mid", mid_id, "/skills/mid/SKILL.md", "Middle one."),
        ];
        let mut states = BTreeMap::new();
        states.insert(alpha_id.to_string(), state(alpha_id, true, true));
        states.insert(mid_id.to_string(), state(mid_id, false, true));

        let rows = rows_from(&metas, &states);

        let names: Vec<&str> = rows.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["alpha", "mid", "zeta"], "sorted by name");

        assert_eq!(rows[0].id, alpha_id.to_string());
        assert!(rows[0].starred && rows[0].archived);
        assert_eq!(rows[0].path, "/skills/alpha/SKILL.md");
        assert_eq!(rows[0].description, "First one.");

        assert!(!rows[1].starred && rows[1].archived);

        // Missing state -> defaults.
        assert_eq!(rows[2].id, zeta_id.to_string());
        assert!(!rows[2].starred && !rows[2].archived);
    }

    #[test]
    fn rows_from_empty_inventory_is_empty() {
        assert!(rows_from(&[], &BTreeMap::new()).is_empty());
    }

    /// End-to-end wiring proof without GTK: real SQLite store (in-memory),
    /// source reads through it, star flip persists and preserves the
    /// seeded annotations + archived flag.
    #[test]
    fn store_source_roundtrips_star_and_preserves_annotations() {
        let store = Arc::new(sm_store::Store::open_in_memory().unwrap());
        let skill_id = store
            .upsert_skill(&SkillUpsert {
                canonical_path: PathBuf::from("/home/tester/.agents/skills/demo-skill/SKILL.md"),
                name: "demo-skill".to_string(),
                description: "A demo skill for the wiring test.".to_string(),
                project_id: None,
                version: None,
                tags: Vec::new(),
                body_text: "Demo body text.".to_string(),
            })
            .unwrap();

        // Seed durable state: archived + non-null annotations, unstarred.
        let seeded = UserSkillState {
            skill_id,
            starred: false,
            archived: true,
            annotations: "{\"keep\":true,\"points\":[1,2]}".parse().unwrap(),
        };
        store.set_skill_state(&seeded).unwrap();

        let mut source = StoreLibrarySource::new(store.clone());

        let rows = source.rows();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].id, skill_id.to_string());
        assert_eq!(rows[0].name, "demo-skill");
        assert_eq!(rows[0].description, "A demo skill for the wiring test.");
        assert_eq!(
            rows[0].path,
            "/home/tester/.agents/skills/demo-skill/SKILL.md"
        );
        assert!(!rows[0].starred && rows[0].archived);

        // Flip starred through the view's source (trait contract).
        source.set_starred(&skill_id.to_string(), true);

        // Read the store directly: starred landed, archived + annotations survived.
        let state = store.skill_state(skill_id).unwrap();
        assert!(state.starred, "star flip must persist: {state:?}");
        assert!(state.archived, "archived flag must be preserved");
        assert_eq!(
            state.annotations, seeded.annotations,
            "annotations JSON must survive the star flip"
        );

        // And the view now reflects it.
        let rows = source.rows();
        assert!(rows[0].starred && rows[0].archived);

        // Invalid / unknown ids are no-ops, never panics.
        source.set_starred("not-a-uuid", true);
        source.set_archived("00000000-0000-0000-0000-000000000000", true);
        let state = store.skill_state(skill_id).unwrap();
        assert!(state.starred && state.archived);
        assert_eq!(state.annotations, seeded.annotations);
    }

    #[test]
    fn project_and_skill_rows_sort_by_name() {
        let projects = vec![
            Project {
                id: ProjectId::new(),
                name: "zeta".to_string(),
                path: PathBuf::from("/zeta"),
                alias: None,
            },
            Project {
                id: ProjectId::new(),
                name: "alpha".to_string(),
                path: PathBuf::from("/alpha"),
                alias: None,
            },
        ];
        let rows = project_rows(&projects);
        assert_eq!(
            rows.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(),
            ["alpha", "zeta"]
        );

        let metas = vec![
            meta("zeta", SkillId::new(), "/zeta/SKILL.md", ""),
            meta("alpha", SkillId::new(), "/alpha/SKILL.md", ""),
        ];
        let rows = skill_rows(&metas);
        assert_eq!(
            rows.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(),
            ["alpha", "zeta"]
        );
        assert_eq!(rows[0].canonical_path, "/alpha/SKILL.md");
        assert!(project_rows(&[]).is_empty() && skill_rows(&[]).is_empty());
    }

    /// Real-store QuickCopy reads: projects sorted, skills scoped per
    /// project (projectless skills excluded), bad ids yield empty.
    #[test]
    fn store_quick_copy_reads_projects_and_scoped_skills() {
        let store = Arc::new(sm_store::Store::open_in_memory().unwrap());
        // Insert B before A so sorted output proves name ordering.
        let project_b = Project {
            id: ProjectId::new(),
            name: "monorepo".to_string(),
            path: PathBuf::from("/home/tester/monorepo"),
            alias: None,
        };
        let project_a = Project {
            id: ProjectId::new(),
            name: "dotfiles".to_string(),
            path: PathBuf::from("/home/tester/dotfiles"),
            alias: None,
        };
        store.insert_project(&project_b).unwrap();
        store.insert_project(&project_a).unwrap();

        fn upsert(store: &sm_store::Store, name: &str, project_id: Option<ProjectId>) {
            store
                .upsert_skill(&SkillUpsert {
                    canonical_path: PathBuf::from(format!(
                        "/home/tester/.agents/skills/{name}/SKILL.md"
                    )),
                    name: name.to_string(),
                    description: format!("{name} skill"),
                    project_id,
                    version: None,
                    tags: Vec::new(),
                    body_text: String::new(),
                })
                .unwrap();
        }

        upsert(&store, "zeta-skill", Some(project_a.id));
        upsert(&store, "alpha-skill", Some(project_a.id));
        upsert(&store, "mid-skill", Some(project_b.id));
        upsert(&store, "orphan-skill", None);

        let fake = Arc::new(FakeClipboard::new());
        let source = StoreQuickCopySource::new(store.clone(), fake);

        let projects = source.projects();
        assert_eq!(
            projects.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(),
            ["dotfiles", "monorepo"],
            "projects sorted by name"
        );
        assert_eq!(projects[0].id, project_a.id.to_string());
        assert_eq!(projects[1].id, project_b.id.to_string());

        let skills_a = source.skills_for(&project_a.id.to_string());
        assert_eq!(
            skills_a.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(),
            ["alpha-skill", "zeta-skill"],
            "exactly A's two skills, sorted by name"
        );
        assert_eq!(
            skills_a[0].canonical_path,
            "/home/tester/.agents/skills/alpha-skill/SKILL.md"
        );
        assert_eq!(
            skills_a[1].canonical_path,
            "/home/tester/.agents/skills/zeta-skill/SKILL.md"
        );

        let skills_b = source.skills_for(&project_b.id.to_string());
        assert_eq!(
            skills_b.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(),
            ["mid-skill"]
        );

        // Unknown-but-valid uuid and unparseable id: empty, no panic.
        assert!(
            source
                .skills_for("00000000-0000-0000-0000-000000000000")
                .is_empty()
        );
        assert!(source.skills_for("not-a-uuid").is_empty());
    }

    /// Copy delegation against the fake clipboard only — never the real one.
    #[test]
    fn store_quick_copy_copy_delegates_to_clipboard() {
        let fake = Arc::new(FakeClipboard::new());
        let mut source = StoreQuickCopySource::new(
            Arc::new(sm_store::Store::open_in_memory().unwrap()),
            fake.clone(),
        );
        source.copy("hello-ref").unwrap();
        assert_eq!(fake.texts(), ["hello-ref".to_string()]);

        let failing = Arc::new(FakeClipboard::failing("wl-copy exited 1"));
        let mut source = StoreQuickCopySource::new(
            Arc::new(sm_store::Store::open_in_memory().unwrap()),
            failing.clone(),
        );
        let error = source.copy("hello-ref").unwrap_err();
        assert!(error.contains("wl-copy exited 1"), "error was: {error}");
        assert!(failing.texts().is_empty(), "failed copies record nothing");
    }

    #[test]
    fn store_settings_add_list_remove_roundtrip() {
        let store = Arc::new(sm_store::Store::open_in_memory().unwrap());
        let mut source = StoreSettingsSource::new(store.clone(), false);

        assert!(!source.global_shortcuts_portal_available());
        assert!(!SettingsSource::app_version(&source).is_empty());
        assert!(!UpdatesSource::app_version(&source).is_empty());
        assert!(source.projects().is_empty());

        // Validation + verbatim errors.
        assert!(source.add_project("  ", "/tmp/x").is_err());
        assert!(source.add_project("x", " ").is_err());
        assert!(source.projects().is_empty());

        source
            .add_project("monorepo", "/home/tester/monorepo")
            .unwrap();
        source
            .add_project("  dotfiles  ", "  /home/tester/dotfiles  ")
            .unwrap();

        let projects = source.projects();
        assert_eq!(
            projects.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(),
            ["dotfiles", "monorepo"],
            "sorted by name, name stored trimmed"
        );
        assert_eq!(projects[0].path, "/home/tester/dotfiles", "path trimmed");
        assert_eq!(store.list_projects().unwrap().len(), 2);

        let dotfiles_id = projects[0].id.clone();
        source.remove_project(&dotfiles_id).unwrap();
        let projects = source.projects();
        assert_eq!(projects.len(), 1);
        assert_eq!(projects[0].name, "monorepo");

        // Re-removal and unparseable ids error verbatim (no panic).
        assert!(source.remove_project(&dotfiles_id).is_err());
        let error = source.remove_project("not-a-uuid").unwrap_err();
        assert!(error.contains("invalid project id"), "error was: {error}");
    }

    #[test]
    fn store_tasks_add_toggle_and_project_isolation() {
        let store = Arc::new(sm_store::Store::open_in_memory().unwrap());
        let project_a = Project {
            id: ProjectId::new(),
            name: "dotfiles".to_string(),
            path: PathBuf::from("/home/tester/dotfiles"),
            alias: None,
        };
        let project_b = Project {
            id: ProjectId::new(),
            name: "monorepo".to_string(),
            path: PathBuf::from("/home/tester/monorepo"),
            alias: None,
        };
        store.insert_project(&project_b).unwrap();
        store.insert_project(&project_a).unwrap();

        let mut source = StoreTasksSource::new(store.clone());

        let projects = source.projects();
        assert_eq!(
            projects.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(),
            ["dotfiles", "monorepo"]
        );

        // Core title validation + id parsing surface as verbatim errors.
        assert!(source.add_task(&project_a.id.to_string(), "   ").is_err());
        assert!(source.add_task("not-a-uuid", "Real title").is_err());
        assert!(source.tasks_for(&project_a.id.to_string()).is_empty());

        source
            .add_task(&project_a.id.to_string(), "Write docs")
            .unwrap();
        source
            .add_task(&project_a.id.to_string(), "  Fix bug  ")
            .unwrap();
        source
            .add_task(&project_b.id.to_string(), "Other project task")
            .unwrap();

        // normalize_sorts: equal sort keys fall back to title order.
        let tasks_a = source.tasks_for(&project_a.id.to_string());
        assert_eq!(
            tasks_a.iter().map(|t| t.title.as_str()).collect::<Vec<_>>(),
            ["Fix bug", "Write docs"],
            "trimmed by core rules, title-ordered by normalize_sorts"
        );
        assert!(tasks_a.iter().all(|t| !t.done));
        assert_eq!(source.tasks_for(&project_b.id.to_string()).len(), 1);

        let fix_bug_id = tasks_a[0].id.clone();
        source.toggle_task(&fix_bug_id).unwrap();
        let tasks_a = source.tasks_for(&project_a.id.to_string());
        assert!(tasks_a[0].done, "toggle persisted");
        assert!(!tasks_a[1].done, "other task untouched");

        source.toggle_task(&fix_bug_id).unwrap();
        assert!(!source.tasks_for(&project_a.id.to_string())[0].done);

        assert!(source.toggle_task("not-a-uuid").is_err());
        assert!(
            source
                .toggle_task("00000000-0000-0000-0000-000000000000")
                .is_err()
        );
        assert!(source.tasks_for("not-a-uuid").is_empty());
        assert!(
            source
                .tasks_for("00000000-0000-0000-0000-000000000000")
                .is_empty()
        );
    }

    /// End-to-end indexing proof: add_project inserts AND indexes a
    /// real temp tree (2 good SKILL.md + 1 broken -> warning only),
    /// skills land stamped with the project id, and a later edit +
    /// rescan updates the same row (stable SkillId).
    #[test]
    fn store_settings_add_project_indexes_temp_tree_and_rescan_updates() {
        use std::time::{SystemTime, UNIX_EPOCH};

        struct TempTree(PathBuf);
        impl Drop for TempTree {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }

        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let root =
            std::env::temp_dir().join(format!("sm-ui-settings-add-{}-{nanos}", std::process::id()));
        let tree = TempTree(root.clone());
        let write = |rel: &str, content: &str| {
            let path = root.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, content).unwrap();
            path
        };
        write(
            "alpha/SKILL.md",
            "---\nname: alpha-skill\ndescription: Alpha description.\n---\n# Alpha\n",
        );
        write(
            "beta/SKILL.md",
            "---\nname: beta-skill\ndescription: Beta description.\n---\n# Beta\n",
        );
        write(
            "broken/SKILL.md",
            "---\nname: broken-skill\ndescription: never closed\n",
        );

        let store = Arc::new(sm_store::Store::open_in_memory().unwrap());
        let mut source = StoreSettingsSource::new(store.clone(), true);

        // Invalid input: Err and NO project inserted.
        assert!(source.add_project("  ", &root.to_string_lossy()).is_err());
        assert_eq!(store.list_projects().unwrap().len(), 0);

        // Add indexes the two good skills; the broken one is a warning.
        let indexed = source
            .add_project("tempproj", &root.to_string_lossy())
            .unwrap();
        assert_eq!(indexed, 2);
        assert_eq!(store.list_projects().unwrap().len(), 1);

        let projects = source.projects();
        assert_eq!(projects.len(), 1);
        assert_eq!(projects[0].name, "tempproj");
        let project_id = ProjectId(uuid::Uuid::parse_str(&projects[0].id).unwrap());

        let skills = store.list_skills(Some(project_id)).unwrap();
        assert_eq!(skills.len(), 2);
        assert!(skills.iter().all(|s| s.project_id == Some(project_id)));
        assert_eq!(
            skills.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(),
            ["alpha-skill", "beta-skill"]
        );

        let alpha_path = root.join("alpha").join("SKILL.md");
        let alpha_id = store.skill_by_path(&alpha_path).unwrap().unwrap().id;
        assert_eq!(
            store.skill(alpha_id).unwrap().description,
            "Alpha description."
        );

        // Edit the skill file, rescan: same SkillId, updated content.
        write(
            "alpha/SKILL.md",
            "---\nname: alpha-skill\ndescription: Alpha description v2.\n---\n# Alpha\n",
        );
        assert_eq!(source.rescan_project(&projects[0].id).unwrap(), 2);
        let after = store.skill(alpha_id).unwrap();
        assert_eq!(after.id, alpha_id, "upsert keeps the stable id");
        assert_eq!(after.description, "Alpha description v2.");

        // Rescan error paths: unparseable id and unknown project.
        let error = source.rescan_project("not-a-uuid").unwrap_err();
        assert!(error.contains("invalid project id"), "error was: {error}");
        let error = source
            .rescan_project("00000000-0000-0000-0000-000000000000")
            .unwrap_err();
        assert!(error.contains("not found"), "error was: {error}");

        drop(tree);
    }
}
