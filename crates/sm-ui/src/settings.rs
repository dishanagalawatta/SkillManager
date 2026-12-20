//! Settings page (lane 04d): Projects CRUD, keyboard-shortcut
//! guidance, and the compact Project Tasks section (spec F5/F9/F12).
//!
//! Sections, top to bottom (whole page scrolls; the status line is
//! pinned below the scroll area):
//! * **Projects** — rows with name/path and a labelled Remove button;
//!   "Add Project…" opens a folder picker (`GtkFileDialog`) and
//!   inserts the picked folder under its basename. Removal asks for
//!   confirmation first (destructive alert dialog).
//! * **Library** — compact-rows density switch for the Library list.
//! * **Keyboard Shortcuts** — portal-derived guidance text plus a
//!   "Copy command" button writing `skill-manager --activate snap`
//!   through the injected `ClipboardPort`.
//! * **Project Tasks** — project dropdown, checkable task rows
//!   (done titles get the `sm-done` strikethrough class), and an
//!   entry + Add button.
//!
//! All persistence goes through the injected sources; widget code
//! holds view state only (project/task caches mirror the sources and
//! are refreshed after every mutation).

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use gtk4::prelude::*;
use relm4::prelude::*;
use sm_domain::ClipboardPort;

use crate::library_model::CollectionRow;
use crate::settings_model::{
    ProjectRow, SNAP_COMMAND, SettingsSource, diagnostics_text, hotkey_guidance,
};
use crate::ui_kit::avatar_tile;

/// Transient feedback forwarded to the shell's toast overlay.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingsOutput {
    Toast(String),
    /// Compact-rows density changed: the shell forwards it to the
    /// Library list container.
    CompactRowsChanged(bool),
    /// Project roots changed (add/remove): the shell rebuilds its
    /// filesystem watcher with the new root set.
    ProjectsChanged(Vec<PathBuf>),
}
use crate::tasks_model::{TaskRow, TasksSource};

/// Initialisation payload: settings + tasks sources and the clipboard
/// (for the "Copy command" button), all injected by `crate::run`.
pub struct SettingsInit {
    pub source: Box<dyn SettingsSource>,
    pub tasks: Box<dyn TasksSource>,
    pub clipboard: Arc<dyn ClipboardPort>,
}

#[derive(Debug)]
pub enum SettingsMsg {
    RemoveProject(String),
    /// Confirmation dialog answered "Remove" for this project id.
    RemoveProjectConfirmed(String),
    RescanProject(String),
    OpenFolderPicker,
    ProjectFolderPicked(PathBuf),
    FolderPickFailed(String),
    CopySnapCommand,
    TasksProjectChanged(u32),
    TaskToggled(String),
    AddTask(String),
    CreateCollection(String),
    DeleteCollection(String),
    CollectionChanged(u32),
    AssignProjectIdxChanged(u32),
    AssignSelectedClicked,
    UnassignProject(String),
    /// Appearance dropdown changed (index 0/1/2 = system/light/dark).
    AppearanceSelected(u32),
    /// Appearance changed elsewhere (Ctrl+T cycle): sync dropdown.
    AppearanceChanged(String),
    CopyDiagnostics,
    /// Shortcuts editor: "Rebind" armed for this action key.
    ShortcutRebindClicked(String),
    /// Shortcuts editor: per-row reset to the default trigger.
    ShortcutResetClicked(String),
    /// Shortcuts editor: reset every action to its default.
    ShortcutResetAllClicked,
    /// Key capture produced a trigger for the armed action.
    ShortcutCaptured(String, String),
    /// Key capture cancelled (Esc).
    ShortcutCaptureCancelled,
    /// Accent dropdown changed (index into ACCENT_NAMES).
    AccentSelected(u32),
    /// Font "Apply" clicked (reads the entry).
    FontApplyClicked,
    /// Font "Reset" clicked.
    FontResetClicked,
    /// "Export report…" clicked (opens the save dialog).
    ExportReportClicked,
    /// Save dialog confirmed: (path, report text captured at click).
    ReportSaveRequested(PathBuf, String),
    /// Export save dialog itself failed (non-dismissal error or a
    /// path-less result): surfaced as status + toast.
    ReportExportFailed(String),
    /// Compact-rows toggle flipped.
    CompactRowsToggled(bool),
    /// "Add source…" clicked (folder picker).
    OpenSourcePicker,
    /// Source folder picked (path).
    SourceFolderPicked(PathBuf),
    /// One source row's Rescan clicked (path).
    RescanSource(String),
    /// One source row's Remove clicked (path).
    RemoveSource(String),
}

/// Convert a captured key event to a GTK trigger string
/// (`"<Control>f"`, `"<Alt>2"`, `"F5"`), or `None` when the key
/// cannot form a binding: modifier-only keys, Escape (the cancel
/// key — the caller handles it before calling), unknown keys, and
/// plain unmodified letters/digits (typing must keep working).
/// Pure apart from gdk keyval table lookups (which skip the
/// main-thread assert, so this is headless-testable).
pub fn trigger_string(
    keyval: gtk4::gdk::Key,
    modifiers: gtk4::gdk::ModifierType,
) -> Option<String> {
    use gtk4::gdk::{Key, ModifierType};
    if keyval == Key::Escape {
        return None;
    }
    if matches!(
        keyval,
        Key::Control_L
            | Key::Control_R
            | Key::Alt_L
            | Key::Alt_R
            | Key::Shift_L
            | Key::Shift_R
            | Key::Super_L
            | Key::Super_R
            | Key::Meta_L
            | Key::Meta_R
            | Key::Caps_Lock
            | Key::ISO_Left_Tab
    ) {
        return None;
    }
    let raw_name = keyval.name()?.to_string();
    let (name, shift_implied) = if raw_name.chars().count() == 1 {
        let c = raw_name.chars().next().unwrap();
        if c.is_ascii_uppercase() {
            (c.to_lowercase().to_string(), true)
        } else {
            (raw_name.clone(), false)
        }
    } else {
        (raw_name, false)
    };
    let control = modifiers.contains(ModifierType::CONTROL_MASK);
    let alt = modifiers.contains(ModifierType::ALT_MASK);
    let super_key = modifiers.contains(ModifierType::SUPER_MASK);
    let shift_held = modifiers.contains(ModifierType::SHIFT_MASK);
    let alphabetic = !name.is_empty() && name.chars().all(|c| c.is_ascii_alphabetic());
    let include_shift = (shift_held || shift_implied) && (alphabetic || name.chars().count() > 1);
    if !control && !alt && !super_key && !include_shift {
        // Plain letters/digits would hijack typing; specials (F5,
        // Return, …) are allowed bare.
        let plain_alphanumeric = name.chars().count() == 1
            && name
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphanumeric());
        if plain_alphanumeric {
            return None;
        }
    }
    let mut out = String::new();
    if control {
        out.push_str("<Control>");
    }
    if alt {
        out.push_str("<Alt>");
    }
    if super_key {
        out.push_str("<Super>");
    }
    if include_shift {
        out.push_str("<Shift>");
    }
    out.push_str(&name);
    Some(out)
}

pub struct Settings {
    source: Box<dyn SettingsSource>,
    tasks: Box<dyn TasksSource>,
    clipboard: Arc<dyn ClipboardPort>,
    status: String,
    hotkey_text: String,
    /// Settings projects cache (drives the Projects list).
    projects: Vec<ProjectRow>,
    /// Tasks dropdown cache (same underlying projects, own source).
    tasks_projects: Vec<ProjectRow>,
    selected_tasks_project: usize,
    tasks_rows: Vec<TaskRow>,
    projects_list: gtk4::ListBox,
    tasks_list: gtk4::ListBox,
    tasks_dropdown: gtk4::DropDown,
    task_entry: gtk4::Entry,
    collections: Vec<CollectionRow>,
    selected_collection: usize,
    assign_projects: Vec<ProjectRow>,
    assign_project_idx: usize,
    collections_list: gtk4::ListBox,
    members_list: gtk4::ListBox,
    collections_dropdown: gtk4::DropDown,
    assign_dropdown: gtk4::DropDown,
    collection_entry: gtk4::Entry,
    appearance_dropdown: gtk4::DropDown,
    accent_dropdown: gtk4::DropDown,
    font_entry: gtk4::Entry,
    shortcuts_list: gtk4::ListBox,
    sources_list: gtk4::ListBox,
    /// Armed rebind action (shared with the key-capture controller).
    capture_armed: Rc<RefCell<Option<String>>>,
    // Diagnostics group row values (computed at init).
    diag_schema: String,
    diag_projects: String,
    diag_skills: String,
    diag_packages: String,
    diag_tasks: String,
    diag_portal: String,
    diag_db: String,
    compact_rows: bool,
}

impl Settings {
    /// Current watch roots: project paths + skill-source paths
    /// (watcher rebuild payload).
    fn project_paths(&self) -> Vec<PathBuf> {
        self.projects
            .iter()
            .map(|p| PathBuf::from(&p.path))
            .chain(self.source.sources().into_iter().map(PathBuf::from))
            .collect()
    }

    fn refresh_sources(&mut self, sender: &relm4::Sender<SettingsMsg>) {
        fill_sources(&self.sources_list, &self.source.sources(), sender);
    }

    /// Confirmation alert for project removal: removal unindexes the
    /// project's skills, so a misclick must not do it silently. The
    /// "Remove" response re-emits as `RemoveProjectConfirmed`.
    fn confirm_remove_project(&self, id: &str, sender: &ComponentSender<Self>) {
        use relm4::adw::prelude::{AdwDialogExt, AlertDialogExt};
        let name = self
            .projects
            .iter()
            .find(|p| p.id == id)
            .map(|p| p.name.clone())
            .unwrap_or_else(|| "project".to_string());
        let dialog = relm4::adw::AlertDialog::new(
            Some("Remove project?"),
            Some(&format!(
                "“{name}” will be removed and its indexed skills will disappear from the Library."
            )),
        );
        dialog.add_response("cancel", "Cancel");
        dialog.add_response("remove", "Remove");
        dialog.set_response_appearance("remove", relm4::adw::ResponseAppearance::Destructive);
        dialog.set_default_response(Some("cancel"));
        dialog.set_close_response("cancel");
        {
            let id = id.to_string();
            let dialog_sender = sender.input_sender().clone();
            dialog.connect_response(None, move |_dialog, response| {
                if response == "remove" {
                    dialog_sender.emit(SettingsMsg::RemoveProjectConfirmed(id.clone()));
                }
            });
        }
        let parent = self
            .task_entry
            .root()
            .and_then(|root| root.downcast::<gtk4::Window>().ok());
        dialog.present(parent.as_ref());
    }

