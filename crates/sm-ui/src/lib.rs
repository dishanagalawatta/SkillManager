//! SkillManager GTK 4 + libadwaita + Relm4 user interface.
//!
//! All four pages are driven by injected data sources: Library
//! (search, collections filter, filters/sort/grouping, virtualised
//! list, inspector with metadata + markdown-lite contents, snap
//! dialog), QuickCopy (projects, format pills with brand logos,
//! commands, deploy/sync), Settings (projects CRUD + rescan/indexing,
//! collections, appearance, keyboard-shortcut guidance, diagnostics,
//! project tasks) and Updates (version + update check + skill
//! packages incl. the built-in catalog). Production sources are
//! Store-backed (`store_source::*`, SQLite via `sm-store`); the
//! in-memory DEMO fakes remain for tests/dev. It builds exclusively
//! inside the Ubuntu 24.04 container (`testing/Dockerfile.ui` via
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
pub mod ui_kit;
pub mod updates;

use std::sync::Arc;

use commands_model::CommandsSource;
use library_model::{LibrarySource, SnapSource};
use quick_copy_model::QuickCopySource;
use settings_model::SettingsSource;
use tasks_model::TasksSource;
use updates::{PackagesSource, UpdatesSource};

pub use app::WatcherInit;

/// Which page the window opens on (sm-app maps `--activate <action>`
/// here; normal launch = `Library`, which defers to the persisted
/// last page — explicit actions override it). `Snap` opens Library
/// and immediately shows the snap dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum InitialAction {
    #[default]
    Library,
    QuickCopy,
    Settings,
    Updates,
    Snap,
}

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
///     Box::new(store_source::StoreQuickCopySource::new(store.clone(), clipboard.clone(), git.clone())),
///     Box::new(store_source::StoreSettingsSource::new(store.clone(), portal_available)),
///     Box::new(store_source::StoreTasksSource::new(store.clone())),
///     Box::new(store_source::StoreSettingsSource::new(store.clone(), portal_available)),
///     Box::new(store_source::StoreCommandsSource::new(store.clone())),
///     Box::new(store_source::StorePackagesSource::new(store.clone(), git, dest_root, process)),
///     Box::new(store_source::StoreSettingsSource::new(store.clone(), portal_available)),
///     Some(sm_ui::WatcherInit { roots: vec![] }), // empty = derive from projects
///     Arc::new(sm_platform::XdgOpener::with_std_runner()),
///     Arc::new(sm_platform::hotkeys::AshpdHotkeyPort::new()), // or UnavailableHotkeyPort
///     snap,
///     sm_ui::InitialAction::Library,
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
    window_source: Box<dyn SettingsSource>,
    watcher: Option<WatcherInit>,
    opener: Arc<dyn sm_domain::OpenerPort>,
    hotkeys: Arc<dyn sm_domain::HotkeyPort>,
    snap: Arc<dyn SnapSource>,
    initial: InitialAction,
    clipboard: Arc<dyn sm_domain::ClipboardPort>,
) {
    // GApplication parses the process command line and rejects CLI flags it
    // does not own (such as `--activate`). sm-app already parsed the CLI and
    // mapped it to `initial`, so hand GTK only the program name.
    let argv0 = std::env::args()
        .next()
        .unwrap_or_else(|| "skill-manager".into());
    relm4::RelmApp::new("app.skillmanager.SkillManager")
        .with_args(vec![argv0])
        .run::<app::App>(app::AppInit {
            source,
            quick_source,
            settings_source,
            tasks_source,
            updates_source,
            commands_source,
            packages_source,
            window_source,
            snap,
            initial,
            clipboard,
            watcher,
            opener,
            hotkeys,
        });
}
