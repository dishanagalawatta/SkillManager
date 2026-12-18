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

use std::sync::Mutex;

use sm_domain::{DomainResult, HotkeyEvent, HotkeyPort, Project};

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

/// Normalise a skill-source path: trimmed, non-empty. Returns the
/// trimmed path. Pure (existence/dedupe checks live in the impls).
pub fn normalize_source_path(path: &str) -> Result<String, String> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err("Source path must not be empty.".to_string());
    }
    Ok(trimmed.to_string())
}

/// Insert `path` into `sources` unless an exact duplicate exists.
/// Returns whether it was inserted. Pure.
pub fn insert_source(sources: &mut Vec<String>, path: &str) -> bool {
    if sources.iter().any(|existing| existing == path) {
        false
    } else {
        sources.push(path.to_string());
        true
    }
}

/// Valid appearance values (persisted under the `appearance`
/// setting): `system` (follow GNOME), `light`, `dark`. Pure.
pub fn validate_appearance(value: &str) -> Result<(), String> {
    match value {
        "system" | "light" | "dark" => Ok(()),
        other => Err(format!("invalid appearance: {other}")),
    }
}

/// Rebindable shortcut actions: `(action_key, display_label,
/// default_trigger)`. Trigger strings are GTK accelerator strings
/// (`gtk_shortcut_trigger_parse_string` format: `"<Alt>2"`,
/// `"<Control>f"`, `"F5"`). The Escape clear-search fallback is
/// deliberately NOT rebindable (it is the cancel key itself).
pub const SHORTCUT_ACTIONS: [(&str, &str, &str); 7] = [
    ("library", "Go to Library", "<Alt>2"),
    ("quickcopy", "Go to QuickCopy", "<Alt>1"),
    ("updates", "Go to Updates", "<Alt>3"),
    ("settings", "Go to Settings", "<Alt>4"),
    ("focus_search", "Focus search", "<Control>f"),
    ("refresh_library", "Refresh library", "F5"),
    ("cycle_theme", "Cycle theme", "<Control>t"),
];

/// Default trigger for an action key, if the key is known. Pure.
pub fn default_shortcut(action: &str) -> Option<&'static str> {
    SHORTCUT_ACTIONS
        .iter()
        .find(|(key, _, _)| *key == action)
        .map(|(_, _, trigger)| *trigger)
}

/// Validate a shortcut assignment (known action + non-empty trigger).
/// Parseability against GTK is checked by the shell at startup
/// (invalid stored triggers fall back to the default there). Pure.
pub fn validate_shortcut_assignment(action: &str, trigger: &str) -> Result<(), String> {
    if default_shortcut(action).is_none() && default_global_hotkey(action).is_none() {
        return Err(format!("unknown shortcut action: {action}"));
    }
    if trigger.trim().is_empty() {
        return Err("shortcut trigger must not be empty".to_string());
    }
    Ok(())
}

/// System-wide (portal) hotkey actions: `(action_key, label,
/// default_trigger)`. Registered with the platform `HotkeyPort` at
/// startup; NOT part of the in-app `GtkShortcutController`. Action
/// keys double as their settings keys (`hotkey_snap`, …).
pub const GLOBAL_HOTKEY_ACTIONS: [(&str, &str, &str); 3] = [
    (
        "hotkey_snap",
        "Snap screenshot (system-wide)",
        "Ctrl+Shift+S",
    ),
    (
        "hotkey_library",
        "Go to Library (system-wide)",
        "Ctrl+Alt+L",
    ),
    (
        "hotkey_quickcopy",
        "Go to QuickCopy (system-wide)",
        "Ctrl+Alt+Q",
    ),
];

/// Portal registration id for a global-hotkey action key
/// (`hotkey_snap` -> `"snap"` — the id activations arrive under).
/// Pure.
pub fn global_hotkey_id(action: &str) -> Option<&'static str> {
    match action {
        "hotkey_snap" => Some("snap"),
        "hotkey_library" => Some("library"),
        "hotkey_quickcopy" => Some("quickcopy"),
        _ => None,
    }
}

