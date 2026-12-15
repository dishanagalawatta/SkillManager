//! Port traits: the contracts between services (`sm-core`) and the outside
//! world. Implementations: persistence in `sm-store`, Ubuntu/Wayland system
//! surfaces in `sm-platform`, fakes in tests.
//!
//! Ports are **synchronous** by design. Implementations that shell out
//! (`wl-copy`, `git`) or talk D-Bus block briefly; `sm-core` runs them via
//! `spawn_blocking` so no executor assumptions leak into the domain.

use crate::errors::DomainResult;
use crate::types::*;
use std::path::{Path, PathBuf};

/// Project persistence. Method names are prefixed so that one concrete type
/// (the store) can implement several repos without ambiguous `get`/`list`.
pub trait ProjectRepo: Send + Sync {
    fn insert_project(&self, project: &Project) -> DomainResult<()>;
    fn project(&self, id: ProjectId) -> DomainResult<Project>;
    fn project_by_path(&self, path: &std::path::Path) -> DomainResult<Option<Project>>;
    fn list_projects(&self) -> DomainResult<Vec<Project>>;
    fn delete_project(&self, id: ProjectId) -> DomainResult<()>;
}

/// Typed settings (key/value JSON, keys defined by consumers).
pub trait SettingsRepo: Send + Sync {
    fn get_setting(&self, key: &str) -> DomainResult<Option<serde_json::Value>>;
    fn set_setting(&self, key: &str, value: serde_json::Value) -> DomainResult<()>;
}

/// Data handed to the store when a discovered skill is (re)indexed.
/// `tags`/`version`/`body_text` feed the FTS index; they are deliberately
/// not part of the lean `SkillMeta` inventory row.
#[derive(Debug, Clone, PartialEq)]
pub struct SkillUpsert {
    pub canonical_path: PathBuf,
    pub name: String,
    pub description: String,
    pub project_id: Option<ProjectId>,
    pub version: Option<String>,
    pub tags: Vec<String>,
    pub category: String,
    pub body_text: String,
}

/// Discovered-skill inventory + per-skill user state.
pub trait SkillRepo: Send + Sync {
    /// Insert or update by `canonical_path`; returns the stable id
    /// (an existing row's id is reused — this is what keeps
    /// `UserSkillState.skill_id` valid across rescans).
    fn upsert_skill(&self, upsert: &SkillUpsert) -> DomainResult<SkillId>;
    fn skill(&self, id: SkillId) -> DomainResult<SkillMeta>;
    fn skill_by_path(&self, path: &Path) -> DomainResult<Option<SkillMeta>>;
    fn list_skills(&self, project_id: Option<ProjectId>) -> DomainResult<Vec<SkillMeta>>;
    fn delete_skill(&self, id: SkillId) -> DomainResult<()>;
    fn set_skill_state(&self, state: &UserSkillState) -> DomainResult<()>;
    /// Default state (all flags false, null annotations) when unset.
    fn skill_state(&self, id: SkillId) -> DomainResult<UserSkillState>;
}

/// Command bundles and their ordered skill links.
pub trait CommandRepo: Send + Sync {
    fn insert_command(&self, command: &Command) -> DomainResult<()>;
    /// Update name/icon of an existing command row.
    fn update_command(&self, command: &Command) -> DomainResult<()>;
    fn list_commands(&self) -> DomainResult<Vec<Command>>;
    fn delete_command(&self, id: CommandId) -> DomainResult<()>;
    fn set_command_skills(&self, id: CommandId, skills: &[SkillId]) -> DomainResult<()>;
    fn command_skills(&self, id: CommandId) -> DomainResult<Vec<SkillId>>;
}

/// Project tasks.
pub trait TaskRepo: Send + Sync {
    fn insert_task(&self, task: &Task) -> DomainResult<()>;
    fn update_task(&self, task: &Task) -> DomainResult<()>;
    fn tasks_for_project(&self, project_id: ProjectId) -> DomainResult<Vec<Task>>;
    fn delete_task(&self, id: TaskId) -> DomainResult<()>;
}

/// Installed skill packages and their skill links.
pub trait PackageRepo: Send + Sync {
    fn insert_package(&self, package: &Package) -> DomainResult<()>;
    /// Update name/source_url/version of an existing package row.
    fn update_package(&self, package: &Package) -> DomainResult<()>;
    fn list_packages(&self) -> DomainResult<Vec<Package>>;
    fn delete_package(&self, id: PackageId) -> DomainResult<()>;
    fn set_package_skills(&self, id: PackageId, skills: &[SkillId]) -> DomainResult<()>;
    fn package_skills(&self, id: PackageId) -> DomainResult<Vec<SkillId>>;
}

