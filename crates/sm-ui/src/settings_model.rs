//! View-model for the Settings page (lane 04d, spec F5/F12): project
//! inventory CRUD plus the global-shortcut guidance text.
//!
//! The view is driven by the small [`SettingsSource`] trait defined
//! here (mirroring the Library/QuickCopy source patterns). The
//! production implementation is
//! `crate::store_source::StoreSettingsSource`;
//! [`InMemorySettingsSource`] is the DEMO fake for tests/dev.
//!
//! Whether the system GlobalShortcuts portal is available is supplied
//! by composition (`global_shortcuts_portal_available`) — `sm-ui` does
//! not depend on `sm-platform`; `sm-app` probes via
//! `sm_platform::hotkeys::detect_global_shortcuts_portal` and passes
//! the boolean in. Everything here is pure/headless-testable.

use sm_domain::Project;

/// One project row in the Settings "Projects" list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectRow {
    pub id: String,
    pub name: String,
    pub path: String,
    pub alias: Option<String>,
}

impl ProjectRow {
    pub fn new(id: &str, name: &str, path: &str, alias: Option<&str>) -> Self {
        Self {
            id: id.to_string(),
            name: name.to_string(),
            path: path.to_string(),
            alias: alias.map(str::to_string),
        }
    }
}

/// The GNOME custom-shortcut command shown to users when the system
/// portal cannot register global shortcuts directly (Ubuntu 24.04 /
/// GNOME 46 fallback, spec §4.2).
pub const SNAP_COMMAND: &str = "skill-manager --activate snap";

/// Validate raw add-project input: both name and path must be
/// non-empty after trimming. Pure.
pub fn validate_project_input(name: &str, path: &str) -> Result<(), &'static str> {
    if name.trim().is_empty() {
        return Err("Project name must not be empty.");
    }
    if path.trim().is_empty() {
        return Err("Project path must not be empty.");
    }
    Ok(())
}

/// Pure mapping: domain projects -> Settings rows, sorted by name
/// (id tiebreak for determinism). Display order for the projects list.
pub fn project_rows(projects: &[Project]) -> Vec<ProjectRow> {
    let mut rows: Vec<ProjectRow> = projects
        .iter()
        .map(|project| ProjectRow {
            id: project.id.to_string(),
            name: project.name.clone(),
            path: project.path.display().to_string(),
            alias: project.alias.clone(),
        })
        .collect();
    rows.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.id.cmp(&b.id)));
    rows
}

/// The app version string shown on the Updates page (shared by the
/// Store-backed and demo sources; version comes from this crate's
/// manifest, which the workspace keeps in lockstep).
pub fn app_version_string() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

/// Valid appearance values (persisted under the `appearance`
/// setting): `system` (follow GNOME), `light`, `dark`. Pure.
pub fn validate_appearance(value: &str) -> Result<(), String> {
    match value {
        "system" | "light" | "dark" => Ok(()),
        other => Err(format!("invalid appearance: {other}")),
    }
}

/// Snapshot of store/health facts for the Settings Diagnostics group.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiagnosticsInfo {
    pub schema_version: i64,
    pub projects: usize,
    pub skills: usize,
    pub packages: usize,
    pub tasks: usize,
    pub portal_available: bool,
    pub db_path: String,
}

/// Plain-text diagnostics summary (clipboard copy + group rows share
/// this formatting source). Pure.
pub fn diagnostics_text(info: &DiagnosticsInfo) -> String {
    format!(
        "SkillManager diagnostics\n\
         Schema version: {}\n\
         Projects: {}\n\
         Skills: {}\n\
         Packages: {}\n\
         Tasks: {}\n\
         Global shortcuts portal: {}\n\
         Database: {}",
        info.schema_version,
        info.projects,
        info.skills,
        info.packages,
        info.tasks,
        if info.portal_available {
            "available"
        } else {
            "unavailable"
        },
        info.db_path,
    )
}

