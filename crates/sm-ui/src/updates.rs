//! Updates page (lane 04d + Stage B follow-up, spec F11): app
//! version + update-check placeholder, plus installed skill
//! packages (install from git URL, list, remove).
//!
//! The version comes from the tiny [`UpdatesSource`] trait rather
//! than reusing `SettingsSource`: the Updates page needs nothing from
//! the projects machinery, and `StoreSettingsSource` (production) and
//! `InMemorySettingsSource` (demo) both implement this trait alongside
//! `SettingsSource`, so `sm-app` composition constructs the
//! Store-backed impl twice over the same `Arc<Store>` (cheap — the
//! store handle itself is shared).
//!
//! Packages go through the separate [`PackagesSource`] trait;
//! production is `crate::store_source::StorePackagesSource` (git via
//! injected `GitPort` — never a real network/git call in tests, which
//! use [`FakePackagesSource`]).

use gtk4::prelude::*;
use relm4::prelude::*;
use sm_domain::{CatalogPackage, OpenerPort};

use crate::ui_kit::{avatar_tile, icon_badge, icon_button, section_heading};

/// Just enough for the version line + release check.
pub trait UpdatesSource {
    fn app_version(&self) -> String;

    /// Check for a newer release: `Ok(Some(tag))` = update available,
    /// `Ok(None)` = up to date, `Err` = check failed (verbatim).
    fn check_for_update(&self) -> Result<Option<String>, String>;

    /// Download the newer release's installer asset (verified
    /// against SHA256SUMS by the Store impl). Returns the downloaded
    /// file NAME (not a path).
    fn download_update(&self) -> Result<String, String>;
}

/// Status text for a download attempt. Pure.
pub fn download_status(result: &Result<String, String>) -> String {
    match result {
        Ok(name) => format!("Downloaded {name} — open it from Downloads to install"),
        Err(error) => action_error("Download failed", error),
    }
}

/// Whether an installed package came from npx (its `source_url` is
/// the `npx:<spec>` form). Such packages have no git clone, so
/// Check/Pull do not apply. Pure.
pub fn is_npx_package(source_url: &str) -> bool {
    source_url.starts_with("npx:")
}

/// Tooltip for the Pull button: for npx packages it explains why
/// there is nothing to pull; otherwise it names the action. Pure.
pub fn pull_button_tooltip(is_npx: bool, package_name: &str) -> String {
    if is_npx {
        "npx packages have no git clone to pull".to_string()
    } else {
        format!("Pull latest changes for {package_name}")
    }
}

/// Tooltip for the Check button: see [`pull_button_tooltip`]. Pure.
pub fn check_button_tooltip(is_npx: bool, package_name: &str) -> String {
    if is_npx {
        "npx packages have no git remote to check".to_string()
    } else {
        format!("Check for updates to {package_name}")
    }
}

/// Handler-side guard for per-package Pull/Check on npx packages.
/// The FigCraft design shows one "NpxNote" overlay when either pill
/// is clicked on an npx row (the pills stay clickable; DISABLED
/// buttons could never produce that note). The note text is the
/// design frame's verbatim copy for both actions. Returns `Some`
/// when the action must be short-circuited, `None` for git packages.
/// Pure.
pub fn package_action_guard(source_url: &str, pull: bool) -> Option<String> {
    let _ = pull; // both pills show the same design note
    if !is_npx_package(source_url) {
        return None;
    }
    Some("npx packages have no git clone to pull or remote to check.".to_string())
}

/// Validate an npx package spec (`owner/repo`): exactly one `/`,
/// both parts non-empty, chars `[A-Za-z0-9._-]`, no `..` anywhere.
/// Returns `(owner, repo)`. Pure.
pub fn validate_npx_spec(spec: &str) -> Result<(String, String), String> {
    let trimmed = spec.trim();
    if trimmed.is_empty() {
        return Err("npx spec must not be empty".to_string());
    }
    let parts: Vec<&str> = trimmed.split('/').collect();
    if parts.len() != 2 || parts.iter().any(|part| part.is_empty()) {
        return Err("npx spec must look like owner/repo".to_string());
    }
    for part in &parts {
        if part.contains("..")
            || !part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        {
            return Err(format!("invalid npx spec part: {part}"));
        }
    }
    Ok((parts[0].to_string(), parts[1].to_string()))
}

/// Status-line text for a check result. Pure.
pub fn update_check_status(result: &Result<Option<String>, String>) -> String {
    match result {
        Ok(Some(tag)) => format!("Update available: {tag}"),
        Ok(None) => "You're up to date.".to_string(),
        Err(error) => action_error("Check failed", error),
    }
}

/// One installed skill package row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageRow {
    pub id: String,
    pub name: String,
    pub version: Option<String>,
    pub skill_count: usize,
    /// Clone URL as installed (verbatim; catalog matching is exact).
    pub source_url: String,
}

/// Clamp a catalog description for row display: trim, and if longer
/// than `max_chars` chars, truncate at a char boundary and append
/// `…`. Pure (char-safe for multibyte text).
///
/// This replaces a `label.set_property("max-width-lines", 2)` call:
/// that GObject property does not exist on GtkLabel in GTK 4.14
/// (verified against Gtk-4.0.gir — only `max-width-chars` exists),
/// and the string-based setter panicked at runtime on startup.
pub fn clamp_description(text: &str, max_chars: usize) -> String {
    let trimmed = text.trim();
    if trimmed.chars().count() <= max_chars {
        return trimmed.to_string();
    }
    let mut out: String = trimmed.chars().take(max_chars).collect();
    out.push('…');
    out
}

/// Character budget for catalog row descriptions (keeps the
/// Agentic Awesome ~560 MB warning — which sits mid-description —
/// fully visible: that entry is ~130 chars).
pub const CATALOG_DESCRIPTION_MAX_CHARS: usize = 180;

/// Derive a package display/destination name from a git URL:
/// last path (or scp-style `:`) segment, trailing `/` and `.git`
/// stripped. Empty results fall back to `"package"`. Pure —
/// `sm_core::packages::install_package` sanitizes the result again
/// for the on-disk destination.
pub fn package_name_from_url(url: &str) -> String {
    let trimmed = url.trim().trim_end_matches('/');
    let base = trimmed.rsplit(['/', ':']).next().unwrap_or(trimmed);
    let base = base.strip_suffix(".git").unwrap_or(base);
    if base.is_empty() {
        "package".to_string()
    } else {
        base.to_string()
    }
}

/// Data source for the "Skill Packages" section.
///
/// Errors are `String` (verbatim-displayable in the status line).
pub trait PackagesSource {
    /// All installed packages, in display order (sorted by name).
    fn packages(&self) -> Vec<PackageRow>;

    /// The built-in curated catalog (all entries, catalog order;
    /// display ordering is the view's `catalog_display_order`).
    fn catalog(&self) -> Vec<CatalogPackage>;

    /// Install the package at `url`. `name` optionally overrides the
    /// derived display/destination name (catalog installs pass their
    /// display name so same-basename repos — e.g. two different
    /// `…/skills.git` — don't collide on disk). `None` derives the
    /// name from the URL. Returns skills indexed count.
    fn install(&mut self, url: &str, name: Option<&str>) -> Result<usize, String>;

    /// Remove a package row (installed files stay on disk — see the
    /// Store-backed impl's TODO).
    fn remove(&mut self, id: &str) -> Result<(), String>;

    /// Rename a package and/or change its source URL (version and
    /// skill links preserved). Name/URL are validated non-empty.
    fn update_package(&mut self, id: &str, name: &str, url: &str) -> Result<(), String>;

    /// Fetch the package's clone and compare HEADs: returns display
    /// text (`"Up to date (<short>)"`, `"Update available: a → b"`,
    /// or a shortened error).
    fn check_update(&self, id: &str) -> Result<String, String>;

    /// Git-pull the package's clone: returns friendly status text
    /// (`"Updated aaa → bbb"` / `"Already up to date (…)"`).
    fn pull_package(&mut self, id: &str) -> Result<String, String>;

    /// Install via `npx skills add <spec> --all`: returns the
    /// indexed skill count. `spec` is `owner/repo`.
    fn install_npx(&mut self, spec: &str) -> Result<usize, String>;
}