    fn emit_projects_changed(&self, sender: &ComponentSender<Self>) {
        let _ = sender.output(SettingsOutput::ProjectsChanged(self.project_paths()));
    }

    fn refresh_projects(&mut self, sender: &relm4::Sender<SettingsMsg>) {
        self.projects = self.source.projects();
        fill_projects(&self.projects_list, &self.projects, sender);
    }

    fn refresh_tasks_projects(&mut self, sender: &relm4::Sender<SettingsMsg>) {
        self.tasks_projects = self.tasks.projects();
        if self.selected_tasks_project >= self.tasks_projects.len() {
            self.selected_tasks_project = self.tasks_projects.len().saturating_sub(1);
        }
        fill_tasks_dropdown(
            &self.tasks_dropdown,
            &self.tasks_projects,
            self.selected_tasks_project,
        );
        self.refresh_tasks(sender);
    }

    fn refresh_tasks(&mut self, sender: &relm4::Sender<SettingsMsg>) {
        self.tasks_rows = match self.tasks_projects.get(self.selected_tasks_project) {
            Some(project) => self.tasks.tasks_for(&project.id),
            None => Vec::new(),
        };
        fill_tasks(&self.tasks_list, &self.tasks_rows, sender);
    }

    fn refresh_collections(&mut self, sender: &relm4::Sender<SettingsMsg>) {
        self.collections = self.source.collections();
        if self.selected_collection >= self.collections.len() {
            self.selected_collection = self.collections.len().saturating_sub(1);
        }
        self.assign_projects = self.source.projects();
        fill_collections(
            &self.collections_list,
            &self.collections,
            &*self.source,
            sender,
        );
        let collection_labels: Vec<String> =
            self.collections.iter().map(|c| c.name.clone()).collect();
        fill_dropdown(
            &self.collections_dropdown,
            &collection_labels,
            self.selected_collection,
        );
        let project_labels: Vec<String> = self
            .assign_projects
            .iter()
            .map(|p| p.name.clone())
            .collect();
        fill_dropdown(
            &self.assign_dropdown,
            &project_labels,
            self.assign_project_idx,
        );
        self.refresh_members(sender);
    }

    fn refresh_members(&mut self, sender: &relm4::Sender<SettingsMsg>) {
        let members = match self.collections.get(self.selected_collection) {
            Some(collection) => self.source.collection_projects(&collection.id),
            None => Vec::new(),
        };
        fill_members(&self.members_list, &members, sender);
    }

    /// Current shortcut rows: (action_key, label, stored trigger) —
    /// in-app and system-wide rows alike (see
    /// [`crate::settings_model::all_shortcut_rows`]).
    fn shortcut_rows_snapshot(&self) -> Vec<(String, String, String)> {
        crate::settings_model::all_shortcut_rows(&*self.source)
    }

    fn refresh_shortcuts(&mut self, sender: &relm4::Sender<SettingsMsg>) {
        let rows = self.shortcut_rows_snapshot();
        let armed = self.capture_armed.borrow().clone();
        fill_shortcuts(&self.shortcuts_list, &rows, armed.as_deref(), sender);
    }
}

/// (Re)build a dropdown's model from `labels`, selecting `selected`
/// (clamped).
fn fill_dropdown(dropdown: &gtk4::DropDown, labels: &[String], selected: usize) {
    let label_refs: Vec<&str> = labels.iter().map(|s| s.as_str()).collect();
    let string_list = gtk4::StringList::new(&label_refs);
    dropdown.set_model(Some(&string_list));
    if !labels.is_empty() {
        dropdown.set_selected(selected.min(labels.len() - 1) as u32);
    }
}

/// One collection row: name + member count, trailing Delete button.
fn collection_row_widget(
    collection: &CollectionRow,
    member_count: usize,
    sender: &relm4::Sender<SettingsMsg>,
) -> gtk4::ListBoxRow {
    let content = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
    content.set_margin_start(12);
    content.set_margin_end(12);
    content.set_margin_top(8);
    content.set_margin_bottom(8);

    let text_box = gtk4::Box::new(gtk4::Orientation::Vertical, 2);
    text_box.set_hexpand(true);
    let name_label = gtk4::Label::new(None);
    name_label.set_text(&collection.name);
    name_label.set_xalign(0.0);
    name_label.set_hexpand(true);
    name_label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    name_label.add_css_class("sm-skill-name");
    let count_label = gtk4::Label::new(None);
    let member_word = if member_count == 1 {
        "project"
    } else {
        "projects"
    };
    count_label.set_text(&format!("{member_count} {member_word}"));
    count_label.set_xalign(0.0);
    count_label.add_css_class("caption");
    count_label.add_css_class("sm-page-subtitle");
    text_box.append(&name_label);
    text_box.append(&count_label);
    content.append(&text_box);

    let delete_button = gtk4::Button::new();
    delete_button.set_label("Delete");
    delete_button.add_css_class("sm-link-destructive");
    delete_button.set_valign(gtk4::Align::Center);
    let accessible = format!("Delete collection {}", collection.name);
    delete_button.set_tooltip_text(Some(&accessible));
    delete_button.update_property(&[gtk4::accessible::Property::Label(&accessible)]);
    let collection_id = collection.id.clone();
    let button_sender = sender.clone();
    delete_button.connect_clicked(move |_| {
        button_sender.emit(SettingsMsg::DeleteCollection(collection_id.clone()));
    });
    content.append(&delete_button);

    let row = gtk4::ListBoxRow::new();
    row.set_child(Some(&content));
    row.set_focusable(true);
    row.add_css_class("sm-card-row");
    row
}

fn fill_collections(
    list: &gtk4::ListBox,
    collections: &[CollectionRow],
    source: &dyn SettingsSource,
    sender: &relm4::Sender<SettingsMsg>,
) {
    clear_list(list);
    for collection in collections {
        let count = source.collection_projects(&collection.id).len();
        list.append(&collection_row_widget(collection, count, sender));
    }
}

/// One collection-member row: project name + Remove button.
fn member_row_widget(
    project: &ProjectRow,
    sender: &relm4::Sender<SettingsMsg>,
) -> gtk4::ListBoxRow {
    let content = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    content.set_margin_start(4);
    content.set_margin_end(4);
    content.set_margin_top(4);
    content.set_margin_bottom(4);

    let name_label = gtk4::Label::new(None);
    name_label.set_text(&project.name);
    name_label.set_xalign(0.0);
    name_label.set_hexpand(true);
    name_label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    content.append(&name_label);

    let remove_button = gtk4::Button::new();
    remove_button.set_label("Remove");
    remove_button.add_css_class("sm-link-destructive");
    remove_button.set_valign(gtk4::Align::Center);
    let accessible = format!("Remove project {}", project.name);
    remove_button.set_tooltip_text(Some(&accessible));
    remove_button.update_property(&[gtk4::accessible::Property::Label(&accessible)]);
    let project_id = project.id.clone();
    let button_sender = sender.clone();
    remove_button.connect_clicked(move |_| {
        button_sender.emit(SettingsMsg::UnassignProject(project_id.clone()));
    });
    content.append(&remove_button);

    let row = gtk4::ListBoxRow::new();
    row.set_child(Some(&content));
    row.set_focusable(true);
    row
}

fn fill_members(list: &gtk4::ListBox, members: &[ProjectRow], sender: &relm4::Sender<SettingsMsg>) {
    clear_list(list);
    for member in members {
        list.append(&member_row_widget(member, sender));
    }
}

/// Is this file-chooser error just the user cancelling?
fn is_dismissed(error: &gtk4::glib::Error) -> bool {
    error.kind::<gtk4::DialogError>() == Some(gtk4::DialogError::Dismissed)
}

/// Status line when the export save dialog itself fails (non-dismissal
/// chooser errors must not vanish silently). Pure.
pub fn export_chooser_status(error: &str) -> String {
    format!("Could not open save dialog: {error}")
}

fn clear_list(list: &gtk4::ListBox) {
    while let Some(child) = list.first_child() {
        list.remove(&child);
    }
}

/// One Projects row: name + path, trailing labelled Rescan/Remove buttons.
fn project_row_widget(
    project: &ProjectRow,
    sender: &relm4::Sender<SettingsMsg>,
) -> gtk4::ListBoxRow {
    let content = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
    content.set_margin_start(12);
    content.set_margin_end(12);
    content.set_margin_top(8);
    content.set_margin_bottom(8);

    let avatar = avatar_tile(&project.name, 32);
    content.append(&avatar);

    let text_box = gtk4::Box::new(gtk4::Orientation::Vertical, 2);
    text_box.set_hexpand(true);

    let name_label = gtk4::Label::new(None);
    name_label.set_text(&project.name);
    name_label.set_xalign(0.0);
    name_label.set_hexpand(true);
    name_label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    name_label.add_css_class("sm-skill-name");

    let path_label = gtk4::Label::new(None);
    path_label.set_text(&project.path);
    path_label.set_xalign(0.0);
    path_label.set_hexpand(true);
    path_label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    path_label.add_css_class("sm-skill-detail");

    text_box.append(&name_label);
    text_box.append(&path_label);

    let rescan_button = gtk4::Button::new();
    rescan_button.set_label("Rescan");
    rescan_button.add_css_class("sm-outline");
    rescan_button.set_valign(gtk4::Align::Center);
    let rescan_accessible = format!("Rescan {}", project.name);
    rescan_button.set_tooltip_text(Some(&rescan_accessible));
    rescan_button.update_property(&[gtk4::accessible::Property::Label(&rescan_accessible)]);
    let rescan_id = project.id.clone();
    let rescan_sender = sender.clone();
    rescan_button.connect_clicked(move |_| {
        rescan_sender.emit(SettingsMsg::RescanProject(rescan_id.clone()));
    });

    let remove_button = gtk4::Button::new();
    remove_button.set_label("Remove");
    remove_button.add_css_class("sm-soft-destructive");
    remove_button.set_valign(gtk4::Align::Center);
    let accessible = format!("Remove project {}", project.name);
    remove_button.set_tooltip_text(Some(&accessible));
    remove_button.update_property(&[gtk4::accessible::Property::Label(&accessible)]);
    let project_id = project.id.clone();
    let button_sender = sender.clone();
    remove_button.connect_clicked(move |_| {
        button_sender.emit(SettingsMsg::RemoveProject(project_id.clone()));
    });

    content.append(&text_box);
    content.append(&rescan_button);
    content.append(&remove_button);

    let row = gtk4::ListBoxRow::new();
    row.set_child(Some(&content));
    row.set_focusable(true);
    row.add_css_class("sm-card-row");
    row
}