/// Default trigger for a global-hotkey action, if known. Pure.
pub fn default_global_hotkey(action: &str) -> Option<&'static str> {
    GLOBAL_HOTKEY_ACTIONS
        .iter()
        .find(|(key, _, _)| *key == action)
        .map(|(_, _, trigger)| *trigger)
}

/// Human label for a stored trigger string (`"<Alt>2"` -> `"Alt+2"`,
/// `"<Control>f"` -> `"Ctrl+F"`, `"F5"` -> `"F5"`). Unknown shapes
/// pass through verbatim. Pure.
pub fn shortcut_label(trigger: &str) -> String {
    let mut mods: Vec<&str> = Vec::new();
    let mut rest = trigger.trim();
    while let Some(end) = rest.strip_prefix('<').and_then(|r| r.find('>')) {
        let modifier = &rest[1..1 + end];
        mods.push(match modifier {
            "Control" => "Ctrl",
            other => other,
        });
        rest = &rest[2 + end..];
    }
    let name = match rest {
        "Prior" => "PageUp",
        "Next" => "PageDown",
        "space" => "Space",
        single if single.len() == 1 => {
            return {
                let upper = single.to_ascii_uppercase();
                if mods.is_empty() {
                    upper
                } else {
                    format!("{}+{upper}", mods.join("+"))
                }
            };
        }
        other => other,
    };
    if mods.is_empty() {
        name.to_string()
    } else {
        format!("{}+{name}", mods.join("+"))
    }
}

/// Every shortcut-editor row: in-app actions first, then system-wide
/// portal actions, each with its stored trigger. The single
/// row-building path for both initial fill and refresh — keeping the
/// portal rows in the refresh path (they previously vanished from
/// the list after the first rebind/reset refresh). Pure apart from
/// the injected source.
pub fn all_shortcut_rows(source: &dyn SettingsSource) -> Vec<(String, String, String)> {
    SHORTCUT_ACTIONS
        .iter()
        .map(|(key, label, _)| (key.to_string(), label.to_string(), source.shortcut(key)))
        .chain(GLOBAL_HOTKEY_ACTIONS.iter().map(|(key, label, _)| {
            (
                key.to_string(),
                label.to_string(),
                source.global_hotkey(key),
            )
        }))
        .collect()
}

/// Allowed accent values (persisted under `accent`): `system`
/// (default) plus the GNOME accent names. Pure list.
pub const ACCENT_NAMES: [&str; 10] = [
    "system", "blue", "teal", "green", "yellow", "orange", "pink", "purple", "red", "slate",
];

/// Validate an accent value against [`ACCENT_NAMES`]. Pure.
pub fn validate_accent(value: &str) -> Result<(), String> {
    if ACCENT_NAMES.contains(&value) {
        Ok(())
    } else {
        Err(format!("invalid accent: {value}"))
    }
}

/// Dropdown index for an accent value (unknown -> 0 = System). Pure.
pub fn accent_index(value: &str) -> u32 {
    ACCENT_NAMES
        .iter()
        .position(|name| *name == value)
        .map_or(0, |index| index as u32)
}

/// GtkSettings `gtk-font-name` value for a family (size fixed at 11,
/// the platform default). Pure.
pub fn font_name_value(family: &str) -> String {
    format!("{} 11", family.trim())
}

/// Last `max` lines of `text`, joined with `\n` (no trailing-empty
/// artefact). Pure.
pub fn last_lines(text: &str, max: usize) -> String {
    if max == 0 {
        return String::new();
    }
    let lines: Vec<&str> = text.lines().collect();
    let start = lines.len().saturating_sub(max);
    lines[start..].join("\n")
}