/// Validate package-edit input: trimmed non-empty name + URL.
/// Returns the trimmed pair. Pure.
pub fn validate_package_edit(name: &str, url: &str) -> Result<(String, String), String> {
    let name = name.trim();
    let url = url.trim();
    if name.is_empty() {
        return Err("Package name must not be empty.".to_string());
    }
    if url.is_empty() {
        return Err("Package URL must not be empty.".to_string());
    }
    Ok((name.to_string(), url.to_string()))
}

/// Shorten an error for a status line: first line only, capped at
/// 160 chars (+ `…`). Pure.
pub fn short_error(text: &str) -> String {
    let first = text.lines().next().unwrap_or("").trim();
    if first.chars().count() <= 160 {
        first.to_string()
    } else {
        let mut out: String = first.chars().take(160).collect();
        out.push('…');
        out
    }
}

/// Status text for a failed action: the failing action is named
/// first, then the shortened error (the app already prefixes
/// `Copy failed: …` / `Reveal failed: …` elsewhere; NN/g error
/// guidance asks for the action and its source to be named). Pure.
pub fn action_error(prefix: &str, error: &str) -> String {
    format!("{prefix}: {}", short_error(error))
}

/// Inline error text for a package row whose pull failed. Pure.
pub fn pull_row_error(error: &str) -> String {
    action_error("Pull failed", error)
}

/// Page-level status when a package pull failed: the detail lives on
/// the package row itself, so the page line points at it instead of
/// repeating the paragraph. Pure.
pub fn pull_row_summary(name: &str) -> String {
    format!("Pull failed for {name} — details in the package row.")
}

/// Display text for a per-package update check. Pure.
pub fn package_update_status(
    result: &Result<Option<sm_core::packages::UpdateCheck>, String>,
    current_short: Option<&str>,
) -> String {
    match result {
        Ok(Some(check)) => format!(
            "Update available: {} → {}",
            check.before.as_deref().unwrap_or("?"),
            check.after.as_deref().unwrap_or("?")
        ),
        Ok(None) => match current_short {
            Some(short) if !short.is_empty() => format!("Up to date ({short})"),
            _ => "Up to date.".to_string(),
        },
        Err(error) => action_error("Check failed", error),
    }
}

/// Display order for catalog entries: featured first (stable within
/// each group, catalog order preserved). Pure.
pub fn catalog_display_order(catalog: &[CatalogPackage]) -> Vec<CatalogPackage> {
    let mut featured: Vec<CatalogPackage> =
        catalog.iter().filter(|e| e.featured).cloned().collect();
    let rest: Vec<CatalogPackage> = catalog.iter().filter(|e| !e.featured).cloned().collect();
    featured.extend(rest);
    featured
}

/// Whether `catalog_url` is already installed, by **exact**
/// `source_url` match (case-sensitive, `.git` suffix significant —
/// the installed URL is stored verbatim from install time, and
/// catalog URLs carry `.git`, so exactness is the documented
/// contract). Pure.
pub fn is_installed(catalog_url: &str, installed: &[PackageRow]) -> bool {
    installed.iter().any(|p| p.source_url == catalog_url)
}

/// DEMO ONLY — in-memory [`PackagesSource`] fake for tests/dev.
/// `install` registers one demo package with one skill.
#[derive(Debug)]
pub struct FakePackagesSource {
    packages: Vec<PackageRow>,
    next_id: usize,
    /// Scripted per-package check results (demo/tests).
    check_results: std::collections::BTreeMap<String, Result<String, String>>,
    /// Scripted per-package pull results (demo/tests).
    pull_results: std::collections::BTreeMap<String, Result<String, String>>,
    /// Package ids passed to `pull_package`, in order.
    pulls: Vec<String>,
    /// Specs passed to `install_npx`, in order.
    npx_calls: Vec<String>,
    /// Scripted npx outcome (demo/tests): Ok(count) or verbatim error.
    npx_result: Result<usize, String>,
    /// Package id -> on-disk folder name (sanitized display name at
    /// install; mirrors the Store impl's dest derivation so rename
    /// collisions can be tested without a filesystem).
    folders: std::collections::BTreeMap<String, String>,
}

impl Default for FakePackagesSource {
    fn default() -> Self {
        Self::new()
    }
}

impl FakePackagesSource {
    pub fn new() -> Self {
        Self {
            packages: Vec::new(),
            next_id: 0,
            check_results: std::collections::BTreeMap::new(),
            pull_results: std::collections::BTreeMap::new(),
            pulls: Vec::new(),
            npx_calls: Vec::new(),
            npx_result: Ok(1),
            folders: std::collections::BTreeMap::new(),
        }
    }

    /// Script the `check_update` result for one package id.
    pub fn set_check_result(&mut self, id: &str, result: Result<String, String>) {
        self.check_results.insert(id.to_string(), result);
    }

    /// Script the `install_npx` outcome (count or verbatim error).
    pub fn set_npx_result(&mut self, result: Result<usize, String>) {
        self.npx_result = result;
    }

    /// Every spec passed to `install_npx`, in order.
    pub fn npx_calls(&self) -> &[String] {
        &self.npx_calls
    }

    /// Script the `pull_package` result for one package id.
    pub fn set_pull_result(&mut self, id: &str, result: Result<String, String>) {
        self.pull_results.insert(id.to_string(), result);
    }

    /// Every package id passed to `pull_package`, in order.
    pub fn pulls(&self) -> &[String] {
        &self.pulls
    }

    /// The on-disk folder name tracked for a package, if installed.
    pub fn folder_of(&self, id: &str) -> Option<&str> {
        self.folders.get(id).map(|s| s.as_str())
    }
}

impl PackagesSource for FakePackagesSource {
    fn packages(&self) -> Vec<PackageRow> {
        self.packages.clone()
    }

    fn catalog(&self) -> Vec<CatalogPackage> {
        sm_domain::BUILTIN_CATALOG.to_vec()
    }

    fn install(&mut self, url: &str, name: Option<&str>) -> Result<usize, String> {
        if url.trim().is_empty() {
            return Err("Package URL must not be empty.".to_string());
        }
        let display_name = name
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| package_name_from_url(url));
        // Mirror the Store impl's already-installed guard.
        if self.packages.iter().any(|p| p.source_url == url.trim()) {
            return Err(format!("{display_name} is already installed."));
        }
        self.next_id += 1;
        let id = format!("demo-package-{}", self.next_id);
        let folder = sm_core::packages::sanitize_package_name(&display_name)
            .unwrap_or_else(|_| display_name.clone());
        self.folders.insert(id.clone(), folder);
        self.packages.push(PackageRow {
            id,
            name: display_name,
            version: Some("0.0.0-demo".to_string()),
            skill_count: 1,
            source_url: url.trim().to_string(),
        });
        Ok(1)
    }

    fn remove(&mut self, id: &str) -> Result<(), String> {
        match self.packages.iter().position(|p| p.id == id) {
            Some(index) => {
                let removed = self.packages.remove(index);
                self.folders.remove(&removed.id);
                Ok(())
            }
            None => Err(format!("package not found: {id}")),
        }
    }

    fn update_package(&mut self, id: &str, name: &str, url: &str) -> Result<(), String> {
        let (name, url) = validate_package_edit(name, url)?;
        if !self.packages.iter().any(|p| p.id == id) {
            return Err(format!("package not found: {id}"));
        }
        // Folder-collision guard mirrors the Store impl's rename:
        // renaming onto another package's folder is refused and the
        // row keeps its old name.
        let new_folder = sm_core::packages::sanitize_package_name(&name)
            .map_err(|e| short_error(&e.to_string()))?;
        let collides = self
            .folders
            .iter()
            .any(|(other_id, folder)| other_id != id && *folder == new_folder);
        if collides {
            return Err(format!("{new_folder} folder already exists"));
        }
        self.folders.insert(id.to_string(), new_folder);
        let package = self.packages.iter_mut().find(|p| p.id == id).unwrap();
        package.name = name;
        package.source_url = url;
        Ok(())
    }

    fn check_update(&self, id: &str) -> Result<String, String> {
        if let Some(scripted) = self.check_results.get(id) {
            return scripted.clone();
        }
        match self.packages.iter().find(|p| p.id == id) {
            Some(package) => Ok(format!(
                "Up to date ({})",
                package.version.as_deref().unwrap_or("demo")
            )),
            None => Err(format!("package not found: {id}")),
        }
    }

    fn pull_package(&mut self, id: &str) -> Result<String, String> {
        self.pulls.push(id.to_string());
        if let Some(scripted) = self.pull_results.get(id) {
            return scripted.clone();
        }
        match self.packages.iter().find(|p| p.id == id) {
            Some(package) => Ok(format!(
                "Already up to date ({})",
                package.version.as_deref().unwrap_or("demo")
            )),
            None => Err(format!("package not found: {id}")),
        }
    }

    fn install_npx(&mut self, spec: &str) -> Result<usize, String> {
        let (owner, repo) = validate_npx_spec(spec)?;
        let spec = format!("{owner}/{repo}");
        self.npx_calls.push(spec.clone());
        let count = self.npx_result.clone()?;
        let source_url = format!("npx:{spec}");
        if self.packages.iter().any(|p| p.source_url == source_url) {
            return Err(format!("{repo} is already installed."));
        }
        self.next_id += 1;
        let id = format!("demo-package-{}", self.next_id);
        let folder = sm_core::packages::sanitize_package_name(&format!("{owner}-{repo}"))
            .unwrap_or_else(|_| format!("{owner}-{repo}"));
        self.folders.insert(id.clone(), folder);
        self.packages.push(PackageRow {
            id,
            name: repo,
            version: None,
            skill_count: count,
            source_url,
        });
        Ok(count)
    }
}

