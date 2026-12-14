//! SkillManager GTK 4 + libadwaita + Relm4 user interface.
//!
//! Lane 04b/04c/04d state: application shell plus all four pages —
//! Library (`library` + `library_model` — search, virtualised list,
//! inspector, star/archive toggles, copy-reference), QuickCopy
//! (`quick_copy` + `quick_copy_model` — project dropdown, per-client
//! format pills), Settings (`settings` + `settings_model` +
//! `tasks_model` — projects CRUD, keyboard-shortcut guidance, project
//! tasks) and Updates (`updates` — honest version + packaging-lane
//! placeholder) — all driven by injected data sources. The production
//! sources are Store-backed (`store_source::*`, SQLite via `sm-store`);
//! the in-memory DEMO fakes remain for tests/dev. It builds
//! exclusively inside the Ubuntu 24.04 container
//! (`testing/Dockerfile.ui` via `testing/build-ui.sh`), where the
//! GTK 4.14 / libadwaita 1.5 development headers exist; the host
//! intentionally carries no GTK headers.
//!
//! `sm-domain` / `sm-core` / `sm-store` are dependencies so later lanes
//! wire view-models to services without touching this manifest again
//! (`uuid` is used to parse id strings at the source boundaries).
//! `sm-ui` deliberately does **not** depend on `sm-platform`: the
//! production clipboard (`WlClipboard`) and the GlobalShortcuts
//! portal probe are injected by the caller (`sm-app`).

pub mod app;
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

use library_model::LibrarySource;
use quick_copy_model::QuickCopySource;
use settings_model::SettingsSource;
use tasks_model::TasksSource;
use updates::UpdatesSource;

/// Run the SkillManager GUI with the given page data sources and
/// clipboard. The caller (once `sm-app` wires the default
/// no-subcommand invocation to the UI) passes production wiring, e.g.:
///
/// ```ignore
/// let store = Arc::new(store);
/// let clipboard: Arc<dyn sm_domain::ClipboardPort> =
///     Arc::new(sm_platform::WlClipboard::with_std_runner(/* ... */));
/// let portal_available = /* sm_platform hotkeys probe result */;
/// sm_ui::run(
///     Box::new(store_source::StoreLibrarySource::new(store.clone())),
///     Box::new(store_source::StoreQuickCopySource::new(store.clone(), clipboard.clone())),
///     Box::new(store_source::StoreSettingsSource::new(store.clone(), portal_available)),
///     Box::new(store_source::StoreTasksSource::new(store.clone())),
///     Box::new(store_source::StoreSettingsSource::new(store, portal_available)),
///     clipboard,
/// );
/// ```
///
/// Blocks until the window is closed (the Relm4/GApplication main loop).
pub fn run(
    source: Box<dyn LibrarySource>,
    quick_source: Box<dyn QuickCopySource>,
    settings_source: Box<dyn SettingsSource>,
    tasks_source: Box<dyn TasksSource>,
    updates_source: Box<dyn UpdatesSource>,
    clipboard: Arc<dyn sm_domain::ClipboardPort>,
) {
    relm4::RelmApp::new("app.skillmanager.SkillManager").run::<app::App>(app::AppInit {
        source,
        quick_source,
        settings_source,
        tasks_source,
        updates_source,
        clipboard,
    });
}