/// Explanatory text for the "Keyboard Shortcuts" section. Pure —
/// both branches are unit-tested against the exact user-facing copy.
pub fn hotkey_guidance(portal_available: bool) -> String {
    if portal_available {
        "Global shortcuts are provided by the system portal.".to_string()
    } else {
        format!(
            "On this Ubuntu version SkillManager cannot register global shortcuts \
             directly. In GNOME Settings → Keyboard → Custom Shortcuts, add: \
             Name 'SkillManager Snap', Command '{SNAP_COMMAND}'."
        )
    }
}

/// Data source for the Settings page.
///
/// Errors are `String` (verbatim-displayable in the status line);
/// backing-store failures likewise surface as their `Display` text.
pub trait SettingsSource {
    /// All projects, in display order (sorted by name).
    fn projects(&self) -> Vec<ProjectRow>;

    /// Add a project and index its skills. Name/path are validated
    /// (trimmed non-empty). Returns the number of skills indexed.
    ///
    /// Semantics: if the insert itself fails, `Err` carries that
    /// error. If the insert succeeds but indexing fails, the project
    /// still exists (no rollback — indexing can be retried via
    /// [`Self::rescan_project`]) and `Err` says so verbatim.
    fn add_project(&mut self, name: &str, path: &str) -> Result<usize, String>;

    /// Re-index one project's skills (discovery + upsert by path, so
    /// ids stay stable). Returns the number of skills indexed.
    fn rescan_project(&mut self, id: &str) -> Result<usize, String>;

    /// Remove a project by id.
    fn remove_project(&mut self, id: &str) -> Result<(), String>;

    /// Persisted appearance: `system` (default) | `light` | `dark`.
    fn appearance(&self) -> String;

    /// Persist an appearance value (validated).
    fn set_appearance(&mut self, value: &str) -> Result<(), String>;

    /// Persisted window geometry: (width, height, maximized).
    fn window_state(&self) -> (Option<i32>, Option<i32>, bool);

    /// Persist window geometry (debounced by the caller).
    fn save_window_state(&mut self, width: i32, height: i32, maximized: bool)
    -> Result<(), String>;

    /// Last_shell page name (`library`/`quickcopy`/`settings`/
    /// `updates`), restored on startup unless an explicit initial
    /// action overrides it.
    fn last_page(&self) -> Option<String>;

    /// Persist the current shell page name.
    fn save_last_page(&mut self, page: &str) -> Result<(), String>;

    /// Health snapshot for the Diagnostics group.
    fn diagnostics(&self) -> DiagnosticsInfo;

    /// All collections, in display order (sorted by name).
    fn collections(&self) -> Vec<crate::library_model::CollectionRow>;

    /// Create a collection (name trimmed, non-empty).
    fn create_collection(&mut self, name: &str) -> Result<(), String>;

    /// Delete a collection and its memberships.
    fn delete_collection(&mut self, id: &str) -> Result<(), String>;

    /// Member projects of a collection, in `projects()` order.
    /// Unknown/invalid id -> empty.
    fn collection_projects(&self, id: &str) -> Vec<ProjectRow>;

    /// Add a project to a collection (idempotent).
    fn assign_project(&mut self, collection_id: &str, project_id: &str) -> Result<(), String>;

    /// Remove a project from a collection.
    fn unassign_project(&mut self, collection_id: &str, project_id: &str) -> Result<(), String>;

    /// Whether the system GlobalShortcuts portal is available on this
    /// host (probed by `sm-app` composition; see module docs).
    fn global_shortcuts_portal_available(&self) -> bool;

    /// Application version for the Updates page.
    fn app_version(&self) -> String;
}

