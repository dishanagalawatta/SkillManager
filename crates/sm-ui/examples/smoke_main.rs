//! Dev-only smoke harness binary (NOT shipped): wires the same
//! production composition `sm-app` will use, against a file-backed
//! store under the XDG data dir, so container screenshot smokes can
//! seed via python/sqlite exactly like the real app.
//!
//! Run: `cargo run -p sm-ui --example smoke_main`

use std::path::PathBuf;
use std::sync::Arc;

use sm_domain::{ClipboardPort, DomainResult, GitPort, PastePort, ScreenshotPort};
use sm_ui::library_model::{FakeClipboard, FakeOpener};
use sm_ui::settings_model::FakeHotkeyPort;
use sm_ui::{InitialAction, WatcherInit, store_source};

/// Minimal git stub: package installs become empty templates.
struct StubGit;

impl GitPort for StubGit {
    fn head_short(&self, _repo: &std::path::Path) -> DomainResult<Option<String>> {
        Ok(None)
    }
    fn is_dirty(&self, _repo: &std::path::Path) -> DomainResult<bool> {
        Ok(false)
    }
    fn clone_repo(&self, _url: &str, dest: &std::path::Path) -> DomainResult<()> {
        std::fs::create_dir_all(dest).map_err(|e| sm_domain::DomainError::Storage(e.to_string()))
    }
    fn fetch(&self, _repo: &std::path::Path) -> DomainResult<()> {
        Ok(())
    }
    fn pull(&self, _repo: &std::path::Path) -> DomainResult<()> {
        Ok(())
    }
    fn changed_files(&self, _repo: &std::path::Path) -> DomainResult<Vec<PathBuf>> {
        Ok(Vec::new())
    }
}

struct StubScreenshot;
impl ScreenshotPort for StubScreenshot {
    fn capture_full_png(&self) -> DomainResult<Vec<u8>> {
        // Synthetic 320x200 capture (see snap-fixture.png) so the snap
        // dialog's crop/redact editor can be exercised headlessly;
        // the real portal is unavailable in the smoke container.
        Ok(include_bytes!("snap-fixture.png").to_vec())
    }
}

/// Process stub: npx installs plant nothing (smoke only needs the wiring).
struct StubProcess;
impl sm_domain::ProcessPort for StubProcess {
    fn run(&self, _program: &str, _args: &[&str], _cwd: &std::path::Path) -> DomainResult<String> {
        Ok(String::new())
    }
}

struct StubPaste;
impl PastePort for StubPaste {
    fn paste(&self) -> DomainResult<()> {
        Ok(())
    }
}

fn main() {
    let data_dir = dirs::data_dir().expect("no data dir");
    let db_path = data_dir.join("skill-manager").join("skill-manager.db");
    let store = Arc::new(sm_store::Store::open(&db_path).expect("open store"));
    let clipboard: Arc<dyn ClipboardPort> = Arc::new(FakeClipboard::new());
    let portal_available = false;
    let packages_root = data_dir.join("skill-manager").join("packages");
    let stub_git: Arc<dyn GitPort> = Arc::new(StubGit);
    let snap = Arc::new(store_source::StoreSnapSource::new(
        Arc::new(StubScreenshot),
        Arc::new(StubPaste),
    ));

    sm_ui::run(
        Box::new(store_source::StoreLibrarySource::new(store.clone())),
        Box::new(store_source::StoreQuickCopySource::new(
            store.clone(),
            clipboard.clone(),
            stub_git.clone(),
        )),
        Box::new(store_source::StoreSettingsSource::new(
            store.clone(),
            portal_available,
        )),
        Box::new(store_source::StoreTasksSource::new(store.clone())),
        Box::new(store_source::StoreSettingsSource::new(
            store.clone(),
            portal_available,
        )),
        Box::new(store_source::StoreCommandsSource::new(store.clone())),
        Box::new(store_source::StorePackagesSource::new(
            store.clone(),
            stub_git,
            packages_root,
            Arc::new(StubProcess),
        )),
        Box::new(store_source::StoreSettingsSource::new(
            store.clone(),
            portal_available,
        )),
        Some(WatcherInit { roots: vec![] }),
        Arc::new(FakeOpener::new()),
        Arc::new(FakeHotkeyPort::new(true)),
        snap,
        // Dev-only: SMOKE_INITIAL=library|quickcopy|settings|updates|snap
        // picks the opening page for container screenshot runs.
        match std::env::var("SMOKE_INITIAL").as_deref() {
            Ok("quickcopy") => InitialAction::QuickCopy,
            Ok("settings") => InitialAction::Settings,
            Ok("updates") => InitialAction::Updates,
            Ok("snap") => InitialAction::Snap,
            _ => InitialAction::Library,
        },
        clipboard,
    );
}