/// Initialisation payload: version + packages sources.
pub struct UpdatesInit {
    pub source: Box<dyn UpdatesSource>,
    pub packages: Box<dyn PackagesSource>,
    pub opener: std::sync::Arc<dyn OpenerPort>,
}

#[derive(Debug)]
pub enum UpdatesMsg {
    CheckClicked,
    InstallPackage(String),
    /// Catalog install: (url, display_name).
    InstallCatalog(String, String),
    RemovePackage(String),
    /// Per-package "Check" clicked (fetch + HEAD compare).
    CheckPackage(String),
    /// Per-package "Edit" clicked (opens the edit dialog).
    EditPackage(String),
    /// Edit-dialog Save: (package_id, name, url).
    PackageEditSave(String, String, String),
    /// Edit dialog was closed (Cancel, WM close, or the close after a
    /// successful save): clear the stored window/status slots.
    PackageEditClosed,
    /// Per-package "Pull" clicked.
    PullPackage(String),
    /// "Install via npx" clicked (spec read from the entry).
    InstallNpxClicked,
    /// "Download <tag>" clicked (shown only when a newer release
    /// is known from the last check).
    DownloadClicked,
    /// Re-read the installed packages from the source (sent by the
    /// shell on navigating here, so installs/removals made while on
    /// another page appear without a restart, mirroring Library's
    /// refresh-on-navigate).
    Refresh,
}

/// Transient feedback forwarded to the shell's toast overlay.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdatesOutput {
    Toast(String),
}

pub struct Updates {
    version_text: String,
    status: String,
    source: Box<dyn UpdatesSource>,
    packages: Box<dyn PackagesSource>,
    package_rows: Vec<PackageRow>,
    packages_list: gtk4::ListBox,
    package_entry: gtk4::Entry,
    npx_entry: gtk4::Entry,
    /// Catalog entries in display order (featured first, stable).
    catalog_entries: Vec<CatalogPackage>,
    catalog_list: gtk4::ListBox,
    /// Open edit-dialog window + its error label (closed on save).
    edit_window: Option<gtk4::Window>,
    edit_status: Option<gtk4::Label>,
    opener: std::sync::Arc<dyn OpenerPort>,
    /// Tag of the newer release found by the last check, if any
    /// (drives the Download button's visibility).
    update_tag: Option<String>,
    /// Watched Download-button label (kept in step with update_tag).
    download_text: String,
    /// Per-package inline errors (package id -> `Pull failed: …`),
    /// rendered on the failing row instead of only in the page status.
    row_errors: std::collections::BTreeMap<String, String>,
    /// Per-package "update available" notices from the last check
    /// (package id -> `Update available: …`), shown as a pill on the row.
    row_updates: std::collections::BTreeMap<String, String>,
    /// Footer counts (kept in step with the installed/catalog lists).
    package_count_text: String,
    catalog_count_text: String,
}

impl Updates {
    fn refresh_packages(&mut self, sender: &relm4::Sender<UpdatesMsg>) {
        self.package_rows = self.packages.packages();
        self.package_count_text = format!("{} installed", self.package_rows.len());
        let ids: Vec<String> = self.package_rows.iter().map(|p| p.id.clone()).collect();
        self.row_errors
            .retain(|id, _| ids.iter().any(|package_id| package_id == id));
        self.row_updates
            .retain(|id, _| ids.iter().any(|package_id| package_id == id));
        fill_packages(
            &self.packages_list,
            &self.package_rows,
            &self.row_errors,
            &self.row_updates,
            sender,
        );
        fill_catalog(
            &self.catalog_list,
            &self.catalog_entries,
            &self.package_rows,
            sender,
        );
    }

    /// Modal package-edit window (name + source URL, prefilled).
    /// Save routes through `PackageEditSave`; the window is closed
    /// by the update handler on success.
    fn open_package_edit(&mut self, package: &PackageRow, sender: &ComponentSender<Self>) {
        let parent = self
            .packages_list
            .root()
            .and_then(|root| root.downcast::<gtk4::Window>().ok());

        let window = gtk4::Window::new();
        window.set_title(Some("Edit package"));
        window.set_modal(true);
        window.set_default_size(480, 320);
        window.add_css_class("sm-dialog-window");
        if let Some(parent) = &parent {
            window.set_transient_for(Some(parent));
            window.set_destroy_with_parent(true);
        }

        let content = gtk4::Box::new(gtk4::Orientation::Vertical, 12);
        content.add_css_class("sm-dialog-surface");

        let heading = gtk4::Label::new(Some("Edit package"));
        heading.set_xalign(0.0);
        heading.add_css_class("title-2");
        content.append(&heading);

        let name_caption = gtk4::Label::new(Some("Package name"));
        name_caption.set_xalign(0.0);
        name_caption.add_css_class("sm-field-label");
        content.append(&name_caption);

        let name_entry = gtk4::Entry::new();
        name_entry.set_text(&package.name);
        name_entry.set_placeholder_text(Some("Package name"));
        name_entry.update_property(&[gtk4::accessible::Property::Label("Package name")]);
        content.append(&name_entry);

        let url_caption = gtk4::Label::new(Some("Source URL"));
        url_caption.set_xalign(0.0);
        url_caption.add_css_class("sm-field-label");
        content.append(&url_caption);

        let url_entry = gtk4::Entry::new();
        url_entry.set_text(&package.source_url);
        url_entry.set_placeholder_text(Some("Package git URL"));
        url_entry.update_property(&[gtk4::accessible::Property::Label("Package source URL")]);
        content.append(&url_entry);

        let status = gtk4::Label::new(None);
        status.set_xalign(0.0);
        status.set_wrap(true);
        status.set_visible(false);
        content.append(&status);

        let cancel_button = gtk4::Button::new();
        cancel_button.set_label("Cancel");
        {
            let window = window.clone();
            cancel_button.connect_clicked(move |_| window.close());
        }

        let save_button = gtk4::Button::new();
        save_button.set_label("Save");
        save_button.add_css_class("suggested-action");
        {
            let package_id = package.id.clone();
            let name_entry = name_entry.clone();
            let url_entry = url_entry.clone();
            let save_sender = sender.input_sender().clone();
            save_button.connect_clicked(move |_| {
                save_sender.emit(UpdatesMsg::PackageEditSave(
                    package_id.clone(),
                    name_entry.text().to_string(),
                    url_entry.text().to_string(),
                ));
            });
        }

        cancel_button.add_css_class("sm-outline");
        let action_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
        action_row.set_margin_top(6);
        cancel_button.set_hexpand(true);
        save_button.set_hexpand(true);
        action_row.append(&cancel_button);
        action_row.append(&save_button);
        content.append(&action_row);

        window.set_child(Some(&content));
        // Any close path (Cancel, WM close, save-success close) must
        // clear the stored slots; the design's dialog-closed state is
        // slot-free. Returning false lets GTK complete the close.
        {
            let closed_sender = sender.input_sender().clone();
            window.connect_close_request(move |_| {
                closed_sender.emit(UpdatesMsg::PackageEditClosed);
                gtk4::glib::Propagation::Proceed
            });
        }
        self.edit_window = Some(window.clone());
        self.edit_status = Some(status);
        window.present();
    }
}

fn clear_list(list: &gtk4::ListBox) {
    while let Some(child) = list.first_child() {
        list.remove(&child);
    }
}