/// DEMO ONLY — in-memory [`SettingsSource`] fake for lane 04d.
///
/// Seeded with two projects; portal availability defaults to `false`
/// so the demo run exercises the GNOME custom-shortcut guidance path.
pub struct InMemorySettingsSource {
    projects: Vec<ProjectRow>,
    /// Deterministic per-project indexed counts returned by rescan
    /// (the fake indexes nothing for real; counts are seeded so the
    /// UI status line behaves exactly like production).
    indexed_counts: std::collections::BTreeMap<String, usize>,
    collections: Vec<crate::library_model::CollectionRow>,
    /// collection id -> member project ids (insertion order).
    collection_links: std::collections::BTreeMap<String, Vec<String>>,
    portal_available: bool,
    version: String,
    next_id: usize,
    next_collection_id: usize,
    appearance: String,
    window_width: Option<i32>,
    window_height: Option<i32>,
    window_maximized: bool,
    last_page: Option<String>,
    /// Scripted update-check result for `check_for_update` (demo).
    update_check: Result<Option<String>, String>,
}

impl InMemorySettingsSource {
    pub fn new(projects: Vec<ProjectRow>, portal_available: bool) -> Self {
        let next_id = projects.len();
        Self {
            projects,
            indexed_counts: std::collections::BTreeMap::new(),
            collections: Vec::new(),
            collection_links: std::collections::BTreeMap::new(),
            portal_available,
            version: app_version_string(),
            next_id,
            next_collection_id: 0,
            appearance: "system".to_string(),
            window_width: None,
            window_height: None,
            window_maximized: false,
            last_page: None,
            update_check: Ok(None),
        }
    }

    /// Script the fake's update-check result (demo/tests).
    pub fn set_update_check(&mut self, result: Result<Option<String>, String>) {
        self.update_check = result;
    }

    /// The demo seed set used by dev runs until `sm-app` composes the
    /// Store-backed source. Seeded indexed counts: dotfiles 3,
    /// monorepo 1 (projects added at runtime rescan to 0).
    pub fn demo() -> Self {
        let mut source = Self::new(demo_projects(), false);
        source.indexed_counts.insert("demo-dotfiles".to_string(), 3);
        source.indexed_counts.insert("demo-monorepo".to_string(), 1);
        source.collections = vec![crate::library_model::CollectionRow::new(
            "demo-favourites",
            "Favourites",
        )];
        source.collection_links.insert(
            "demo-favourites".to_string(),
            vec!["demo-dotfiles".to_string()],
        );
        source.next_collection_id = 1;
        source
    }
}

impl Default for InMemorySettingsSource {
    fn default() -> Self {
        Self::demo()
    }
}

impl SettingsSource for InMemorySettingsSource {
    fn projects(&self) -> Vec<ProjectRow> {
        self.projects.clone()
    }

    fn add_project(&mut self, name: &str, path: &str) -> Result<usize, String> {
        validate_project_input(name, path).map_err(str::to_string)?;
        self.next_id += 1;
        let id = format!("demo-project-{}", self.next_id);
        self.projects.push(ProjectRow {
            id: id.clone(),
            name: name.trim().to_string(),
            path: path.trim().to_string(),
            alias: None,
        });
        self.indexed_counts.insert(id, 0);
        Ok(0)
    }

    fn rescan_project(&mut self, id: &str) -> Result<usize, String> {
        if self.projects.iter().any(|p| p.id == id) {
            Ok(self.indexed_counts.get(id).copied().unwrap_or(0))
        } else {
            Err(format!("project not found: {id}"))
        }
    }

    fn remove_project(&mut self, id: &str) -> Result<(), String> {
        match self.projects.iter().position(|p| p.id == id) {
            Some(index) => {
                self.projects.remove(index);
                self.indexed_counts.remove(id);
                for members in self.collection_links.values_mut() {
                    members.retain(|member| member != id);
                }
                Ok(())
            }
            None => Err(format!("project not found: {id}")),
        }
    }

    fn collections(&self) -> Vec<crate::library_model::CollectionRow> {
        self.collections.clone()
    }