/// Full diagnostics report bundle: header (app version + OS/arch),
/// the diagnostics text, and the recent-log tail (capped at 50
/// lines; `(no log file found)` when empty). Pure.
pub fn build_report(info: &DiagnosticsInfo, log_tail: &str) -> String {
    let tail = last_lines(log_tail, 50);
    let tail = if tail.trim().is_empty() {
        "(no log file found)".to_string()
    } else {
        tail
    };
    format!(
        "SkillManager report\n\
         Version: {}\n\
         OS: {}\n\
         Arch: {}\n\
         \n\
         {}\n\
         \n\
         --- recent log ---\n\
         {tail}",
        app_version_string(),
        std::env::consts::OS,
        std::env::consts::ARCH,
        diagnostics_text(info),
    )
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

    /// Persisted trigger for `action` (stored value, else the
    /// default from [`SHORTCUT_ACTIONS`]; unknown action -> empty).
    fn shortcut(&self, action: &str) -> String;

    /// Persist a trigger for `action` (validated: known action,
    /// non-empty trigger).
    fn set_shortcut(&mut self, action: &str, trigger: &str) -> Result<(), String>;

    /// Restore every action's default trigger.
    fn reset_shortcuts(&mut self);

    /// Persisted system-wide hotkey trigger for `action`
    /// (`hotkey_snap`/`hotkey_library`/`hotkey_quickcopy`; stored
    /// value or the [`GLOBAL_HOTKEY_ACTIONS`] default; unknown
    /// action -> empty).
    fn global_hotkey(&self, action: &str) -> String;

    /// Persist a system-wide hotkey trigger (validated like
    /// in-app shortcuts). Applies on next launch (portal
    /// registration happens at shell init).
    fn set_global_hotkey(&mut self, action: &str, trigger: &str) -> Result<(), String>;

    /// Compact Library rows (density setting, default off).
    fn compact_rows(&self) -> bool;

    /// Persist the compact-rows setting.
    fn set_compact_rows(&mut self, compact: bool) -> Result<(), String>;

    /// Persisted accent: `system` (default) or a name from
    /// [`ACCENT_NAMES`].
    fn accent(&self) -> String;

    /// Persist an accent value (validated).
    fn set_accent(&mut self, value: &str) -> Result<(), String>;

    /// Persisted UI font family (empty = platform default).
    fn font_family(&self) -> String;

    /// Persist a font family (empty resets to the platform default).
    fn set_font_family(&mut self, family: &str) -> Result<(), String>;

    /// Full diagnostics report bundle (see [`build_report`]),
    /// including the recent file-log tail when available.
    fn report_text(&self) -> String;

    /// Projectless skill-source roots (folders scanned for skills
    /// independently of projects), in insertion order.
    fn sources(&self) -> Vec<String>;

    /// Add a skill source: validate (non-empty, existing folder,
    /// not an exact duplicate), persist, then index its skills
    /// projectlessly. Returns the indexed count. If indexing
    /// fails the source stays listed and `Err` says to use Rescan.
    fn add_source(&mut self, path: &str) -> Result<usize, String>;

    /// Remove a skill source (indexed skills stay in the
    /// inventory). Unknown path -> error.
    fn remove_source(&mut self, path: &str) -> Result<(), String>;

    /// Re-index one source's skills. Returns the indexed count.
    fn rescan_source(&self, path: &str) -> Result<usize, String>;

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
    shortcuts: std::collections::BTreeMap<String, String>,
    accent: String,
    font_family: String,
    sources: Vec<String>,
    global_hotkeys: std::collections::BTreeMap<String, String>,
    compact_rows: bool,
    /// Scripted indexed counts per source path (demo/tests).
    source_counts: std::collections::BTreeMap<String, usize>,
    /// Scripted update-check result for `check_for_update` (demo).
    update_check: Result<Option<String>, String>,
    /// Scripted download result for `download_update` (demo).
    download_result: Result<String, String>,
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
            shortcuts: std::collections::BTreeMap::new(),
            accent: "system".to_string(),
            font_family: String::new(),
            sources: Vec::new(),
            global_hotkeys: std::collections::BTreeMap::new(),
            compact_rows: false,
            source_counts: std::collections::BTreeMap::new(),
            update_check: Ok(None),
            download_result: Err("update download not yet wired (demo)".to_string()),
        }
    }

    /// Script the fake's download result (demo/tests).
    pub fn set_download_result(&mut self, result: Result<String, String>) {
        self.download_result = result;
    }

    /// Script the fake's update-check result (demo/tests).
    pub fn set_update_check(&mut self, result: Result<Option<String>, String>) {
        self.update_check = result;
    }

    /// Script the indexed count returned for one source path.
    pub fn set_source_count(&mut self, path: &str, count: usize) {
        self.source_counts.insert(path.to_string(), count);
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

    fn shortcut(&self, action: &str) -> String {
        match self.shortcuts.get(action) {
            Some(stored) if !stored.trim().is_empty() => stored.clone(),
            _ => default_shortcut(action).unwrap_or_default().to_string(),
        }
    }

    fn set_shortcut(&mut self, action: &str, trigger: &str) -> Result<(), String> {
        validate_shortcut_assignment(action, trigger)?;
        self.shortcuts
            .insert(action.to_string(), trigger.trim().to_string());
        Ok(())
    }

    fn reset_shortcuts(&mut self) {
        self.shortcuts.clear();
        self.global_hotkeys.clear();
    }

    fn global_hotkey(&self, action: &str) -> String {
        match self.global_hotkeys.get(action) {
            Some(stored) if !stored.trim().is_empty() => stored.clone(),
            _ => default_global_hotkey(action)
                .unwrap_or_default()
                .to_string(),
        }
    }

    fn set_global_hotkey(&mut self, action: &str, trigger: &str) -> Result<(), String> {
        validate_shortcut_assignment(action, trigger)?;
        self.global_hotkeys
            .insert(action.to_string(), trigger.trim().to_string());
        Ok(())
    }

    fn compact_rows(&self) -> bool {
        self.compact_rows
    }

    fn set_compact_rows(&mut self, compact: bool) -> Result<(), String> {
        self.compact_rows = compact;
        Ok(())
    }

    fn accent(&self) -> String {
        self.accent.clone()
    }

    fn set_accent(&mut self, value: &str) -> Result<(), String> {
        validate_accent(value)?;
        self.accent = value.to_string();
        Ok(())
    }

    fn font_family(&self) -> String {
        self.font_family.clone()
    }

    fn set_font_family(&mut self, family: &str) -> Result<(), String> {
        self.font_family = family.trim().to_string();
        Ok(())
    }

    fn report_text(&self) -> String {
        build_report(
            &self.diagnostics(),
            "2026-12-15T00:00:00Z  INFO demo log line\n",
        )
    }

    fn sources(&self) -> Vec<String> {
        self.sources.clone()
    }

    fn add_source(&mut self, path: &str) -> Result<usize, String> {
        let path = normalize_source_path(path)?;
        if !std::path::Path::new(&path).is_dir() {
            return Err(format!("source folder does not exist: {path}"));
        }
        if !insert_source(&mut self.sources, &path) {
            return Err(format!("source already added: {path}"));
        }
        Ok(self.source_counts.get(&path).copied().unwrap_or(0))
    }

    fn remove_source(&mut self, path: &str) -> Result<(), String> {
        let path = normalize_source_path(path)?;
        let Some(index) = self.sources.iter().position(|s| s == &path) else {
            return Err(format!("source not found: {path}"));
        };
        self.sources.remove(index);
        Ok(())
    }

    fn rescan_source(&self, path: &str) -> Result<usize, String> {
        let path = normalize_source_path(path)?;
        if !self.sources.contains(&path) {
            return Err(format!("source not found: {path}"));
        }
        Ok(self.source_counts.get(&path).copied().unwrap_or(0))
    }
}