/// One package row: name + `version · N skills` (or the inline
/// `Pull failed: …` error surface when the last pull failed), trailing
/// row actions.
fn package_row_widget(
    package: &PackageRow,
    row_error: Option<&str>,
    row_update: Option<&str>,
    sender: &relm4::Sender<UpdatesMsg>,
) -> gtk4::ListBoxRow {
    let content = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
    content.set_margin_start(12);
    content.set_margin_end(12);
    content.set_margin_top(8);
    content.set_margin_bottom(8);

    let avatar = avatar_tile(&package.name, 36);
    content.append(&avatar);

    let text_box = gtk4::Box::new(gtk4::Orientation::Vertical, 2);
    text_box.set_hexpand(true);
    content.append(&text_box);

    let name_label = gtk4::Label::new(None);
    name_label.set_text(&package.name);
    name_label.set_xalign(0.0);
    name_label.set_hexpand(true);
    name_label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    name_label.add_css_class("sm-skill-name");

    text_box.append(&name_label);
    if let Some(error) = row_error {
        let error_label = gtk4::Label::new(Some(error));
        error_label.set_xalign(0.0);
        error_label.set_hexpand(true);
        error_label.set_wrap(true);
        error_label.set_ellipsize(gtk4::pango::EllipsizeMode::None);
        error_label.add_css_class("sm-package-error");
        text_box.append(&error_label);
    } else {
        let detail_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
        let detail_label = gtk4::Label::new(None);
        detail_label.set_text(&format!(
            "{} · {} skills",
            package.version.as_deref().unwrap_or("—"),
            package.skill_count
        ));
        detail_label.set_xalign(0.0);
        detail_label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        detail_label.add_css_class("caption");
        detail_label.add_css_class("sm-page-subtitle");
        detail_row.append(&detail_label);
        if let Some(update) = row_update {
            let badge = gtk4::Label::new(Some("Update"));
            badge.set_valign(gtk4::Align::Center);
            badge.add_css_class("sm-update-pill");
            badge.set_tooltip_text(Some(update));
            detail_row.append(&badge);
        }
        text_box.append(&detail_row);
    }

    // npx rows keep Pull/Check clickable: the handlers short-circuit
    // via `package_action_guard` and report the design's NpxNote text
    // (see the guard's doc comment). Tooltips still explain up front.
    let is_npx = is_npx_package(&package.source_url);
    let pull_button = gtk4::Button::new();
    pull_button.set_label("Pull");
    pull_button.add_css_class("sm-outline");
    pull_button.set_valign(gtk4::Align::Center);
    let pull_accessible = format!("Pull latest changes for {}", package.name);
    pull_button.set_tooltip_text(Some(&pull_button_tooltip(is_npx, &package.name)));
    pull_button.update_property(&[gtk4::accessible::Property::Label(&pull_accessible)]);
    let pull_id = package.id.clone();
    let pull_sender = sender.clone();
    pull_button.connect_clicked(move |_| {
        pull_sender.emit(UpdatesMsg::PullPackage(pull_id.clone()));
    });
    content.append(&pull_button);

    let check_button = gtk4::Button::new();
    check_button.set_label("Check");
    check_button.add_css_class("sm-outline");
    check_button.set_valign(gtk4::Align::Center);
    let check_accessible = format!("Check for updates to {}", package.name);
    check_button.set_tooltip_text(Some(&check_button_tooltip(is_npx, &package.name)));
    check_button.update_property(&[gtk4::accessible::Property::Label(&check_accessible)]);
    let check_id = package.id.clone();
    let check_sender = sender.clone();
    check_button.connect_clicked(move |_| {
        check_sender.emit(UpdatesMsg::CheckPackage(check_id.clone()));
    });
    content.append(&check_button);

    let edit_button = gtk4::Button::new();
    edit_button.set_label("Edit");
    edit_button.set_valign(gtk4::Align::Center);
    edit_button.add_css_class("sm-outline");
    let edit_accessible = format!("Edit package {}", package.name);
    edit_button.set_tooltip_text(Some(&edit_accessible));
    edit_button.update_property(&[gtk4::accessible::Property::Label(&edit_accessible)]);
    let edit_id = package.id.clone();
    let edit_sender = sender.clone();
    edit_button.connect_clicked(move |_| {
        edit_sender.emit(UpdatesMsg::EditPackage(edit_id.clone()));
    });
    content.append(&edit_button);

    let remove_button = gtk4::Button::new();
    remove_button.set_label("Remove");
    remove_button.set_valign(gtk4::Align::Center);
    remove_button.add_css_class("sm-soft-destructive");
    let accessible = format!("Remove package {}", package.name);
    remove_button.set_tooltip_text(Some(&accessible));
    remove_button.update_property(&[gtk4::accessible::Property::Label(&accessible)]);
    let package_id = package.id.clone();
    let button_sender = sender.clone();
    remove_button.connect_clicked(move |_| {
        button_sender.emit(UpdatesMsg::RemovePackage(package_id.clone()));
    });

    content.append(&remove_button);

    let row = gtk4::ListBoxRow::new();
    row.set_child(Some(&content));
    row.set_focusable(true);
    row.add_css_class("sm-card-row");
    if row_error.is_some() {
        row.add_css_class("sm-row-error");
    }
    row
}

fn fill_packages(
    list: &gtk4::ListBox,
    packages: &[PackageRow],
    row_errors: &std::collections::BTreeMap<String, String>,
    row_updates: &std::collections::BTreeMap<String, String>,
    sender: &relm4::Sender<UpdatesMsg>,
) {
    clear_list(list);
    for package in packages {
        list.append(&package_row_widget(
            package,
            row_errors.get(&package.id).map(String::as_str),
            row_updates.get(&package.id).map(String::as_str),
            sender,
        ));
    }
}

/// One catalog row: display name, description (wrapped, 2-line
/// ellipsize), author+tags caption, trailing Install/Installed.
fn catalog_row_widget(
    entry: &CatalogPackage,
    installed: bool,
    sender: &relm4::Sender<UpdatesMsg>,
) -> gtk4::ListBoxRow {
    let content = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
    content.set_margin_start(12);
    content.set_margin_end(12);
    content.set_margin_top(8);
    content.set_margin_bottom(8);

    let avatar = avatar_tile(entry.display_name, 36);
    content.append(&avatar);

    let text_box = gtk4::Box::new(gtk4::Orientation::Vertical, 2);
    text_box.set_hexpand(true);

    let name_label = gtk4::Label::new(None);
    name_label.set_text(entry.display_name);
    name_label.set_xalign(0.0);
    name_label.set_hexpand(true);
    name_label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    name_label.add_css_class("sm-skill-name");

    let description_label = gtk4::Label::new(None);
    // Pre-clamped text (see `clamp_description`) + wrap only — NO
    // ellipsize: at row width ellipsizing wins over wrapping and
    // cut the Agentic Awesome "~560 MB" warning mid-word in the
    // integrator's screenshot. Wrap alone shows the full
    // (pre-clamped) text on 1-2 lines.
    description_label.set_text(&clamp_description(
        entry.description,
        CATALOG_DESCRIPTION_MAX_CHARS,
    ));
    description_label.set_xalign(0.0);
    description_label.set_wrap(true);
    description_label.set_ellipsize(gtk4::pango::EllipsizeMode::None);

    let caption_label = gtk4::Label::new(None);
    caption_label.set_text(&format!("by {} · {}", entry.author, entry.tags.join(", ")));
    caption_label.set_xalign(0.0);
    caption_label.set_hexpand(true);
    caption_label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    caption_label.add_css_class("caption");
    caption_label.add_css_class("sm-page-subtitle");

    text_box.append(&name_label);
    text_box.append(&description_label);
    text_box.append(&caption_label);
    content.append(&text_box);

    if installed {
        let installed_label = gtk4::Label::new(Some("Installed"));
        installed_label.set_valign(gtk4::Align::Center);
        installed_label.add_css_class("caption");
        installed_label.add_css_class("sm-page-subtitle");
        installed_label.set_tooltip_text(Some("This package is already installed"));
        content.append(&installed_label);
    } else {
        let install_button =
            icon_button("Install", "folder-download-symbolic", &["suggested-action"]);
        let tooltip = format!("Install {} from {}", entry.display_name, entry.url);
        install_button.set_tooltip_text(Some(&tooltip));
        let accessible = format!("Install {}", entry.display_name);
        install_button.update_property(&[gtk4::accessible::Property::Label(&accessible)]);
        let url = entry.url.to_string();
        let display_name = entry.display_name.to_string();
        let button_sender = sender.clone();
        install_button.connect_clicked(move |_| {
            button_sender.emit(UpdatesMsg::InstallCatalog(
                url.clone(),
                display_name.clone(),
            ));
        });
        content.append(&install_button);
    }

    let row = gtk4::ListBoxRow::new();
    row.set_child(Some(&content));
    row.set_focusable(true);
    row.add_css_class("sm-card-row");
    row
}