    fn create_collection(&mut self, name: &str) -> Result<(), String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("Collection name must not be empty.".to_string());
        }
        self.next_collection_id += 1;
        let id = format!("demo-collection-{}", self.next_collection_id);
        self.collection_links.insert(id.clone(), Vec::new());
        self.collections.push(crate::library_model::CollectionRow {
            id,
            name: name.to_string(),
        });
        Ok(())
    }

    fn delete_collection(&mut self, id: &str) -> Result<(), String> {
        match self.collections.iter().position(|c| c.id == id) {
            Some(index) => {
                self.collections.remove(index);
                self.collection_links.remove(id);
                Ok(())
            }
            None => Err(format!("collection not found: {id}")),
        }
    }

    fn collection_projects(&self, id: &str) -> Vec<ProjectRow> {
        let Some(member_ids) = self.collection_links.get(id) else {
            return Vec::new();
        };
        self.projects
            .iter()
            .filter(|p| member_ids.contains(&p.id))
            .cloned()
            .collect()
    }

    fn assign_project(&mut self, collection_id: &str, project_id: &str) -> Result<(), String> {
        if !self.collections.iter().any(|c| c.id == collection_id) {
            return Err(format!("collection not found: {collection_id}"));
        }
        if !self.projects.iter().any(|p| p.id == project_id) {
            return Err(format!("project not found: {project_id}"));
        }
        let members = self
            .collection_links
            .entry(collection_id.to_string())
            .or_default();
        if !members.iter().any(|m| m == project_id) {
            members.push(project_id.to_string());
        }
        Ok(())
    }

    fn unassign_project(&mut self, collection_id: &str, project_id: &str) -> Result<(), String> {
        if !self.collections.iter().any(|c| c.id == collection_id) {
            return Err(format!("collection not found: {collection_id}"));
        }
        if let Some(members) = self.collection_links.get_mut(collection_id) {
            members.retain(|m| m != project_id);
        }
        Ok(())
    }

    fn global_shortcuts_portal_available(&self) -> bool {
        self.portal_available
    }

    fn app_version(&self) -> String {
        self.version.clone()
    }

    fn appearance(&self) -> String {
        self.appearance.clone()
    }

    fn set_appearance(&mut self, value: &str) -> Result<(), String> {
        validate_appearance(value)?;
        self.appearance = value.to_string();
        Ok(())
    }

    fn window_state(&self) -> (Option<i32>, Option<i32>, bool) {
        (self.window_width, self.window_height, self.window_maximized)
    }

    fn save_window_state(
        &mut self,
        width: i32,
        height: i32,
        maximized: bool,
    ) -> Result<(), String> {
        self.window_width = Some(width);
        self.window_height = Some(height);
        self.window_maximized = maximized;
        Ok(())
    }

    fn last_page(&self) -> Option<String> {
        self.last_page.clone()
    }

    fn save_last_page(&mut self, page: &str) -> Result<(), String> {
        self.last_page = Some(page.to_string());
        Ok(())
    }

    fn diagnostics(&self) -> DiagnosticsInfo {
        DiagnosticsInfo {
            schema_version: 0,
            projects: self.projects.len(),
            skills: 0,
            packages: 0,
            tasks: 0,
            portal_available: self.portal_available,
            db_path: "/home/tester/.local/share/skill-manager/skill-manager.db".to_string(),
        }
    }
}

/// The demo fake also satisfies the Updates page's tiny trait.
impl crate::updates::UpdatesSource for InMemorySettingsSource {
    fn app_version(&self) -> String {
        self.version.clone()
    }

    fn check_for_update(&self) -> Result<Option<String>, String> {
        self.update_check.clone()
    }
}

