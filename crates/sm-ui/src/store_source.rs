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

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::Arc;

use sm_core::{new_task, normalize_sorts, toggle_done};
use sm_domain::{
    ClipboardHistoryRepo, ClipboardPort, Collection, CollectionId, CollectionRepo, Command,
    CommandId, CommandRepo, GitPort, Package, PackageId, PackageRepo, PastePort, Project,
    ProjectId, ProjectRepo, ScreenshotPort, SettingsRepo, SkillId, SkillMeta, SkillRepo,
    SkillUpsert, TaskId, TaskRepo, UserSkillState,
};

use crate::commands_model::{CommandRow, CommandsSource};
use crate::library_model::{
    CollectionRow, LibraryRow, LibrarySource, SnapSource, annotation_display_indices,
    annotation_texts, collection_rows, preview_body,
};
use crate::quick_copy_model::{
    HistoryRow, QuickCopySource, QuickProjectRow, QuickSkillRow, SyncSummary, summarize_sync,
    sync_status_text,
};
use crate::settings_model::{
    ProjectRow, SettingsSource, app_version_string, project_rows as settings_project_rows,
    validate_project_input,
};
use crate::tasks_model::{TaskRow, TasksSource, task_rows};
use crate::updates::{
    PackageRow, PackagesSource, UpdatesSource, package_name_from_url, package_update_status,
    short_error, validate_npx_spec, validate_package_edit,
};

/// Pure join of inventory + user state into display rows.
///
/// `states` is keyed by `SkillId` string form; a skill with no entry
/// gets the default state (unstarred, unarchived). `project_names`
/// maps `ProjectId` string form -> display name for the inspector
/// metadata (skills without a project, or missing from the map, get
/// `None`). Version/tags carry over from the inventory row. Display
/// order is sorted by name, with path as a deterministic tiebreak.
pub fn rows_from(
    metas: &[SkillMeta],
    states: &BTreeMap<String, UserSkillState>,
    project_names: &BTreeMap<String, String>,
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
                project_name: meta
                    .project_id
                    .and_then(|pid| project_names.get(&pid.to_string()).cloned()),
                version: meta.version.clone(),
                tags: meta.tags.clone(),
                category: meta.category.clone(),
                project_id: meta.project_id.map(|pid| pid.to_string()),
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
    /// Active collection filter (project ids resolved per `rows()`).
    collection_filter: Option<String>,
}

impl StoreLibrarySource {
    pub fn new(store: Arc<sm_store::Store>) -> Self {
        Self {
            store,
            collection_filter: None,
        }
    }

    /// Raw file content for one skill id (shared by the preview body
    /// and the references extraction below).
    fn content_for(&self, id: &str) -> Option<String> {
        let metas = self.store.list_skills(None).ok()?;
        let meta = metas.iter().find(|m| m.id.to_string() == id)?;
        std::fs::read_to_string(&meta.canonical_path).ok()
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
        let Ok(mut metas) = self.store.list_skills(None) else {
            return Vec::new();
        };
        // Collection filter: restrict to member projects (unknown or
        // unparseable collection -> empty, per trait contract).
        if let Some(filter) = &self.collection_filter {
            let Ok(uuid) = uuid::Uuid::parse_str(filter) else {
                return Vec::new();
            };
            match self.store.collection_projects(CollectionId(uuid)) {
                Ok(member_ids) => {
                    let allowed: BTreeSet<String> =
                        member_ids.iter().map(|id| id.to_string()).collect();
                    metas.retain(|meta| {
                        meta.project_id
                            .is_some_and(|pid| allowed.contains(&pid.to_string()))
                    });
                }
                Err(_) => return Vec::new(),
            }
        }
        let mut states = BTreeMap::new();
        for meta in &metas {
            if let Ok(state) = self.store.skill_state(meta.id) {
                states.insert(meta.id.to_string(), state);
            }
        }
        let mut project_names = BTreeMap::new();
        if let Ok(projects) = self.store.list_projects() {
            for project in projects {
                project_names.insert(project.id.to_string(), project.name);
            }
        }
        rows_from(&metas, &states, &project_names)
    }

    fn set_starred(&mut self, id: &str, starred: bool) {
        self.set_flag(id, Some(starred), None);
    }

    fn set_archived(&mut self, id: &str, archived: bool) {
        self.set_flag(id, None, Some(archived));
    }

    fn skill_body(&self, id: &str) -> Option<String> {
        self.content_for(id).map(|c| preview_body(&c))
    }

    fn references_for(&self, id: &str) -> Vec<String> {
        match self.content_for(id) {
            Some(content) => sm_core::references::referenced_skill_names(&content),
            None => Vec::new(),
        }
    }

    fn collections(&self) -> Vec<CollectionRow> {
        match self.store.list_collections() {
            Ok(collections) => collection_rows(&collections),
            Err(_) => Vec::new(),
        }
    }

    fn set_collection_filter(&mut self, id: Option<String>) {
        self.collection_filter = id;
    }

    fn project_options(&self) -> Vec<(String, String, String)> {
        match self.store.list_projects() {
            Ok(mut projects) => {
                projects.sort_by(|a, b| {
                    a.name
                        .cmp(&b.name)
                        .then_with(|| a.id.to_string().cmp(&b.id.to_string()))
                });
                projects
                    .iter()
                    .map(|p| {
                        (
                            p.id.to_string(),
                            p.name.clone(),
                            p.path.display().to_string(),
                        )
                    })
                    .collect()
            }
            Err(_) => Vec::new(),
        }
    }

    fn annotations_for(&self, id: &str) -> Vec<String> {
        let Ok(uuid) = uuid::Uuid::parse_str(id) else {
            return Vec::new();
        };
        match self.store.skill_state(SkillId(uuid)) {
            Ok(state) => annotation_texts(&state.annotations),
            Err(_) => Vec::new(),
        }
    }

    fn add_annotation(&mut self, id: &str, text: &str) -> Result<(), String> {
        let text = text.trim();
        if text.is_empty() {
            return Err("Annotation must not be empty.".to_string());
        }
        let skill_id =
            SkillId(uuid::Uuid::parse_str(id).map_err(|_| format!("invalid skill id: {id}"))?);
        // Existence guard: never create orphan state for unknown skills.
        self.store
            .skill(skill_id)
            .map_err(|_| format!("skill not found: {id}"))?;
        let mut state = self
            .store
            .skill_state(skill_id)
            .map_err(|e| e.to_string())?;
        let created_at = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() as i64);
        let entry = serde_json::json!({"text": text, "created_at": created_at});
        state.annotations = match state.annotations.clone() {
            serde_json::Value::Array(mut items) => {
                items.push(entry);
                serde_json::Value::Array(items)
            }
            // Legacy non-array shape: preserve the old value verbatim
            // as the first element when it displays any text, then
            // append — nothing the user had is destroyed.
            other => {
                let mut items = Vec::new();
                if !annotation_texts(&other).is_empty() {
                    items.push(other);
                }
                items.push(entry);
                serde_json::Value::Array(items)
            }
        };
        // Whole-state write-back (loaded above) preserves
        // starred/archived and any other keys.
        self.store
            .set_skill_state(&state)
            .map_err(|e| e.to_string())
    }

    fn remove_annotation(&mut self, id: &str, index: usize) -> Result<(), String> {
        let skill_id =
            SkillId(uuid::Uuid::parse_str(id).map_err(|_| format!("invalid skill id: {id}"))?);
        let mut state = self
            .store
            .skill_state(skill_id)
            .map_err(|e| e.to_string())?;
        let texts = annotation_texts(&state.annotations);
        if index >= texts.len() {
            return Err("annotation index out of range".to_string());
        }
        state.annotations = match state.annotations.clone() {
            serde_json::Value::Array(mut items) => {
                let display_indices = annotation_display_indices(&state.annotations);
                if let Some(&array_index) = display_indices.get(index) {
                    items.remove(array_index);
                }
                serde_json::Value::Array(items)
            }
            // Legacy single value: removing its only display row
            // clears the annotations value.
            _ => serde_json::Value::Null,
        };
        self.store
            .set_skill_state(&state)
            .map_err(|e| e.to_string())
    }

    fn deploy(
        &mut self,
        skill_id: &str,
        project_id: &str,
        symlink: bool,
    ) -> Result<String, String> {
        deploy_skill_into(&self.store, skill_id, project_id, symlink)
    }
}

/// Bring one store skill into a project (copy its files in, or symlink
/// them in): shared by the Library and QuickCopy sources. Returns the
/// destination path display string.
fn deploy_skill_into(
    store: &sm_store::Store,
    skill_id: &str,
    project_id: &str,
    symlink: bool,
) -> Result<String, String> {
    let skill_id = parse_skill_id(skill_id)?;
    let project_id = parse_project_id(project_id)?;
    let meta = store.skill(skill_id).map_err(|e| e.to_string())?;
    let project = store.project(project_id).map_err(|e| e.to_string())?;
    let source_dir = meta.canonical_path.parent().ok_or_else(|| {
        format!(
            "skill has no source directory: {}",
            meta.canonical_path.display()
        )
    })?;
    let mode = if symlink {
        sm_core::copier::CopyMode::Symlink
    } else {
        sm_core::copier::CopyMode::Copy
    };
    let dest = sm_core::copier::deploy_skill(source_dir, &project.path, mode)
        .map_err(|e| e.to_string())?;
    Ok(dest.display().to_string())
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
            project_id: meta.project_id.map(|pid| pid.to_string()),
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
    git: Arc<dyn GitPort>,
}

impl StoreQuickCopySource {
    /// `git` powers `pull_project` (P5). INTEGRATOR: sm-app
    /// composition must pass its `GitPort` here too.
    pub fn new(
        store: Arc<sm_store::Store>,
        clipboard: Arc<dyn ClipboardPort>,
        git: Arc<dyn GitPort>,
    ) -> Self {
        Self {
            store,
            clipboard,
            git,
        }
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
        self.clipboard.set_text(text).map_err(|e| e.to_string())?;
        // Record successful TEXT copies only (snap image copies go
        // through set_image_png elsewhere and are never recorded).
        let _ = self.store.record_clipboard(text);
        Ok(())
    }