fn fill_projects(
    list: &gtk4::ListBox,
    projects: &[ProjectRow],
    sender: &relm4::Sender<SettingsMsg>,
) {
    clear_list(list);
    for project in projects {
        list.append(&project_row_widget(project, sender));
    }
}

/// One skill-source row: ellipsised path, trailing Rescan/Remove.
fn source_row_widget(path: &str, sender: &relm4::Sender<SettingsMsg>) -> gtk4::ListBoxRow {
    let content = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    content.set_margin_start(12);
    content.set_margin_end(12);
    content.set_margin_top(8);
    content.set_margin_bottom(8);

    let path_label = gtk4::Label::new(Some(path));
    path_label.set_xalign(0.0);
    path_label.set_hexpand(true);
    path_label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    path_label.add_css_class("sm-skill-detail");
    content.append(&path_label);

    let rescan_button = gtk4::Button::new();
    rescan_button.set_label("Rescan");
    rescan_button.add_css_class("sm-outline");
    rescan_button.set_valign(gtk4::Align::Center);
    let rescan_accessible = format!("Rescan source {path}");
    rescan_button.set_tooltip_text(Some(&rescan_accessible));
    rescan_button.update_property(&[gtk4::accessible::Property::Label(&rescan_accessible)]);
    let rescan_path = path.to_string();
    let rescan_sender = sender.clone();
    rescan_button.connect_clicked(move |_| {
        rescan_sender.emit(SettingsMsg::RescanSource(rescan_path.clone()));
    });
    content.append(&rescan_button);

    let remove_button = gtk4::Button::new();
    remove_button.set_label("Remove");
    remove_button.add_css_class("sm-soft-destructive");
    remove_button.set_valign(gtk4::Align::Center);
    let remove_accessible = format!("Remove source {path}");
    remove_button.set_tooltip_text(Some(&remove_accessible));
    remove_button.update_property(&[gtk4::accessible::Property::Label(&remove_accessible)]);
    let remove_path = path.to_string();
    let remove_sender = sender.clone();
    remove_button.connect_clicked(move |_| {
        remove_sender.emit(SettingsMsg::RemoveSource(remove_path.clone()));
    });
    content.append(&remove_button);

    let row = gtk4::ListBoxRow::new();
    row.set_child(Some(&content));
    row.set_focusable(true);
    row.add_css_class("sm-card-row");
    row
}

fn fill_sources(list: &gtk4::ListBox, sources: &[String], sender: &relm4::Sender<SettingsMsg>) {
    clear_list(list);
    if sources.is_empty() {
        let label = gtk4::Label::new(Some("No skill sources yet."));
        label.set_xalign(0.0);
        label.set_margin_start(12);
        label.set_margin_top(6);
        label.set_margin_bottom(6);
        label.add_css_class("sm-page-subtitle");
        let row = gtk4::ListBoxRow::new();
        row.set_child(Some(&label));
        list.append(&row);
        return;
    }
    for path in sources {
        list.append(&source_row_widget(path, sender));
    }
}

/// One task row: check button (accessible name = task title) + title
/// label (strikethrough class when done).
fn task_row_widget(task: &TaskRow, sender: &relm4::Sender<SettingsMsg>) -> gtk4::ListBoxRow {
    let content = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    content.set_margin_start(4);
    content.set_margin_end(4);
    content.set_margin_top(6);
    content.set_margin_bottom(6);

    let check = gtk4::CheckButton::new();
    // Set the initial state before connecting: no toggled echo on build.
    check.set_active(task.done);
    check.set_valign(gtk4::Align::Center);
    check.set_tooltip_text(Some("Toggle done"));
    let title_for_accessible = task.title.clone();
    check.update_property(&[gtk4::accessible::Property::Label(&title_for_accessible)]);
    let task_id = task.id.clone();
    let check_sender = sender.clone();
    check.connect_toggled(move |_| {
        check_sender.emit(SettingsMsg::TaskToggled(task_id.clone()));
    });

    let title_label = gtk4::Label::new(None);
    title_label.set_text(&task.title);
    title_label.set_xalign(0.0);
    title_label.set_hexpand(true);
    title_label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    if task.done {
        title_label.add_css_class("sm-done");
    }

    content.append(&check);
    content.append(&title_label);

    let row = gtk4::ListBoxRow::new();
    row.set_child(Some(&content));
    row.set_focusable(true);
    row
}

fn fill_tasks(list: &gtk4::ListBox, tasks: &[TaskRow], sender: &relm4::Sender<SettingsMsg>) {
    clear_list(list);
    for task in tasks {
        list.append(&task_row_widget(task, sender));
    }
}

/// (Re)build the tasks-project dropdown model from `projects`.
fn fill_tasks_dropdown(dropdown: &gtk4::DropDown, projects: &[ProjectRow], selected: usize) {
    let labels: Vec<String> = projects.iter().map(|p| p.name.clone()).collect();
    let label_refs: Vec<&str> = labels.iter().map(|s| s.as_str()).collect();
    let string_list = gtk4::StringList::new(&label_refs);
    dropdown.set_model(Some(&string_list));
    if !projects.is_empty() {
        let clamped = selected.min(projects.len() - 1);
        dropdown.set_selected(clamped as u32);
    }
}

/// One shortcuts-editor row: action label, current binding (or
/// "Press keys…" while armed), Rebind + Reset buttons.
fn shortcut_row_widget(
    action_key: &str,
    label: &str,
    trigger: &str,
    armed: bool,
    sender: &relm4::Sender<SettingsMsg>,
) -> gtk4::ListBoxRow {
    let content = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    content.set_margin_start(12);
    content.set_margin_end(12);
    content.set_margin_top(6);
    content.set_margin_bottom(6);

    let name_label = gtk4::Label::new(Some(label));
    name_label.set_xalign(0.0);
    name_label.set_hexpand(true);
    name_label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    name_label.add_css_class("sm-skill-name");
    content.append(&name_label);

    let binding_text = if armed {
        "Press keys… (Esc cancels)".to_string()
    } else {
        crate::settings_model::shortcut_label(trigger)
    };
    let binding_label = gtk4::Label::new(Some(binding_text.as_str()));
    binding_label.set_xalign(0.0);
    binding_label.add_css_class("sm-skill-detail");
    content.append(&binding_label);

    let rebind_button = gtk4::Button::new();
    rebind_button.set_label(if armed { "Press keys…" } else { "Rebind" });
    rebind_button.add_css_class("sm-outline");
    rebind_button.set_valign(gtk4::Align::Center);
    if armed {
        rebind_button.add_css_class("suggested-action");
    }
    let rebind_accessible = format!("Rebind {label}");
    rebind_button.set_tooltip_text(Some(&rebind_accessible));
    rebind_button.update_property(&[gtk4::accessible::Property::Label(&rebind_accessible)]);
    let rebind_key = action_key.to_string();
    let rebind_sender = sender.clone();
    rebind_button.connect_clicked(move |_| {
        rebind_sender.emit(SettingsMsg::ShortcutRebindClicked(rebind_key.clone()));
    });
    content.append(&rebind_button);

    let reset_button = gtk4::Button::new();
    reset_button.set_label("Reset");
    reset_button.add_css_class("sm-outline");
    reset_button.set_valign(gtk4::Align::Center);
    let reset_accessible = format!("Reset {label} shortcut to default");
    reset_button.set_tooltip_text(Some(&reset_accessible));
    reset_button.update_property(&[gtk4::accessible::Property::Label(&reset_accessible)]);
    let reset_key = action_key.to_string();
    let reset_sender = sender.clone();
    reset_button.connect_clicked(move |_| {
        reset_sender.emit(SettingsMsg::ShortcutResetClicked(reset_key.clone()));
    });
    content.append(&reset_button);

    let row = gtk4::ListBoxRow::new();
    row.set_child(Some(&content));
    row.set_focusable(true);
    row
}

fn fill_shortcuts(
    list: &gtk4::ListBox,
    rows: &[(String, String, String)],
    armed: Option<&str>,
    sender: &relm4::Sender<SettingsMsg>,
) {
    clear_list(list);
    for (key, label, trigger) in rows {
        list.append(&shortcut_row_widget(
            key,
            label,
            trigger,
            armed == Some(key.as_str()),
            sender,
        ));
    }
}

#[relm4::component(pub)]
impl SimpleComponent for Settings {
    type Init = SettingsInit;
    type Input = SettingsMsg;
    type Output = SettingsOutput;