/// DEMO seed projects (see [`InMemorySettingsSource`]). Ids match the
/// tasks demo fake so the two compose coherently in dev runs.
pub fn demo_projects() -> Vec<ProjectRow> {
    vec![
        ProjectRow::new("demo-dotfiles", "dotfiles", "/home/tester/dotfiles", None),
        ProjectRow::new(
            "demo-monorepo",
            "monorepo",
            "/home/tester/monorepo",
            Some("mono"),
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use sm_domain::ProjectId;
    use std::path::PathBuf;

    #[test]
    fn validate_project_input_rejects_empty_name_and_path() {
        assert_eq!(
            validate_project_input("", "/tmp/x"),
            Err("Project name must not be empty.")
        );
        assert_eq!(
            validate_project_input("   ", "/tmp/x"),
            Err("Project name must not be empty.")
        );
        assert_eq!(
            validate_project_input("dotfiles", ""),
            Err("Project path must not be empty.")
        );
        assert_eq!(
            validate_project_input("dotfiles", "  \t "),
            Err("Project path must not be empty.")
        );
        assert!(validate_project_input("dotfiles", "/home/tester/dotfiles").is_ok());
        // Surrounding whitespace on otherwise-valid input is fine
        // (callers trim before storing).
        assert!(validate_project_input("  dotfiles  ", "  /tmp/x  ").is_ok());
    }

    #[test]
    fn hotkey_guidance_portal_branch() {
        assert_eq!(
            hotkey_guidance(true),
            "Global shortcuts are provided by the system portal."
        );
    }

    #[test]
    fn hotkey_guidance_fallback_branch_names_the_command() {
        let text = hotkey_guidance(false);
        assert_eq!(
            text,
            "On this Ubuntu version SkillManager cannot register global shortcuts \
             directly. In GNOME Settings → Keyboard → Custom Shortcuts, add: \
             Name 'SkillManager Snap', Command 'skill-manager --activate snap'."
        );
        assert!(text.contains(SNAP_COMMAND));
    }

    #[test]
    fn project_rows_map_fields_and_sort_by_name() {
        let id_b = ProjectId::new();
        let id_a = ProjectId::new();
        let projects = vec![
            Project {
                id: id_b,
                name: "monorepo".to_string(),
                path: PathBuf::from("/home/tester/monorepo"),
                alias: Some("mono".to_string()),
            },
            Project {
                id: id_a,
                name: "dotfiles".to_string(),
                path: PathBuf::from("/home/tester/dotfiles"),
                alias: None,
            },
        ];
        let rows = project_rows(&projects);
        assert_eq!(
            rows.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(),
            ["dotfiles", "monorepo"]
        );
        assert_eq!(rows[0].id, id_a.to_string());
        assert_eq!(rows[0].path, "/home/tester/dotfiles");
        assert_eq!(rows[0].alias, None);
        assert_eq!(rows[1].alias.as_deref(), Some("mono"));
        assert!(project_rows(&[]).is_empty());
    }

    #[test]
    fn in_memory_add_remove_roundtrip_and_validation() {
        let mut source = InMemorySettingsSource::demo();
        assert_eq!(source.projects().len(), 2);
        assert!(!source.global_shortcuts_portal_available());
        assert!(!source.app_version().is_empty());

        // Validation enforced through the trait.
        assert!(source.add_project(" ", "/tmp/x").is_err());
        assert!(source.add_project("x", " ").is_err());
        assert_eq!(source.projects().len(), 2);

        // Fake indexes nothing for real: adds report 0 indexed.
        assert_eq!(
            source
                .add_project("  newproj  ", "  /tmp/newproj  ")
                .unwrap(),
            0
        );
        let projects = source.projects();
        assert_eq!(projects.len(), 3);
        let added = projects.iter().find(|p| p.name == "newproj").unwrap();
        assert_eq!(added.path, "/tmp/newproj", "stored trimmed");

        // Deterministic seeded rescan counts; added projects rescan to 0.
        assert_eq!(source.rescan_project("demo-dotfiles").unwrap(), 3);
        assert_eq!(source.rescan_project("demo-monorepo").unwrap(), 1);
        assert_eq!(source.rescan_project(&added.id).unwrap(), 0);
        assert!(source.rescan_project("no-such-id").is_err());

        let added_id = added.id.clone();
        source.remove_project(&added_id).unwrap();
        assert_eq!(source.projects().len(), 2);
        // Second removal / unknown id: verbatim error, no panic.
        assert!(source.remove_project(&added_id).is_err());
        assert!(source.remove_project("no-such-id").is_err());
        assert_eq!(source.projects().len(), 2);
    }

    #[test]
    fn in_memory_collections_crud_and_membership() {
        let mut source = InMemorySettingsSource::demo();
        let collections = source.collections();
        assert_eq!(collections.len(), 1);
        assert_eq!(collections[0].id, "demo-favourites");

        let members = source.collection_projects("demo-favourites");
        assert_eq!(members.len(), 1);
        assert_eq!(members[0].id, "demo-dotfiles");
        assert!(source.collection_projects("no-such-collection").is_empty());

        // Create validates; assign dedups; unassign removes.
        assert!(source.create_collection("   ").is_err());
        source.create_collection("  Work stuff  ").unwrap();
        let created = source
            .collections()
            .iter()
            .find(|c| c.name == "Work stuff")
            .unwrap()
            .clone();
        assert_eq!(created.name, "Work stuff", "name stored trimmed");

        source.assign_project(&created.id, "demo-monorepo").unwrap();
        source.assign_project(&created.id, "demo-monorepo").unwrap();
        assert_eq!(source.collection_projects(&created.id).len(), 1);
        source
            .assign_project(&created.id, "no-such-project")
            .unwrap_err();
        source
            .assign_project("no-such-collection", "demo-dotfiles")
            .unwrap_err();

        source
            .unassign_project(&created.id, "demo-monorepo")
            .unwrap();
        assert!(source.collection_projects(&created.id).is_empty());

        source.delete_collection(&created.id).unwrap();
        assert!(source.collections().iter().all(|c| c.id != created.id));
        assert!(source.delete_collection(&created.id).is_err());
    }

    #[test]
    fn validate_appearance_accepts_only_known_values() {
        assert!(validate_appearance("system").is_ok());
        assert!(validate_appearance("light").is_ok());
        assert!(validate_appearance("dark").is_ok());
        assert!(validate_appearance("").is_err());
        assert!(validate_appearance("DARK").is_err());
        assert!(validate_appearance("sepia").is_err());
    }

    #[test]
    fn diagnostics_text_format_exact() {
        let info = DiagnosticsInfo {
            schema_version: 3,
            projects: 2,
            skills: 41,
            packages: 1,
            tasks: 5,
            portal_available: true,
            db_path: "/home/tester/.local/share/skill-manager/skill-manager.db".to_string(),
        };
        assert_eq!(
            diagnostics_text(&info),
            "SkillManager diagnostics\n\
             Schema version: 3\n\
             Projects: 2\n\
             Skills: 41\n\
             Packages: 1\n\
             Tasks: 5\n\
             Global shortcuts portal: available\n\
             Database: /home/tester/.local/share/skill-manager/skill-manager.db"
        );
        let mut info = info;
        info.portal_available = false;
        assert!(diagnostics_text(&info).contains("portal: unavailable"));
    }

    #[test]
    fn in_memory_appearance_window_lastpage_and_update_check() {
        use crate::updates::UpdatesSource as _;
        let mut source = InMemorySettingsSource::demo();
        assert_eq!(source.appearance(), "system");
        source.set_appearance("dark").unwrap();
        assert_eq!(source.appearance(), "dark");
        assert!(source.set_appearance("sepia").is_err());
        assert_eq!(source.appearance(), "dark", "failed set keeps old value");

        assert_eq!(source.window_state(), (None, None, false));
        source.save_window_state(1280, 800, true).unwrap();
        assert_eq!(source.window_state(), (Some(1280), Some(800), true));

        assert_eq!(source.last_page(), None);
        source.save_last_page("settings").unwrap();
        assert_eq!(source.last_page().as_deref(), Some("settings"));

        let diag = source.diagnostics();
        assert_eq!(diag.projects, 2);
        assert_eq!(diag.skills, 0);
        assert!(!diag.db_path.is_empty());

        // Scripted update check round-trips through the trait.
        assert_eq!(source.check_for_update(), Ok(None));
        source.set_update_check(Ok(Some("v9.9.9".to_string())));
        assert_eq!(source.check_for_update(), Ok(Some("v9.9.9".to_string())));
        source.set_update_check(Err("offline".to_string()));
        assert_eq!(source.check_for_update(), Err("offline".to_string()));
    }
}