    fn history(&self, limit: usize) -> Vec<HistoryRow> {
        self.store
            .clipboard_history(limit)
            .map(|entries| {
                entries
                    .into_iter()
                    .map(|entry| HistoryRow {
                        text: entry.text,
                        created_at: entry.created_at,
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    fn copy_history_text(&mut self, text: &str) -> Result<(), String> {
        // Delegates the clipboard write and records the entry
        // anew, which refreshes its recency (newest-first list).
        self.copy(text)
    }

    fn clear_history(&mut self) {
        let _ = self.store.clear_clipboard_history();
    }

    fn all_skills(&self) -> Vec<QuickSkillRow> {
        match self.store.list_skills(None) {
            Ok(metas) => skill_rows(&metas),
            Err(_) => Vec::new(),
        }
    }

    fn deploy(
        &mut self,
        skill_id: &str,
        project_id: &str,
        symlink: bool,
    ) -> Result<String, String> {
        deploy_skill_into(&self.store, skill_id, project_id, symlink)
    }

    fn check_sync(&self, skill_id: &str, project_id: &str) -> Result<String, String> {
        let skill_id = parse_skill_id(skill_id)?;
        let project_id = parse_project_id(project_id)?;
        let meta = self.store.skill(skill_id).map_err(|e| e.to_string())?;
        let project = self.store.project(project_id).map_err(|e| e.to_string())?;
        let entries = sm_core::git_sync::plan_surgical_sync(&[meta], &project.path)
            .map_err(|e| e.to_string())?;
        Ok(entries
            .first()
            .map(|entry| sync_status_text(entry.action).to_string())
            .unwrap_or_else(|| "Not deployed yet.".to_string()))
    }

    fn sync_summaries(&self) -> Vec<SyncSummary> {
        // Same display order as `projects()` (name, id tiebreak), but
        // kept in domain form so the plan gets the real project path.
        let Ok(mut projects) = self.store.list_projects() else {
            return Vec::new();
        };
        projects.sort_by(|a, b| {
            a.name
                .cmp(&b.name)
                .then_with(|| a.id.to_string().cmp(&b.id.to_string()))
        });
        let mut summaries = Vec::with_capacity(projects.len());
        for project in &projects {
            let metas = self.store.list_skills(Some(project.id)).unwrap_or_default();
            let mut summary = match sm_core::git_sync::plan_surgical_sync(&metas, &project.path) {
                Ok(entries) => summarize_sync(&project.name, &entries),
                // One unreadable/missing source should not sink the
                // whole overview: count the project's skills as not
                // deployed (the per-skill Check surfaces the error).
                Err(_) => SyncSummary {
                    project_id: String::new(),
                    project_name: project.name.clone(),
                    stale_names: Vec::new(),
                    up_to_date: 0,
                    missing: metas.len(),
                },
            };
            summary.project_id = project.id.to_string();
            summaries.push(summary);
        }
        summaries
    }

    fn pull_project(&mut self, project_id: &str) -> Result<String, String> {
        let project_id = parse_project_id(project_id)?;
        let project = self.store.project(project_id).map_err(|e| e.to_string())?;
        if !project.path.join(".git").exists() {
            return Err("not a git repository".to_string());
        }
        let before = self
            .git
            .head_short(&project.path)
            .map_err(|e| short_error(&e.to_string()))?;
        self.git
            .pull(&project.path)
            .map_err(|e| short_error(&e.to_string()))?;
        let after = self
            .git
            .head_short(&project.path)
            .map_err(|e| short_error(&e.to_string()))?;
        Ok(crate::quick_copy_model::pull_status_text(
            before.as_deref(),
            after.as_deref(),
        ))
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

    fn collections(&self) -> Vec<CollectionRow> {
        match self.store.list_collections() {
            Ok(collections) => collection_rows(&collections),
            Err(_) => Vec::new(),
        }
    }

    fn create_collection(&mut self, name: &str) -> Result<(), String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("Collection name must not be empty.".to_string());
        }
        self.store
            .insert_collection(&Collection {
                id: CollectionId::new(),
                name: name.to_string(),
            })
            .map_err(|e| e.to_string())
    }

    fn delete_collection(&mut self, id: &str) -> Result<(), String> {
        let collection_id = parse_collection_id(id)?;
        self.store
            .delete_collection(collection_id)
            .map_err(|e| e.to_string())
    }

    fn collection_projects(&self, id: &str) -> Vec<ProjectRow> {
        let Ok(collection_id) = parse_collection_id(id) else {
            return Vec::new();
        };
        match self.store.collection_projects(collection_id) {
            Ok(member_ids) => {
                let wanted: BTreeSet<String> =
                    member_ids.iter().map(|pid| pid.to_string()).collect();
                settings_project_rows(&self.store.list_projects().unwrap_or_default())
                    .into_iter()
                    .filter(|row| wanted.contains(&row.id))
                    .collect()
            }
            Err(_) => Vec::new(),
        }
    }

    fn assign_project(&mut self, collection_id: &str, project_id: &str) -> Result<(), String> {
        let collection_id = parse_collection_id(collection_id)?;
        let project_id = parse_project_id(project_id)?;
        let mut current = self
            .store
            .collection_projects(collection_id)
            .map_err(|e| e.to_string())?;
        if !current.contains(&project_id) {
            current.push(project_id);
        }
        self.store
            .set_collection_projects(collection_id, &current)
            .map_err(|e| e.to_string())
    }

    fn unassign_project(&mut self, collection_id: &str, project_id: &str) -> Result<(), String> {
        let collection_id = parse_collection_id(collection_id)?;
        let project_id = parse_project_id(project_id)?;
        let mut current = self
            .store
            .collection_projects(collection_id)
            .map_err(|e| e.to_string())?;
        current.retain(|pid| *pid != project_id);
        self.store
            .set_collection_projects(collection_id, &current)
            .map_err(|e| e.to_string())
    }

    fn global_shortcuts_portal_available(&self) -> bool {
        self.portal_available
    }

    fn app_version(&self) -> String {
        app_version_string()
    }

    fn appearance(&self) -> String {
        self.store
            .get_setting("appearance")
            .ok()
            .flatten()
            .and_then(|v| v.as_str().map(str::to_string))
            .filter(|v| crate::settings_model::validate_appearance(v).is_ok())
            .unwrap_or_else(|| "system".to_string())
    }

    fn set_appearance(&mut self, value: &str) -> Result<(), String> {
        crate::settings_model::validate_appearance(value)?;
        self.store
            .set_setting("appearance", format!("\"{value}\"").parse().unwrap())
            .map_err(|e| e.to_string())
    }

    fn window_state(&self) -> (Option<i32>, Option<i32>, bool) {
        let get_i64 = |key: &str| {
            self.store
                .get_setting(key)
                .ok()
                .flatten()
                .and_then(|v| v.as_i64())
                .map(|n| n as i32)
        };
        let maximized = self
            .store
            .get_setting("window_maximized")
            .ok()
            .flatten()
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        (get_i64("window_width"), get_i64("window_height"), maximized)
    }

    fn save_window_state(
        &mut self,
        width: i32,
        height: i32,
        maximized: bool,
    ) -> Result<(), String> {
        self.store
            .set_setting("window_width", width.to_string().parse().unwrap())
            .map_err(|e| e.to_string())?;
        self.store
            .set_setting("window_height", height.to_string().parse().unwrap())
            .map_err(|e| e.to_string())?;
        self.store
            .set_setting("window_maximized", maximized.to_string().parse().unwrap())
            .map_err(|e| e.to_string())
    }

    fn last_page(&self) -> Option<String> {
        self.store
            .get_setting("last_page")
            .ok()
            .flatten()
            .and_then(|v| v.as_str().map(str::to_string))
    }

    fn save_last_page(&mut self, page: &str) -> Result<(), String> {
        self.store
            .set_setting("last_page", format!("\"{page}\"").parse().unwrap())
            .map_err(|e| e.to_string())
    }

    fn diagnostics(&self) -> crate::settings_model::DiagnosticsInfo {
        let projects = self.store.list_projects().unwrap_or_default();
        let tasks_count: usize = projects
            .iter()
            .map(|p| {
                self.store
                    .tasks_for_project(p.id)
                    .map(|t| t.len())
                    .unwrap_or(0)
            })
            .sum();
        crate::settings_model::DiagnosticsInfo {
            schema_version: self.store.schema_version().unwrap_or(0),
            projects: projects.len(),
            skills: self.store.list_skills(None).map(|s| s.len()).unwrap_or(0),
            packages: self.store.list_packages().map(|p| p.len()).unwrap_or(0),
            tasks: tasks_count,
            portal_available: self.portal_available,
            db_path: dirs::data_dir()
                .map(|d| {
                    d.join("skill-manager")
                        .join("skill-manager.db")
                        .display()
                        .to_string()
                })
                .unwrap_or_default(),
        }
    }

    fn shortcut(&self, action: &str) -> String {
        let stored = self
            .store
            .get_setting(&format!("shortcut_{action}"))
            .ok()
            .flatten()
            .and_then(|v| v.as_str().map(str::to_string))
            .filter(|v| !v.trim().is_empty());
        match stored {
            Some(value) => value,
            None => crate::settings_model::default_shortcut(action)
                .unwrap_or_default()
                .to_string(),
        }
    }

    fn set_shortcut(&mut self, action: &str, trigger: &str) -> Result<(), String> {
        crate::settings_model::validate_shortcut_assignment(action, trigger)?;
        set_json_string_setting(&self.store, &format!("shortcut_{action}"), trigger.trim())
    }

    fn reset_shortcuts(&mut self) {
        // No delete in SettingsRepo: writing the defaults back is
        // observably identical through `shortcut()`.
        for (action, _, default) in crate::settings_model::SHORTCUT_ACTIONS {
            let _ = set_json_string_setting(&self.store, &format!("shortcut_{action}"), default);
        }
        for (action, _, default) in crate::settings_model::GLOBAL_HOTKEY_ACTIONS {
            let _ = set_json_string_setting(&self.store, action, default);
        }
    }

    fn global_hotkey(&self, action: &str) -> String {
        let stored = self
            .store
            .get_setting(action)
            .ok()
            .flatten()
            .and_then(|v| v.as_str().map(str::to_string))
            .filter(|v| !v.trim().is_empty());
        match stored {
            Some(value) => value,
            None => crate::settings_model::default_global_hotkey(action)
                .unwrap_or_default()
                .to_string(),
        }
    }

    fn set_global_hotkey(&mut self, action: &str, trigger: &str) -> Result<(), String> {
        crate::settings_model::validate_shortcut_assignment(action, trigger)?;
        set_json_string_setting(&self.store, action, trigger.trim())
    }

    fn compact_rows(&self) -> bool {
        self.store
            .get_setting("compact_rows")
            .ok()
            .flatten()
            .and_then(|v| v.as_bool())
            .unwrap_or(false)
    }

    fn set_compact_rows(&mut self, compact: bool) -> Result<(), String> {
        self.store
            .set_setting("compact_rows", serde_json::Value::Bool(compact))
            .map_err(|e| e.to_string())
    }

    fn accent(&self) -> String {
        self.store
            .get_setting("accent")
            .ok()
            .flatten()
            .and_then(|v| v.as_str().map(str::to_string))
            .filter(|v| crate::settings_model::validate_accent(v).is_ok())
            .unwrap_or_else(|| "system".to_string())
    }

    fn set_accent(&mut self, value: &str) -> Result<(), String> {
        crate::settings_model::validate_accent(value)?;
        set_json_string_setting(&self.store, "accent", value)
    }

    fn font_family(&self) -> String {
        self.store
            .get_setting("font_family")
            .ok()
            .flatten()
            .and_then(|v| v.as_str().map(str::to_string))
            .unwrap_or_default()
    }

    fn set_font_family(&mut self, family: &str) -> Result<(), String> {
        set_json_string_setting(&self.store, "font_family", family.trim())
    }

    fn report_text(&self) -> String {
        crate::settings_model::build_report(
            &self.diagnostics(),
            &newest_log_tail(dirs::state_dir().as_deref(), 50),
        )
    }

    fn sources(&self) -> Vec<String> {
        self.store
            .get_setting("skill_sources")
            .ok()
            .flatten()
            .and_then(|v| v.as_array().cloned())
            .map(|items| {
                items
                    .iter()
                    .filter_map(|item| item.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default()
    }

    fn add_source(&mut self, path: &str) -> Result<usize, String> {
        let path = crate::settings_model::normalize_source_path(path)?;
        if !std::path::Path::new(&path).is_dir() {
            return Err(format!("source folder does not exist: {path}"));
        }
        let mut sources = self.sources();
        if !crate::settings_model::insert_source(&mut sources, &path) {
            return Err(format!("source already added: {path}"));
        }
        self.persist_sources(&sources)?;
        self.refresh_source_now(&path)
            .map_err(|e| format!("{e} — source saved, use Rescan to retry"))
    }

    fn remove_source(&mut self, path: &str) -> Result<(), String> {
        let path = crate::settings_model::normalize_source_path(path)?;
        let mut sources = self.sources();
        let Some(index) = sources.iter().position(|s| s == &path) else {
            return Err(format!("source not found: {path}"));
        };
        sources.remove(index);
        self.persist_sources(&sources)
    }

    fn rescan_source(&self, path: &str) -> Result<usize, String> {
        let path = crate::settings_model::normalize_source_path(path)?;
        if !self.sources().contains(&path) {
            return Err(format!("source not found: {path}"));
        }
        self.refresh_source_now(&path)
    }
}

impl StoreSettingsSource {
    fn persist_sources(&self, sources: &[String]) -> Result<(), String> {
        let value = serde_json::Value::Array(
            sources
                .iter()
                .map(|s| serde_json::Value::String(s.clone()))
                .collect(),
        );
        self.store
            .set_setting("skill_sources", value)
            .map_err(|e| e.to_string())
    }

    /// Index one skill source projectlessly (skills get no project)
    /// via the shared core refresh (identical upsert semantics to
    /// project indexing, `project_id: None`).
    fn refresh_source_now(&self, path: &str) -> Result<usize, String> {
        let home =
            dirs::home_dir().ok_or_else(|| "could not determine home directory".to_string())?;
        let cwd = std::env::current_dir().map_err(|e| e.to_string())?;
        sm_core::refresh::refresh_source_skills(
            self.store.as_ref(),
            std::path::Path::new(path),
            &home,
            &cwd,
        )
        .map(|report| report.indexed)
        .map_err(|e| e.to_string())
    }
}

/// Persist a string setting as a JSON string value (escape-safe —
/// font families / triggers are user text, unlike the validated
/// appearance values that use the inline parse form).
fn set_json_string_setting(store: &sm_store::Store, key: &str, value: &str) -> Result<(), String> {
    store
        .set_setting(key, serde_json::Value::String(value.to_string()))
        .map_err(|e| e.to_string())
}

/// Tail (last `max_lines`) of the newest
/// `<state_dir>/skill-manager/logs/skill-manager.log.*` file, or an
/// empty string when no readable log exists. Daily-rolling file
/// names sort chronologically, so the lexicographically greatest
/// is the newest.
pub fn newest_log_tail(state_dir: Option<&std::path::Path>, max_lines: usize) -> String {
    let Some(state_dir) = state_dir else {
        return String::new();
    };
    let log_dir = state_dir.join("skill-manager").join("logs");
    let Ok(entries) = std::fs::read_dir(&log_dir) else {
        return String::new();
    };
    let newest = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("skill-manager.log"))
        })
        .max();
    match newest {
        Some(path) => match std::fs::read_to_string(&path) {
            Ok(content) => crate::settings_model::last_lines(&content, max_lines),
            Err(_) => String::new(),
        },
        None => String::new(),
    }
}

/// The Updates page reads the version through this tiny trait; the
/// same Store-backed settings source satisfies both (composition
/// constructs two instances over one shared `Arc<Store>`).
impl UpdatesSource for StoreSettingsSource {
    fn app_version(&self) -> String {
        app_version_string()
    }

    fn check_for_update(&self) -> Result<Option<String>, String> {
        update_check_result(
            &app_version_string(),
            sm_core::app_update::check_latest_release(),
        )
    }

    fn download_update(&self) -> Result<String, String> {
        let short = |e: sm_core::app_update::AppUpdateError| short_error(&e.to_string());
        let release = sm_core::app_update::check_latest_release().map_err(short)?;
        let Some(release) = release else {
            return Err("no update available".to_string());
        };
        if !sm_core::app_update::is_newer(&app_version_string(), &release.tag) {
            return Err("no update available".to_string());
        }
        let prefer_deb = std::env::current_exe()
            .map(|exe| exe.starts_with("/usr"))
            .unwrap_or(false);
        let asset = sm_core::app_update::asset_for_install_type(&release.assets, prefer_deb)
            .ok_or_else(|| "no downloadable installer asset in the latest release".to_string())?;
        let dest_dir = dirs::download_dir()
            .ok_or_else(|| "could not determine Downloads folder".to_string())?;
        let dest = dest_dir.join(&asset.name);
        sm_core::app_update::download_asset(&asset.url, &dest).map_err(short)?;
        if let Some(sums) = release
            .assets
            .iter()
            .find(|candidate| candidate.name.contains("SHA256SUMS"))
        {
            let text = sm_core::app_update::fetch_sha256sums(&sums.url).map_err(short)?;
            let parsed = sm_core::app_update::parse_sha256sums(&text);
            match parsed.iter().find(|(name, _)| name == &asset.name) {
                Some((_, expected)) => {
                    sm_core::app_update::verify_sha256(&dest, expected).map_err(short)?
                }
                None => {
                    return Err(format!("no checksum entry for {}", asset.name));
                }
            }
        }
        Ok(asset.name.clone())
    }
}

/// Pure mapping from the core release check to the Updates trait
/// surface: `Some(tag)` only when the latest release is newer than
/// the running version. Separated so the network call itself stays
/// out of unit tests.
pub fn update_check_result(
    current: &str,
    result: Result<Option<sm_core::app_update::ReleaseInfo>, sm_core::app_update::AppUpdateError>,
) -> Result<Option<String>, String> {
    match result {
        Ok(Some(release)) if sm_core::app_update::is_newer(current, &release.tag) => {
            Ok(Some(release.tag))
        }
        Ok(_) => Ok(None),
        Err(e) => Err(e.to_string()),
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

fn parse_skill_id(id: &str) -> Result<SkillId, String> {
    uuid::Uuid::parse_str(id)
        .map(SkillId)
        .map_err(|_| format!("invalid skill id: {id}"))
}

fn parse_collection_id(id: &str) -> Result<CollectionId, String> {
    uuid::Uuid::parse_str(id)
        .map(CollectionId)
        .map_err(|_| format!("invalid collection id: {id}"))
}

fn parse_command_id(id: &str) -> Result<CommandId, String> {
    uuid::Uuid::parse_str(id)
        .map(CommandId)
        .map_err(|_| format!("invalid command id: {id}"))
}

/// True when `dest` exists as a directory with at least one entry
/// (the orphan-adoption precondition in `install`).
fn dest_is_nonempty_dir(dest: &std::path::Path) -> bool {
    match std::fs::read_dir(dest) {
        Ok(mut entries) => entries.next().is_some(),
        Err(_) => false,
    }
}

fn parse_package_id(id: &str) -> Result<PackageId, String> {
    uuid::Uuid::parse_str(id)
        .map(PackageId)
        .map_err(|_| format!("invalid package id: {id}"))
}

/// On-disk folder name for a package under `dest_root`: the sanitized
/// display name for git packages, `<owner>-<repo>` sanitized for npx
/// packages (mirroring `install_npx`). Pure.
fn package_folder_name(package: &Package) -> Result<String, String> {
    let raw = match package.source_url.strip_prefix("npx:") {
        Some(spec) => spec.replace('/', "-"),
        None => package.name.clone(),
    };
    sm_core::packages::sanitize_package_name(&raw).map_err(|e| short_error(&e.to_string()))
}

/// Pure mapping: domain packages + per-package skill counts ->
/// display rows, sorted by name (id tiebreak).
pub fn package_rows(
    packages: &[Package],
    skill_counts: &BTreeMap<String, usize>,
) -> Vec<PackageRow> {
    let mut rows: Vec<PackageRow> = packages
        .iter()
        .map(|package| PackageRow {
            id: package.id.to_string(),
            name: package.name.clone(),
            version: package.version.clone(),
            skill_count: skill_counts
                .get(&package.id.to_string())
                .copied()
                .unwrap_or(0),
            source_url: package.source_url.clone(),
        })
        .collect();
    rows.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.id.cmp(&b.id)));
    rows
}

/// [`CommandsSource`] backed by a shared `sm-store` handle. Merges
/// go through `sm_core::commands::plan_carry` so carry order/dedup
/// rules live in one place.
pub struct StoreCommandsSource {
    store: Arc<sm_store::Store>,
}

impl StoreCommandsSource {
    pub fn new(store: Arc<sm_store::Store>) -> Self {
        Self { store }
    }
}

impl CommandsSource for StoreCommandsSource {
    fn commands(&self) -> Vec<CommandRow> {
        let Ok(commands) = self.store.list_commands() else {
            return Vec::new();
        };
        let mut rows: Vec<CommandRow> = commands
            .iter()
            .map(|command| CommandRow {
                id: command.id.to_string(),
                name: command.name.clone(),
                icon: command.icon.clone(),
                skill_ids: self
                    .store
                    .command_skills(command.id)
                    .unwrap_or_default()
                    .iter()
                    .map(|id| id.to_string())
                    .collect(),
            })
            .collect();
        rows.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.id.cmp(&b.id)));
        rows
    }

    fn create_command(&mut self, name: &str) -> Result<String, String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("Command name must not be empty.".to_string());
        }
        let command = Command {
            id: CommandId::new(),
            name: name.to_string(),
            icon: None,
        };
        self.store
            .insert_command(&command)
            .map_err(|e| e.to_string())?;
        Ok(command.id.to_string())
    }