    view! {
        gtk::Box {
            set_orientation: gtk::Orientation::Vertical,
            set_spacing: 12,
            set_margin_start: 24,
            set_margin_end: 24,
            set_margin_top: 24,
            set_focusable: true,

            gtk::Label {
                set_label: "Settings",
                set_xalign: 0.0,
                add_css_class: "title-1",
            },

            gtk::ScrolledWindow {
                set_vexpand: true,
                set_hexpand: true,

                gtk::Box {
                    set_orientation: gtk::Orientation::Vertical,
                    set_spacing: 16,
                    set_margin_bottom: 24,

                    // --- Top row: Projects / Skill sources | Collections / Appearance / Library ---
                    gtk::Box {
                        set_orientation: gtk::Orientation::Horizontal,
                        set_spacing: 16,
                        set_homogeneous: true,

                        // Left column.
                        gtk::Box {
                            set_orientation: gtk::Orientation::Vertical,
                            set_spacing: 16,
                            set_hexpand: true,

                            // --- Projects card ---
                            gtk::Box {
                                add_css_class: "sm-card",
                                set_orientation: gtk::Orientation::Vertical,
                                set_spacing: 10,
                                set_valign: gtk::Align::Start,

                                gtk::Label {
                                    set_label: "Projects",
                                    set_xalign: 0.0,
                                    add_css_class: "sm-card-title",
                                },
                                gtk::Label {
                                    set_label: "Folders indexed automatically. Their skills appear in the Library store.",
                                    set_xalign: 0.0,
                                    set_wrap: true,
                                    add_css_class: "caption",
                                    add_css_class: "sm-page-subtitle",
                                },
                                #[local_ref]
                                projects_box -> gtk::ListBox {},
                                gtk::Box {
                                    set_orientation: gtk::Orientation::Horizontal,
                                    set_spacing: 10,

                                    #[local_ref]
                                    add_project_button -> gtk::Button {},
                                    gtk::Label {
                                        set_label: "Folders are indexed automatically.",
                                        set_valign: gtk::Align::Center,
                                        set_xalign: 0.0,
                                        set_wrap: true,
                                        add_css_class: "caption",
                                        add_css_class: "sm-page-subtitle",
                                    },
                                },
                            },

                            // --- Skill sources card ---
                            gtk::Box {
                                add_css_class: "sm-card",
                                set_orientation: gtk::Orientation::Vertical,
                                set_spacing: 10,
                                set_valign: gtk::Align::Start,

                                gtk::Label {
                                    set_label: "Skill sources",
                                    set_xalign: 0.0,
                                    add_css_class: "sm-card-title",
                                },
                                gtk::Label {
                                    set_label: "Folders scanned for skills without a project. Their skills appear in the Library store.",
                                    set_xalign: 0.0,
                                    set_wrap: true,
                                    add_css_class: "caption",
                                    add_css_class: "sm-page-subtitle",
                                },
                                #[local_ref]
                                sources_box -> gtk::ListBox {},
                                #[local_ref]
                                add_source_button -> gtk::Button {},
                            },
                        },

                        // Right column.
                        gtk::Box {
                            set_orientation: gtk::Orientation::Vertical,
                            set_spacing: 16,
                            set_hexpand: true,

                            // --- Collections card ---
                            gtk::Box {
                                add_css_class: "sm-card",
                                set_orientation: gtk::Orientation::Vertical,
                                set_spacing: 10,
                                set_valign: gtk::Align::Start,

                                gtk::Label {
                                    set_label: "Collections",
                                    set_xalign: 0.0,
                                    add_css_class: "sm-card-title",
                                },
                                #[local_ref]
                                collections_box -> gtk::ListBox {},
                                gtk::Box {
                                    set_orientation: gtk::Orientation::Horizontal,
                                    set_spacing: 8,

                                    #[local_ref]
                                    collection_entry -> gtk::Entry {},
                                    #[local_ref]
                                    create_collection_box -> gtk::Box {},
                                },
                                gtk::Box {
                                    set_orientation: gtk::Orientation::Horizontal,
                                    set_spacing: 8,

                                    #[local_ref]
                                    collections_dropdown -> gtk::DropDown {},
                                    #[local_ref]
                                    assign_project_dropdown -> gtk::DropDown {},
                                    gtk::Button {
                                        set_label: "Add project",
                                        add_css_class: "sm-outline",
                                        set_tooltip_text: Some("Add the chosen project to the chosen collection"),
                                        connect_clicked[sender] => move |_| {
                                            sender.input(SettingsMsg::AssignSelectedClicked);
                                        },
                                    },
                                },
                                gtk::Label {
                                    set_label: "Members",
                                    set_xalign: 0.0,
                                    add_css_class: "caption",
                                    add_css_class: "sm-metadata-label",
                                },
                                #[local_ref]
                                collection_members_box -> gtk::ListBox {},
                            },

                            // --- Appearance card ---
                            gtk::Box {
                                add_css_class: "sm-card",
                                set_orientation: gtk::Orientation::Vertical,
                                set_spacing: 10,
                                set_valign: gtk::Align::Start,

                                gtk::Label {
                                    set_label: "Appearance",
                                    set_xalign: 0.0,
                                    add_css_class: "sm-card-title",
                                },
                                gtk::Box {
                                    set_orientation: gtk::Orientation::Horizontal,
                                    set_spacing: 10,

                                    gtk::Label {
                                        set_label: "Appearance",
                                        set_size_request: (110, -1),
                                        set_xalign: 0.0,
                                        add_css_class: "sm-metadata-label",
                                    },
                                    #[local_ref]
                                    appearance_dropdown -> gtk::DropDown {},
                                },
                                gtk::Label {
                                    set_label: "System follows your GNOME light/dark appearance. Shortcut: Ctrl+T cycles.",
                                    set_xalign: 0.0,
                                    set_wrap: true,
                                    add_css_class: "caption",
                                    add_css_class: "sm-page-subtitle",
                                },
                                gtk::Box {
                                    set_orientation: gtk::Orientation::Horizontal,
                                    set_spacing: 10,

                                    gtk::Label {
                                        set_label: "Accent colour",
                                        set_size_request: (110, -1),
                                        set_xalign: 0.0,
                                        add_css_class: "sm-metadata-label",
                                    },
                                    #[local_ref]
                                    accent_dropdown -> gtk::DropDown {},
                                },
                                gtk::Box {
                                    set_orientation: gtk::Orientation::Horizontal,
                                    set_spacing: 10,

                                    gtk::Label {
                                        set_label: "Font",
                                        set_size_request: (110, -1),
                                        set_xalign: 0.0,
                                        add_css_class: "sm-metadata-label",
                                    },
                                    #[local_ref]
                                    font_entry -> gtk::Entry {},
                                    gtk::Button {
                                        set_label: "Apply font",
                                        add_css_class: "sm-outline",
                                        set_tooltip_text: Some("Apply the font family from the entry"),
                                        connect_clicked[sender] => move |_| {
                                            sender.input(SettingsMsg::FontApplyClicked);
                                        },
                                    },
                                    gtk::Button {
                                        set_label: "Reset font",
                                        add_css_class: "sm-link-destructive",
                                        set_tooltip_text: Some("Restore the system default font"),
                                        connect_clicked[sender] => move |_| {
                                            sender.input(SettingsMsg::FontResetClicked);
                                        },
                                    },
                                },
                            },

                            // --- Library card ---
                            gtk::Box {
                                add_css_class: "sm-card",
                                set_orientation: gtk::Orientation::Vertical,
                                set_spacing: 10,
                                set_valign: gtk::Align::Start,

                                gtk::Label {
                                    set_label: "Library",
                                    set_xalign: 0.0,
                                    add_css_class: "sm-card-title",
                                },
                                gtk::Box {
                                    set_orientation: gtk::Orientation::Horizontal,
                                    set_spacing: 10,

                                    gtk::Label {
                                        set_label: "Compact rows",
                                        set_valign: gtk::Align::Center,
                                        set_hexpand: true,
                                        set_xalign: 0.0,
                                    },
                                    gtk::Label {
                                        set_label: "Use tighter Library rows",
                                        set_valign: gtk::Align::Center,
                                        add_css_class: "caption",
                                        add_css_class: "sm-page-subtitle",
                                    },
                                    gtk::Switch {
                                        set_valign: gtk::Align::Center,
                                        set_tooltip_text: Some("Use tighter Library rows"),
                                        set_active: model.compact_rows,
                                        connect_active_notify[sender] => move |switch| {
                                            sender.input(SettingsMsg::CompactRowsToggled(switch.is_active()));
                                        },
                                        #[watch]
                                        set_active: model.compact_rows,
                                    },
                                },
                            },
                        },
                    },

                    // --- Keyboard Shortcuts card (full width) ---
                    gtk::Box {
                        add_css_class: "sm-card",
                        set_orientation: gtk::Orientation::Vertical,
                        set_spacing: 10,

                        gtk::Box {
                            set_orientation: gtk::Orientation::Horizontal,
                            set_spacing: 8,

                            gtk::Label {
                                set_label: "Keyboard Shortcuts",
                                set_xalign: 0.0,
                                set_hexpand: true,
                                add_css_class: "sm-card-title",
                            },
                            gtk::Button {
                                set_label: "Copy command",
                                add_css_class: "sm-link-button",
                                set_tooltip_text: Some("Copy the GNOME custom-shortcut command"),
                                connect_clicked[sender] => move |_| {
                                    sender.input(SettingsMsg::CopySnapCommand);
                                },
                            },
                        },
                        gtk::Label {
                            set_label: &model.hotkey_text,
                            set_xalign: 0.0,
                            set_wrap: true,
                            set_justify: gtk::Justification::Left,
                            add_css_class: "caption",
                            add_css_class: "sm-page-subtitle",
                        },
                        #[local_ref]
                        shortcuts_box -> gtk::ListBox {},
                        gtk::Box {
                            set_orientation: gtk::Orientation::Horizontal,
                            set_spacing: 8,

                            gtk::Button {
                                set_label: "Reset all shortcuts",
                                add_css_class: "sm-link-destructive",
                                set_tooltip_text: Some("Restore every shortcut to its default binding"),
                                connect_clicked[sender] => move |_| {
                                    sender.input(SettingsMsg::ShortcutResetAllClicked);
                                },
                            },
                            gtk::Label {
                                set_label: "Rebound keys take effect after restarting SkillManager.",
                                set_xalign: 0.0,
                                set_wrap: true,
                                add_css_class: "caption",
                                add_css_class: "sm-page-subtitle",
                            },
                        },
                    },

                    // --- Bottom row: Project Tasks | Diagnostics ---
                    gtk::Box {
                        set_orientation: gtk::Orientation::Horizontal,
                        set_spacing: 16,
                        set_homogeneous: true,

                        // --- Project Tasks card ---
                        gtk::Box {
                            add_css_class: "sm-card",
                            set_orientation: gtk::Orientation::Vertical,
                            set_spacing: 10,
                            set_valign: gtk::Align::Start,

                            gtk::Label {
                                set_label: "Project Tasks",
                                set_xalign: 0.0,
                                add_css_class: "sm-card-title",
                            },
                            #[local_ref]
                            tasks_dropdown -> gtk::DropDown {},
                            #[local_ref]
                            tasks_box -> gtk::ListBox {},
                            gtk::Box {
                                set_orientation: gtk::Orientation::Horizontal,
                                set_spacing: 8,

                                #[local_ref]
                                task_entry -> gtk::Entry {},
                                #[local_ref]
                                add_task_box -> gtk::Box {},
                            },
                        },

                        // --- Diagnostics card ---
                        gtk::Box {
                            add_css_class: "sm-card",
                            set_orientation: gtk::Orientation::Vertical,
                            set_spacing: 10,
                            set_valign: gtk::Align::Start,

                            gtk::Label {
                                set_label: "Diagnostics",
                                set_xalign: 0.0,
                                add_css_class: "sm-card-title",
                            },
                            gtk::Box {
                                set_orientation: gtk::Orientation::Vertical,
                                set_spacing: 4,

                                gtk::Box {
                                    set_orientation: gtk::Orientation::Horizontal,
                                    set_spacing: 8,
                                    gtk::Label {
                                        set_label: "Schema version",
                                        set_size_request: (150, -1),
                                        add_css_class: "sm-metadata-label",
                                    },
                                    gtk::Label {
                                        set_label: &model.diag_schema,
                                        set_xalign: 0.0,
                                    },
                                },
                                gtk::Box {
                                    set_orientation: gtk::Orientation::Horizontal,
                                    set_spacing: 8,
                                    gtk::Label {
                                        set_label: "Projects",
                                        set_size_request: (150, -1),
                                        add_css_class: "sm-metadata-label",
                                    },
                                    gtk::Label {
                                        set_label: &model.diag_projects,
                                        set_xalign: 0.0,
                                    },
                                },
                                gtk::Box {
                                    set_orientation: gtk::Orientation::Horizontal,
                                    set_spacing: 8,
                                    gtk::Label {
                                        set_label: "Skills",
                                        set_size_request: (150, -1),
                                        add_css_class: "sm-metadata-label",
                                    },
                                    gtk::Label {
                                        set_label: &model.diag_skills,
                                        set_xalign: 0.0,
                                    },
                                },
                                gtk::Box {
                                    set_orientation: gtk::Orientation::Horizontal,
                                    set_spacing: 8,
                                    gtk::Label {
                                        set_label: "Packages",
                                        set_size_request: (150, -1),
                                        add_css_class: "sm-metadata-label",
                                    },
                                    gtk::Label {
                                        set_label: &model.diag_packages,
                                        set_xalign: 0.0,
                                    },
                                },
                                gtk::Box {
                                    set_orientation: gtk::Orientation::Horizontal,
                                    set_spacing: 8,
                                    gtk::Label {
                                        set_label: "Tasks",
                                        set_size_request: (150, -1),
                                        add_css_class: "sm-metadata-label",
                                    },
                                    gtk::Label {
                                        set_label: &model.diag_tasks,
                                        set_xalign: 0.0,
                                    },
                                },
                                gtk::Box {
                                    set_orientation: gtk::Orientation::Horizontal,
                                    set_spacing: 8,
                                    gtk::Label {
                                        set_label: "Shortcuts portal",
                                        set_size_request: (150, -1),
                                        add_css_class: "sm-metadata-label",
                                    },
                                    gtk::Label {
                                        set_label: &model.diag_portal,
                                        set_xalign: 0.0,
                                    },
                                },
                                gtk::Box {
                                    set_orientation: gtk::Orientation::Horizontal,
                                    set_spacing: 8,
                                    gtk::Label {
                                        set_label: "Database",
                                        set_size_request: (150, -1),
                                        add_css_class: "sm-metadata-label",
                                    },
                                    gtk::Label {
                                        #[watch]
                                        set_label: &model.diag_db,
                                        set_xalign: 0.0,
                                        set_selectable: true,
                                        set_ellipsize: gtk::pango::EllipsizeMode::End,
                                    },
                                },
                            },
                            gtk::Box {
                                set_orientation: gtk::Orientation::Horizontal,
                                set_spacing: 8,

                                gtk::Button {
                                    set_label: "Copy diagnostics",
                                    add_css_class: "sm-outline",
                                    set_tooltip_text: Some("Copy a plain-text diagnostics summary"),
                                    connect_clicked[sender] => move |_| {
                                        sender.input(SettingsMsg::CopyDiagnostics);
                                    },
                                },
                                gtk::Button {
                                    set_label: "Export report…",
                                    add_css_class: "sm-outline",
                                    set_tooltip_text: Some("Save a diagnostics report bundle (includes the recent log)"),
                                    connect_clicked[sender] => move |_| {
                                        sender.input(SettingsMsg::ExportReportClicked);
                                    },
                                },
                            },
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
                    set_xalign: 0.0,
                    set_selectable: true,
                    set_ellipsize: gtk::pango::EllipsizeMode::End,
                    add_css_class: "sm-page-subtitle",
                },
            },
        }
    }

    fn init(
        init: Self::Init,
        root: Self::Root,
        sender: ComponentSender<Self>,
    ) -> ComponentParts<Self> {
        let projects = init.source.projects();
        let tasks_projects = init.tasks.projects();
        let hotkey_text = hotkey_guidance(init.source.global_shortcuts_portal_available());
        let tasks_rows = match tasks_projects.first() {
            Some(project) => init.tasks.tasks_for(&project.id),
            None => Vec::new(),
        };

        // Projects list (imperative rows; see `project_row_widget`).
        let projects_box_widget = gtk4::ListBox::new();
        projects_box_widget.set_selection_mode(gtk4::SelectionMode::None);
        projects_box_widget.add_css_class("sm-card-list");
        fill_projects(&projects_box_widget, &projects, sender.input_sender());

        // Skill-sources list (imperative rows; see `fill_sources`).
        let sources_box_widget = gtk4::ListBox::new();
        sources_box_widget.set_selection_mode(gtk4::SelectionMode::None);
        sources_box_widget.add_css_class("sm-card-list");
        fill_sources(
            &sources_box_widget,
            &init.source.sources(),
            sender.input_sender(),
        );

        // Tasks list.
        let tasks_box_widget = gtk4::ListBox::new();
        tasks_box_widget.set_selection_mode(gtk4::SelectionMode::None);
        tasks_box_widget.add_css_class("sm-card-list");
        fill_tasks(&tasks_box_widget, &tasks_rows, sender.input_sender());

        // Tasks-project dropdown.
        let labels: Vec<String> = tasks_projects.iter().map(|p| p.name.clone()).collect();
        let label_refs: Vec<&str> = labels.iter().map(|s| s.as_str()).collect();
        let string_list = gtk4::StringList::new(&label_refs);
        let tasks_dropdown_widget = gtk4::DropDown::builder()
            .model(&string_list)
            .selected(0)
            .build();
        let dropdown_sender = sender.input_sender().clone();
        tasks_dropdown_widget.connect_notify(Some("selected"), move |dropdown, _param| {
            dropdown_sender.emit(SettingsMsg::TasksProjectChanged(dropdown.selected()));
        });
        tasks_dropdown_widget.update_property(&[gtk4::accessible::Property::Label("Task project")]);
        tasks_dropdown_widget.set_tooltip_text(Some("Project whose tasks are shown"));

        // New-task entry + Add button (button reads the entry directly).
        let task_entry_widget = gtk4::Entry::new();
        task_entry_widget.set_placeholder_text(Some("New task title…"));
        task_entry_widget.set_hexpand(true);
        task_entry_widget.update_property(&[gtk4::accessible::Property::Label("New task title")]);
        task_entry_widget.set_tooltip_text(Some("Title for the new task"));

        let add_task_box_widget = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
        let add_button = gtk4::Button::new();
        add_button.set_label("Add Task");
        add_button.add_css_class("sm-outline");
        add_button.set_tooltip_text(Some("Add the titled task to the selected project"));
        let entry_for_button = task_entry_widget.clone();
        let add_sender = sender.input_sender().clone();
        add_button.connect_clicked(move |_| {
            add_sender.emit(SettingsMsg::AddTask(entry_for_button.text().to_string()));
        });
        add_task_box_widget.append(&add_button);

        // Collections section widgets.
        let collections = init.source.collections();
        let assign_projects = init.source.projects();
        let collections_list_widget = gtk4::ListBox::new();
        collections_list_widget.set_selection_mode(gtk4::SelectionMode::None);
        collections_list_widget.add_css_class("sm-card-list");
        fill_collections(
            &collections_list_widget,
            &collections,
            &*init.source,
            sender.input_sender(),
        );

        let collections_dropdown_widget = {
            let labels: Vec<String> = collections.iter().map(|c| c.name.clone()).collect();
            let label_refs: Vec<&str> = labels.iter().map(|s| s.as_str()).collect();
            let string_list = gtk4::StringList::new(&label_refs);
            let dropdown = gtk4::DropDown::builder()
                .model(&string_list)
                .selected(0)
                .build();
            let dropdown_sender = sender.input_sender().clone();
            dropdown.connect_notify(Some("selected"), move |dropdown, _param| {
                dropdown_sender.emit(SettingsMsg::CollectionChanged(dropdown.selected()));
            });
            dropdown.update_property(&[gtk4::accessible::Property::Label("Collection")]);
            dropdown.set_tooltip_text(Some("Collection to edit"));
            dropdown
        };
        let assign_dropdown_widget = {
            let labels: Vec<String> = assign_projects.iter().map(|p| p.name.clone()).collect();
            let label_refs: Vec<&str> = labels.iter().map(|s| s.as_str()).collect();
            let string_list = gtk4::StringList::new(&label_refs);
            let dropdown = gtk4::DropDown::builder()
                .model(&string_list)
                .selected(0)
                .build();
            let dropdown_sender = sender.input_sender().clone();
            dropdown.connect_notify(Some("selected"), move |dropdown, _param| {
                dropdown_sender.emit(SettingsMsg::AssignProjectIdxChanged(dropdown.selected()));
            });
            dropdown.update_property(&[gtk4::accessible::Property::Label("Project to add")]);
            dropdown.set_tooltip_text(Some("Project to add to the collection"));
            dropdown
        };

        let collection_entry_widget = gtk4::Entry::new();
        collection_entry_widget.set_placeholder_text(Some("New collection name…"));
        collection_entry_widget.set_hexpand(true);
        collection_entry_widget
            .update_property(&[gtk4::accessible::Property::Label("New collection name")]);
        let create_collection_box_widget = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
        {
            let create_button = gtk4::Button::new();
            create_button.set_label("Create collection");
            create_button.add_css_class("suggested-action");
            create_button.set_tooltip_text(Some("Create a collection with this name"));
            let entry_for_button = collection_entry_widget.clone();
            let create_sender = sender.input_sender().clone();
            create_button.connect_clicked(move |_| {
                create_sender.emit(SettingsMsg::CreateCollection(
                    entry_for_button.text().to_string(),
                ));
            });
            create_collection_box_widget.append(&create_button);
        }

        let members_list_widget = gtk4::ListBox::new();
        members_list_widget.set_selection_mode(gtk4::SelectionMode::None);
        members_list_widget.add_css_class("sm-card-list");
        {
            let members = match collections.first() {
                Some(collection) => init.source.collection_projects(&collection.id),
                None => Vec::new(),
            };
            fill_members(&members_list_widget, &members, sender.input_sender());
        }

        // Appearance dropdown (0=system, 1=light, 2=dark).
        let appearance_dropdown_widget = {
            let string_list = gtk4::StringList::new(&["System", "Light", "Dark"]);
            let initial_index = match init.source.appearance().as_str() {
                "light" => 1,
                "dark" => 2,
                _ => 0,
            };
            let dropdown = gtk4::DropDown::builder()
                .model(&string_list)
                .selected(initial_index)
                .build();
            let dropdown_sender = sender.input_sender().clone();
            dropdown.connect_notify(Some("selected"), move |dropdown, _param| {
                dropdown_sender.emit(SettingsMsg::AppearanceSelected(dropdown.selected()));
            });
            dropdown.update_property(&[gtk4::accessible::Property::Label("Appearance")]);
            dropdown.set_tooltip_text(Some("Light, dark, or follow the system"));
            dropdown
        };

        // Accent dropdown (index into ACCENT_NAMES).
        let accent_dropdown_widget = {
            let labels: Vec<String> = crate::settings_model::ACCENT_NAMES
                .iter()
                .map(|name| {
                    let mut chars = name.chars();
                    match chars.next() {
                        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                        None => String::new(),
                    }
                })
                .collect();
            let label_refs: Vec<&str> = labels.iter().map(|s| s.as_str()).collect();
            let string_list = gtk4::StringList::new(&label_refs);
            let dropdown = gtk4::DropDown::builder()
                .model(&string_list)
                .selected(crate::settings_model::accent_index(&init.source.accent()))
                .build();
            let dropdown_sender = sender.input_sender().clone();
            dropdown.connect_notify(Some("selected"), move |dropdown, _param| {
                dropdown_sender.emit(SettingsMsg::AccentSelected(dropdown.selected()));
            });
            dropdown.update_property(&[gtk4::accessible::Property::Label("Accent colour")]);
            dropdown.set_tooltip_text(Some("Accent colour for highlights and buttons"));
            dropdown
        };

        // Font family entry (empty = system default).
        let font_entry_widget = gtk4::Entry::new();
        font_entry_widget.set_placeholder_text(Some("System default"));
        font_entry_widget.set_text(&init.source.font_family());
        font_entry_widget.set_hexpand(true);
        font_entry_widget.update_property(&[gtk4::accessible::Property::Label("Font family")]);
        font_entry_widget.set_tooltip_text(Some("Font family name, e.g. Ubuntu Sans or Monospace"));

        // Shortcuts editor list.
        let capture_armed: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
        let shortcuts_box_widget = gtk4::ListBox::new();
        shortcuts_box_widget.set_selection_mode(gtk4::SelectionMode::None);
        shortcuts_box_widget.add_css_class("sm-card-list");
        {
            let rows = crate::settings_model::all_shortcut_rows(&*init.source);
            fill_shortcuts(&shortcuts_box_widget, &rows, None, sender.input_sender());
        }

        let diagnostics_info = init.source.diagnostics();

        let add_project_button_widget =
            crate::ui_kit::icon_button("Add Project…", "list-add-symbolic", &["sm-outline"]);
        add_project_button_widget.set_halign(gtk4::Align::Start);
        add_project_button_widget.set_tooltip_text(Some("Choose a project folder to add"));
        {
            let add_sender = sender.input_sender().clone();
            add_project_button_widget.connect_clicked(move |_| {
                add_sender.emit(SettingsMsg::OpenFolderPicker);
            });
        }
        let add_source_button_widget =
            crate::ui_kit::icon_button("Add source…", "list-add-symbolic", &["sm-outline"]);
        add_source_button_widget.set_halign(gtk4::Align::Start);
        add_source_button_widget.set_tooltip_text(Some("Choose a folder to scan for skills"));
        {
            let add_sender = sender.input_sender().clone();
            add_source_button_widget.connect_clicked(move |_| {
                add_sender.emit(SettingsMsg::OpenSourcePicker);
            });
        }

        let initial_compact_rows = init.source.compact_rows();

        let model = Settings {
            source: init.source,
            tasks: init.tasks,
            clipboard: init.clipboard,
            status: String::new(),
            hotkey_text,
            projects,
            tasks_projects,
            selected_tasks_project: 0,
            tasks_rows,
            projects_list: projects_box_widget.clone(),
            sources_list: sources_box_widget.clone(),
            tasks_list: tasks_box_widget.clone(),
            tasks_dropdown: tasks_dropdown_widget.clone(),
            task_entry: task_entry_widget.clone(),
            collections,
            selected_collection: 0,
            assign_projects,
            assign_project_idx: 0,
            collections_list: collections_list_widget.clone(),
            members_list: members_list_widget.clone(),
            collections_dropdown: collections_dropdown_widget.clone(),
            assign_dropdown: assign_dropdown_widget.clone(),
            collection_entry: collection_entry_widget.clone(),
            appearance_dropdown: appearance_dropdown_widget.clone(),
            accent_dropdown: accent_dropdown_widget.clone(),
            font_entry: font_entry_widget.clone(),
            shortcuts_list: shortcuts_box_widget.clone(),
            capture_armed: Rc::clone(&capture_armed),
            diag_schema: diagnostics_info.schema_version.to_string(),
            diag_projects: diagnostics_info.projects.to_string(),
            diag_skills: diagnostics_info.skills.to_string(),
            diag_packages: diagnostics_info.packages.to_string(),
            diag_tasks: diagnostics_info.tasks.to_string(),
            diag_portal: if diagnostics_info.portal_available {
                "available".to_string()
            } else {
                "unavailable".to_string()
            },
            diag_db: diagnostics_info.db_path.clone(),
            compact_rows: initial_compact_rows,
        };

        let projects_box = &projects_box_widget;
        let add_project_button = &add_project_button_widget;
        let sources_box = &sources_box_widget;
        let add_source_button = &add_source_button_widget;
        let tasks_box = &tasks_box_widget;
        let tasks_dropdown = &tasks_dropdown_widget;
        let task_entry = &task_entry_widget;
        let add_task_box = &add_task_box_widget;
        let collections_box = &collections_list_widget;
        let collection_entry = &collection_entry_widget;
        let create_collection_box = &create_collection_box_widget;
        let collections_dropdown = &collections_dropdown_widget;
        let assign_project_dropdown = &assign_dropdown_widget;
        let collection_members_box = &members_list_widget;
        let appearance_dropdown = &appearance_dropdown_widget;
        let accent_dropdown = &accent_dropdown_widget;
        let font_entry = &font_entry_widget;
        let shortcuts_box = &shortcuts_box_widget;
        let widgets = view_output!();

        // Shortcut capture: key events anywhere on this page are
        // offered to the armed action first (Capture phase). Escape
        // cancels; modifier-only/unknown keys are ignored (capture
        // stays armed); a mappable combo is emitted for the model
        // to persist. The armed state is shared with the model.
        {
            let armed = Rc::clone(&capture_armed);
            let capture_sender = sender.input_sender().clone();
            let controller = gtk4::EventControllerKey::new();
            controller.set_propagation_phase(gtk4::PropagationPhase::Capture);
            controller.connect_key_pressed(move |_controller, keyval, _keycode, modifiers| {
                let Some(action) = armed.borrow().clone() else {
                    return gtk4::glib::Propagation::Proceed;
                };
                if keyval == gtk4::gdk::Key::Escape {
                    capture_sender.emit(SettingsMsg::ShortcutCaptureCancelled);
                    return gtk4::glib::Propagation::Stop;
                }
                match trigger_string(keyval, modifiers) {
                    Some(trigger) => {
                        capture_sender.emit(SettingsMsg::ShortcutCaptured(action, trigger));
                        gtk4::glib::Propagation::Stop
                    }
                    None => gtk4::glib::Propagation::Proceed,
                }
            });
            root.add_controller(controller);
        }

        ComponentParts { model, widgets }
    }

    fn update(&mut self, msg: Self::Input, sender: ComponentSender<Self>) {
        match msg {
            SettingsMsg::RescanProject(id) => {
                let name = self
                    .projects
                    .iter()
                    .find(|p| p.id == id)
                    .map(|p| p.name.clone());
                self.status = match self.source.rescan_project(&id) {
                    Ok(indexed) => {
                        format!(
                            "Indexed {indexed} skills for {}.",
                            name.as_deref().unwrap_or("project")
                        )
                    }
                    Err(error) => error,
                };
                let _ = sender.output(SettingsOutput::Toast(self.status.clone()));
            }
            SettingsMsg::RemoveProject(id) => {
                self.confirm_remove_project(&id, &sender);
            }
            SettingsMsg::RemoveProjectConfirmed(id) => {
                let name = self
                    .projects
                    .iter()
                    .find(|p| p.id == id)
                    .map(|p| p.name.clone());
                match self.source.remove_project(&id) {
                    Ok(()) => {
                        self.status = format!("Removed {}.", name.as_deref().unwrap_or("project"));
                        self.refresh_projects(sender.input_sender());
                        self.refresh_tasks_projects(sender.input_sender());
                        self.refresh_collections(sender.input_sender());
                        self.emit_projects_changed(&sender);
                    }
                    Err(error) => self.status = error,
                }
                let _ = sender.output(SettingsOutput::Toast(self.status.clone()));
            }
            SettingsMsg::OpenFolderPicker => {
                // Parent from the entry's live hierarchy (by click time
                // the page is inside the window).
                let parent = self
                    .task_entry
                    .root()
                    .and_then(|root| root.downcast::<gtk4::Window>().ok());
                let dialog = gtk4::FileDialog::new();
                dialog.set_title("Choose project folder");
                let cancellable = gtk4::gio::Cancellable::new();
                let picker_sender = sender.input_sender().clone();
                dialog.select_folder(
                    parent.as_ref(),
                    Some(&cancellable),
                    move |result| match result {
                        Ok(file) => match file.path() {
                            Some(path) => {
                                picker_sender.emit(SettingsMsg::ProjectFolderPicked(path));
                            }
                            None => picker_sender.emit(SettingsMsg::FolderPickFailed(
                                "selected item is not a folder".to_string(),
                            )),
                        },
                        Err(error) if is_dismissed(&error) => {}
                        Err(error) => picker_sender.emit(SettingsMsg::FolderPickFailed(format!(
                            "Could not open folder chooser: {error}"
                        ))),
                    },
                );
            }
            SettingsMsg::ProjectFolderPicked(path) => {
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "project".to_string());
                match self.source.add_project(&name, &path.to_string_lossy()) {
                    Ok(indexed) => {
                        self.status = format!("Project added: {name} (indexed {indexed} skills).");
                    }
                    Err(error) => self.status = error,
                }
                // Refresh unconditionally: an "added but indexing
                // failed" error still added the project row.
                self.refresh_projects(sender.input_sender());
                self.refresh_tasks_projects(sender.input_sender());
                self.refresh_collections(sender.input_sender());
                self.emit_projects_changed(&sender);
                let _ = sender.output(SettingsOutput::Toast(self.status.clone()));
            }
            SettingsMsg::FolderPickFailed(error) => {
                self.status = error;
                let _ = sender.output(SettingsOutput::Toast(self.status.clone()));
            }
            SettingsMsg::OpenSourcePicker => {
                let parent = self
                    .task_entry
                    .root()
                    .and_then(|root| root.downcast::<gtk4::Window>().ok());
                let dialog = gtk4::FileDialog::new();
                dialog.set_title("Choose skill source folder");
                let cancellable = gtk4::gio::Cancellable::new();
                let picker_sender = sender.input_sender().clone();
                dialog.select_folder(
                    parent.as_ref(),
                    Some(&cancellable),
                    move |result| match result {
                        Ok(file) => match file.path() {
                            Some(path) => {
                                picker_sender.emit(SettingsMsg::SourceFolderPicked(path));
                            }
                            None => picker_sender.emit(SettingsMsg::FolderPickFailed(
                                "selected item is not a folder".to_string(),
                            )),
                        },
                        Err(error) if is_dismissed(&error) => {}
                        Err(error) => picker_sender.emit(SettingsMsg::FolderPickFailed(format!(
                            "Could not open folder chooser: {error}"
                        ))),
                    },
                );
            }
            SettingsMsg::SourceFolderPicked(path) => {
                let path_str = path.to_string_lossy().into_owned();
                self.status = match self.source.add_source(&path_str) {
                    Ok(indexed) => format!("Source added: {path_str} (indexed {indexed} skills)."),
                    Err(error) => error,
                };
                self.refresh_sources(sender.input_sender());
                self.emit_projects_changed(&sender);
                let _ = sender.output(SettingsOutput::Toast(self.status.clone()));
            }
            SettingsMsg::RescanSource(path) => {
                self.status = match self.source.rescan_source(&path) {
                    Ok(indexed) => format!("Indexed {indexed} skills from {path}."),
                    Err(error) => error,
                };
                let _ = sender.output(SettingsOutput::Toast(self.status.clone()));
            }
            SettingsMsg::RemoveSource(path) => {
                self.status = match self.source.remove_source(&path) {
                    Ok(()) => format!("Removed source {path}."),
                    Err(error) => error,
                };
                self.refresh_sources(sender.input_sender());
                self.emit_projects_changed(&sender);
                let _ = sender.output(SettingsOutput::Toast(self.status.clone()));
            }
            SettingsMsg::CopySnapCommand => {
                self.status = match self.clipboard.set_text(SNAP_COMMAND) {
                    Ok(()) => format!("Copied: {SNAP_COMMAND}"),
                    Err(error) => format!("Copy failed: {error}"),
                };
                let _ = sender.output(SettingsOutput::Toast(self.status.clone()));
            }
            SettingsMsg::TasksProjectChanged(index) => {
                self.selected_tasks_project = index as usize;
                self.refresh_tasks(sender.input_sender());
            }
            SettingsMsg::TaskToggled(id) => match self.tasks.toggle_task(&id) {
                Ok(()) => {
                    self.status = "Task updated.".to_string();
                    self.refresh_tasks(sender.input_sender());
                    let _ = sender.output(SettingsOutput::Toast(self.status.clone()));
                }
                Err(error) => self.status = error,
            },
            SettingsMsg::AddTask(title) => {
                let Some(project) = self
                    .tasks_projects
                    .get(self.selected_tasks_project)
                    .cloned()
                else {
                    self.status = "No project selected.".to_string();
                    return;
                };
                match self.tasks.add_task(&project.id, &title) {
                    Ok(()) => {
                        self.task_entry.set_text("");
                        self.status = format!("Added task '{}'.", title.trim());
                        self.refresh_tasks(sender.input_sender());
                    }
                    Err(error) => self.status = error,
                }
                let _ = sender.output(SettingsOutput::Toast(self.status.clone()));
            }
            SettingsMsg::CreateCollection(name) => match self.source.create_collection(&name) {
                Ok(()) => {
                    self.collection_entry.set_text("");
                    self.status = format!("Created collection '{}'.", name.trim());
                    self.refresh_collections(sender.input_sender());
                    let _ = sender.output(SettingsOutput::Toast(self.status.clone()));
                }
                Err(error) => self.status = error,
            },
            SettingsMsg::DeleteCollection(id) => {
                let name = self
                    .collections
                    .iter()
                    .find(|c| c.id == id)
                    .map(|c| c.name.clone());
                match self.source.delete_collection(&id) {
                    Ok(()) => {
                        self.status = format!(
                            "Removed collection {}.",
                            name.as_deref().unwrap_or("collection")
                        );
                        self.refresh_collections(sender.input_sender());
                        let _ = sender.output(SettingsOutput::Toast(self.status.clone()));
                    }
                    Err(error) => self.status = error,
                }
            }
            SettingsMsg::CollectionChanged(index) => {
                self.selected_collection = index as usize;
                self.refresh_members(sender.input_sender());
            }
            SettingsMsg::AssignProjectIdxChanged(index) => {
                self.assign_project_idx = index as usize;
            }
            SettingsMsg::AssignSelectedClicked => {
                let collection = self.collections.get(self.selected_collection).cloned();
                let project = self.assign_projects.get(self.assign_project_idx).cloned();
                match (collection, project) {
                    (Some(collection), Some(project)) => {
                        match self.source.assign_project(&collection.id, &project.id) {
                            Ok(()) => {
                                self.status =
                                    format!("Added {} to {}.", project.name, collection.name);
                                self.refresh_collections(sender.input_sender());
                                let _ = sender.output(SettingsOutput::Toast(self.status.clone()));
                            }
                            Err(error) => self.status = error,
                        }
                    }
                    _ => {
                        self.status = "No collection/project selected.".to_string();
                        let _ = sender.output(SettingsOutput::Toast(self.status.clone()));
                    }
                }
            }
            SettingsMsg::UnassignProject(project_id) => {
                let Some(collection) = self.collections.get(self.selected_collection).cloned()
                else {
                    self.status = "No collection selected.".to_string();
                    let _ = sender.output(SettingsOutput::Toast(self.status.clone()));
                    return;
                };
                let project_name = self
                    .assign_projects
                    .iter()
                    .find(|p| p.id == project_id)
                    .map(|p| p.name.clone());
                match self.source.unassign_project(&collection.id, &project_id) {
                    Ok(()) => {
                        self.status = format!(
                            "Removed {} from {}.",
                            project_name.as_deref().unwrap_or("project"),
                            collection.name
                        );
                        self.refresh_collections(sender.input_sender());
                        let _ = sender.output(SettingsOutput::Toast(self.status.clone()));
                    }
                    Err(error) => self.status = error,
                }
            }
            SettingsMsg::AppearanceSelected(index) => {
                let value = ["system", "light", "dark"]
                    .get(index as usize)
                    .copied()
                    .unwrap_or("system");
                match self.source.set_appearance(value) {
                    Ok(()) => {
                        crate::app::apply_appearance(value);
                        self.status = format!("Appearance set to {value}.");
                        let _ = sender.output(SettingsOutput::Toast(self.status.clone()));
                    }
                    Err(error) => {
                        self.status = error;
                        // Revert the dropdown to the stored value.
                        let stored = self.source.appearance();
                        let idx = match stored.as_str() {
                            "light" => 1,
                            "dark" => 2,
                            _ => 0,
                        };
                        self.appearance_dropdown.set_selected(idx);
                    }
                }
            }
            SettingsMsg::AppearanceChanged(value) => {
                // Changed elsewhere (Ctrl+T cycle in the shell):
                // sync the dropdown only (already persisted/applied).
                let idx = match value.as_str() {
                    "light" => 1,
                    "dark" => 2,
                    _ => 0,
                };
                self.appearance_dropdown.set_selected(idx);
            }
            SettingsMsg::CopyDiagnostics => {
                let text = diagnostics_text(&self.source.diagnostics());
                self.status = match self.clipboard.set_text(&text) {
                    Ok(()) => "Copied diagnostics.".to_string(),
                    Err(error) => format!("Copy failed: {error}"),
                };
                let _ = sender.output(SettingsOutput::Toast(self.status.clone()));
            }
            SettingsMsg::ShortcutRebindClicked(action) => {
                *self.capture_armed.borrow_mut() = Some(action);
                self.refresh_shortcuts(sender.input_sender());
            }
            SettingsMsg::ShortcutCaptureCancelled => {
                *self.capture_armed.borrow_mut() = None;
                self.status = "Rebind cancelled.".to_string();
                let _ = sender.output(SettingsOutput::Toast(self.status.clone()));
                self.refresh_shortcuts(sender.input_sender());
            }
            SettingsMsg::ShortcutCaptured(action, trigger) => {
                *self.capture_armed.borrow_mut() = None;
                let is_global = crate::settings_model::default_global_hotkey(&action).is_some();
                let label = crate::settings_model::SHORTCUT_ACTIONS
                    .iter()
                    .chain(crate::settings_model::GLOBAL_HOTKEY_ACTIONS.iter())
                    .find(|(key, _, _)| *key == action.as_str())
                    .map(|(_, label, _)| *label)
                    .unwrap_or("Shortcut");
                let persist = if is_global {
                    self.source.set_global_hotkey(&action, &trigger)
                } else {
                    self.source.set_shortcut(&action, &trigger)
                };
                let succeeded = persist.is_ok();
                self.status = match persist {
                    Ok(()) => format!(
                        "{label} set to {}.",
                        crate::settings_model::shortcut_label(&trigger)
                    ),
                    Err(error) => error,
                };
                if succeeded {
                    let _ = sender.output(SettingsOutput::Toast(self.status.clone()));
                }
                self.refresh_shortcuts(sender.input_sender());
            }
            SettingsMsg::ShortcutResetClicked(action) => {
                let default = crate::settings_model::default_shortcut(&action)
                    .or_else(|| crate::settings_model::default_global_hotkey(&action));
                if let Some(default) = default {
                    let is_global = crate::settings_model::default_global_hotkey(&action).is_some();
                    let persist = if is_global {
                        self.source.set_global_hotkey(&action, default)
                    } else {
                        self.source.set_shortcut(&action, default)
                    };
                    let succeeded = persist.is_ok();
                    self.status = match persist {
                        Ok(()) => format!(
                            "Reset to {}.",
                            crate::settings_model::shortcut_label(default)
                        ),
                        Err(error) => error,
                    };
                    if succeeded {
                        let _ = sender.output(SettingsOutput::Toast(self.status.clone()));
                    }
                }
                self.refresh_shortcuts(sender.input_sender());
            }
            SettingsMsg::ShortcutResetAllClicked => {
                self.source.reset_shortcuts();
                self.status = "All shortcuts reset to defaults.".to_string();
                let _ = sender.output(SettingsOutput::Toast(self.status.clone()));
                self.refresh_shortcuts(sender.input_sender());
            }
            SettingsMsg::CompactRowsToggled(compact) => {
                self.compact_rows = compact;
                self.status = match self.source.set_compact_rows(compact) {
                    Ok(()) => {
                        format!("Compact rows {}.", if compact { "on" } else { "off" })
                    }
                    Err(error) => error,
                };
                let _ = sender.output(SettingsOutput::Toast(self.status.clone()));
                let _ = sender.output(SettingsOutput::CompactRowsChanged(
                    self.source.compact_rows(),
                ));
            }
            SettingsMsg::AccentSelected(index) => {
                let value = crate::settings_model::ACCENT_NAMES
                    .get(index as usize)
                    .copied()
                    .unwrap_or("system");
                match self.source.set_accent(value) {
                    Ok(()) => {
                        crate::theme::apply_accent(value);
                        self.status = format!("Accent set to {value}.");
                        let _ = sender.output(SettingsOutput::Toast(self.status.clone()));
                    }
                    Err(error) => {
                        self.status = error;
                        self.accent_dropdown
                            .set_selected(crate::settings_model::accent_index(
                                &self.source.accent(),
                            ));
                    }
                }
            }
            SettingsMsg::FontApplyClicked => {
                let family = self.font_entry.text().to_string();
                let font_result = self.source.set_font_family(&family);
                let succeeded = font_result.is_ok();
                self.status = match font_result {
                    Ok(()) => {
                        crate::app::apply_font_family(&self.source.font_family());
                        let stored = self.source.font_family();
                        if stored.is_empty() {
                            "Font reset to the system default.".to_string()
                        } else {
                            format!("Font set to {stored}.")
                        }
                    }
                    Err(error) => error,
                };
                if succeeded {
                    let _ = sender.output(SettingsOutput::Toast(self.status.clone()));
                }
            }
            SettingsMsg::FontResetClicked => {
                self.font_entry.set_text("");
                let font_result = self.source.set_font_family("");
                let succeeded = font_result.is_ok();
                self.status = match font_result {
                    Ok(()) => {
                        crate::app::apply_font_family("");
                        "Font reset to the system default.".to_string()
                    }
                    Err(error) => error,
                };
                if succeeded {
                    let _ = sender.output(SettingsOutput::Toast(self.status.clone()));
                }
            }
            SettingsMsg::ExportReportClicked => {
                let parent = self
                    .task_entry
                    .root()
                    .and_then(|root| root.downcast::<gtk4::Window>().ok());
                let dialog = gtk4::FileDialog::new();
                dialog.set_title("Export diagnostics report");
                dialog.set_initial_name(Some("skill-manager-report.txt"));
                let cancellable = gtk4::gio::Cancellable::new();
                let report = self.source.report_text();
                let export_sender = sender.input_sender().clone();
                dialog.save(
                    parent.as_ref(),
                    Some(&cancellable),
                    move |result| match result {
                        Ok(file) => match file.path() {
                            Some(path) => {
                                export_sender
                                    .emit(SettingsMsg::ReportSaveRequested(path, report.clone()));
                            }
                            None => export_sender.emit(SettingsMsg::ReportExportFailed(
                                export_chooser_status("selected file has no path"),
                            )),
                        },
                        Err(error) if is_dismissed(&error) => {}
                        Err(error) => export_sender.emit(SettingsMsg::ReportExportFailed(
                            export_chooser_status(&error.to_string()),
                        )),
                    },
                );
            }
            SettingsMsg::ReportExportFailed(error) => {
                self.status = error;
                let _ = sender.output(SettingsOutput::Toast(self.status.clone()));
            }
            SettingsMsg::ReportSaveRequested(path, text) => {
                let filename = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "report".to_string());
                self.status = match std::fs::write(&path, &text) {
                    Ok(()) => format!("Report saved to {filename}"),
                    Err(error) => format!("Could not save report: {error}"),
                };
                let _ = sender.output(SettingsOutput::Toast(self.status.clone()));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gtk4::gdk::{Key, ModifierType};

    fn key(name: &str) -> Key {
        Key::from_name(name).unwrap_or_else(|| panic!("key name {name} must resolve"))
    }

    #[test]
    fn export_chooser_status_names_the_failure() {
        // Regression: non-dismissal save-dialog errors were swallowed
        // silently (`Err(_) => {}`), unlike the folder pickers.
        assert_eq!(
            export_chooser_status("disk full"),
            "Could not open save dialog: disk full"
        );
        assert_eq!(
            export_chooser_status("selected file has no path"),
            "Could not open save dialog: selected file has no path"
        );
    }

    #[test]
    fn trigger_string_maps_modifiers_and_main_keys() {
        let none = ModifierType::empty();
        let ctrl = ModifierType::CONTROL_MASK;
        let alt = ModifierType::ALT_MASK;
        let shift = ModifierType::SHIFT_MASK;
        let super_key = ModifierType::SUPER_MASK;

        assert_eq!(trigger_string(key("2"), alt).as_deref(), Some("<Alt>2"));
        assert_eq!(
            trigger_string(key("f"), ctrl).as_deref(),
            Some("<Control>f")
        );
        assert_eq!(
            trigger_string(key("t"), ctrl).as_deref(),
            Some("<Control>t")
        );
        assert_eq!(trigger_string(key("F5"), none).as_deref(), Some("F5"));
        assert_eq!(
            trigger_string(key("F1"), shift).as_deref(),
            Some("<Shift>F1")
        );
        assert_eq!(
            trigger_string(key("q"), super_key).as_deref(),
            Some("<Super>q")
        );
        assert_eq!(
            trigger_string(key("t"), ctrl | shift).as_deref(),
            Some("<Control><Shift>t")
        );
        // Uppercase keyval implies Shift (canonical lowercase base).
        assert_eq!(
            trigger_string(key("A"), ctrl).as_deref(),
            Some("<Control><Shift>a")
        );
        assert_eq!(
            trigger_string(key("A"), ctrl | shift).as_deref(),
            Some("<Control><Shift>a")
        );
        assert_eq!(
            trigger_string(key("space"), ctrl).as_deref(),
            Some("<Control>space")
        );
        assert_eq!(
            trigger_string(key("Prior"), ctrl).as_deref(),
            Some("<Control>Page_Up")
        );
        assert_eq!(
            trigger_string(key("Return"), ctrl).as_deref(),
            Some("<Control>Return")
        );
    }

    #[test]
    fn trigger_string_rejects_unbindable_keys() {
        let none = ModifierType::empty();
        let ctrl = ModifierType::CONTROL_MASK;
        // Plain typing keys without modifiers.
        assert_eq!(trigger_string(key("a"), none), None);
        assert_eq!(trigger_string(key("5"), none), None);
        // Modifier-only presses.
        assert_eq!(trigger_string(key("Control_L"), ctrl), None);
        assert_eq!(trigger_string(key("Alt_L"), ctrl), None);
        assert_eq!(trigger_string(key("Shift_L"), ctrl), None);
        assert_eq!(trigger_string(key("Super_L"), ctrl), None);
        // Escape is the capture-cancel key, never a binding here.
        assert_eq!(trigger_string(key("Escape"), ctrl), None);
        assert_eq!(trigger_string(key("Escape"), none), None);
        // Shift-only letter is a real binding.
        assert_eq!(
            trigger_string(key("a"), ModifierType::SHIFT_MASK).as_deref(),
            Some("<Shift>a")
        );
    }
}
