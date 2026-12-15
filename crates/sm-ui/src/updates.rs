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
use sm_domain::CatalogPackage;

/// Just enough for the version line + release check.
pub trait UpdatesSource {
    fn app_version(&self) -> String;

    /// Check for a newer release: `Ok(Some(tag))` = update available,
    /// `Ok(None)` = up to date, `Err` = check failed (verbatim).
    fn check_for_update(&self) -> Result<Option<String>, String>;
}

/// Status-line text for a check result. Pure.
pub fn update_check_status(result: &Result<Option<String>, String>) -> String {
    match result {
        Ok(Some(tag)) => format!("Update available: {tag}"),
        Ok(None) => "You're up to date.".to_string(),
        Err(error) => error.clone(),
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
#[derive(Debug, Default)]
pub struct FakePackagesSource {
    packages: Vec<PackageRow>,
    next_id: usize,
}

impl FakePackagesSource {
    pub fn new() -> Self {
        Self::default()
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
        self.packages.push(PackageRow {
            id: format!("demo-package-{}", self.next_id),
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
                self.packages.remove(index);
                Ok(())
            }
            None => Err(format!("package not found: {id}")),
        }
    }
}

/// Initialisation payload: version + packages sources.
pub struct UpdatesInit {
    pub source: Box<dyn UpdatesSource>,
    pub packages: Box<dyn PackagesSource>,
}

#[derive(Debug)]
pub enum UpdatesMsg {
    CheckClicked,
    InstallPackage(String),
    /// Catalog install: (url, display_name).
    InstallCatalog(String, String),
    RemovePackage(String),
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
    /// Catalog entries in display order (featured first, stable).
    catalog_entries: Vec<CatalogPackage>,
    catalog_list: gtk4::ListBox,
}

impl Updates {
    fn refresh_packages(&mut self, sender: &relm4::Sender<UpdatesMsg>) {
        self.package_rows = self.packages.packages();
        fill_packages(&self.packages_list, &self.package_rows, sender);
        fill_catalog(
            &self.catalog_list,
            &self.catalog_entries,
            &self.package_rows,
            sender,
        );
    }
}

fn clear_list(list: &gtk4::ListBox) {
    while let Some(child) = list.first_child() {
        list.remove(&child);
    }
}

/// One package row: name + `version · N skills`, trailing Remove.
fn package_row_widget(
    package: &PackageRow,
    sender: &relm4::Sender<UpdatesMsg>,
) -> gtk4::ListBoxRow {
    let content = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    content.set_margin_start(12);
    content.set_margin_end(12);
    content.set_margin_top(6);
    content.set_margin_bottom(6);

    let text_box = gtk4::Box::new(gtk4::Orientation::Vertical, 2);
    text_box.set_hexpand(true);

    let name_label = gtk4::Label::new(None);
    name_label.set_text(&package.name);
    name_label.set_xalign(0.0);
    name_label.set_hexpand(true);
    name_label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    name_label.add_css_class("sm-skill-name");

    let detail_label = gtk4::Label::new(None);
    detail_label.set_text(&format!(
        "{} · {} skills",
        package.version.as_deref().unwrap_or("—"),
        package.skill_count
    ));
    detail_label.set_xalign(0.0);
    detail_label.set_hexpand(true);
    detail_label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    detail_label.add_css_class("caption");
    detail_label.add_css_class("sm-page-subtitle");

    text_box.append(&name_label);
    text_box.append(&detail_label);

    let remove_button = gtk4::Button::new();
    remove_button.set_label("Remove");
    remove_button.set_valign(gtk4::Align::Center);
    let accessible = format!("Remove package {}", package.name);
    remove_button.set_tooltip_text(Some(&accessible));
    remove_button.update_property(&[gtk4::accessible::Property::Label(&accessible)]);
    let package_id = package.id.clone();
    let button_sender = sender.clone();
    remove_button.connect_clicked(move |_| {
        button_sender.emit(UpdatesMsg::RemovePackage(package_id.clone()));
    });

    content.append(&text_box);
    content.append(&remove_button);

    let row = gtk4::ListBoxRow::new();
    row.set_child(Some(&content));
    row.set_focusable(true);
    row
}

fn fill_packages(
    list: &gtk4::ListBox,
    packages: &[PackageRow],
    sender: &relm4::Sender<UpdatesMsg>,
) {
    clear_list(list);
    for package in packages {
        list.append(&package_row_widget(package, sender));
    }
}

/// One catalog row: display name, description (wrapped, 2-line
/// ellipsize), author+tags caption, trailing Install/Installed.
fn catalog_row_widget(
    entry: &CatalogPackage,
    installed: bool,
    sender: &relm4::Sender<UpdatesMsg>,
) -> gtk4::ListBoxRow {
    let content = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    content.set_margin_start(12);
    content.set_margin_end(12);
    content.set_margin_top(6);
    content.set_margin_bottom(6);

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
        let install_button = gtk4::Button::new();
        install_button.set_label("Install");
        install_button.set_valign(gtk4::Align::Center);
        install_button.add_css_class("suggested-action");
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

                gtk::Box {
                    set_orientation: gtk::Orientation::Vertical,
                    set_spacing: 16,
                    set_margin_all: 24,

                    adw::StatusPage {
                        set_icon_name: Some("software-update-available-symbolic"),
                        set_title: "SkillManager",
                        #[watch]
                        set_description: Some(model.version_text.as_str()),
                        set_focusable: true,
                        add_css_class: "sm-status-icon",
                    },

                    gtk::Button {
                        set_label: "Check for Updates",
                        set_halign: gtk::Align::Center,
                        add_css_class: "suggested-action",
                        set_tooltip_text: Some("Check whether a newer SkillManager release exists"),
                        connect_clicked[sender] => move |_| {
                            sender.input(UpdatesMsg::CheckClicked);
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

                    gtk::Separator {},

                    gtk::Label {
                        set_label: "Skill Packages",
                        set_halign: gtk::Align::Center,
                        add_css_class: "title-3",
                    },

                    gtk::Box {
                        set_orientation: gtk::Orientation::Horizontal,
                        set_spacing: 8,
                        set_halign: gtk::Align::Center,

                        #[local_ref]
                        package_entry -> gtk::Entry {},
                        #[local_ref]
                        install_box -> gtk::Box {},
                    },

                    #[local_ref]
                    packages_box -> gtk::ListBox {},

                    gtk::Separator {},

                    gtk::Label {
                        set_label: "Available packages",
                        set_halign: gtk::Align::Center,
                        add_css_class: "title-3",
                    },

                    #[local_ref]
                    catalog_box -> gtk::ListBox {},
                },
            },
        }
    }

    fn init(
        init: Self::Init,
        _root: Self::Root,
        // Named `sender` (not `_sender`): the view! macro binds it.
        sender: ComponentSender<Self>,
    ) -> ComponentParts<Self> {
        let package_rows = init.packages.packages();

        // Install row: URL entry + imperative Install button (reads
        // the entry directly, like Settings' task entry).
        let package_entry_widget = gtk4::Entry::new();
        package_entry_widget.set_placeholder_text(Some("Package git URL…"));
        package_entry_widget.set_size_request(280, -1);
        package_entry_widget.update_property(&[gtk4::accessible::Property::Label("Package URL")]);
        package_entry_widget.set_tooltip_text(Some("Git URL of a skill package repository"));

        let install_box_widget = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
        let install_button = gtk4::Button::new();
        install_button.set_label("Install from URL");
        install_button.set_tooltip_text(Some("Clone and index the package at this URL"));
        let entry_for_button = package_entry_widget.clone();
        let install_sender = sender.input_sender().clone();
        install_button.connect_clicked(move |_| {
            install_sender.emit(UpdatesMsg::InstallPackage(
                entry_for_button.text().to_string(),
            ));
        });
        install_box_widget.append(&install_button);

        let packages_box_widget = gtk4::ListBox::new();
        packages_box_widget.set_selection_mode(gtk4::SelectionMode::None);
        fill_packages(&packages_box_widget, &package_rows, sender.input_sender());

        let catalog_entries = catalog_display_order(&init.packages.catalog());
        let catalog_box_widget = gtk4::ListBox::new();
        catalog_box_widget.set_selection_mode(gtk4::SelectionMode::None);
        fill_catalog(
            &catalog_box_widget,
            &catalog_entries,
            &package_rows,
            sender.input_sender(),
        );

        let model = Updates {
            version_text: format!("Version {}", init.source.app_version()),
            status: String::new(),
            source: init.source,
            packages: init.packages,
            package_rows,
            packages_list: packages_box_widget.clone(),
            package_entry: package_entry_widget.clone(),
            catalog_entries,
            catalog_list: catalog_box_widget.clone(),
        };

        let package_entry = &package_entry_widget;
        let install_box = &install_box_widget;
        let packages_box = &packages_box_widget;
        let catalog_box = &catalog_box_widget;
        let widgets = view_output!();

        ComponentParts { model, widgets }
    }

    fn update(&mut self, msg: Self::Input, sender: ComponentSender<Self>) {
        match msg {
            UpdatesMsg::CheckClicked => {
                self.status = update_check_status(&self.source.check_for_update());
            }
            UpdatesMsg::InstallPackage(url) => {
                match self.packages.install(&url, None) {
                    Ok(count) => {
                        self.package_entry.set_text("");
                        self.status = format!("Installed {count} skills.");
                        self.refresh_packages(sender.input_sender());
                    }
                    Err(error) => self.status = error,
                }
                let _ = sender.output(UpdatesOutput::Toast(self.status.clone()));
            }
            UpdatesMsg::InstallCatalog(url, display_name) => {
                match self.packages.install(&url, Some(&display_name)) {
                    Ok(count) => {
                        self.status = format!("Installed {display_name} ({count} skills).");
                        self.refresh_packages(sender.input_sender());
                    }
                    Err(error) => self.status = error,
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
                        self.status = format!("Removed {}.", name.as_deref().unwrap_or("package"));
                        self.refresh_packages(sender.input_sender());
                    }
                    Err(error) => self.status = error,
                }
                let _ = sender.output(UpdatesOutput::Toast(self.status.clone()));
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
        assert_eq!(update_check_status(&Err("offline".to_string())), "offline");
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