    fn add_skills(&mut self, command_id: &str, skill_ids: &[String]) -> Result<(), String> {
        let command_id = parse_command_id(command_id)?;
        let existing = self
            .store
            .command_skills(command_id)
            .map_err(|e| e.to_string())?;
        // Unparseable incoming ids are ignored (documented): the UI
        // only ever passes ids it handed out itself.
        let incoming: Vec<SkillId> = skill_ids
            .iter()
            .filter_map(|id| uuid::Uuid::parse_str(id).ok().map(SkillId))
            .collect();
        let merged = sm_core::commands::plan_carry(&existing, &incoming);
        self.store
            .set_command_skills(command_id, &merged)
            .map_err(|e| e.to_string())
    }

    fn remove_skill(&mut self, command_id: &str, skill_id: &str) -> Result<(), String> {
        let command_id = parse_command_id(command_id)?;
        let skill_id = parse_skill_id(skill_id)?;
        let mut current = self
            .store
            .command_skills(command_id)
            .map_err(|e| e.to_string())?;
        current.retain(|id| *id != skill_id);
        self.store
            .set_command_skills(command_id, &current)
            .map_err(|e| e.to_string())
    }

    fn rename_command(&mut self, command_id: &str, name: &str) -> Result<(), String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("Command name must not be empty.".to_string());
        }
        let mut command = self.load_command(command_id)?;
        command.name = name.to_string();
        self.store
            .update_command(&command)
            .map_err(|e| e.to_string())
    }

    fn set_command_icon(&mut self, command_id: &str, icon: Option<&str>) -> Result<(), String> {
        let mut command = self.load_command(command_id)?;
        command.icon = icon
            .map(str::trim)
            .filter(|glyph| !glyph.is_empty())
            .map(str::to_string);
        self.store
            .update_command(&command)
            .map_err(|e| e.to_string())
    }
}

impl StoreCommandsSource {
    /// Load one command row by string id (list + find; the repo has
    /// no single-getter).
    fn load_command(&self, command_id: &str) -> Result<Command, String> {
        let parsed = parse_command_id(command_id)?;
        self.store
            .list_commands()
            .map_err(|e| e.to_string())?
            .into_iter()
            .find(|c| c.id == parsed)
            .ok_or_else(|| format!("command not found: {command_id}"))
    }
}

/// [`PackagesSource`] backed by a shared `sm-store` handle plus the
/// injected `GitPort` and package destination root.
pub struct StorePackagesSource {
    store: Arc<sm_store::Store>,
    git: Arc<dyn GitPort>,
    dest_root: PathBuf,
    process: Arc<dyn sm_domain::ProcessPort>,
}

impl StorePackagesSource {
    /// `process` runs the npx installer (production:
    /// `sm_platform::StdProcess` — INTEGRATOR FLAG: sm-app wiring
    /// must pass it when constructing this source).
    pub fn new(
        store: Arc<sm_store::Store>,
        git: Arc<dyn GitPort>,
        dest_root: PathBuf,
        process: Arc<dyn sm_domain::ProcessPort>,
    ) -> Self {
        Self {
            store,
            git,
            dest_root,
            process,
        }
    }
}

impl PackagesSource for StorePackagesSource {
    fn packages(&self) -> Vec<PackageRow> {
        let Ok(packages) = self.store.list_packages() else {
            return Vec::new();
        };
        let mut counts = BTreeMap::new();
        for package in &packages {
            let count = self
                .store
                .package_skills(package.id)
                .map(|skills| skills.len())
                .unwrap_or(0);
            counts.insert(package.id.to_string(), count);
        }
        package_rows(&packages, &counts)
    }

    fn catalog(&self) -> Vec<sm_domain::CatalogPackage> {
        sm_domain::BUILTIN_CATALOG.to_vec()
    }

    fn install(&mut self, url: &str, name: Option<&str>) -> Result<usize, String> {
        if url.trim().is_empty() {
            return Err("Package URL must not be empty.".to_string());
        }
        let url = url.trim();
        // Preferred display name wins (catalog installs): repos
        // sharing a basename ("skills") would otherwise collide
        // on dest_root/<basename>. Freeform installs derive it.
        let display_name = name
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| package_name_from_url(url));
        let source = sm_core::packages::PackageSource {
            name: display_name.clone(),
            url: url.to_string(),
        };

        // Already installed (exact source_url — same semantics as
        // the catalog rows' Installed state)? Belt-and-braces: the
        // UI hides Install in that state, but a stale view or a
        // freeform URL re-install must not duplicate rows.
        let already = self
            .store
            .list_packages()
            .map(|packages| packages.iter().any(|p| p.source_url == url))
            .unwrap_or(false);
        if already {
            return Err(format!("{display_name} is already installed."));
        }

        let plan =
            sm_core::packages::install_plan(&source, &self.dest_root).map_err(|e| e.to_string())?;
        let dest = plan.dest.clone();