/// Named project groupings.
pub trait CollectionRepo: Send + Sync {
    fn insert_collection(&self, collection: &Collection) -> DomainResult<()>;
    fn list_collections(&self) -> DomainResult<Vec<Collection>>;
    fn delete_collection(&self, id: CollectionId) -> DomainResult<()>;
    fn set_collection_projects(&self, id: CollectionId, projects: &[ProjectId])
    -> DomainResult<()>;
    fn collection_projects(&self, id: CollectionId) -> DomainResult<Vec<ProjectId>>;
}

/// Running external tools (e.g. `npx`) on behalf of services.
/// Returns captured stdout (tail-truncated by implementations on error paths).
pub trait ProcessPort: Send + Sync {
    fn run(&self, program: &str, args: &[&str], cwd: &Path) -> DomainResult<String>;
}

/// Opening paths with the desktop's default handler / file manager.
pub trait OpenerPort: Send + Sync {
    /// Open the path with its default application (`xdg-open`).
    fn open_path(&self, path: &Path) -> DomainResult<()>;
    /// Reveal the path in the file manager (opens its parent folder).
    fn reveal(&self, path: &Path) -> DomainResult<()>;
}

/// System clipboard (Wayland). Implementations must verify the write landed
/// (dual-write read-back) before returning `Ok`.
pub trait ClipboardPort: Send + Sync {
    fn set_text(&self, text: &str) -> DomainResult<()>;
    fn set_image_png(&self, png_bytes: &[u8]) -> DomainResult<()>;
}

/// Synthetic keystrokes into the focused window (Wayland: `ydotool`-class
/// adapters only; must refuse when the host guard forbids injection).
pub trait PastePort: Send + Sync {
    fn paste(&self) -> DomainResult<()>;
}

/// Global hotkeys. `register` binds a stable string id (e.g. `"snap"`) to a
/// key sequence; activations arrive on the platform event channel.
/// One global-hotkey activation delivered by a port implementation.
#[derive(Debug, Clone, PartialEq)]
pub struct HotkeyEvent {
    /// The id passed to `register` (e.g. `"snap"`).
    pub id: String,
}

pub trait HotkeyPort: Send + Sync {
    fn is_available(&self) -> bool;
    fn register(&self, id: &str, sequence: &str) -> DomainResult<()>;
    fn unregister(&self, id: &str) -> DomainResult<()>;
    /// Drain pending activations (non-blocking, FIFO). Adapters with a
    /// live event source (portal sessions) queue events here; the UI
    /// polls this from its main loop. Default: no live events.
    fn drain_events(&self) -> Vec<HotkeyEvent> {
        Vec::new()
    }
}

/// Screenshot capture (portal-backed on Wayland).
pub trait ScreenshotPort: Send + Sync {
    fn capture_full_png(&self) -> DomainResult<Vec<u8>>;
    /// Capture with the compositor's interactive region UI where the
    /// platform supports it (e.g. portal `interactive=true`); defaults
    /// to a plain full-frame capture for adapters without one.
    fn capture_interactive_png(&self) -> DomainResult<Vec<u8>> {
        self.capture_full_png()
    }
}

/// One text entry in the clipboard history (most recent first when listed).
#[derive(Debug, Clone, PartialEq)]
pub struct ClipboardEntry {
    pub id: String,
    pub text: String,
    /// Unix seconds.
    pub created_at: i64,
}

/// Bounded text clipboard history (oldest entries pruned by the store).
pub trait ClipboardHistoryRepo: Send + Sync {
    fn record_clipboard(&self, text: &str) -> DomainResult<()>;
    fn clipboard_history(&self, limit: usize) -> DomainResult<Vec<ClipboardEntry>>;
    fn clear_clipboard_history(&self) -> DomainResult<()>;
}

/// Desktop notifications.
pub trait NotifyPort: Send + Sync {
    fn notify(&self, title: &str, body: &str) -> DomainResult<()>;
}

/// Secret storage (OS keyring). Values must never be logged by callers.
pub trait SecretPort: Send + Sync {
    fn get(&self, service: &str, account: &str) -> DomainResult<Option<String>>;
    fn set(&self, service: &str, account: &str, value: &str) -> DomainResult<()>;
    fn delete(&self, service: &str, account: &str) -> DomainResult<()>;
}

/// Git operations needed by sync/package features.
pub trait GitPort: Send + Sync {
    /// Short HEAD identifier (or `None` on a fresh repo).
    fn head_short(&self, repo: &Path) -> DomainResult<Option<String>>;
    fn is_dirty(&self, repo: &Path) -> DomainResult<bool>;
    /// Clone `url` into `dest` (must not exist or be empty).
    fn clone_repo(&self, url: &str, dest: &Path) -> DomainResult<()>;
    /// Fetch updates from the configured remote without merging.
    fn fetch(&self, repo: &Path) -> DomainResult<()>;
    /// Working-tree paths with local changes (staged or unstaged).
    fn changed_files(&self, repo: &Path) -> DomainResult<Vec<PathBuf>>;
    /// Fast-forward pull from the configured remote (`git pull --ff-only`).
    fn pull(&self, repo: &Path) -> DomainResult<()>;
}
