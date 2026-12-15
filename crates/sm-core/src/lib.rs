//! Application services ("use cases") for SkillManager.
//!
//! Services depend only on `sm-domain` types and port traits — never on
//! SQLite, GTK, Wayland, or subprocesses. Lanes (sub-plan 02):
//! discovery/parsing/search (02a, this module tree), copier/quick-copy/
//! commands (02b), packages/git/tasks (02c).

pub mod app_update;
pub mod commands;
pub mod copier;
pub mod discovery;
pub mod formats;
pub mod git_sync;
pub mod packages;
pub mod parsing;
pub mod quick_copy;
pub mod references;
pub mod refresh;
pub mod search;
pub mod tasks;
pub mod watcher;

pub use app_update::{
    AppUpdateError, ReleaseAsset, ReleaseInfo, asset_for_install_type, check_latest_release,
    download_asset, fetch_sha256sums, is_newer, parse_latest_release, parse_sha256sums,
    verify_sha256,
};
pub use commands::{merge_order, plan_carry};
pub use copier::{CopyError, CopyMode, deploy_skill, remove_deployed, skills_dir_for_project};
pub use discovery::{
    DetailedDiscoveryOutcome, DiscoveredSkill, DiscoveryOutcome, DiscoveryWarning, discover_skills,
    discover_skills_detailed,
};
pub use formats::{ClientKind, format_reference};
pub use git_sync::{SyncAction, SyncEntry, SyncError, fnv1a_file, plan_surgical_sync};
pub use packages::{
    InstallPlan, InstalledPackage, PackageError, PackageSource, UpdateCheck, check_for_update,
    install_package, install_plan, pull_package, sanitize_package_name,
};
pub use parsing::{
    FrontmatterError, ParsedSkill, SkillExtractionError, SkillFrontmatter, parse_skill_markdown,
    skill_meta_from_parsed,
};
pub use quick_copy::{
    project_label, project_root_for_project, replace_skill_references_in_command,
    skill_base_relative,
};
pub use references::referenced_skill_names;
pub use refresh::{
    RefreshError, RefreshReport, refresh_all_projects, refresh_project_skills,
    refresh_source_skills,
};
pub use search::{SearchDocument, SearchHit, search_documents, search_skills};
pub use tasks::{TaskError, new_task, normalize_sorts, toggle_done};
pub use watcher::{ProjectWatcher, RefreshNotice, WatchError, start_watching};