/// Recording [`HotkeyPort`] fake for tests/dev (never touches the
/// portal). `available` scripts `is_available`; registrations are
/// recorded; `push_event` queues an activation for `drain_events`.
#[derive(Debug)]
pub struct FakeHotkeyPort {
    available: bool,
    registered: Mutex<Vec<(String, String)>>,
    events: Mutex<Vec<HotkeyEvent>>,
    fail_register_with: Option<String>,
}

impl FakeHotkeyPort {
    pub fn new(available: bool) -> Self {
        Self {
            available,
            registered: Mutex::new(Vec::new()),
            events: Mutex::new(Vec::new()),
            fail_register_with: None,
        }
    }

    pub fn failing(message: &str) -> Self {
        Self {
            available: true,
            fail_register_with: Some(message.to_string()),
            ..Self::new(true)
        }
    }

    pub fn registered(&self) -> Vec<(String, String)> {
        self.registered
            .lock()
            .expect("hotkey fake mutex poisoned")
            .clone()
    }

    pub fn push_event(&self, id: &str) {
        self.events
            .lock()
            .expect("hotkey fake mutex poisoned")
            .push(HotkeyEvent { id: id.to_string() });
    }
}

impl HotkeyPort for FakeHotkeyPort {
    fn is_available(&self) -> bool {
        self.available
    }