fn fill_catalog(
    list: &gtk4::ListBox,
    entries: &[CatalogPackage],
    installed: &[PackageRow],
    sender: &relm4::Sender<UpdatesMsg>,
) {
    clear_list(list);
    for entry in entries {
        let is_installed = is_installed(entry.url, installed);
        list.append(&catalog_row_widget(entry, is_installed, sender));
    }
}

#[relm4::component(pub)]
impl SimpleComponent for Updates {
    type Init = UpdatesInit;
    type Input = UpdatesMsg;
    type Output = UpdatesOutput;

    // Root is a scrolling box with the StatusPage as header block:
    // as a bare StatusPage root, tall content (packages list) was
    // centered/clipped with no scroll region at short heights.
    view! {
        gtk::Box {
            set_orientation: gtk::Orientation::Vertical,
            set_focusable: true,

            gtk::ScrolledWindow {
                set_vexpand: true,
                set_hexpand: true,

                adw::Clamp {
                    set_maximum_size: 780,
                    set_tightening_threshold: 780,
                    set_hexpand: true,

                    #[wrap(Some)]
                    set_child = &gtk::Box {
                        set_orientation: gtk::Orientation::Vertical,
                        set_spacing: 14,
                        set_margin_top: 24,
                        set_margin_bottom: 32,
                        set_margin_start: 24,
                        set_margin_end: 24,

                        gtk::Box {
                            set_orientation: gtk::Orientation::Vertical,
                            set_spacing: 8,
                            set_halign: gtk::Align::Center,
                            set_margin_top: 8,

                            #[local_ref]
                            hero_badge -> gtk::Box {},

                            gtk::Label {
                                set_label: "SkillManager",
                                add_css_class: "title-1",
                            },

                            gtk::Label {
                                #[watch]
                                set_label: &model.version_text,
                                add_css_class: "sm-page-subtitle",
                            },
                        },

                        gtk::Box {
                            set_orientation: gtk::Orientation::Horizontal,
                            set_spacing: 10,
                            set_halign: gtk::Align::Center,
                            set_margin_top: 4,

                            #[local_ref]
                            check_button -> gtk::Button {},

                            gtk::Revealer {
                                set_transition_type: gtk::RevealerTransitionType::SlideUp,
                                set_transition_duration: 200,
                                #[watch]
                                set_reveal_child: model.update_tag.is_some(),

                                #[wrap(Some)]
                                set_child = &gtk::Button {
                                    #[watch]
                                    set_label: &model.download_text,
                                    add_css_class: "suggested-action",
                                    set_tooltip_text: Some("Download the installer (open it from Downloads to install)"),
                                    connect_clicked[sender] => move |_| {
                                        sender.input(UpdatesMsg::DownloadClicked);
                                    },
                                },
                            },
                        },

                        gtk::Revealer {
                            set_transition_type: gtk::RevealerTransitionType::SlideUp,
                            set_transition_duration: 200,
                            #[watch]
                            set_reveal_child: !model.status.is_empty(),

                            #[wrap(Some)]
                            set_child = &gtk::Label {
                                #[watch]
                                set_label: &model.status,
                                set_halign: gtk::Align::Center,
                                set_wrap: true,
                                set_selectable: true,
                                add_css_class: "sm-page-subtitle",
                            },
                        },

                        gtk::Separator {
                            set_margin_top: 6,
                        },

                        gtk::Box {
                            set_orientation: gtk::Orientation::Vertical,
                            set_spacing: 10,
                            set_margin_top: 4,

                            #[local_ref]
                            packages_heading -> gtk::Box {},

                            gtk::Box {
                                set_orientation: gtk::Orientation::Horizontal,
                                set_spacing: 8,

                                #[local_ref]
                                package_entry -> gtk::Entry {},

                                #[local_ref]
                                install_box -> gtk::Box {},
                            },

                            gtk::Box {
                                set_orientation: gtk::Orientation::Horizontal,
                                set_spacing: 8,

                                #[local_ref]
                                npx_entry -> gtk::Entry {},

                                #[local_ref]
                                npx_install_box -> gtk::Box {},
                            },

                            #[local_ref]
                            packages_box -> gtk::ListBox {},
                        },

                        gtk::Separator {
                            set_margin_top: 6,
                        },

                        gtk::Box {
                            set_orientation: gtk::Orientation::Horizontal,
                            set_spacing: 8,
                            set_margin_top: 4,

                            gtk::Label {
                                #[watch]
                                set_label: &model.package_count_text,
                                set_halign: gtk::Align::Start,
                                set_hexpand: true,
                                add_css_class: "caption",
                                add_css_class: "sm-page-subtitle",
                            },

                            #[local_ref]
                            catalog_heading -> gtk::Box {},

                            gtk::Label {
                                #[watch]
                                set_label: &model.catalog_count_text,
                                set_halign: gtk::Align::End,
                                set_hexpand: true,
                                add_css_class: "caption",
                                add_css_class: "sm-page-subtitle",
                            },
                        },

                        #[local_ref]
                        catalog_box -> gtk::ListBox {},
                    },
                },
            },
        },
    }

    fn init(
        init: Self::Init,
        _root: Self::Root,
        // Named `sender` (not `_sender`): the view! macro binds it.
        sender: ComponentSender<Self>,
    ) -> ComponentParts<Self> {
        let package_rows = init.packages.packages();

        // Hero badge: tinted rounded icon tile above the version.
        let hero_badge_widget = icon_badge("folder-download-symbolic", "sm-badge-success", 28);

        // Hero check button with leading refresh icon.
        let check_button_widget = icon_button(
            "Check for Updates",
            "view-refresh-symbolic",
            &["suggested-action"],
        );
        check_button_widget
            .set_tooltip_text(Some("Check whether a newer SkillManager release exists"));
        check_button_widget
            .update_property(&[gtk4::accessible::Property::Label("Check for Updates")]);
        {
            let check_sender = sender.input_sender().clone();
            check_button_widget.connect_clicked(move |_| {
                check_sender.emit(UpdatesMsg::CheckClicked);
            });
        }

        // Install row: URL entry + imperative Install button (reads
        // the entry directly, like Settings' task entry).
        let package_entry_widget = gtk4::Entry::new();
        package_entry_widget.set_placeholder_text(Some("Package git URL…"));
        package_entry_widget.set_hexpand(true);
        package_entry_widget.update_property(&[gtk4::accessible::Property::Label("Package URL")]);
        package_entry_widget.set_tooltip_text(Some("Git URL of a skill package repository"));

        let install_box_widget = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
        let install_button = icon_button(
            "Install from URL",
            "folder-download-symbolic",
            &["sm-outline"],
        );
        install_button.set_tooltip_text(Some("Clone and index the package at this URL"));
        install_button.update_property(&[gtk4::accessible::Property::Label("Install from URL")]);
        let entry_for_button = package_entry_widget.clone();
        let install_sender = sender.input_sender().clone();
        install_button.connect_clicked(move |_| {
            install_sender.emit(UpdatesMsg::InstallPackage(
                entry_for_button.text().to_string(),
            ));
        });
        install_box_widget.append(&install_button);

        // npx install row: freeform spec entry + imperative button.
        let npx_entry_widget = gtk4::Entry::new();
        npx_entry_widget.set_placeholder_text(Some("npx spec, e.g. vercel-labs/skills"));
        npx_entry_widget.set_hexpand(true);
        npx_entry_widget.update_property(&[gtk4::accessible::Property::Label("npx package spec")]);
        npx_entry_widget.set_tooltip_text(Some("Runs: npx skills add <spec> --all"));
        let npx_install_box_widget = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
        {
            let npx_button = gtk4::Button::new();
            npx_button.set_label("Install via npx");
            npx_button.add_css_class("sm-outline");
            npx_button.set_tooltip_text(Some("Install the npx skill package at this spec"));
            npx_button.update_property(&[gtk4::accessible::Property::Label("Install via npx")]);
            let npx_sender = sender.input_sender().clone();
            npx_button.connect_clicked(move |_| {
                npx_sender.emit(UpdatesMsg::InstallNpxClicked);
            });
            npx_install_box_widget.append(&npx_button);
        }

        // Section headings with leading symbolic icons.
        let packages_heading_widget =
            section_heading("package-x-generic-symbolic", "Skill Packages");
        packages_heading_widget.set_halign(gtk4::Align::Center);
        let catalog_heading_widget =
            section_heading("package-x-generic-symbolic", "Available packages");

        let packages_box_widget = gtk4::ListBox::new();
        packages_box_widget.set_selection_mode(gtk4::SelectionMode::None);
        packages_box_widget.add_css_class("sm-card-list");
        let row_errors = std::collections::BTreeMap::new();
        let row_updates = std::collections::BTreeMap::new();
        fill_packages(
            &packages_box_widget,
            &package_rows,
            &row_errors,
            &row_updates,
            sender.input_sender(),
        );

        let catalog_entries = catalog_display_order(&init.packages.catalog());
        let catalog_box_widget = gtk4::ListBox::new();
        catalog_box_widget.set_selection_mode(gtk4::SelectionMode::None);
        catalog_box_widget.add_css_class("sm-card-list");
        fill_catalog(
            &catalog_box_widget,
            &catalog_entries,
            &package_rows,
            sender.input_sender(),
        );

        let package_count_text = format!("{} installed", package_rows.len());
        let catalog_count_text = format!("{} in catalog", catalog_entries.len());
        let model = Updates {
            version_text: format!("Version {}", init.source.app_version()),
            status: String::new(),
            source: init.source,
            packages: init.packages,
            package_rows,
            packages_list: packages_box_widget.clone(),
            package_entry: package_entry_widget.clone(),
            npx_entry: npx_entry_widget.clone(),
            catalog_entries,
            catalog_list: catalog_box_widget.clone(),
            edit_window: None,
            edit_status: None,
            opener: init.opener,
            update_tag: None,
            download_text: "Download update".to_string(),
            row_errors,
            row_updates,
            package_count_text,
            catalog_count_text,
        };

        let package_entry = &package_entry_widget;
        let npx_entry = &npx_entry_widget;
        let npx_install_box = &npx_install_box_widget;
        let install_box = &install_box_widget;
        let packages_box = &packages_box_widget;
        let catalog_box = &catalog_box_widget;
        let hero_badge = &hero_badge_widget;
        let check_button = &check_button_widget;
        let packages_heading = &packages_heading_widget;
        let catalog_heading = &catalog_heading_widget;
        let widgets = view_output!();

        ComponentParts { model, widgets }
    }