        // Orphan adoption: a previous install cloned dest but died
        // before inserting the package row (interrupted/failed
        // post-clone step). Cloning again would refuse
        // ("destination already exists" — with an absolute path in
        // the UI error) and brick the package forever. Instead, if
        // dest is a non-empty directory, discover its skills and
        // adopt the on-disk tree: no clone, version best-effort
        // from HEAD, then the same upsert/link flow below.
        let installed = if dest_is_nonempty_dir(&dest) {
            let outcome = sm_core::discovery::discover_skills(&dest);
            if outcome.skills.is_empty() {
                let folder = dest
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| display_name.clone());
                return Err(format!(
                    "{display_name} folder exists but contains no skills — \
                     remove packages/{folder} and retry"
                ));
            }
            let mut package = plan.package.clone();
            package.version = self.git.head_short(&dest).ok().flatten();
            sm_core::packages::InstalledPackage {
                package,
                dest: dest.clone(),
                skills: outcome.skills,
                warnings: outcome.warnings,
            }
        } else {
            sm_core::packages::install_package(&*self.git, &source, &self.dest_root)
                .map_err(|e| e.to_string())?
        };
        // Index every discovered skill (projectless; rich fields from
        // discovery, body text intentionally empty — the lean
        // inventory row doesn't carry bodies, files stay the source
        // of truth for content). NOTE: upserts run before the package
        // row insert; a failure midway leaves indexed skills (and,
        // on the clone path, the dest tree) behind — retries now
        // converge via orphan adoption above instead of refusing.
        let mut ids = Vec::new();
        for skill in &installed.skills {
            let id = self
                .store
                .upsert_skill(&SkillUpsert {
                    canonical_path: skill.canonical_path.clone(),
                    name: skill.name.clone(),
                    description: skill.description.clone(),
                    project_id: None,
                    version: skill.version.clone(),
                    category: skill.category.clone(),
                    tags: skill.tags.clone(),
                    body_text: String::new(),
                })
                .map_err(|e| e.to_string())?;
            ids.push(id);
        }
        self.store
            .insert_package(&installed.package)
            .map_err(|e| e.to_string())?;
        self.store
            .set_package_skills(installed.package.id, &ids)
            .map_err(|e| e.to_string())?;
        Ok(ids.len())
    }

    fn remove(&mut self, id: &str) -> Result<(), String> {
        let package_id = parse_package_id(id)?;
        let package = self
            .store
            .list_packages()
            .map_err(|e| e.to_string())?
            .into_iter()
            .find(|p| p.id == package_id)
            .ok_or_else(|| format!("package not found: {id}"))?;
        // Reclaim the cloned folder first (disk-first, like the
        // rename path): a removal failure leaves the row untouched so
        // the user can retry. The sanitized folder name can never
        // escape dest_root (separators become `_`, `.`/`..` rejected).
        let folder = package_folder_name(&package)?;
        let dest = self.dest_root.join(folder);
        if dest.exists() {
            std::fs::remove_dir_all(&dest).map_err(|e| short_error(&e.to_string()))?;
        }
        self.store
            .delete_package(package_id)
            .map_err(|e| e.to_string())
    }

    fn update_package(&mut self, id: &str, name: &str, url: &str) -> Result<(), String> {
        let (name, url) = validate_package_edit(name, url)?;
        let package_id = parse_package_id(id)?;
        let mut package = self
            .store
            .list_packages()
            .map_err(|e| e.to_string())?
            .into_iter()
            .find(|p| p.id == package_id)
            .ok_or_else(|| format!("package not found: {id}"))?;
        // Keep the on-disk folder in step with the display name:
        // dest is dest_root/<sanitized name> (see check_update), so
        // a rename without moving the folder would orphan the clone.
        // Move first; the DB row updates only after the rename
        // succeeds (a rename failure leaves the row unchanged).
        let new_folder = sm_core::packages::sanitize_package_name(&name)
            .map_err(|e| short_error(&e.to_string()))?;
        let old_folder =
            sm_core::packages::sanitize_package_name(&package.name).unwrap_or_default();
        if !old_folder.is_empty() && old_folder != new_folder {
            let old_dest = self.dest_root.join(&old_folder);
            let new_dest = self.dest_root.join(&new_folder);
            if old_dest.is_dir() {
                if new_dest.exists() {
                    return Err(format!("{new_folder} folder already exists"));
                }
                std::fs::rename(&old_dest, &new_dest)
                    .map_err(|e| format!("could not move package folder {old_folder}: {e}"))?;
            }
        }
        package.name = name;
        package.source_url = url;
        self.store
            .update_package(&package)
            .map_err(|e| e.to_string())
    }

    fn check_update(&self, id: &str) -> Result<String, String> {
        let package = self
            .store
            .list_packages()
            .map_err(|e| e.to_string())?
            .into_iter()
            .find(|p| p.id.to_string() == id)
            .ok_or_else(|| format!("package not found: {id}"))?;
        let sanitized = sm_core::packages::sanitize_package_name(&package.name)
            .map_err(|e| short_error(&e.to_string()))?;
        let dest = self.dest_root.join(sanitized);
        if !dest.is_dir() {
            return Err(short_error(&format!(
                "package folder not found: {}",
                dest.display()
            )));
        }
        let result = sm_core::packages::check_for_update(&*self.git, &dest)
            .map_err(|e| short_error(&e.to_string()));
        let current = self.git.head_short(&dest).ok().flatten();
        Ok(package_update_status(&result, current.as_deref()))
    }

    fn pull_package(&mut self, id: &str) -> Result<String, String> {
        let package = self
            .store
            .list_packages()
            .map_err(|e| e.to_string())?
            .into_iter()
            .find(|p| p.id.to_string() == id)
            .ok_or_else(|| format!("package not found: {id}"))?;
        let sanitized = sm_core::packages::sanitize_package_name(&package.name)
            .map_err(|e| short_error(&e.to_string()))?;
        let dest = self.dest_root.join(sanitized);
        if !dest.is_dir() {
            return Err(short_error(&format!(
                "package folder not found: {}",
                dest.display()
            )));
        }
        let check = sm_core::packages::pull_package(&*self.git, &dest)
            .map_err(|e| short_error(&e.to_string()))?;
        Ok(crate::quick_copy_model::pull_status_text(
            check.before.as_deref(),
            check.after.as_deref(),
        ))
    }

    fn install_npx(&mut self, spec: &str) -> Result<usize, String> {
        let (owner, repo) = validate_npx_spec(spec)?;
        let spec = format!("{owner}/{repo}");
        let source_url = format!("npx:{spec}");
        // Already-installed guard (exact source_url, as the git path).
        let already = self
            .store
            .list_packages()
            .map(|packages| packages.iter().any(|p| p.source_url == source_url))
            .unwrap_or(false);
        if already {
            return Err(format!("{repo} is already installed."));
        }
        let folder = sm_core::packages::sanitize_package_name(&format!("{owner}-{repo}"))
            .map_err(|e| short_error(&e.to_string()))?;
        let dest = self.dest_root.join(&folder);
        std::fs::create_dir_all(&dest).map_err(|e| short_error(&e.to_string()))?;
        // Old-app semantics (ef1d7ed catalog.py): `npx skills add
        // <spec>` with default args `--all`, run inside the dest
        // folder so installer output lands under dest_root/<folder>.
        match self
            .process
            .run("npx", &["--yes", "skills", "add", &spec, "--all"], &dest)
        {
            Ok(_output) => {}
            Err(sm_domain::DomainError::PlatformUnavailable(_)) => {
                return Err("npx not found — install Node.js to use npx packages".to_string());
            }
            Err(error) => return Err(short_error(&error.to_string())),
        }
        let outcome = sm_core::discovery::discover_skills(&dest);
        if outcome.skills.is_empty() {
            return Err(format!("{spec} installed no skills (check the spec)"));
        }
        let mut ids = Vec::new();
        for skill in &outcome.skills {
            let id = self
                .store
                .upsert_skill(&SkillUpsert {
                    canonical_path: skill.canonical_path.clone(),
                    name: skill.name.clone(),
                    description: skill.description.clone(),
                    project_id: None,
                    version: skill.version.clone(),
                    category: skill.category.clone(),
                    tags: skill.tags.clone(),
                    body_text: String::new(),
                })
                .map_err(|e| e.to_string())?;
            ids.push(id);
        }
        let package = Package {
            id: PackageId::new(),
            name: repo,
            source_url,
            version: None,
        };
        self.store
            .insert_package(&package)
            .map_err(|e| e.to_string())?;
        self.store
            .set_package_skills(package.id, &ids)
            .map_err(|e| e.to_string())?;
        Ok(ids.len())
    }
}

/// [`SnapSource`] delegating to the injected screenshot/paste ports
/// (production: portal screenshot + ydotool paste via `sm-platform`
/// input guard — both injected by `sm-app` composition).
pub struct StoreSnapSource {
    screenshot: Arc<dyn ScreenshotPort>,
    paste: Arc<dyn PastePort>,
}

impl StoreSnapSource {
    pub fn new(screenshot: Arc<dyn ScreenshotPort>, paste: Arc<dyn PastePort>) -> Self {
        Self { screenshot, paste }
    }
}

impl SnapSource for StoreSnapSource {
    fn capture_png(&self) -> Result<Vec<u8>, String> {
        self.screenshot
            .capture_full_png()
            .map_err(|e| e.to_string())
    }

    fn capture_region_png(&self) -> Result<Vec<u8>, String> {
        self.screenshot
            .capture_interactive_png()
            .map_err(|e| e.to_string())
    }