    fn register(&self, id: &str, sequence: &str) -> DomainResult<()> {
        if let Some(message) = &self.fail_register_with {
            return Err(sm_domain::DomainError::PlatformUnavailable(message.clone()));
        }
        self.registered
            .lock()
            .expect("hotkey fake mutex poisoned")
            .push((id.to_string(), sequence.to_string()));
        Ok(())
    }

    fn unregister(&self, id: &str) -> DomainResult<()> {
        self.registered
            .lock()
            .expect("hotkey fake mutex poisoned")
            .retain(|(registered_id, _)| registered_id != id);
        Ok(())
    }

    fn drain_events(&self) -> Vec<HotkeyEvent> {
        std::mem::take(&mut *self.events.lock().expect("hotkey fake mutex poisoned"))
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

    fn download_update(&self) -> Result<String, String> {
        self.download_result.clone()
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

    #[test]
    fn shortcut_defaults_map_matches_legacy_bindings() {
        assert_eq!(default_shortcut("library"), Some("<Alt>2"));
        assert_eq!(default_shortcut("quickcopy"), Some("<Alt>1"));
        assert_eq!(default_shortcut("updates"), Some("<Alt>3"));
        assert_eq!(default_shortcut("settings"), Some("<Alt>4"));
        assert_eq!(default_shortcut("focus_search"), Some("<Control>f"));
        assert_eq!(default_shortcut("refresh_library"), Some("F5"));
        assert_eq!(default_shortcut("cycle_theme"), Some("<Control>t"));
        assert_eq!(default_shortcut("nope"), None);
        assert_eq!(SHORTCUT_ACTIONS.len(), 7);
        // Keys unique (the store keys off them).
        let mut keys: Vec<&str> = SHORTCUT_ACTIONS.iter().map(|(k, _, _)| *k).collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), SHORTCUT_ACTIONS.len());
    }

    #[test]
    fn shortcut_label_prettifies_triggers() {
        assert_eq!(shortcut_label("<Alt>2"), "Alt+2");
        assert_eq!(shortcut_label("<Control>f"), "Ctrl+F");
        assert_eq!(shortcut_label("<Control><Shift>t"), "Ctrl+Shift+T");
        assert_eq!(shortcut_label("<Super>q"), "Super+Q");
        assert_eq!(shortcut_label("F5"), "F5");
        assert_eq!(shortcut_label("<Control>Prior"), "Ctrl+PageUp");
        assert_eq!(shortcut_label("<Control>space"), "Ctrl+Space");
        assert_eq!(shortcut_label("bogus"), "bogus");
        assert_eq!(shortcut_label(""), "");
    }

    #[test]
    fn accent_validation_and_index() {
        for name in ACCENT_NAMES {
            assert!(validate_accent(name).is_ok(), "{name}");
        }
        assert!(validate_accent("").is_err());
        assert!(validate_accent("Blue").is_err());
        assert!(validate_accent("sepia").is_err());
        assert_eq!(accent_index("system"), 0);
        assert_eq!(accent_index("purple"), 7);
        assert_eq!(accent_index("bogus"), 0);
    }