    fn update(&mut self, msg: Self::Input, sender: ComponentSender<Self>) {
        match msg {
            UpdatesMsg::Refresh => {
                self.refresh_packages(sender.input_sender());
            }
            UpdatesMsg::CheckClicked => {
                let result = self.source.check_for_update();
                self.update_tag = result.clone().ok().flatten();
                self.download_text = match &self.update_tag {
                    Some(tag) => format!("Download {tag}"),
                    None => "Download update".to_string(),
                };
                self.status = update_check_status(&result);
            }
            UpdatesMsg::PullPackage(id) => {
                let name = self
                    .package_rows
                    .iter()
                    .find(|p| p.id == id)
                    .map(|p| p.name.clone())
                    .unwrap_or_else(|| "package".to_string());
                if let Some(note) = self
                    .package_rows
                    .iter()
                    .find(|p| p.id == id)
                    .and_then(|p| package_action_guard(&p.source_url, true))
                {
                    self.status = note.clone();
                    let _ = sender.output(UpdatesOutput::Toast(note));
                    return;
                }
                match self.packages.pull_package(&id) {
                    Ok(text) => {
                        self.status = text;
                        let error_cleared = self.row_errors.remove(&id).is_some();
                        let update_cleared = self.row_updates.remove(&id).is_some();
                        if error_cleared || update_cleared {
                            self.refresh_packages(sender.input_sender());
                        }
                        let _ = sender.output(UpdatesOutput::Toast(self.status.clone()));
                    }
                    Err(error) => {
                        // Show the failure on the row itself; the page
                        // status points there instead of duplicating it.
                        let detail = pull_row_error(&error);
                        self.row_errors.insert(id, detail.clone());
                        self.status = pull_row_summary(&name);
                        self.refresh_packages(sender.input_sender());
                        let _ = sender.output(UpdatesOutput::Toast(detail));
                    }
                }
            }
            UpdatesMsg::InstallNpxClicked => {
                let spec = self.npx_entry.text().to_string();
                match self.packages.install_npx(&spec) {
                    Ok(count) => {
                        self.npx_entry.set_text("");
                        self.status = format!("Installed via npx ({count} skills).");
                        self.refresh_packages(sender.input_sender());
                    }
                    Err(error) => self.status = action_error("Install failed", &error),
                }
                let _ = sender.output(UpdatesOutput::Toast(self.status.clone()));
            }
            UpdatesMsg::DownloadClicked => {
                // NOTE: download_update is synchronous (trait design);
                // a large asset stalls the UI thread for its duration
                // — accepted v1 limitation shared with other sources.
                let result = self.source.download_update();
                self.status = download_status(&result);
                if let Ok(name) = &result
                    && let Some(dir) = dirs::download_dir()
                {
                    let _ = self.opener.reveal(&dir.join(name));
                }
                let _ = sender.output(UpdatesOutput::Toast(self.status.clone()));
            }
            UpdatesMsg::InstallPackage(url) => {
                match self.packages.install(&url, None) {
                    Ok(count) => {
                        self.package_entry.set_text("");
                        self.status = format!("Installed {count} skills.");
                        self.refresh_packages(sender.input_sender());
                    }
                    Err(error) => self.status = action_error("Install failed", &error),
                }
                let _ = sender.output(UpdatesOutput::Toast(self.status.clone()));
            }
            UpdatesMsg::InstallCatalog(url, display_name) => {
                match self.packages.install(&url, Some(&display_name)) {
                    Ok(count) => {
                        self.status = format!("Installed {display_name} ({count} skills).");
                        self.refresh_packages(sender.input_sender());
                    }
                    Err(error) => self.status = action_error("Install failed", &error),
                }
                let _ = sender.output(UpdatesOutput::Toast(self.status.clone()));
            }
            UpdatesMsg::RemovePackage(id) => {
                let name = self
                    .package_rows
                    .iter()
                    .find(|p| p.id == id)
                    .map(|p| p.name.clone());
                match self.packages.remove(&id) {
                    Ok(()) => {
                        self.row_errors.remove(&id);
                        self.row_updates.remove(&id);
                        self.status = format!("Removed {}.", name.as_deref().unwrap_or("package"));
                        self.refresh_packages(sender.input_sender());
                    }
                    Err(error) => self.status = action_error("Remove failed", &error),
                }
                let _ = sender.output(UpdatesOutput::Toast(self.status.clone()));
            }
            UpdatesMsg::CheckPackage(id) => {
                if let Some(note) = self
                    .package_rows
                    .iter()
                    .find(|p| p.id == id)
                    .and_then(|p| package_action_guard(&p.source_url, false))
                {
                    self.status = note.clone();
                    let _ = sender.output(UpdatesOutput::Toast(note));
                    return;
                }
                match self.packages.check_update(&id) {
                    Ok(text) => {
                        let new_update = if text.starts_with("Update available") {
                            Some(text.clone())
                        } else {
                            None
                        };
                        let update_changed =
                            self.row_updates.get(&id).map(String::as_str) != new_update.as_deref();
                        match new_update {
                            Some(update) => {
                                self.row_updates.insert(id.clone(), update);
                            }
                            None => {
                                self.row_updates.remove(&id);
                            }
                        }
                        self.status = text;
                        let error_cleared = self.row_errors.remove(&id).is_some();
                        if update_changed || error_cleared {
                            self.refresh_packages(sender.input_sender());
                        }
                    }
                    Err(error) => self.status = action_error("Check failed", &error),
                }
                let _ = sender.output(UpdatesOutput::Toast(self.status.clone()));
            }
            UpdatesMsg::EditPackage(id) => {
                if let Some(package) = self.package_rows.iter().find(|p| p.id == id).cloned() {
                    self.open_package_edit(&package, &sender);
                }
            }
            UpdatesMsg::PackageEditSave(id, name, url) => {
                let set_dialog_error = |text: &str, label: &Option<gtk4::Label>| {
                    if let Some(label) = label {
                        label.set_text(text);
                        label.set_visible(true);
                    }
                };
                match validate_package_edit(&name, &url) {
                    Err(error) => set_dialog_error(&error, &self.edit_status),
                    Ok((name, url)) => match self.packages.update_package(&id, &name, &url) {
                        Ok(()) => {
                            self.row_errors.remove(&id);
                            self.row_updates.remove(&id);
                            self.status = format!("Updated package {name}.");
                            self.refresh_packages(sender.input_sender());
                            if let Some(window) = self.edit_window.take() {
                                window.close();
                            }
                            self.edit_status = None;
                            let _ = sender.output(UpdatesOutput::Toast(self.status.clone()));
                        }
                        Err(error) => set_dialog_error(&error, &self.edit_status),
                    },
                }
            }
            UpdatesMsg::PackageEditClosed => {
                self.edit_window.take();
                self.edit_status = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn update_check_status_covers_all_outcomes() {
        assert_eq!(
            update_check_status(&Ok(Some("v2.0.0".to_string()))),
            "Update available: v2.0.0"
        );
        assert_eq!(update_check_status(&Ok(None)), "You're up to date.");
        assert_eq!(
            update_check_status(&Err("offline".to_string())),
            "Check failed: offline"
        );
    }

    #[test]
    fn package_name_from_url_cases() {
        assert_eq!(
            package_name_from_url("https://github.com/org/my-pkg.git"),
            "my-pkg"
        );
        assert_eq!(
            package_name_from_url("https://github.com/org/my-pkg"),
            "my-pkg"
        );
        assert_eq!(
            package_name_from_url("https://github.com/org/my-pkg.git/"),
            "my-pkg"
        );
        assert_eq!(package_name_from_url("git@github.com:org/repo.git"), "repo");
        assert_eq!(
            package_name_from_url("  https://example.com/a.b-c  "),
            "a.b-c"
        );
        assert_eq!(package_name_from_url(""), "package");
        assert_eq!(package_name_from_url("https://example.com/.git"), "package");
    }

    #[test]
    fn clamp_description_cases() {
        // Short text passes through trimmed.
        assert_eq!(clamp_description("  hello  ", 180), "hello");
        // Exact boundary: no ellipsis appended.
        assert_eq!(clamp_description("12345", 5), "12345");
        // Over boundary: truncated at max_chars + ellipsis.
        let clamped = clamp_description("1234567890", 5);
        assert_eq!(clamped, "12345…");
        assert_eq!(clamped.chars().count(), 6);
        // Unicode/multibyte safe (chars, not bytes).
        let unicode = clamp_description(&"é".repeat(10), 4);
        assert_eq!(unicode, "éééé…");
        assert_eq!(unicode.chars().count(), 5);
        // Empty/whitespace-only stays empty.
        assert_eq!(clamp_description("", 180), "");
        assert_eq!(clamp_description("   ", 180), "");
    }

    #[test]
    fn catalog_agentic_description_clamp_keeps_size_warning() {
        // Regression guard for the startup panic fix: the real
        // Agentic Awesome entry, clamped at the row budget, must
        // still carry its ~560 MB size warning verbatim.
        let agentic = sm_domain::BUILTIN_CATALOG
            .iter()
            .find(|e| e.id == "agentic-awesome-skills")
            .unwrap();
        let clamped = clamp_description(agentic.description, CATALOG_DESCRIPTION_MAX_CHARS);
        assert!(clamped.contains("560"), "clamped was: {clamped}");
        // Every catalog description clamps to a non-empty string.
        for entry in sm_domain::BUILTIN_CATALOG {
            let clamped = clamp_description(entry.description, CATALOG_DESCRIPTION_MAX_CHARS);
            assert!(!clamped.is_empty(), "{} clamped to empty", entry.id);
            assert!(clamped.chars().count() <= CATALOG_DESCRIPTION_MAX_CHARS + 1);
        }
    }

    #[test]
    fn fake_packages_install_list_remove_roundtrip() {
        let mut source = FakePackagesSource::new();
        assert!(source.packages().is_empty());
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
        assert_eq!(packages[0].skill_count, 1);
        assert_eq!(packages[0].source_url, "https://example.invalid/my-pkg.git");

        let id = packages[0].id.clone();
        source.remove(&id).unwrap();
        assert!(source.packages().is_empty());
        assert!(source.remove(&id).is_err());
    }

    #[test]
    fn fake_catalog_is_the_builtin_seven() {
        let source = FakePackagesSource::new();
        let catalog = source.catalog();
        assert_eq!(catalog.len(), 7);
        assert_eq!(catalog, sm_domain::BUILTIN_CATALOG.to_vec());
    }

    #[test]
    fn fake_named_install_uses_preferred_name_not_basename() {
        let mut source = FakePackagesSource::new();
        source
            .install(
                "https://github.com/vercel-labs/skills.git",
                Some("Vercel Skills"),
            )
            .unwrap();
        source
            .install(
                "https://github.com/anthropics/skills.git",
                Some("Anthropic Skills"),
            )
            .unwrap();
        let packages = source.packages();
        assert_eq!(packages.len(), 2);
        let mut names: Vec<&str> = packages.iter().map(|p| p.name.as_str()).collect();
        names.sort_unstable();
        assert_eq!(names, ["Anthropic Skills", "Vercel Skills"]);
        // Basename-derived freeform install still derives the name.
        source
            .install("https://example.invalid/other-pkg.git", None)
            .unwrap();
        assert_eq!(source.packages()[2].name, "other-pkg");
    }

    #[test]
    fn validate_package_edit_trims_and_rejects_empty() {
        assert_eq!(
            validate_package_edit("  My Pkg ", " https://x/y.git ").unwrap(),
            ("My Pkg".to_string(), "https://x/y.git".to_string())
        );
        assert!(validate_package_edit("", "https://x").is_err());
        assert!(validate_package_edit("  ", "https://x").is_err());
        assert!(validate_package_edit("name", "").is_err());
        assert!(validate_package_edit("name", "  ").is_err());
    }

    #[test]
    fn package_update_status_formats_all_outcomes() {
        use sm_core::packages::UpdateCheck;
        let moved = UpdateCheck {
            before: Some("abc1234".to_string()),
            after: Some("def5678".to_string()),
        };
        assert_eq!(
            package_update_status(&Ok(Some(moved)), Some("abc1234")),
            "Update available: abc1234 → def5678"
        );
        assert_eq!(
            package_update_status(&Ok(None), Some("abc1234")),
            "Up to date (abc1234)"
        );
        assert_eq!(package_update_status(&Ok(None), None), "Up to date.");
        assert_eq!(package_update_status(&Ok(None), Some("")), "Up to date.");
        // Errors shortened to first line / 160 chars.
        assert_eq!(
            package_update_status(&Err("boom\nsecond line".to_string()), None),
            "Check failed: boom"
        );
        let long = "e".repeat(300);
        let shortened = short_error(&long);
        assert!(shortened.ends_with('…'));
        assert_eq!(shortened.chars().count(), 161);
    }

    #[test]
    fn fake_packages_edit_and_check_roundtrip() {
        let mut source = FakePackagesSource::new();
        source
            .install("https://example.invalid/my-pkg.git", None)
            .unwrap();
        let id = source.packages()[0].id.clone();

        source
            .update_package(&id, "Renamed", "https://example.invalid/new.git")
            .unwrap();
        let packages = source.packages();
        assert_eq!(packages[0].name, "Renamed");
        assert_eq!(packages[0].source_url, "https://example.invalid/new.git");
        assert_eq!(
            packages[0].version.as_deref(),
            Some("0.0.0-demo"),
            "version preserved"
        );

        assert!(source.update_package(&id, " ", "https://x").is_err());
        assert!(source.update_package(&id, "x", " ").is_err());
        assert!(source.update_package("missing", "x", "https://x").is_err());
        assert_eq!(
            source.packages()[0].name,
            "Renamed",
            "failed edits keep values"
        );
        // Folder tracking follows the rename (sanitized display name).
        assert_eq!(source.folder_of(&id), Some("Renamed"));

        // Renaming onto another package's folder is refused.
        source
            .install("https://example.invalid/other.git", Some("Other Pkg"))
            .unwrap();
        let collision = source
            .update_package(&id, "Other Pkg", "https://x")
            .unwrap_err();
        assert!(collision.contains("folder already exists"), "{collision}");
        assert_eq!(
            source.packages()[0].name,
            "Renamed",
            "collision keeps old name"
        );
        assert_eq!(source.folder_of(&id), Some("Renamed"));

        assert_eq!(source.check_update(&id).unwrap(), "Up to date (0.0.0-demo)");
        source.set_check_result(&id, Ok("Update available: a → b".to_string()));
        assert_eq!(source.check_update(&id).unwrap(), "Update available: a → b");
        source.set_check_result(&id, Err("fetch failed".to_string()));
        assert_eq!(source.check_update(&id).unwrap_err(), "fetch failed");
        assert!(source.check_update("missing").is_err());
    }

    #[test]
    fn action_prefixed_failure_copy() {
        assert_eq!(
            pull_row_error("your local changes would be overwritten by merge"),
            "Pull failed: your local changes would be overwritten by merge"
        );
        assert_eq!(
            pull_row_error("first line\nsecond line"),
            "Pull failed: first line"
        );
        assert_eq!(
            pull_row_summary("anthropics/skills"),
            "Pull failed for anthropics/skills — details in the package row."
        );
        assert_eq!(
            action_error("Install failed", "package destination already exists: /x"),
            "Install failed: package destination already exists: /x"
        );
        assert_eq!(
            action_error("Remove failed", "permission denied (package folder)"),
            "Remove failed: permission denied (package folder)"
        );
    }

    #[test]
    fn download_status_and_fake_pull() {
        assert_eq!(
            download_status(&Ok("skill-manager_2.0.0_amd64.deb".to_string())),
            "Downloaded skill-manager_2.0.0_amd64.deb — open it from Downloads to install"
        );
        assert_eq!(
            download_status(&Err("update download not yet wired".to_string())),
            "Download failed: update download not yet wired"
        );

        let mut source = FakePackagesSource::new();
        source
            .install("https://example.invalid/my-pkg.git", None)
            .unwrap();
        let id = source.packages()[0].id.clone();
        assert_eq!(
            source.pull_package(&id).unwrap(),
            "Already up to date (0.0.0-demo)"
        );
        assert_eq!(source.pulls(), std::slice::from_ref(&id));
        source.set_pull_result(&id, Ok("Updated aaa1111 → bbb2222".to_string()));
        assert_eq!(
            source.pull_package(&id).unwrap(),
            "Updated aaa1111 → bbb2222"
        );
        assert!(source.pull_package("missing").is_err());
    }

    #[test]
    fn validate_npx_spec_matrix() {
        assert_eq!(
            validate_npx_spec("vercel-labs/skills").unwrap(),
            ("vercel-labs".to_string(), "skills".to_string())
        );
        assert_eq!(
            validate_npx_spec("  owner.name/my_repo-1 ").unwrap(),
            ("owner.name".to_string(), "my_repo-1".to_string())
        );
        for bad in [
            "",
            "   ",
            "noslash",
            "a/b/c",
            "/repo",
            "owner/",
            "a b/c",
            "owner/re po",
            "../evil",
            "owner/../x",
            "a..b/c",
            "own er/repo",
            "owner/repo!",
            "öwner/repo",
        ] {
            assert!(validate_npx_spec(bad).is_err(), "must reject: {bad:?}");
        }
        assert!(is_npx_package("npx:vercel-labs/skills"));
        assert!(!is_npx_package("https://github.com/x/y.git"));
        assert!(!is_npx_package(""));
    }

    #[test]
    fn pull_and_check_tooltips_explain_npx_disabled_state() {
        // Regression: the generic tooltip overwrote the npx
        // explanation, leaving a disabled button with a misleading
        // "action" tooltip.
        assert_eq!(
            pull_button_tooltip(true, "skills"),
            "npx packages have no git clone to pull"
        );
        assert_eq!(
            check_button_tooltip(true, "skills"),
            "npx packages have no git remote to check"
        );
        assert_eq!(
            pull_button_tooltip(false, "skills"),
            "Pull latest changes for skills"
        );
        assert_eq!(
            check_button_tooltip(false, "skills"),
            "Check for updates to skills"
        );
    }

    #[test]
    fn package_action_guard_short_circuits_npx_pull_and_check() {
        // Design (verified TLA+ backport, slice S7a): clicking Pull or
        // Check on an npx row shows the NpxNote instead of running the
        // git action; git rows are unaffected.
        assert_eq!(
            package_action_guard("npx:owner/repo", true).as_deref(),
            Some("npx packages have no git clone to pull or remote to check.")
        );
        assert_eq!(
            package_action_guard("npx:owner/repo", false).as_deref(),
            Some("npx packages have no git clone to pull or remote to check.")
        );
        assert_eq!(
            package_action_guard("https://github.com/x/y.git", true),
            None
        );
        assert_eq!(
            package_action_guard("https://github.com/x/y.git", false),
            None
        );
        assert_eq!(package_action_guard("", true), None);
    }

    #[test]
    fn fake_install_npx_records_and_registers() {
        let mut source = FakePackagesSource::new();
        assert_eq!(source.install_npx("vercel-labs/skills").unwrap(), 1);
        assert_eq!(source.npx_calls(), ["vercel-labs/skills".to_string()]);
        let packages = source.packages();
        assert_eq!(packages[0].name, "skills");
        assert_eq!(packages[0].source_url, "npx:vercel-labs/skills");
        assert_eq!(packages[0].version, None);
        let id = packages[0].id.clone();
        assert_eq!(source.folder_of(&id), Some("vercel-labs-skills"));

        // Already-installed guard by exact source_url.
        assert!(source.install_npx("vercel-labs/skills").is_err());
        // Invalid spec rejected before recording a call result row.
        assert!(source.install_npx("bad spec").is_err());
        assert_eq!(source.packages().len(), 1);

        // Scripted count + scripted error.
        source.set_npx_result(Ok(3));
        assert_eq!(source.install_npx("other/pkg").unwrap(), 3);
        source.set_npx_result(Err(
            "npx not found — install Node.js to use npx packages".to_string()
        ));
        assert_eq!(
            source.install_npx("third/pkg").unwrap_err(),
            "npx not found — install Node.js to use npx packages"
        );
    }

    fn catalog_entry(id: &'static str, featured: bool) -> CatalogPackage {
        CatalogPackage {
            id,
            display_name: id,
            description: "",
            author: "tester",
            tags: &[],
            url: "https://example.invalid/x.git",
            featured,
        }
    }

    #[test]
    fn catalog_display_order_is_featured_first_and_stable() {
        let catalog = vec![
            catalog_entry("a-plain", false),
            catalog_entry("b-featured", true),
            catalog_entry("c-plain", false),
            catalog_entry("d-featured", true),
            catalog_entry("e-plain", false),
        ];
        let ordered = catalog_display_order(&catalog);
        assert_eq!(
            ordered.iter().map(|e| e.id).collect::<Vec<_>>(),
            ["b-featured", "d-featured", "a-plain", "c-plain", "e-plain"]
        );
        assert!(catalog_display_order(&[]).is_empty());
        // Real catalog: the three featured entries lead, in order.
        let ordered = catalog_display_order(sm_domain::BUILTIN_CATALOG);
        assert_eq!(ordered.len(), 7);
        assert!(ordered[..3].iter().all(|e| e.featured));
        assert!(ordered[3..].iter().all(|e| !e.featured));
        assert_eq!(ordered[0].id, "vercel-skills");
        assert_eq!(ordered[1].id, "anthropic-skills");
        assert_eq!(ordered[2].id, "agentic-awesome-skills");
    }

    #[test]
    fn is_installed_matches_source_url_exactly() {
        let installed = vec![PackageRow {
            id: "pkg-1".to_string(),
            name: "Vercel Skills".to_string(),
            version: None,
            skill_count: 1,
            source_url: "https://github.com/vercel-labs/skills.git".to_string(),
        }];
        // Exact match (as stored verbatim at install time) hits.
        assert!(is_installed(
            "https://github.com/vercel-labs/skills.git",
            &installed
        ));
        // Without the .git suffix it does NOT match — documented
        // exact-match semantics (no normalization).
        assert!(!is_installed(
            "https://github.com/vercel-labs/skills",
            &installed
        ));
        // Case-sensitive.
        assert!(!is_installed(
            "https://github.com/Vercel-Labs/skills.git",
            &installed
        ));
        assert!(!is_installed(
            "https://github.com/vercel-labs/skills.git",
            &[]
        ));
    }
}
