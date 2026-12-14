//! Settings page (lane 04d): Projects CRUD, keyboard-shortcut
//! guidance, and the compact Project Tasks section (spec F5/F9/F12).
//!
//! Sections, top to bottom (whole page scrolls; the status line is
//! pinned below the scroll area):
//! * **Projects** — rows with name/path and a labelled Remove button;
//!   "Add Project…" opens a folder picker (`GtkFileDialog`) and
//!   inserts the picked folder under its basename. Removal is
//!   immediate (status confirms) — `TODO(integrator)`: add a confirm
//!   dialog if destructive-removal friction is wanted later.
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

use std::path::PathBuf;
use std::sync::Arc;

use gtk4::prelude::*;
use relm4::prelude::*;
use sm_domain::ClipboardPort;

use crate::settings_model::{ProjectRow, SNAP_COMMAND, SettingsSource, hotkey_guidance};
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
    RescanProject(String),
    OpenFolderPicker,
    ProjectFolderPicked(PathBuf),
    FolderPickFailed(String),
    CopySnapCommand,
    TasksProjectChanged(u32),
    TaskToggled(String),
    AddTask(String),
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
}

impl Settings {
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
}

/// Is this file-chooser error just the user cancelling?
fn is_dismissed(error: &gtk4::glib::Error) -> bool {
    error.kind::<gtk4::DialogError>() == Some(gtk4::DialogError::Dismissed)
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
    let content = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    content.set_margin_start(12);
    content.set_margin_end(12);
    content.set_margin_top(6);
    content.set_margin_bottom(6);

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

/// One task row: check button (accessible name = task title) + title
/// label (strikethrough class when done).
fn task_row_widget(task: &TaskRow, sender: &relm4::Sender<SettingsMsg>) -> gtk4::ListBoxRow {
    let content = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    content.set_margin_start(12);
    content.set_margin_end(12);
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

#[relm4::component(pub)]
impl SimpleComponent for Settings {
    type Init = SettingsInit;
    type Input = SettingsMsg;
    type Output = ();

    view! {
        gtk::Box {
            set_orientation: gtk::Orientation::Vertical,
            set_spacing: 12,
            set_margin_all: 18,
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
                    set_spacing: 18,

                    // --- Projects ---
                    gtk::Box {
                        set_orientation: gtk::Orientation::Vertical,
                        set_spacing: 8,

                        gtk::Label {
                            set_label: "Projects",
                            set_xalign: 0.0,
                            add_css_class: "title-3",
                        },
                        gtk::Box {
                            set_orientation: gtk::Orientation::Vertical,
                            set_spacing: 4,
                            #[local_ref]
                            projects_box -> gtk::ListBox {}
                        },
                        gtk::Button {
                            set_label: "Add Project…",
                            set_halign: gtk::Align::Start,
                            set_tooltip_text: Some("Choose a project folder to add"),
                            connect_clicked[sender] => move |_| {
                                sender.input(SettingsMsg::OpenFolderPicker);
                            },
                        },
                    },

                    gtk::Separator {},

                    // --- Keyboard Shortcuts ---
                    gtk::Box {
                        set_orientation: gtk::Orientation::Vertical,
                        set_spacing: 8,

                        gtk::Label {
                            set_label: "Keyboard Shortcuts",
                            set_xalign: 0.0,
                            add_css_class: "title-3",
                        },
                        gtk::Label {
                            set_label: &model.hotkey_text,
                            set_xalign: 0.0,
                            set_wrap: true,
                            set_justify: gtk::Justification::Left,
                        },
                        gtk::Button {
                            set_label: "Copy command",
                            set_halign: gtk::Align::Start,
                            set_tooltip_text: Some("Copy the GNOME custom-shortcut command"),
                            connect_clicked[sender] => move |_| {
                                sender.input(SettingsMsg::CopySnapCommand);
                            },
                        },
                    },

                    gtk::Separator {},

                    // --- Project Tasks ---
                    gtk::Box {
                        set_orientation: gtk::Orientation::Vertical,
                        set_spacing: 8,

                        gtk::Label {
                            set_label: "Project Tasks",
                            set_xalign: 0.0,
                            add_css_class: "title-3",
                        },
                        #[local_ref]
                        tasks_dropdown -> gtk::DropDown {},
                        gtk::Box {
                            set_orientation: gtk::Orientation::Vertical,
                            set_spacing: 4,
                            #[local_ref]
                            tasks_box -> gtk::ListBox {}
                        },
                        gtk::Box {
                            set_orientation: gtk::Orientation::Horizontal,
                            set_spacing: 8,

                            #[local_ref]
                            task_entry -> gtk::Entry {},
                            #[local_ref]
                            add_task_box -> gtk::Box {},
                        },
                    },
                },
            },

            #[name(status_label)]
            gtk::Label {
                #[watch]
                set_label: &model.status,
                #[watch]
                set_visible: !model.status.is_empty(),
                set_xalign: 0.0,
                set_selectable: true,
                add_css_class: "sm-page-subtitle",
            },
        }
    }

    fn init(
        init: Self::Init,
        _root: Self::Root,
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
        fill_projects(&projects_box_widget, &projects, sender.input_sender());

        // Tasks list.
        let tasks_box_widget = gtk4::ListBox::new();
        tasks_box_widget.set_selection_mode(gtk4::SelectionMode::None);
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
        add_button.set_tooltip_text(Some("Add the titled task to the selected project"));
        let entry_for_button = task_entry_widget.clone();
        let add_sender = sender.input_sender().clone();
        add_button.connect_clicked(move |_| {
            add_sender.emit(SettingsMsg::AddTask(entry_for_button.text().to_string()));
        });
        add_task_box_widget.append(&add_button);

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
            tasks_list: tasks_box_widget.clone(),
            tasks_dropdown: tasks_dropdown_widget.clone(),
            task_entry: task_entry_widget.clone(),
        };

        let projects_box = &projects_box_widget;
        let tasks_box = &tasks_box_widget;
        let tasks_dropdown = &tasks_dropdown_widget;
        let task_entry = &task_entry_widget;
        let add_task_box = &add_task_box_widget;
        let widgets = view_output!();

        widgets
            .status_label
            .set_ellipsize(gtk4::pango::EllipsizeMode::End);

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
            }
            SettingsMsg::RemoveProject(id) => {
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
                    }
                    Err(error) => self.status = error,
                }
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
            }
            SettingsMsg::FolderPickFailed(error) => {
                self.status = error;
            }
            SettingsMsg::CopySnapCommand => {
                self.status = match self.clipboard.set_text(SNAP_COMMAND) {
                    Ok(()) => format!("Copied: {SNAP_COMMAND}"),
                    Err(error) => format!("Copy failed: {error}"),
                };
            }
            SettingsMsg::TasksProjectChanged(index) => {
                self.selected_tasks_project = index as usize;
                self.refresh_tasks(sender.input_sender());
            }
            SettingsMsg::TaskToggled(id) => match self.tasks.toggle_task(&id) {
                Ok(()) => self.refresh_tasks(sender.input_sender()),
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
            }
        }
    }
}