    #[test]
    fn font_name_value_and_build_report_shape() {
        assert_eq!(font_name_value("Monospace"), "Monospace 11");
        assert_eq!(font_name_value("  Ubuntu Sans "), "Ubuntu Sans 11");

        let info = DiagnosticsInfo {
            schema_version: 3,
            projects: 2,
            skills: 41,
            packages: 1,
            tasks: 5,
            portal_available: true,
            db_path: "/db/skill-manager.db".to_string(),
        };
        let report = build_report(&info, "line one\nline two\n");
        assert!(report.starts_with("SkillManager report\nVersion: "));
        assert!(report.contains("OS: "));
        assert!(report.contains("Arch: "));
        assert!(report.contains("Schema version: 3"));
        assert!(report.contains("--- recent log ---"));
        assert!(report.contains("line one\nline two"));
        // No log -> explicit placeholder.
        let bare = build_report(&info, "");
        assert!(bare.contains("(no log file found)"));
        // Tail capped at 50 lines.
        let long = (0..80)
            .map(|i| format!("log-{i}"))
            .collect::<Vec<_>>()
            .join("\n");
        let capped = build_report(&info, &long);
        assert!(capped.contains("log-79"));
        assert!(
            !capped.contains("log-29\n"),
            "older lines must be capped away"
        );
        assert_eq!(last_lines("a\nb\nc\n", 2), "b\nc");
        assert_eq!(last_lines("", 5), "");
        assert_eq!(last_lines("a\nb", 0), "");
    }

    #[test]
    fn in_memory_shortcuts_accent_font_and_report() {
        let mut source = InMemorySettingsSource::demo();
        // Defaults before any assignment.
        assert_eq!(source.shortcut("library"), "<Alt>2");
        assert_eq!(source.shortcut("unknown-action"), "");
        assert_eq!(source.accent(), "system");
        assert_eq!(source.font_family(), "");

        source.set_shortcut("library", "<Super>l").unwrap();
        assert_eq!(source.shortcut("library"), "<Super>l");
        assert!(source.set_shortcut("library", "  ").is_err());
        assert!(source.set_shortcut("bogus", "<Alt>1").is_err());
        assert_eq!(
            source.shortcut("library"),
            "<Super>l",
            "failed set keeps old"
        );

        source.reset_shortcuts();
        assert_eq!(source.shortcut("library"), "<Alt>2");

        source.set_accent("purple").unwrap();
        assert_eq!(source.accent(), "purple");
        assert!(source.set_accent("sepia").is_err());
        assert_eq!(source.accent(), "purple");

        source.set_font_family("  Monospace ").unwrap();
        assert_eq!(source.font_family(), "Monospace");
        source.set_font_family("").unwrap();
        assert_eq!(source.font_family(), "");

        let report = source.report_text();
        assert!(report.contains("Schema version: 0"));
        assert!(report.contains("demo log line"));
    }