    fn paste(&self) -> Result<(), String> {
        self.paste.paste().map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library_model::FakeClipboard;
    use sm_domain::SkillUpsert;
    use std::path::{Path, PathBuf};
    use std::sync::Mutex as StdMutex;

    /// Fake git: clone plants one skill (mirrors sm-core's own fake).
    /// Records clone URLs so adoption tests can assert no clone ran.
    struct FakeGitPort {
        head: Option<String>,
        clones: StdMutex<Vec<String>>,
        /// When set, `fetch` moves HEAD to this value (update-check
        /// moved-HEAD simulation).
        fetch_head: StdMutex<Option<String>>,
        fetched: StdMutex<bool>,
    }

    impl FakeGitPort {
        fn new(head: Option<String>) -> Self {
            Self {
                head,
                clones: StdMutex::new(Vec::new()),
                fetch_head: StdMutex::new(None),
                fetched: StdMutex::new(false),
            }
        }

        fn clone_count(&self) -> usize {
            self.clones.lock().unwrap().len()
        }

        fn script_fetch_head(&self, head: Option<String>) {
            *self.fetch_head.lock().unwrap() = head;
            // Re-arm: the NEXT fetch moves HEAD (a prior check's
            // fetch must not leak into the next check's "before").
            *self.fetched.lock().unwrap() = false;
        }
    }

    impl GitPort for FakeGitPort {
        fn head_short(&self, _repo: &Path) -> sm_domain::DomainResult<Option<String>> {
            if *self.fetched.lock().unwrap() {
                let moved = self.fetch_head.lock().unwrap().clone();
                if moved.is_some() {
                    return Ok(moved);
                }
            }
            Ok(self.head.clone())
        }
        fn is_dirty(&self, _repo: &Path) -> sm_domain::DomainResult<bool> {
            Ok(false)
        }
        fn clone_repo(&self, url: &str, dest: &Path) -> sm_domain::DomainResult<()> {
            self.clones.lock().unwrap().push(url.to_string());
            let skill_dir = dest.join("skill-one");
            std::fs::create_dir_all(&skill_dir).unwrap();
            std::fs::write(
                skill_dir.join("SKILL.md"),
                "---\nname: planted-skill\ndescription: Planted by the fake.\n---\n# Planted\n",
            )
            .unwrap();
            Ok(())
        }
        fn fetch(&self, _repo: &Path) -> sm_domain::DomainResult<()> {
            *self.fetched.lock().unwrap() = true;
            Ok(())
        }
        fn pull(&self, _repo: &Path) -> sm_domain::DomainResult<()> {
            // Same moved-HEAD scripting as fetch (pull = fetch+merge
            // from this fake's point of view).
            *self.fetched.lock().unwrap() = true;
            Ok(())
        }
        fn changed_files(&self, _repo: &Path) -> sm_domain::DomainResult<Vec<PathBuf>> {
            Ok(Vec::new())
        }
    }

    /// Recording [`sm_domain::ProcessPort`] fake: records every
    /// (program, args, cwd) call, optionally plants a SKILL.md into
    /// the cwd (npx side effect), optionally fails as missing-binary.
    #[derive(Default)]
    struct FakeProcessPort {
        calls: StdMutex<Vec<(String, Vec<String>, PathBuf)>>,
        missing_binary: bool,
        plant_skill: bool,
    }

    impl FakeProcessPort {
        fn new() -> Self {
            Self::default()
        }
        fn planting() -> Self {
            Self {
                plant_skill: true,
                ..Self::default()
            }
        }
        fn missing() -> Self {
            Self {
                missing_binary: true,
                ..Self::default()
            }
        }
        fn calls(&self) -> Vec<(String, Vec<String>, PathBuf)> {
            self.calls.lock().unwrap().clone()
        }
    }

    impl sm_domain::ProcessPort for FakeProcessPort {
        fn run(&self, program: &str, args: &[&str], cwd: &Path) -> sm_domain::DomainResult<String> {
            self.calls.lock().unwrap().push((
                program.to_string(),
                args.iter().map(|a| a.to_string()).collect(),
                cwd.to_path_buf(),
            ));
            if self.missing_binary {
                return Err(sm_domain::DomainError::PlatformUnavailable(
                    "npx not found (fake)".to_string(),
                ));
            }
            if self.plant_skill {
                let dir = cwd.join("planted-skill");
                std::fs::create_dir_all(&dir).unwrap();
                std::fs::write(
                    dir.join("SKILL.md"),
                    "---\nname: planted-skill\ndescription: Planted by the fake process.\n---\n# Planted\n",
                )
                .unwrap();
            }
            Ok("ok".to_string())
        }
    }

    struct FakeScreenshotPort {
        result: Result<Vec<u8>, String>,
    }

    impl ScreenshotPort for FakeScreenshotPort {
        fn capture_full_png(&self) -> sm_domain::DomainResult<Vec<u8>> {
            self.result.clone().map_err(sm_domain::DomainError::Storage)
        }
    }

    struct FakePastePort {
        count: StdMutex<usize>,
        fail: Option<String>,
    }

    impl PastePort for FakePastePort {
        fn paste(&self) -> sm_domain::DomainResult<()> {
            *self.count.lock().unwrap() += 1;
            match &self.fail {
                Some(message) => Err(sm_domain::DomainError::Storage(message.clone())),
                None => Ok(()),
            }
        }
    }

    fn meta(name: &str, id: SkillId, path: &str, description: &str) -> SkillMeta {
        SkillMeta {
            id,
            canonical_path: PathBuf::from(path),
            name: name.to_string(),
            description: description.to_string(),
            project_id: None,
            version: None,
            tags: Vec::new(),
            category: String::new(),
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
        let mut alpha = meta("alpha", alpha_id, "/skills/alpha/SKILL.md", "First one.");
        let alpha_project = ProjectId::new();
        alpha.project_id = Some(alpha_project);
        alpha.version = Some("1.2.0".to_string());
        alpha.tags = vec!["pdf".to_string(), "docs".to_string()];
        let metas = vec![
            meta("zeta", zeta_id, "/skills/zeta/SKILL.md", "Last one."),
            alpha,
            meta("mid", mid_id, "/skills/mid/SKILL.md", "Middle one."),
        ];
        let mut states = BTreeMap::new();
        states.insert(alpha_id.to_string(), state(alpha_id, true, true));
        states.insert(mid_id.to_string(), state(mid_id, false, true));
        let mut project_names = BTreeMap::new();
        project_names.insert(alpha_project.to_string(), "dotfiles".to_string());

        let rows = rows_from(&metas, &states, &project_names);

        let names: Vec<&str> = rows.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["alpha", "mid", "zeta"], "sorted by name");

        assert_eq!(rows[0].id, alpha_id.to_string());
        assert!(rows[0].starred && rows[0].archived);
        assert_eq!(rows[0].path, "/skills/alpha/SKILL.md");
        assert_eq!(rows[0].description, "First one.");
        // New metadata fields land from meta + project-names map.
        assert_eq!(rows[0].project_name.as_deref(), Some("dotfiles"));
        assert_eq!(rows[0].version.as_deref(), Some("1.2.0"));
        assert_eq!(rows[0].tags, ["pdf".to_string(), "docs".to_string()]);
        assert_eq!(rows[0].category, "");
        assert_eq!(
            rows[0].project_id.as_deref(),
            Some(alpha_project.to_string().as_str())
        );
        assert_eq!(rows[1].project_id, None);
        assert_eq!(rows[1].project_name, None);
        assert_eq!(rows[1].version, None);
        assert!(rows[1].tags.is_empty());

        assert!(!rows[1].starred && rows[1].archived);

        // Missing state -> defaults.
        assert_eq!(rows[2].id, zeta_id.to_string());
        assert!(!rows[2].starred && !rows[2].archived);
    }

    #[test]
    fn rows_from_empty_inventory_is_empty() {
        assert!(rows_from(&[], &BTreeMap::new(), &BTreeMap::new()).is_empty());
    }

    #[test]
    fn store_skill_body_reads_file_and_strips_frontmatter() {
        use std::time::{SystemTime, UNIX_EPOCH};
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let dir =
            std::env::temp_dir().join(format!("sm-ui-skill-body-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(dir.join("demo")).unwrap();
        let file = dir.join("demo").join("SKILL.md");
        std::fs::write(
            &file,
            "---\nname: demo\ndescription: Demo.\n---\n# Demo\n\nPreview body.\n",
        )
        .unwrap();

        let store = Arc::new(sm_store::Store::open_in_memory().unwrap());
        let skill_id = store
            .upsert_skill(&SkillUpsert {
                canonical_path: file.clone(),
                name: "demo".to_string(),
                description: "Demo.".to_string(),
                project_id: None,
                version: None,
                category: String::new(),
                tags: Vec::new(),
                body_text: String::new(),
            })
            .unwrap();

        let source = StoreLibrarySource::new(store);
        assert_eq!(
            source.skill_body(&skill_id.to_string()).unwrap(),
            "# Demo\n\nPreview body.\n"
        );
        assert!(source.skill_body("not-a-uuid").is_none());
        assert!(
            source
                .skill_body("00000000-0000-0000-0000-000000000000")
                .is_none()
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn store_references_for_extracts_names_from_file_content() {
        use std::time::{SystemTime, UNIX_EPOCH};
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let dir = std::env::temp_dir().join(format!("sm-ui-refs-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(dir.join("demo")).unwrap();
        let file = dir.join("demo").join("SKILL.md");
        std::fs::write(
            &file,
            "---\nname: demo\ndescription: Demo.\n---\n# Demo\n\nUse /alpha-skill then @beta-skill.\n",
        )
        .unwrap();

        let store = Arc::new(sm_store::Store::open_in_memory().unwrap());
        let skill_id = store
            .upsert_skill(&SkillUpsert {
                canonical_path: file.clone(),
                name: "demo".to_string(),
                description: "Demo.".to_string(),
                project_id: None,
                version: None,
                category: String::new(),
                tags: Vec::new(),
                body_text: String::new(),
            })
            .unwrap();

        let source = StoreLibrarySource::new(store);
        assert_eq!(
            source.references_for(&skill_id.to_string()),
            ["alpha-skill", "beta-skill"]
        );
        assert!(source.references_for("not-a-uuid").is_empty());
        assert!(
            source
                .references_for("00000000-0000-0000-0000-000000000000")
                .is_empty()
        );

        let _ = std::fs::remove_dir_all(&dir);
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
                category: String::new(),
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
                    category: String::new(),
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
        let source =
            StoreQuickCopySource::new(store.clone(), fake, Arc::new(FakeGitPort::new(None)));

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
            Arc::new(FakeGitPort::new(None)),
        );
        source.copy("hello-ref").unwrap();
        assert_eq!(fake.texts(), ["hello-ref".to_string()]);

        let failing = Arc::new(FakeClipboard::failing("wl-copy exited 1"));
        let mut source = StoreQuickCopySource::new(
            Arc::new(sm_store::Store::open_in_memory().unwrap()),
            failing.clone(),
            Arc::new(FakeGitPort::new(None)),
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

    #[test]
    fn store_library_collection_filter_narrows_rows() {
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
        for (name, pid) in [("a-skill", project_a.id), ("b-skill", project_b.id)] {
            store
                .upsert_skill(&SkillUpsert {
                    canonical_path: PathBuf::from(format!("/skills/{name}/SKILL.md")),
                    name: name.to_string(),
                    description: String::new(),
                    project_id: Some(pid),
                    version: None,
                    category: String::new(),
                    tags: Vec::new(),
                    body_text: String::new(),
                })
                .unwrap();
        }
        let collection = Collection {
            id: CollectionId::new(),
            name: "Favourites".to_string(),
        };
        store.insert_collection(&collection).unwrap();
        store
            .set_collection_projects(collection.id, &[project_a.id])
            .unwrap();

        let mut source = StoreLibrarySource::new(store.clone());
        assert_eq!(source.rows().len(), 2);
        let collections = source.collections();
        assert_eq!(collections.len(), 1);
        assert_eq!(collections[0].name, "Favourites");
        assert_eq!(
            source.project_options(),
            [
                (
                    project_a.id.to_string(),
                    "dotfiles".to_string(),
                    "/home/tester/dotfiles".to_string()
                ),
                (
                    project_b.id.to_string(),
                    "monorepo".to_string(),
                    "/home/tester/monorepo".to_string()
                ),
            ]
            .to_vec()
        );

        source.set_collection_filter(Some(collection.id.to_string()));
        let rows = source.rows();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].name, "a-skill");

        source.set_collection_filter(Some("not-a-uuid".to_string()));
        assert!(source.rows().is_empty(), "invalid filter id -> empty");
        source.set_collection_filter(Some("00000000-0000-0000-0000-000000000000".to_string()));
        assert!(source.rows().is_empty(), "unknown collection -> empty");

        source.set_collection_filter(None);
        assert_eq!(source.rows().len(), 2);
    }

    #[test]
    fn store_settings_collections_crud() {
        let store = Arc::new(sm_store::Store::open_in_memory().unwrap());
        let mut source = StoreSettingsSource::new(store.clone(), true);

        assert!(source.create_collection("   ").is_err());
        source.create_collection("Favourites").unwrap();
        let collections = source.collections();
        assert_eq!(collections.len(), 1);
        let collection_id = collections[0].id.clone();

        source
            .add_project("dotfiles", "/nonexistent-dotfiles")
            .unwrap();
        let project_id = source.projects()[0].id.clone();

        source.assign_project(&collection_id, &project_id).unwrap();
        source.assign_project(&collection_id, &project_id).unwrap();
        let members = source.collection_projects(&collection_id);
        assert_eq!(members.len(), 1, "assign dedups");
        assert_eq!(members[0].name, "dotfiles");

        assert!(source.assign_project(&collection_id, "not-a-uuid").is_err());
        assert!(source.assign_project("not-a-uuid", &project_id).is_err());

        source
            .unassign_project(&collection_id, &project_id)
            .unwrap();
        assert!(source.collection_projects(&collection_id).is_empty());
        assert!(source.unassign_project("not-a-uuid", &project_id).is_err());

        source.delete_collection(&collection_id).unwrap();
        assert!(source.collections().is_empty());
        assert!(source.delete_collection(&collection_id).is_err());
        assert!(source.collection_projects("not-a-uuid").is_empty());
    }

    #[test]
    fn store_commands_create_add_dedup_remove() {
        let store = Arc::new(sm_store::Store::open_in_memory().unwrap());
        let upsert = |store: &sm_store::Store, name: &str| {
            store
                .upsert_skill(&SkillUpsert {
                    canonical_path: PathBuf::from(format!("/skills/{name}/SKILL.md")),
                    name: name.to_string(),
                    description: String::new(),
                    project_id: None,
                    version: None,
                    category: String::new(),
                    tags: Vec::new(),
                    body_text: String::new(),
                })
                .unwrap()
                .to_string()
        };
        let skill_a = upsert(&store, "skill-a");
        let skill_b = upsert(&store, "skill-b");

        let mut source = StoreCommandsSource::new(store.clone());
        assert!(source.create_command("  ").is_err());
        let bundle_id = source.create_command("Bundle").unwrap();
        let alpha_id = source.create_command("Alpha").unwrap();

        // plan_carry dedup: existing first, incoming deduped.
        source
            .add_skills(
                &bundle_id,
                &[skill_a.clone(), skill_b.clone(), skill_a.clone()],
            )
            .unwrap();
        source
            .add_skills(&bundle_id, std::slice::from_ref(&skill_b))
            .unwrap();
        let commands = source.commands();
        assert_eq!(
            commands.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(),
            ["Alpha", "Bundle"],
            "commands sorted by name"
        );
        let bundle = commands.iter().find(|c| c.id == bundle_id).unwrap();
        assert_eq!(bundle.skill_ids, [skill_a.clone(), skill_b.clone()]);

        source.remove_skill(&bundle_id, &skill_a).unwrap();
        let bundle = source
            .commands()
            .into_iter()
            .find(|c| c.id == bundle_id)
            .unwrap();
        assert_eq!(bundle.skill_ids, [skill_b]);

        assert!(source.add_skills("not-a-uuid", &[]).is_err());
        assert!(source.remove_skill(&bundle_id, "not-a-uuid").is_err());
        assert!(
            source
                .add_skills("00000000-0000-0000-0000-000000000000", &[skill_a])
                .is_err()
        );
        // Alpha untouched.
        let alpha = source
            .commands()
            .into_iter()
            .find(|c| c.id == alpha_id)
            .unwrap();
        assert!(alpha.skill_ids.is_empty());
    }

    #[test]
    fn store_packages_installs_links_and_removes_with_fake_git() {
        use std::time::{SystemTime, UNIX_EPOCH};
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let root =
            std::env::temp_dir().join(format!("sm-ui-packages-{}-{nanos}", std::process::id()));
        let dest_root = root.join("packages");
        std::fs::create_dir_all(&dest_root).unwrap();

        let store = Arc::new(sm_store::Store::open_in_memory().unwrap());
        let git = Arc::new(FakeGitPort::new(Some("abc1234".to_string())));
        let mut source = StorePackagesSource::new(
            store.clone(),
            git,
            dest_root,
            Arc::new(FakeProcessPort::new()),
        );

        assert!(source.install("  ", None).is_err());
        assert_eq!(
            source
                .install("https://example.invalid/my-pkg.git", None)
                .unwrap(),
            1
        );

        let packages = source.packages();
        assert_eq!(packages.len(), 1);
        assert_eq!(packages[0].name, "my-pkg");
        assert_eq!(packages[0].version.as_deref(), Some("abc1234"));
        assert_eq!(packages[0].skill_count, 1);

        let package_id = PackageId(uuid::Uuid::parse_str(&packages[0].id).unwrap());
        assert_eq!(store.package_skills(package_id).unwrap().len(), 1);
        let skills = store.list_skills(None).unwrap();
        assert_eq!(skills.len(), 1);
        assert_eq!(skills[0].name, "planted-skill");

        let package_row_id = packages[0].id.clone();
        source.remove(&package_row_id).unwrap();
        assert!(source.packages().is_empty());
        assert!(store.list_packages().unwrap().is_empty());
        assert!(source.remove(&package_row_id).is_err());
        assert!(source.remove("not-a-uuid").is_err());

        let _ = std::fs::remove_dir_all(&root);
    }

    /// Catalog installs carry a preferred display name: two repos
    /// whose URLs share the basename `skills` must land in distinct
    /// destination dirs (named from the display name) instead of
    /// colliding on `dest_root/skills`.
    #[test]
    fn store_packages_named_catalog_installs_do_not_collide() {
        use std::time::{SystemTime, UNIX_EPOCH};
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let root = std::env::temp_dir().join(format!(
            "sm-ui-packages-named-{}-{nanos}",
            std::process::id()
        ));
        let dest_root = root.join("packages");
        std::fs::create_dir_all(&dest_root).unwrap();

        let store = Arc::new(sm_store::Store::open_in_memory().unwrap());
        let git = Arc::new(FakeGitPort::new(Some("abc1234".to_string())));
        let mut source = StorePackagesSource::new(
            store.clone(),
            git,
            dest_root.clone(),
            Arc::new(FakeProcessPort::new()),
        );

        assert_eq!(source.catalog().len(), 7);
        assert_eq!(
            source
                .install(
                    "https://github.com/vercel-labs/skills.git",
                    Some("Vercel Skills")
                )
                .unwrap(),
            1
        );
        assert_eq!(
            source
                .install(
                    "https://github.com/anthropics/skills.git",
                    Some("Anthropic Skills")
                )
                .unwrap(),
            1
        );

        // Distinct sanitized destination dirs, each with its skill.
        let vercel_dest = dest_root.join("Vercel_Skills");
        let anthropic_dest = dest_root.join("Anthropic_Skills");
        assert!(vercel_dest.join("skill-one").join("SKILL.md").exists());
        assert!(anthropic_dest.join("skill-one").join("SKILL.md").exists());
        assert!(!dest_root.join("skills").exists(), "no basename collision");

        let packages = source.packages();
        assert_eq!(packages.len(), 2);
        let mut names: Vec<&str> = packages.iter().map(|p| p.name.as_str()).collect();
        names.sort_unstable();
        assert_eq!(names, ["Anthropic Skills", "Vercel Skills"]);
        let mut urls: Vec<&str> = packages.iter().map(|p| p.source_url.as_str()).collect();
        urls.sort_unstable();
        assert_eq!(
            urls,
            [
                "https://github.com/anthropics/skills.git",
                "https://github.com/vercel-labs/skills.git",
            ]
        );
        let mut ids: Vec<&str> = packages.iter().map(|p| p.id.as_str()).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), 2, "distinct package ids");
        assert!(packages.iter().all(|p| p.skill_count == 1));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn store_quick_copy_deploy_and_check_sync_temp_tree() {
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
            std::env::temp_dir().join(format!("sm-ui-deploy-{}-{nanos}", std::process::id()));
        let tree = TempTree(root.clone());
        let skill_file = root.join("src").join("alpha").join("SKILL.md");
        std::fs::create_dir_all(skill_file.parent().unwrap()).unwrap();
        std::fs::write(
            &skill_file,
            "---\nname: alpha\ndescription: A.\n---\n# Alpha\n",
        )
        .unwrap();
        let project_dir = root.join("proj");
        std::fs::create_dir_all(&project_dir).unwrap();

        let store = Arc::new(sm_store::Store::open_in_memory().unwrap());
        let project = Project {
            id: ProjectId::new(),
            name: "proj".to_string(),
            path: project_dir.clone(),
            alias: None,
        };
        store.insert_project(&project).unwrap();
        let skill_id = store
            .upsert_skill(&SkillUpsert {
                canonical_path: skill_file.clone(),
                name: "alpha".to_string(),
                description: "A.".to_string(),
                project_id: Some(project.id),
                version: None,
                category: String::new(),
                tags: Vec::new(),
                body_text: String::new(),
            })
            .unwrap();

        let clipboard = Arc::new(FakeClipboard::new());
        let mut source =
            StoreQuickCopySource::new(store.clone(), clipboard, Arc::new(FakeGitPort::new(None)));

        assert_eq!(
            source
                .check_sync(&skill_id.to_string(), &project.id.to_string())
                .unwrap(),
            "Not deployed yet."
        );

        let dest = source
            .deploy(&skill_id.to_string(), &project.id.to_string(), false)
            .unwrap();
        assert!(
            Path::new(&dest).join("SKILL.md").exists(),
            "deployed dest: {dest}"
        );
        assert_eq!(
            source
                .check_sync(&skill_id.to_string(), &project.id.to_string())
                .unwrap(),
            "Up to date."
        );

        // The Library source deploys through the same helper.
        std::fs::remove_dir_all(&dest).unwrap();
        let mut library = StoreLibrarySource::new(store.clone());
        let lib_dest = library
            .deploy(&skill_id.to_string(), &project.id.to_string(), true)
            .unwrap();
        assert!(
            Path::new(&lib_dest).join("SKILL.md").exists(),
            "library-deployed dest: {lib_dest}"
        );

        // Second deploy refuses (destination exists); bad ids error.
        assert!(
            source
                .deploy(&skill_id.to_string(), &project.id.to_string(), false)
                .is_err()
        );
        assert!(
            source
                .deploy("not-a-uuid", &project.id.to_string(), false)
                .is_err()
        );
        assert!(
            source
                .check_sync(&skill_id.to_string(), "not-a-uuid")
                .is_err()
        );

        drop(tree);
    }

    #[test]
    fn store_sync_summaries_counts_missing_then_up_to_date() {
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
            std::env::temp_dir().join(format!("sm-ui-syncsum-{}-{nanos}", std::process::id()));
        let tree = TempTree(root.clone());
        let skill_file = root.join("src").join("alpha").join("SKILL.md");
        std::fs::create_dir_all(skill_file.parent().unwrap()).unwrap();
        std::fs::write(
            &skill_file,
            "---\nname: alpha\ndescription: A.\n---\n# Alpha\n",
        )
        .unwrap();
        let project_dir = root.join("proj");
        std::fs::create_dir_all(&project_dir).unwrap();

        let store = Arc::new(sm_store::Store::open_in_memory().unwrap());
        let project = Project {
            id: ProjectId::new(),
            name: "proj".to_string(),
            path: project_dir.clone(),
            alias: None,
        };
        store.insert_project(&project).unwrap();
        let skill_id = store
            .upsert_skill(&SkillUpsert {
                canonical_path: skill_file.clone(),
                name: "alpha".to_string(),
                description: "A.".to_string(),
                project_id: Some(project.id),
                version: None,
                category: String::new(),
                tags: Vec::new(),
                body_text: String::new(),
            })
            .unwrap();

        let mut source = StoreQuickCopySource::new(
            store.clone(),
            Arc::new(FakeClipboard::new()),
            Arc::new(FakeGitPort::new(None)),
        );

        // skill_rows carry the owning project id now.
        let listed = source.skills_for(&project.id.to_string());
        assert_eq!(listed.len(), 1);
        assert_eq!(
            listed[0].project_id.as_deref(),
            Some(project.id.to_string().as_str())
        );

        // Nothing deployed yet.
        let summaries = source.sync_summaries();
        assert_eq!(summaries.len(), 1);
        assert_eq!(summaries[0].project_name, "proj");
        assert_eq!(summaries[0].missing, 1);
        assert_eq!(summaries[0].up_to_date, 0);
        assert!(summaries[0].stale_names.is_empty());

        // Deploy, then the summary flips to up to date.
        source
            .deploy(&skill_id.to_string(), &project.id.to_string(), false)
            .unwrap();
        let summaries = source.sync_summaries();
        assert_eq!(summaries[0].up_to_date, 1);
        assert_eq!(summaries[0].missing, 0);

        drop(tree);
    }

    #[test]
    fn store_snap_source_delegates_and_maps_errors() {
        let shot = Arc::new(FakeScreenshotPort {
            result: Ok(vec![9, 8, 7]),
        });
        let paste = Arc::new(FakePastePort {
            count: StdMutex::new(0),
            fail: None,
        });
        let source = StoreSnapSource::new(shot, paste.clone());
        assert_eq!(source.capture_png().unwrap(), vec![9, 8, 7]);
        source.paste().unwrap();
        assert_eq!(*paste.count.lock().unwrap(), 1);

        let failing = StoreSnapSource::new(
            Arc::new(FakeScreenshotPort {
                result: Err("portal dismissed".to_string()),
            }),
            Arc::new(FakePastePort {
                count: StdMutex::new(0),
                fail: Some("ydotool refused".to_string()),
            }),
        );
        let error = failing.capture_png().unwrap_err();
        assert!(error.contains("portal dismissed"), "error was: {error}");
        let error = failing.paste().unwrap_err();
        assert!(error.contains("ydotool refused"), "error was: {error}");
    }

    /// Temp dest_root with a pre-planted orphan package tree
    /// (cloned earlier, DB row never landed — the reported defect).
    fn orphan_dest_root(skills: &[(&str, &str)]) -> (PathBuf, PathBuf) {
        use std::time::{SystemTime, UNIX_EPOCH};
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let root =
            std::env::temp_dir().join(format!("sm-ui-orphan-{}-{nanos}", std::process::id()));
        let dest_root = root.join("packages");
        let dest = dest_root.join("Marketing_Skills");
        for (dir, name) in skills {
            let skill_dir = dest.join(dir);
            std::fs::create_dir_all(&skill_dir).unwrap();
            std::fs::write(
                skill_dir.join("SKILL.md"),
                format!("---\nname: {name}\ndescription: Orphan {name}.\n---\n# {name}\n"),
            )
            .unwrap();
        }
        (root, dest_root)
    }

    #[test]
    fn store_packages_adopts_orphan_dest_without_cloning() {
        let (root, dest_root) =
            orphan_dest_root(&[("seo-skill", "seo-skill"), ("ads-skill", "ads-skill")]);
        let store = Arc::new(sm_store::Store::open_in_memory().unwrap());
        let git = Arc::new(FakeGitPort::new(Some("def5678".to_string())));
        let mut source = StorePackagesSource::new(
            store.clone(),
            git.clone(),
            dest_root.clone(),
            Arc::new(FakeProcessPort::new()),
        );

        let url = "https://github.com/coreyhaines31/marketingskills.git";
        assert_eq!(source.install(url, Some("Marketing Skills")).unwrap(), 2);
        assert_eq!(git.clone_count(), 0, "adoption must skip clone entirely");

        let packages = source.packages();
        assert_eq!(packages.len(), 1);
        assert_eq!(packages[0].name, "Marketing Skills");
        assert_eq!(packages[0].source_url, url, "source_url stored verbatim");
        assert_eq!(packages[0].version.as_deref(), Some("def5678"));
        assert_eq!(packages[0].skill_count, 2);
        let package_id = PackageId(uuid::Uuid::parse_str(&packages[0].id).unwrap());
        assert_eq!(store.package_skills(package_id).unwrap().len(), 2);
        assert_eq!(store.list_skills(None).unwrap().len(), 2);

        // Second install of the same URL: short already-installed error.
        let error = source.install(url, Some("Marketing Skills")).unwrap_err();
        assert!(error.contains("already installed"), "error was: {error}");
        assert!(error.chars().count() < 110, "error was: {error}");
        assert_eq!(git.clone_count(), 0);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn store_package_remove_reclaims_cloned_folder() {
        let (root, dest_root) = orphan_dest_root(&[("seo-skill", "seo-skill")]);
        let dest = dest_root.join("Marketing_Skills");
        assert!(dest.is_dir());
        let store = Arc::new(sm_store::Store::open_in_memory().unwrap());
        let git = Arc::new(FakeGitPort::new(Some("def5678".to_string())));
        let mut source = StorePackagesSource::new(
            store.clone(),
            git.clone(),
            dest_root.clone(),
            Arc::new(FakeProcessPort::new()),
        );
        source
            .install(
                "https://github.com/coreyhaines31/marketingskills.git",
                Some("Marketing Skills"),
            )
            .unwrap();
        let id = source.packages()[0].id.clone();

        source.remove(&id).unwrap();
        assert!(!dest.exists(), "cloned folder reclaimed on remove");
        assert!(source.packages().is_empty(), "row deleted on remove");
        // Second remove: not found, and it must not error the folder away.
        assert!(source.remove(&id).is_err());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn store_packages_orphan_without_skills_errors_short_and_pathless() {
        let (root, dest_root) = orphan_dest_root(&[]);
        // Non-empty dir, but no SKILL.md anywhere inside.
        let stray = dest_root.join("Marketing_Skills").join("random.txt");
        std::fs::create_dir_all(stray.parent().unwrap()).unwrap();
        std::fs::write(&stray, "not a skill\n").unwrap();

        let store = Arc::new(sm_store::Store::open_in_memory().unwrap());
        let git = Arc::new(FakeGitPort::new(None));
        let mut source = StorePackagesSource::new(
            store.clone(),
            git.clone(),
            dest_root.clone(),
            Arc::new(FakeProcessPort::new()),
        );

        let error = source
            .install(
                "https://github.com/coreyhaines31/marketingskills.git",
                Some("Marketing Skills"),
            )
            .unwrap_err();
        assert!(error.contains("contains no skills"), "error was: {error}");
        assert!(
            !error.contains(&dest_root.to_string_lossy().into_owned()),
            "error must not leak the absolute dest path: {error}"
        );
        assert!(
            error.chars().count() < 160,
            "error too long: {} chars: {error}",
            error.chars().count()
        );
        assert_eq!(git.clone_count(), 0, "adoption path must not clone");
        assert!(source.packages().is_empty(), "nothing installed on failure");

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn store_package_update_and_check_update_roundtrip() {
        use std::time::{SystemTime, UNIX_EPOCH};
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let root =
            std::env::temp_dir().join(format!("sm-ui-pkgedit-{}-{nanos}", std::process::id()));
        let dest_root = root.join("packages");
        let dest = dest_root.join("Marketing_Skills");
        std::fs::create_dir_all(dest.join("seo-skill")).unwrap();
        std::fs::write(
            dest.join("seo-skill").join("SKILL.md"),
            "---\nname: seo-skill\ndescription: SEO.\n---\n# SEO\n",
        )
        .unwrap();

        let store = Arc::new(sm_store::Store::open_in_memory().unwrap());
        let git = Arc::new(FakeGitPort::new(Some("abc1234".to_string())));
        let mut source = StorePackagesSource::new(
            store.clone(),
            git.clone(),
            dest_root.clone(),
            Arc::new(FakeProcessPort::new()),
        );

        let url = "https://github.com/coreyhaines31/marketingskills.git";
        source.install(url, Some("Marketing Skills")).unwrap();
        let id = source.packages()[0].id.clone();

        // Edit: rename + new URL; version/links preserved.
        source
            .update_package(
                &id,
                "Marketing Renamed",
                "https://example.invalid/moved.git",
            )
            .unwrap();
        let packages = source.packages();
        assert_eq!(packages[0].name, "Marketing Renamed");
        assert_eq!(packages[0].source_url, "https://example.invalid/moved.git");
        assert_eq!(packages[0].skill_count, 1);
        assert!(source.update_package(&id, " ", "https://x").is_err());
        assert!(source.update_package("missing", "x", "https://x").is_err());
        assert_eq!(source.packages()[0].name, "Marketing Renamed");

        // Rename moved the folder (P4), so Check resolves the new
        // dest directly: HEAD unchanged -> up to date.
        assert_eq!(source.check_update(&id).unwrap(), "Up to date (abc1234)");

        // Fetch moves HEAD -> update available with both shorts.
        git.script_fetch_head(Some("def5678".to_string()));
        assert_eq!(
            source.check_update(&id).unwrap(),
            "Update available: abc1234 → def5678"
        );
        assert!(source.check_update("missing").is_err());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn store_settings_persist_appearance_window_lastpage_and_diagnostics() {
        let store = Arc::new(sm_store::Store::open_in_memory().unwrap());
        let mut source = StoreSettingsSource::new(store.clone(), true);

        // Defaults before anything is stored.
        assert_eq!(source.appearance(), "system");
        assert_eq!(source.window_state(), (None, None, false));
        assert_eq!(source.last_page(), None);

        source.set_appearance("dark").unwrap();
        assert_eq!(source.appearance(), "dark");
        assert!(source.set_appearance("sepia").is_err());
        assert_eq!(source.appearance(), "dark");

        source.save_window_state(1440, 900, true).unwrap();
        assert_eq!(source.window_state(), (Some(1440), Some(900), true));

        source.save_last_page("settings").unwrap();
        assert_eq!(source.last_page().as_deref(), Some("settings"));

        // Diagnostics: schema from the real store, counts live.
        source.add_project("diagproj", "/nonexistent-diag").unwrap();
        let diag = source.diagnostics();
        assert!(
            diag.schema_version >= 1,
            "schema was {}",
            diag.schema_version
        );
        assert_eq!(diag.projects, 1);
        assert_eq!(diag.skills, 0);
        assert!(diag.portal_available);
        assert!(
            diag.db_path.ends_with("skill-manager/skill-manager.db"),
            "db_path was: {}",
            diag.db_path
        );
        let text = crate::settings_model::diagnostics_text(&diag);
        assert!(text.contains("Schema version:"));
        assert!(text.contains("Projects: 1"));

        // Update check mapping: pure partition over the core parser
        // result (no network in tests); the trait method itself makes
        // the real GitHub call.
        let info = sm_core::app_update::ReleaseInfo {
            tag: "v9.9.9".to_string(),
            html_url: "https://example.invalid/release".to_string(),
            body: None,
            assets: Vec::new(),
        };
        assert_eq!(
            update_check_result("1.0.0", Ok(Some(info.clone()))),
            Ok(Some("v9.9.9".to_string()))
        );
        assert_eq!(update_check_result("9.9.9", Ok(Some(info))), Ok(None));
        assert_eq!(update_check_result("1.0.0", Ok(None)), Ok(None));
        assert!(
            update_check_result("1.0.0", Err(sm_core::app_update::AppUpdateError::Http(500)))
                .is_err()
        );
    }

    #[test]
    fn store_settings_persist_shortcuts_accent_font_and_report() {
        let store = Arc::new(sm_store::Store::open_in_memory().unwrap());
        let mut source = StoreSettingsSource::new(store.clone(), false);

        // Defaults.
        assert_eq!(source.shortcut("quickcopy"), "<Alt>1");
        assert_eq!(source.accent(), "system");
        assert_eq!(source.font_family(), "");

        source.set_shortcut("quickcopy", "<Super>q").unwrap();
        assert_eq!(source.shortcut("quickcopy"), "<Super>q");
        assert!(source.set_shortcut("quickcopy", "").is_err());
        assert!(source.set_shortcut("bogus", "<Alt>1").is_err());
        assert_eq!(source.shortcut("quickcopy"), "<Super>q");

        source.reset_shortcuts();
        assert_eq!(source.shortcut("quickcopy"), "<Alt>1");
        assert_eq!(source.shortcut("library"), "<Alt>2");

        source.set_accent("teal").unwrap();
        assert_eq!(source.accent(), "teal");
        assert!(source.set_accent("sepia").is_err());
        assert_eq!(source.accent(), "teal");

        source.set_font_family("  Fira Sans ").unwrap();
        assert_eq!(source.font_family(), "Fira Sans");
        source.set_font_family("").unwrap();
        assert_eq!(source.font_family(), "");

        // Report bundle: header + diagnostics; no log dir in the
        // test HOME state path is tolerated (placeholder text).
        let report = source.report_text();
        assert!(report.contains("SkillManager report\nVersion: "));
        assert!(report.contains("Schema version:"));
        assert!(report.contains("--- recent log ---"));
    }

    #[test]
    fn newest_log_tail_picks_newest_daily_file_and_caps() {
        use std::time::{SystemTime, UNIX_EPOCH};
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let state = std::env::temp_dir().join(format!("sm-ui-logtail-{nanos}"));
        let logs = state.join("skill-manager").join("logs");
        std::fs::create_dir_all(&logs).unwrap();
        std::fs::write(logs.join("skill-manager.log.2026-12-14"), "old-1\nold-2\n").unwrap();
        let tail_content: Vec<String> = (0..60).map(|i| format!("new-{i}")).collect();
        std::fs::write(
            logs.join("skill-manager.log.2026-12-15"),
            tail_content.join("\n"),
        )
        .unwrap();
        std::fs::write(logs.join("unrelated.txt"), "ignore me\n").unwrap();

        let tail = newest_log_tail(Some(&state), 50);
        assert!(tail.contains("new-59"));
        assert!(tail.contains("new-10"), "50-line cap keeps new-10..new-59");
        assert!(!tail.contains("new-9\n"), "older lines capped away");
        assert!(!tail.contains("old-1"));
        assert_eq!(newest_log_tail(Some(&state.join("missing")), 50), "");
        assert_eq!(newest_log_tail(None, 50), "");

        let _ = std::fs::remove_dir_all(&state);
    }

    #[test]
    fn store_annotations_add_remove_preserves_flags_and_shapes() {
        let store = Arc::new(sm_store::Store::open_in_memory().unwrap());
        let skill_id = store
            .upsert_skill(&SkillUpsert {
                canonical_path: PathBuf::from("/x/demo/SKILL.md"),
                name: "demo".to_string(),
                description: "Demo.".to_string(),
                project_id: None,
                version: None,
                category: String::new(),
                tags: Vec::new(),
                body_text: String::new(),
            })
            .unwrap();
        // Seed flags + a legacy single-object annotations shape.
        let mut state = store.skill_state(skill_id).unwrap();
        state.starred = true;
        state.archived = true;
        state.annotations = serde_json::json!({"text": "legacy note", "points": [1, 2]});
        store.set_skill_state(&state).unwrap();

        let mut source = StoreLibrarySource::new(store.clone());
        let id = skill_id.to_string();
        assert_eq!(source.annotations_for(&id), ["legacy note"]);

        // Add: legacy object preserved verbatim as first element.
        source.add_annotation(&id, "  second note  ").unwrap();
        assert_eq!(source.annotations_for(&id), ["legacy note", "second note"]);
        let saved = store.skill_state(skill_id).unwrap();
        assert!(saved.starred && saved.archived, "flags preserved");
        let items = saved.annotations.as_array().unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(
            items[0]["points"],
            serde_json::json!([1, 2]),
            "legacy object intact"
        );
        assert_eq!(items[1]["text"], "second note");
        assert!(items[1]["created_at"].as_i64().unwrap() > 0);

        // Remove display index 0 (the legacy object).
        source.remove_annotation(&id, 0).unwrap();
        assert_eq!(source.annotations_for(&id), ["second note"]);
        let saved = store.skill_state(skill_id).unwrap();
        assert!(saved.starred && saved.archived);

        assert!(source.add_annotation(&id, " ").is_err());
        assert!(source.remove_annotation(&id, 9).is_err());
        assert!(source.add_annotation("not-a-uuid", "x").is_err());
        assert!(source.annotations_for("not-a-uuid").is_empty());

        // Null shape: add starts a fresh array; remove-all clears to empty array.
        let mut state = store.skill_state(skill_id).unwrap();
        state.annotations = serde_json::Value::Null;
        store.set_skill_state(&state).unwrap();
        source.add_annotation(&id, "fresh").unwrap();
        assert_eq!(source.annotations_for(&id), ["fresh"]);
        source.remove_annotation(&id, 0).unwrap();
        assert!(source.annotations_for(&id).is_empty());
    }

    #[test]
    fn store_sources_add_rescan_remove_indexes_projectless() {
        use std::time::{SystemTime, UNIX_EPOCH};
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let root =
            std::env::temp_dir().join(format!("sm-ui-sources-{}-{nanos}", std::process::id()));
        let src = root.join("mysrc");
        std::fs::create_dir_all(src.join("alpha-skill")).unwrap();
        std::fs::write(
            src.join("alpha-skill").join("SKILL.md"),
            "---\nname: alpha-skill\ndescription: From a source.\n---\n# Alpha\n",
        )
        .unwrap();
        std::fs::write(
            src.join("alpha-skill").join("SKILL.md"),
            "---\nname: alpha-skill\ndescription: From a source.\n---\n# Alpha\n",
        )
        .unwrap();

        let store = Arc::new(sm_store::Store::open_in_memory().unwrap());
        let mut source = StoreSettingsSource::new(store.clone(), false);
        let path_str = src.to_string_lossy().into_owned();

        assert!(source.sources().is_empty());
        assert!(source.add_source("/nonexistent-sm-ui-source").is_err());
        assert_eq!(
            source.add_source(&path_str).unwrap(),
            1,
            "one skill indexed"
        );
        assert_eq!(source.sources(), std::slice::from_ref(&path_str));
        assert!(source.add_source(&path_str).is_err(), "duplicate rejected");

        // Indexed projectlessly.
        let skills = store.list_skills(None).unwrap();
        assert_eq!(skills.len(), 1);
        assert_eq!(skills[0].name, "alpha-skill");
        assert_eq!(skills[0].project_id, None);

        assert_eq!(source.rescan_source(&path_str).unwrap(), 1);
        assert!(source.rescan_source("/elsewhere").is_err());

        source.remove_source(&path_str).unwrap();
        assert!(source.sources().is_empty());
        assert!(source.remove_source(&path_str).is_err());
        // Skills stay indexed after source removal.
        assert_eq!(store.list_skills(None).unwrap().len(), 1);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn store_history_records_via_copy_paths() {
        let store = Arc::new(sm_store::Store::open_in_memory().unwrap());
        let clipboard = Arc::new(FakeClipboard::new());
        let mut quick = StoreQuickCopySource::new(
            store.clone(),
            clipboard.clone(),
            Arc::new(FakeGitPort::new(None)),
        );
        assert!(quick.history(10).is_empty());
        quick.copy("/first/path").unwrap();
        quick.copy("").unwrap(); // empty copy records nothing (repo rules)
        assert_eq!(
            clipboard.texts(),
            ["/first/path".to_string(), "".to_string()]
        );

        let history = quick.history(10);
        assert_eq!(history.len(), 1);
        assert_eq!(history[0].text, "/first/path", "newest first");
        assert!(history[0].created_at > 0);

        // Re-copy via history refreshes recency.
        quick.copy_history_text("/first/path").unwrap();
        assert_eq!(quick.history(10)[0].text, "/first/path");

        // Failed clipboard copy records nothing new.
        let failing = StoreQuickCopySource::new(
            store.clone(),
            Arc::new(FakeClipboard::failing("down")),
            Arc::new(FakeGitPort::new(None)),
        );
        let mut failing = failing;
        assert!(failing.copy("/never").is_err());
        // 2 rows: /first, /first again (re-copy records anew).
        assert_eq!(quick.history(10).len(), 2);

        quick.clear_history();
        assert!(quick.history(10).is_empty());
    }

    #[test]
    fn store_package_rename_moves_folder_and_check_still_works() {
        use std::time::{SystemTime, UNIX_EPOCH};
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let root =
            std::env::temp_dir().join(format!("sm-ui-pkgrename-{}-{nanos}", std::process::id()));
        let dest_root = root.join("packages");

        let store = Arc::new(sm_store::Store::open_in_memory().unwrap());
        let git = Arc::new(FakeGitPort::new(Some("abc1234".to_string())));
        let mut source = StorePackagesSource::new(
            store.clone(),
            git.clone(),
            dest_root.clone(),
            Arc::new(FakeProcessPort::new()),
        );

        // FakeGitPort clone plants dest/skill-one.
        source
            .install("https://example.invalid/orig.git", Some("Orig Pkg"))
            .unwrap();
        let id = source.packages()[0].id.clone();
        let old_dir = dest_root.join("Orig_Pkg");
        let new_dir = dest_root.join("Renamed_Pkg");
        assert!(old_dir.is_dir(), "install planted folder");

        // Rename via edit: folder moves, DB row follows.
        source
            .update_package(&id, "Renamed Pkg", "https://example.invalid/new.git")
            .unwrap();
        assert!(!old_dir.exists(), "old folder moved away");
        assert!(
            new_dir.join("skill-one").join("SKILL.md").exists(),
            "tree preserved"
        );
        assert_eq!(source.packages()[0].name, "Renamed Pkg");

        // Check now resolves the NEW folder (previously "not found").
        assert_eq!(source.check_update(&id).unwrap(), "Up to date (abc1234)");

        // Collision: plant another dest folder, rename onto it refused.
        source
            .install("https://example.invalid/other.git", Some("Other Pkg"))
            .unwrap();
        let other_id = source
            .packages()
            .iter()
            .find(|p| p.name == "Other Pkg")
            .unwrap()
            .id
            .clone();
        let error = source
            .update_package(&other_id, "Renamed Pkg", "https://example.invalid/o.git")
            .unwrap_err();
        assert!(
            error.contains("folder already exists"),
            "error was: {error}"
        );
        assert!(
            !error.contains(&dest_root.to_string_lossy().into_owned()),
            "{error}"
        );
        // Row unchanged after refused rename.
        assert_eq!(
            source
                .packages()
                .iter()
                .find(|p| p.id == other_id)
                .unwrap()
                .name,
            "Other Pkg"
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn store_pull_package_and_project_status_texts() {
        use std::time::{SystemTime, UNIX_EPOCH};
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let root = std::env::temp_dir().join(format!("sm-ui-pull-{}-{nanos}", std::process::id()));
        let dest_root = root.join("packages");
        let proj_dir = root.join("proj");
        std::fs::create_dir_all(proj_dir.join(".git")).unwrap();

        let store = Arc::new(sm_store::Store::open_in_memory().unwrap());
        let git = Arc::new(FakeGitPort::new(Some("abc1234".to_string())));
        let mut packages = StorePackagesSource::new(
            store.clone(),
            git.clone(),
            dest_root.clone(),
            Arc::new(FakeProcessPort::new()),
        );
        let mut quick =
            StoreQuickCopySource::new(store.clone(), Arc::new(FakeClipboard::new()), git.clone());

        // Package pull: install (fake clone plants dest), then pull.
        packages
            .install("https://example.invalid/p.git", Some("Pkg"))
            .unwrap();
        let pkg_id = packages.packages()[0].id.clone();
        assert_eq!(
            packages.pull_package(&pkg_id).unwrap(),
            "Already up to date (abc1234)"
        );
        git.script_fetch_head(Some("def5678".to_string()));
        assert_eq!(
            packages.pull_package(&pkg_id).unwrap(),
            "Updated abc1234 → def5678"
        );
        assert!(packages.pull_package("missing").is_err());

        // Project pull: .git present -> pull; absent -> verbatim error.
        let project = Project {
            id: ProjectId::new(),
            name: "proj".to_string(),
            path: proj_dir.clone(),
            alias: None,
        };
        store.insert_project(&project).unwrap();
        git.script_fetch_head(Some("def5678".to_string()));
        assert_eq!(
            quick.pull_project(&project.id.to_string()).unwrap(),
            "Updated abc1234 → def5678"
        );
        let plain = Project {
            id: ProjectId::new(),
            name: "plain".to_string(),
            path: root.join("plain"),
            alias: None,
        };
        std::fs::create_dir_all(&plain.path).unwrap();
        store.insert_project(&plain).unwrap();
        assert_eq!(
            quick.pull_project(&plain.id.to_string()).unwrap_err(),
            "not a git repository"
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn store_globals_density_and_command_rename_icon() {
        let store = Arc::new(sm_store::Store::open_in_memory().unwrap());
        let mut settings = StoreSettingsSource::new(store.clone(), false);
        assert_eq!(settings.global_hotkey("hotkey_snap"), "Ctrl+Shift+S");
        settings
            .set_global_hotkey("hotkey_snap", "Ctrl+Shift+X")
            .unwrap();
        assert_eq!(settings.global_hotkey("hotkey_snap"), "Ctrl+Shift+X");
        assert!(!settings.compact_rows());
        settings.set_compact_rows(true).unwrap();
        assert!(settings.compact_rows());
        settings.reset_shortcuts();
        assert_eq!(settings.global_hotkey("hotkey_snap"), "Ctrl+Shift+S");

        let mut commands = StoreCommandsSource::new(store.clone());
        let id = commands.create_command("Bundle").unwrap();
        commands.set_command_icon(&id, Some("🚀")).unwrap();
        commands.rename_command(&id, "Renamed").unwrap();
        let rows = commands.commands();
        assert_eq!(rows[0].name, "Renamed");
        assert_eq!(
            rows[0].icon.as_deref(),
            Some("🚀"),
            "icon preserved across rename"
        );
        commands.set_command_icon(&id, None).unwrap();
        assert_eq!(commands.commands()[0].icon, None);
        assert!(commands.rename_command(&id, " ").is_err());
        assert!(commands.rename_command("missing", "x").is_err());
    }

    #[test]
    fn store_install_npx_flow_and_error_mapping() {
        use std::time::{SystemTime, UNIX_EPOCH};
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let root = std::env::temp_dir().join(format!("sm-ui-npx-{}-{nanos}", std::process::id()));
        let dest_root = root.join("packages");
        let store = Arc::new(sm_store::Store::open_in_memory().unwrap());
        let git = Arc::new(FakeGitPort::new(None));
        let process = Arc::new(FakeProcessPort::planting());
        let mut source =
            StorePackagesSource::new(store.clone(), git, dest_root.clone(), process.clone());

        assert_eq!(source.install_npx("vercel-labs/skills").unwrap(), 1);
        // Exact argv + cwd recorded.
        let calls = process.calls();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].0, "npx");
        assert_eq!(
            calls[0].1,
            ["--yes", "skills", "add", "vercel-labs/skills", "--all"]
        );
        assert_eq!(calls[0].2, dest_root.join("vercel-labs-skills"));
        // Row + link + projectless skill.
        let packages = source.packages();
        assert_eq!(packages.len(), 1);
        assert_eq!(packages[0].name, "skills");
        assert_eq!(packages[0].source_url, "npx:vercel-labs/skills");
        assert_eq!(packages[0].skill_count, 1);
        let skills = store.list_skills(None).unwrap();
        assert_eq!(skills.len(), 1);
        assert_eq!(skills[0].project_id, None);

        // Already-installed guard (exact source_url).
        let error = source.install_npx("vercel-labs/skills").unwrap_err();
        assert!(error.contains("already installed"), "{error}");
        // Invalid spec rejected before any process call.
        let calls_before = process.calls().len();
        assert!(source.install_npx("bad spec").is_err());
        assert_eq!(process.calls().len(), calls_before);

        // Missing binary -> friendly short error, no path dump.
        let missing_process = Arc::new(FakeProcessPort::missing());
        let mut missing_source = StorePackagesSource::new(
            store.clone(),
            Arc::new(FakeGitPort::new(None)),
            dest_root.clone(),
            missing_process,
        );
        let error = missing_source.install_npx("other/pkg").unwrap_err();
        assert_eq!(error, "npx not found — install Node.js to use npx packages");
        assert!(
            !error.contains(&dest_root.to_string_lossy().into_owned()),
            "{error}"
        );

        // Zero discovered skills -> short spec error.
        let dry_process = Arc::new(FakeProcessPort::new());
        let mut dry_source = StorePackagesSource::new(
            store.clone(),
            Arc::new(FakeGitPort::new(None)),
            dest_root.clone(),
            dry_process,
        );
        let error = dry_source.install_npx("empty/pkg").unwrap_err();
        assert!(error.contains("installed no skills"), "{error}");
        assert!(error.contains("empty/pkg"), "{error}");

        let _ = std::fs::remove_dir_all(&root);
    }
}
