//! SkillManager GTK 4 + libadwaita + Relm4 user interface.
//!
//! Lane 04b/04c/04d + Stage A/B state: application shell plus all
//! four pages — Library (search, collections filter, virtualised
//! list, inspector with metadata + contents preview, snap-to-project
//! dialog), QuickCopy (project dropdown, format pills, commands,
//! deploy/sync), Settings (projects CRUD + rescan/indexing,
//! collections, keyboard-shortcut guidance, project tasks) and
//! Updates (version + skill packages) — all driven by injected data
//! sources. The production sources are Store-backed
//! (`store_source::*`, SQLite via `sm-store`); the in-memory DEMO
//! fakes remain for tests/dev. It builds exclusively inside the
//! Ubuntu 24.04 container (`testing/Dockerfile.ui` via
//! `testing/build-ui.sh`), where the GTK 4.14 / libadwaita 1.5
//! development headers exist; the host intentionally carries no GTK
//! headers.
//!
//! `sm-domain` / `sm-core` / `sm-store` are dependencies so later lanes
//! wire view-models to services without touching this manifest again
//! (`uuid`/`dirs` are used at the source boundaries). `sm-ui`
//! deliberately does **not** depend on `sm-platform`: the production
//! clipboard (`WlClipboard`), git (`StdGit`), screenshot portal and
//! ydotool paste are injected by the caller (`sm-app`).

pub mod app;
pub mod commands_model;
pub mod library;
pub mod library_model;
pub mod quick_copy;
pub mod quick_copy_model;
pub mod settings;
pub mod settings_model;
pub mod store_source;
pub mod tasks_model;
pub mod theme;
pub mod updates;

use std::sync::Arc;

use commands_model::CommandsSource;
use library_model::{LibrarySource, SnapSource};
use quick_copy_model::QuickCopySource;
use settings_model::SettingsSource;
use tasks_model::TasksSource;
use updates::{PackagesSource, UpdatesSource};

/// Run the SkillManager GUI with the given page data sources and
/// clipboard. The caller (once `sm-app` wires the default
/// no-subcommand invocation to the UI) passes production wiring, e.g.:
///
/// ```ignore
/// let store = Arc::new(store); // sm_store::Store
/// let clipboard: Arc<dyn sm_domain::ClipboardPort> =
///     Arc::new(sm_platform::WlClipboard::with_std_runner(/* ... */));
/// let portal_available = /* sm_platform hotkeys probe result */;
/// let git: Arc<dyn sm_domain::GitPort> = Arc::new(sm_platform::StdGit::new(/* ... */));
/// let snap: Arc<dyn library_model::SnapSource> = Arc::new(
///     store_source::StoreSnapSource::new(
///         Arc::new(sm_platform::PortalScreenshot::new(/* ... */)),
///         Arc::new(sm_platform::YdotoolPaste::new(/* ... */)),
///     ),
/// );
/// let dest_root = /* packages install root, e.g. data_dir/packages */;
/// sm_ui::run(
///     Box::new(store_source::StoreLibrarySource::new(store.clone())),
///     Box::new(store_source::StoreQuickCopySource::new(store.clone(), clipboard.clone())),
///     Box::new(store_source::StoreSettingsSource::new(store.clone(), portal_available)),
///     Box::new(store_source::StoreTasksSource::new(store.clone())),
///     Box::new(store_source::StoreSettingsSource::new(store.clone(), portal_available)),
///     Box::new(store_source::StoreCommandsSource::new(store.clone())),
///     Box::new(store_source::StorePackagesSource::new(store, git, dest_root)),
///     snap,
///     clipboard,
/// );
/// ```
///
/// Blocks until the window is closed (the Relm4/GApplication main loop).
#[allow(clippy::too_many_arguments)]
pub fn run(
    source: Box<dyn LibrarySource>,
    quick_source: Box<dyn QuickCopySource>,
    settings_source: Box<dyn SettingsSource>,
    tasks_source: Box<dyn TasksSource>,
    updates_source: Box<dyn UpdatesSource>,
    commands_source: Box<dyn CommandsSource>,
    packages_source: Box<dyn PackagesSource>,
    snap: Arc<dyn SnapSource>,
    clipboard: Arc<dyn sm_domain::ClipboardPort>,
) {
    relm4::RelmApp::new("app.skillmanager.SkillManager").run::<app::App>(app::AppInit {
        source,
        quick_source,
        settings_source,
        tasks_source,
        updates_source,
        commands_source,
        packages_source,
        snap,
        clipboard,
    });
}