    #[test]
    fn in_memory_sources_add_dedupe_remove_rescan() {
        use std::time::{SystemTime, UNIX_EPOCH};
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let dir = std::env::temp_dir().join(format!("sm-ui-srcfake-{nanos}"));
        std::fs::create_dir_all(&dir).unwrap();
        let dir_str = dir.to_string_lossy().into_owned();

        let mut source = InMemorySettingsSource::demo();
        assert!(source.sources().is_empty());
        assert!(source.add_source("  ").is_err());
        assert!(source.add_source("/nonexistent-sm-ui-source").is_err());
        assert!(source.sources().is_empty(), "failed adds persist nothing");

        source.set_source_count(&dir_str, 3);
        assert_eq!(source.add_source(&format!("  {dir_str}  ")).unwrap(), 3);
        assert_eq!(source.sources(), std::slice::from_ref(&dir_str));
        assert!(
            source.add_source(&dir_str).is_err(),
            "exact duplicate rejected"
        );

        assert_eq!(source.rescan_source(&dir_str).unwrap(), 3);
        assert!(source.rescan_source("/elsewhere").is_err());

        source.remove_source(&dir_str).unwrap();
        assert!(source.sources().is_empty());
        assert!(source.remove_source(&dir_str).is_err());
        assert!(source.rescan_source(&dir_str).is_err());

        // Pure helpers.
        assert_eq!(normalize_source_path("  /x ").unwrap(), "/x");
        assert!(normalize_source_path(" ").is_err());
        let mut list = vec!["/a".to_string()];
        assert!(!insert_source(&mut list, "/a"));
        assert!(insert_source(&mut list, "/b"));
        assert_eq!(list, ["/a".to_string(), "/b".to_string()]);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn global_hotkey_defaults_ids_and_fake_roundtrip() {
        assert_eq!(default_global_hotkey("hotkey_snap"), Some("Ctrl+Shift+S"));
        assert_eq!(default_global_hotkey("hotkey_library"), Some("Ctrl+Alt+L"));
        assert_eq!(
            default_global_hotkey("hotkey_quickcopy"),
            Some("Ctrl+Alt+Q")
        );
        assert_eq!(default_global_hotkey("library"), None);
        assert_eq!(global_hotkey_id("hotkey_snap"), Some("snap"));
        assert_eq!(global_hotkey_id("hotkey_library"), Some("library"));
        assert_eq!(global_hotkey_id("hotkey_quickcopy"), Some("quickcopy"));
        assert_eq!(global_hotkey_id("snap"), None);

        let mut source = InMemorySettingsSource::demo();
        assert_eq!(source.global_hotkey("hotkey_snap"), "Ctrl+Shift+S");
        assert_eq!(source.global_hotkey("bogus"), "");
        source
            .set_global_hotkey("hotkey_snap", "<Control><Shift>s")
            .unwrap();
        assert_eq!(source.global_hotkey("hotkey_snap"), "<Control><Shift>s");
        assert!(source.set_global_hotkey("hotkey_snap", " ").is_err());
        assert!(source.set_global_hotkey("bogus", "<Alt>1").is_err());
        assert_eq!(source.global_hotkey("hotkey_snap"), "<Control><Shift>s");

        assert!(!source.compact_rows());
        source.set_compact_rows(true).unwrap();
        assert!(source.compact_rows());
        source.set_compact_rows(false).unwrap();
        assert!(!source.compact_rows());
    }

    #[test]
    fn all_shortcut_rows_includes_in_app_and_system_wide_rows() {
        // Regression: the refresh path used to rebuild the editor
        // from SHORTCUT_ACTIONS only, so the three system-wide rows
        // vanished after the first rebind/reset refresh.
        let mut source = InMemorySettingsSource::demo();
        source.set_shortcut("library", "<Super>l").unwrap();
        source
            .set_global_hotkey("hotkey_quickcopy", "<Control><Alt>q")
            .unwrap();

        let rows = all_shortcut_rows(&source);
        assert_eq!(
            rows.len(),
            SHORTCUT_ACTIONS.len() + GLOBAL_HOTKEY_ACTIONS.len()
        );
        let keys: Vec<&str> = rows.iter().map(|(k, _, _)| k.as_str()).collect();
        assert_eq!(
            keys,
            [
                "library",
                "quickcopy",
                "updates",
                "settings",
                "focus_search",
                "refresh_library",
                "cycle_theme",
                "hotkey_snap",
                "hotkey_library",
                "hotkey_quickcopy",
            ]
        );
        // Stored triggers flow through for both row groups.
        assert_eq!(rows[0].2, "<Super>l");
        assert_eq!(rows[7].2, "Ctrl+Shift+S");
        assert_eq!(rows[9].2, "<Control><Alt>q");
    }

    #[test]
    fn fake_hotkey_port_records_and_drains() {
        let port = FakeHotkeyPort::new(true);
        assert!(port.is_available());
        port.register("snap", "Ctrl+Shift+S").unwrap();
        port.register("library", "Ctrl+Alt+L").unwrap();
        assert_eq!(
            port.registered(),
            [
                ("snap".to_string(), "Ctrl+Shift+S".to_string()),
                ("library".to_string(), "Ctrl+Alt+L".to_string()),
            ]
        );
        port.push_event("snap");
        port.push_event("quickcopy");
        let drained = port.drain_events();
        assert_eq!(drained.len(), 2);
        assert_eq!(drained[0].id, "snap");
        assert_eq!(drained[1].id, "quickcopy");
        assert!(port.drain_events().is_empty(), "drain empties the queue");

        let unavailable = FakeHotkeyPort::new(false);
        assert!(!unavailable.is_available());
        let failing = FakeHotkeyPort::failing("portal unavailable");
        assert!(failing.register("snap", "Ctrl+Shift+S").is_err());
    }
}
