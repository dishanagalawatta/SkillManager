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

/// Just enough for the version line: the running app's version string.
pub trait UpdatesSource {
    fn app_version(&self) -> String;
}

/// Status text shown when "Check for Updates" is clicked. Pure
/// helper so the copy is unit-testable and single-sourced.
pub fn updates_status_text() -> &'static str {
    "Update checks arrive with the packaging lane."
}

/// One installed skill package row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageRow {
    pub id: String,
    pub name: String,
    pub version: Option<String>,
    pub skill_count: usize,
}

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

    /// Install the package at `url`. Returns skills indexed count.
    fn install(&mut self, url: &str) -> Result<usize, String>;

    /// Remove a package row (installed files stay on disk — see the
    /// Store-backed impl's TODO).
    fn remove(&mut self, id: &str) -> Result<(), String>;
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

    fn install(&mut self, url: &str) -> Result<usize, String> {
        if url.trim().is_empty() {
            return Err("Package URL must not be empty.".to_string());
        }
        self.next_id += 1;
        self.packages.push(PackageRow {
            id: format!("demo-package-{}", self.next_id),
            name: package_name_from_url(url),
            version: Some("0.0.0-demo".to_string()),
            skill_count: 1,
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
    RemovePackage(String),
}

pub struct Updates {
    version_text: String,
    status: String,
    packages: Box<dyn PackagesSource>,
    package_rows: Vec<PackageRow>,
    packages_list: gtk4::ListBox,
    package_entry: gtk4::Entry,
}

impl Updates {
    fn refresh_packages(&mut self, sender: &relm4::Sender<UpdatesMsg>) {
        self.package_rows = self.packages.packages();
        fill_packages(&self.packages_list, &self.package_rows, sender);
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

#[relm4::component(pub)]
impl SimpleComponent for Updates {
    type Init = UpdatesInit;
    type Input = UpdatesMsg;
    type Output = ();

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
                    set_margin_all: 18,

                    adw::StatusPage {
                        set_icon_name: Some("software-update-available-symbolic"),
                        set_title: "SkillManager",
                        #[watch]
                        set_description: Some(model.version_text.as_str()),
                        set_focusable: true,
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

                    gtk::Label {
                        #[watch]
                        set_label: &model.status,
                        #[watch]
                        set_visible: !model.status.is_empty(),
                        set_halign: gtk::Align::Center,
                        set_wrap: true,
                        set_selectable: true,
                        add_css_class: "sm-page-subtitle",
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

        let model = Updates {
            version_text: format!("Version {}", init.source.app_version()),
            status: String::new(),
            packages: init.packages,
            package_rows,
            packages_list: packages_box_widget.clone(),
            package_entry: package_entry_widget.clone(),
        };

        let package_entry = &package_entry_widget;
        let install_box = &install_box_widget;
        let packages_box = &packages_box_widget;
        let widgets = view_output!();

        ComponentParts { model, widgets }
    }

    fn update(&mut self, msg: Self::Input, sender: ComponentSender<Self>) {
        match msg {
            UpdatesMsg::CheckClicked => {
                self.status = updates_status_text().to_string();
            }
            UpdatesMsg::InstallPackage(url) => match self.packages.install(&url) {
                Ok(count) => {
                    self.package_entry.set_text("");
                    self.status = format!("Installed {count} skills.");
                    self.refresh_packages(sender.input_sender());
                }
                Err(error) => self.status = error,
            },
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
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn updates_status_text_is_the_honest_placeholder() {
        assert_eq!(
            updates_status_text(),
            "Update checks arrive with the packaging lane."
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
    fn fake_packages_install_list_remove_roundtrip() {
        let mut source = FakePackagesSource::new();
        assert!(source.packages().is_empty());
        assert!(source.install("  ").is_err());

        assert_eq!(
            source
                .install("https://example.invalid/my-pkg.git")
                .unwrap(),
            1
        );
        let packages = source.packages();
        assert_eq!(packages.len(), 1);
        assert_eq!(packages[0].name, "my-pkg");
        assert_eq!(packages[0].skill_count, 1);

        let id = packages[0].id.clone();
        source.remove(&id).unwrap();
        assert!(source.packages().is_empty());
        assert!(source.remove(&id).is_err());
    }
}
