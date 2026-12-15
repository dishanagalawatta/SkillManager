//! QuickCopy page (lane 04c, spec F3): pick a project, pick a client
//! format, copy a skill reference in per-client syntax.
//!
//! Layout: heading; a header row with the project `GtkDropDown` and
//! the format pills (radio-grouped `GtkToggleButton`s, one per
//! `ClientKind`); the skill list (`GtkListBox` — deliberately simple
//! imperative rows rather than a virtualised factory: per-project
//! skill counts are small, and each row needs its own Copy button);
//! and an ellipsised status line (`Copied: <ref>` on success, the
//! error string verbatim on failure).
//!
//! Defaults: first project, first format (`ClaudeCode`), first skill
//! row present. Copying delegates reference building to
//! `quick_copy_model::reference_for` and the actual clipboard write to
//! the injected [`QuickCopySource::copy`] (production wiring routes
//! that to the `ClipboardPort`; tests use the recording fake).

use gtk4::prelude::*;
use relm4::prelude::*;
use sm_core::formats::ClientKind;

use crate::commands_model::{CommandRow, CommandsSource};
use crate::quick_copy_model::{
    HistoryRow, QuickCopySource, QuickProjectRow, QuickSkillRow, client_logo, copy_status_for,
    format_time, history_preview, reference_for, sync_overview_headline, sync_overview_text,
};

/// Decoded logo texture for a client, cached per client (embedded
/// PNGs decode once per process). Runs on the main thread at pill
/// construction (`MemoryTexture::new` asserts main-thread init).
fn client_logo_texture(client: ClientKind) -> &'static gtk4::gdk::MemoryTexture {
    use std::sync::OnceLock;
    static TEX_CLAUDE: OnceLock<gtk4::gdk::MemoryTexture> = OnceLock::new();
    static TEX_CODEX: OnceLock<gtk4::gdk::MemoryTexture> = OnceLock::new();
    static TEX_CURSOR: OnceLock<gtk4::gdk::MemoryTexture> = OnceLock::new();
    static TEX_OPENCODE: OnceLock<gtk4::gdk::MemoryTexture> = OnceLock::new();
    static TEX_GEMINI: OnceLock<gtk4::gdk::MemoryTexture> = OnceLock::new();
    static TEX_ANTIGRAVITY: OnceLock<gtk4::gdk::MemoryTexture> = OnceLock::new();

    fn decode(bytes: &[u8]) -> gtk4::gdk::MemoryTexture {
        let decoded = image::ImageReader::new(std::io::Cursor::new(bytes))
            .with_guessed_format()
            .expect("embedded client logo must decode (PNG magic checked in tests)")
            .decode()
            .expect("embedded client logo must decode");
        let rgba = decoded.to_rgba8();
        let (width, height) = rgba.dimensions();
        gtk4::gdk::MemoryTexture::new(
            width as i32,
            height as i32,
            gtk4::gdk::MemoryFormat::R8g8b8a8,
            &gtk4::glib::Bytes::from(&rgba.as_raw()[..]),
            rgba.width() as usize * 4,
        )
    }

    let bytes = client_logo(client).bytes;
    match client {
        ClientKind::ClaudeCode => TEX_CLAUDE.get_or_init(|| decode(bytes)),
        ClientKind::Codex => TEX_CODEX.get_or_init(|| decode(bytes)),
        ClientKind::Cursor => TEX_CURSOR.get_or_init(|| decode(bytes)),
        ClientKind::OpenCode => TEX_OPENCODE.get_or_init(|| decode(bytes)),
        ClientKind::GeminiCli => TEX_GEMINI.get_or_init(|| decode(bytes)),
        ClientKind::Antigravity => TEX_ANTIGRAVITY.get_or_init(|| decode(bytes)),
    }
}

/// Logo image for a pill chip (18px, decorative — the pill's text
/// label beside it carries the accessible name).
fn client_logo_image(client: ClientKind) -> gtk4::Image {
    let image = gtk4::Image::from_paintable(Some(client_logo_texture(client)));
    image.set_pixel_size(18);
    image.set_valign(gtk4::Align::Center);
    image.set_accessible_role(gtk4::AccessibleRole::Presentation);
    image
}

/// Transient feedback forwarded to the shell's toast overlay.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QuickCopyOutput {
    Toast(String),
}

/// Initialisation payload: the data sources the view reads through.
pub struct QuickCopyInit {
    pub source: Box<dyn QuickCopySource>,
    pub commands: Box<dyn CommandsSource>,
}

#[derive(Debug)]
pub enum QuickCopyMsg {
    /// Project dropdown selection changed (index into `projects`).
    ProjectChanged(u32),
    /// A format pill became active.
    ClientSelected(ClientKind),
    /// A row's "Copy" button was clicked (skill id).
    CopySkill(String),
    /// A skill row was activated (index into current `skills`).
    SkillActivated(u32),
    /// Commands dropdown selection changed (index into commands).
    CommandChanged(u32),
    /// Create-command button clicked with the entry text.
    CreateCommand(String),
    /// "Add selected skill" button clicked.
    AddSelectedSkillToCommand,
    /// A command-skill row's Remove button clicked (skill id).
    RemoveCommandSkill(String),
    /// Deploy skill dropdown changed (index into `all_skills`).
    DeploySkillChanged(u32),
    /// Deploy project dropdown changed (index into `projects`).
    DeployProjectChanged(u32),
    /// Copy/Symlink pill changed (`true` = symlink).
    DeployModeChanged(bool),
    DeployCheckClicked,
    DeployClicked,
    /// "Check all projects" — repo-wide sync overview.
    CheckAllClicked,
    /// A clipboard-history row was clicked: copy its text again.
    HistoryEntryClicked(String),
    /// "Clear" under the clipboard history.
    ClearHistoryClicked,
}

pub struct QuickCopy {
    source: Box<dyn QuickCopySource>,
    commands_source: Box<dyn CommandsSource>,
    projects: Vec<QuickProjectRow>,
    /// Skills of the currently selected project (mirrors the ListBox).
    skills: Vec<QuickSkillRow>,
    client: ClientKind,
    status: String,
    /// Repo-wide sync overview text (empty = hidden).
    sync_overview: String,
    /// Kept so project changes can rebuild the rows in place.
    skills_list: gtk4::ListBox,
    /// Format pill handles by kind (for the selected-accent class).
    pills: Vec<(ClientKind, gtk4::ToggleButton)>,
    /// Index into `skills` of the last activated/copied row.
    selected_skill_idx: usize,
    command_rows: Vec<CommandRow>,
    selected_command: usize,
    all_skills: Vec<QuickSkillRow>,
    selected_deploy_skill: usize,
    selected_deploy_project: usize,
    deploy_symlink: bool,
    command_skills_list: gtk4::ListBox,
    commands_dropdown: gtk4::DropDown,
    command_entry: gtk4::Entry,
    history_list: gtk4::ListBox,
    history_rows: Vec<HistoryRow>,
}

impl QuickCopy {
    fn skills_for_project(&mut self, index: usize) -> Vec<QuickSkillRow> {
        match self.projects.get(index) {
            Some(project) => self.source.skills_for(&project.id),
            None => Vec::new(),
        }
    }

    fn selected_skill_id(&self) -> Option<String> {
        self.skills
            .get(self.selected_skill_idx)
            .or_else(|| self.skills.first())
            .map(|s| s.id.clone())
    }

    fn selected_command_row(&self) -> Option<&CommandRow> {
        self.command_rows.get(self.selected_command)
    }

    fn refresh_commands(&mut self, sender: &relm4::Sender<QuickCopyMsg>) {
        self.command_rows = self.commands_source.commands();
        if self.selected_command >= self.command_rows.len() {
            self.selected_command = self.command_rows.len().saturating_sub(1);
        }
        let labels: Vec<String> = self.command_rows.iter().map(|c| c.name.clone()).collect();
        fill_dropdown(&self.commands_dropdown, &labels, self.selected_command);
        self.refresh_command_skills(sender);
    }

    fn refresh_history(&mut self, sender: &relm4::Sender<QuickCopyMsg>) {
        self.history_rows = self.source.history(50);
        fill_history(&self.history_list, &self.history_rows, sender);
    }

    fn refresh_command_skills(&mut self, sender: &relm4::Sender<QuickCopyMsg>) {
        let ids: Vec<String> = self
            .selected_command_row()
            .map(|c| c.skill_ids.clone())
            .unwrap_or_default();
        fill_command_skills(
            &self.command_skills_list,
            &ids,
            &self.skills,
            &self.all_skills,
            sender,
        );
    }
}

/// Display name for a command skill id: looked up in the known skill
/// lists, else the id shortened (first 8 chars). Pure.
pub fn skill_display_name(
    id: &str,
    skills: &[QuickSkillRow],
    all_skills: &[QuickSkillRow],
) -> String {
    skills
        .iter()
        .chain(all_skills.iter())
        .find(|s| s.id == id)
        .map(|s| s.name.clone())
        .unwrap_or_else(|| id.chars().take(8).collect())
}

/// (Re)build a dropdown's model from `labels`, selecting `selected`
/// (clamped). Empty labels leave an empty model.
fn fill_dropdown(dropdown: &gtk4::DropDown, labels: &[String], selected: usize) {
    let label_refs: Vec<&str> = labels.iter().map(|s| s.as_str()).collect();
    let string_list = gtk4::StringList::new(&label_refs);
    dropdown.set_model(Some(&string_list));
    if !labels.is_empty() {
        dropdown.set_selected(selected.min(labels.len() - 1) as u32);
    }
}

/// One command-skill row: display name + Remove button.
fn command_skill_row(
    skill_id: &str,
    display_name: &str,
    sender: &relm4::Sender<QuickCopyMsg>,
) -> gtk4::ListBoxRow {
    let content = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    content.set_margin_start(12);
    content.set_margin_end(12);
    content.set_margin_top(6);
    content.set_margin_bottom(6);

    let name_label = gtk4::Label::new(None);
    name_label.set_text(display_name);
    name_label.set_xalign(0.0);
    name_label.set_hexpand(true);
    name_label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    name_label.add_css_class("sm-skill-name");
    content.append(&name_label);

    let remove_button = gtk4::Button::new();
    remove_button.set_label("Remove");
    remove_button.set_valign(gtk4::Align::Center);
    let accessible = format!("Remove {display_name} from command");
    remove_button.set_tooltip_text(Some(&accessible));
    remove_button.update_property(&[gtk4::accessible::Property::Label(&accessible)]);
    let remove_id = skill_id.to_string();
    let button_sender = sender.clone();
    remove_button.connect_clicked(move |_| {
        button_sender.emit(QuickCopyMsg::RemoveCommandSkill(remove_id.clone()));
    });
    content.append(&remove_button);

    let row = gtk4::ListBoxRow::new();
    row.set_child(Some(&content));
    row.set_focusable(true);
    row
}

fn fill_command_skills(
    list: &gtk4::ListBox,
    skill_ids: &[String],
    skills: &[QuickSkillRow],
    all_skills: &[QuickSkillRow],
    sender: &relm4::Sender<QuickCopyMsg>,
) {
    while let Some(child) = list.first_child() {
        list.remove(&child);
    }
    for skill_id in skill_ids {
        let display = skill_display_name(skill_id, skills, all_skills);
        list.append(&command_skill_row(skill_id, &display, sender));
    }
}

/// One imperative skill row: name + path secondary, trailing Copy
/// button. Built per (re)fill — counts are small, no factory needed.
fn skill_row(skill: &QuickSkillRow, sender: &relm4::Sender<QuickCopyMsg>) -> gtk4::ListBoxRow {
    let content = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    content.set_margin_start(12);
    content.set_margin_end(12);
    content.set_margin_top(6);
    content.set_margin_bottom(6);

    // Leading icon tile (same treatment as Library rows).
    let tile = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
    tile.add_css_class("sm-icon-tile");
    tile.set_valign(gtk4::Align::Center);
    let tile_icon = gtk4::Image::from_icon_name("text-x-generic-symbolic");
    tile_icon.set_valign(gtk4::Align::Center);
    tile_icon.set_accessible_role(gtk4::AccessibleRole::Presentation);
    tile.append(&tile_icon);

    let text_box = gtk4::Box::new(gtk4::Orientation::Vertical, 2);
    text_box.set_hexpand(true);

    let name_label = gtk4::Label::new(None);
    name_label.set_text(&skill.name);
    name_label.set_xalign(0.0);
    name_label.set_hexpand(true);
    name_label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    name_label.add_css_class("sm-skill-name");

    let path_label = gtk4::Label::new(None);
    path_label.set_text(&skill.canonical_path);
    path_label.set_xalign(0.0);
    path_label.set_hexpand(true);
    path_label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    path_label.add_css_class("sm-skill-detail");

    text_box.append(&name_label);
    text_box.append(&path_label);

    let copy_button = gtk4::Button::new();
    let copy_content = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
    let copy_icon = gtk4::Image::from_icon_name("edit-copy-symbolic");
    copy_icon.set_valign(gtk4::Align::Center);
    copy_icon.set_accessible_role(gtk4::AccessibleRole::Presentation);
    let copy_text = gtk4::Label::new(Some("Copy"));
    copy_content.append(&copy_icon);
    copy_content.append(&copy_text);
    copy_button.set_child(Some(&copy_content));
    copy_button.set_valign(gtk4::Align::Center);
    copy_button.set_tooltip_text(Some(&format!("Copy reference for {}", skill.name)));
    // Visible text is just "Copy" (repeated on every row), so give each
    // button a distinguishing accessible name.
    let accessible_label = format!("Copy reference for {}", skill.name);
    copy_button.update_property(&[gtk4::accessible::Property::Label(&accessible_label)]);
    let skill_id = skill.id.clone();
    let button_sender = sender.clone();
    copy_button.connect_clicked(move |_| {
        button_sender.emit(QuickCopyMsg::CopySkill(skill_id.clone()));
    });

    content.append(&tile);
    content.append(&text_box);
    content.append(&copy_button);

    let row = gtk4::ListBoxRow::new();
    row.set_child(Some(&content));
    row.set_focusable(true);
    row
}

/// One clipboard-history row: flat button with time + first-line
/// preview; clicking copies the full text again.
fn history_row_widget(
    row_data: &HistoryRow,
    sender: &relm4::Sender<QuickCopyMsg>,
) -> gtk4::ListBoxRow {
    let button = gtk4::Button::new();
    button.add_css_class("flat");
    let content = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    content.set_margin_start(12);
    content.set_margin_end(12);
    content.set_margin_top(4);
    content.set_margin_bottom(4);

    let time_label = gtk4::Label::new(Some(&format_time(row_data.created_at)));
    time_label.set_xalign(0.0);
    time_label.add_css_class("sm-skill-detail");
    content.append(&time_label);

    let preview = history_preview(&row_data.text);
    let preview_label = gtk4::Label::new(Some(&preview));
    preview_label.set_xalign(0.0);
    preview_label.set_hexpand(true);
    preview_label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    content.append(&preview_label);

    button.set_child(Some(&content));
    let accessible = format!("Copy again: {preview}");
    button.set_tooltip_text(Some(&accessible));
    button.update_property(&[gtk4::accessible::Property::Label(&accessible)]);
    let text = row_data.text.clone();
    let button_sender = sender.clone();
    button.connect_clicked(move |_| {
        button_sender.emit(QuickCopyMsg::HistoryEntryClicked(text.clone()));
    });

    let row = gtk4::ListBoxRow::new();
    row.set_child(Some(&button));
    row.set_focusable(true);
    row
}

fn fill_history(list: &gtk4::ListBox, rows: &[HistoryRow], sender: &relm4::Sender<QuickCopyMsg>) {
    while let Some(child) = list.first_child() {
        list.remove(&child);
    }
    if rows.is_empty() {
        let label = gtk4::Label::new(Some("No clipboard history yet."));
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
    for row_data in rows {
        list.append(&history_row_widget(row_data, sender));
    }
}

/// Replace the ListBox contents with `skills` (project switch).
fn fill_skills_list(
    list: &gtk4::ListBox,
    skills: &[QuickSkillRow],
    sender: &relm4::Sender<QuickCopyMsg>,
) {
    while let Some(child) = list.first_child() {
        list.remove(&child);
    }
    for skill in skills {
        list.append(&skill_row(skill, sender));
    }
}

#[relm4::component(pub)]
impl SimpleComponent for QuickCopy {
    type Init = QuickCopyInit;
    type Input = QuickCopyMsg;
    type Output = QuickCopyOutput;

    view! {
        gtk::Box {
            set_orientation: gtk::Orientation::Vertical,
            set_spacing: 12,
            set_margin_all: 24,
            set_focusable: true,

            gtk::Label {
                set_label: "QuickCopy",
                set_xalign: 0.0,
                add_css_class: "title-1",
            },

            gtk::Box {
                set_orientation: gtk::Orientation::Horizontal,
                set_spacing: 12,

                gtk::Box {
                    set_orientation: gtk::Orientation::Vertical,
                    set_spacing: 4,
                    gtk::Label {
                        set_label: "Project",
                        set_xalign: 0.0,
                        add_css_class: "caption",
                        add_css_class: "sm-page-subtitle",
                    },
                    #[local_ref]
                    project_dropdown -> gtk::DropDown {},
                },

                gtk::Box {
                    set_orientation: gtk::Orientation::Vertical,
                    set_spacing: 4,
                    gtk::Label {
                        set_label: "Format",
                        set_xalign: 0.0,
                        add_css_class: "caption",
                        add_css_class: "sm-page-subtitle",
                    },
                    #[local_ref]
                    pills_box -> gtk::Box {},
                },
            },

            gtk::ScrolledWindow {
                set_vexpand: true,
                set_hexpand: true,
                #[local_ref]
                skills_box -> gtk::ListBox {}
            },

            gtk::Separator {},

            gtk::Label {
                set_label: "Commands",
                set_xalign: 0.0,
                add_css_class: "title-3",
            },
            gtk::Box {
                set_orientation: gtk::Orientation::Horizontal,
                set_spacing: 8,

                #[local_ref]
                commands_dropdown -> gtk::DropDown {},
                #[local_ref]
                command_entry -> gtk::Entry {},
                #[local_ref]
                create_command_box -> gtk::Box {},
            },
            gtk::Box {
                set_orientation: gtk::Orientation::Vertical,
                set_spacing: 4,
                #[local_ref]
                command_skills_box -> gtk::ListBox {}
            },
            gtk::Button {
                set_label: "Add selected skill",
                set_halign: gtk::Align::Start,
                set_tooltip_text: Some("Add the selected skill above to the chosen command"),
                connect_clicked[sender] => move |_| {
                    sender.input(QuickCopyMsg::AddSelectedSkillToCommand);
                },
            },

            gtk::Separator {},

            gtk::Label {
                set_label: "Deploy",
                set_xalign: 0.0,
                add_css_class: "title-3",
            },
            gtk::Box {
                set_orientation: gtk::Orientation::Horizontal,
                set_spacing: 8,

                #[local_ref]
                deploy_skill_dropdown -> gtk::DropDown {},
                #[local_ref]
                deploy_project_dropdown -> gtk::DropDown {},
                #[local_ref]
                deploy_pills_box -> gtk::Box {},
            },
            gtk::Box {
                set_orientation: gtk::Orientation::Horizontal,
                set_spacing: 8,

                gtk::Button {
                    set_label: "Check status",
                    set_tooltip_text: Some("Compare the deployed copy with the source"),
                    connect_clicked[sender] => move |_| {
                        sender.input(QuickCopyMsg::DeployCheckClicked);
                    },
                },
                gtk::Button {
                    set_label: "Deploy",
                    add_css_class: "suggested-action",
                    set_tooltip_text: Some("Deploy the chosen skill into the chosen project"),
                    connect_clicked[sender] => move |_| {
                        sender.input(QuickCopyMsg::DeployClicked);
                    },
                },
                gtk::Button {
                    set_label: "Check all projects",
                    set_tooltip_text: Some("Summarise sync status for every project"),
                    connect_clicked[sender] => move |_| {
                        sender.input(QuickCopyMsg::CheckAllClicked);
                    },
                },
            },

            gtk::Revealer {
                set_transition_type: gtk::RevealerTransitionType::SlideUp,
                set_transition_duration: 200,
                #[watch]
                set_reveal_child: !model.sync_overview.is_empty(),

                #[wrap(Some)]
                set_child = &gtk::Label {
                    #[watch]
                    set_label: &model.sync_overview,
                    set_xalign: 0.0,
                    set_wrap: true,
                    set_justify: gtk::Justification::Left,
                    set_selectable: true,
                    add_css_class: "sm-page-subtitle",
                },
            },

            gtk::Separator {},

            gtk::Label {
                set_label: "Clipboard history",
                set_xalign: 0.0,
                add_css_class: "title-3",
            },
            gtk::ScrolledWindow {
                set_max_content_height: 170,
                set_propagate_natural_height: true,
                #[local_ref]
                history_box -> gtk::ListBox {}
            },
            gtk::Button {
                set_label: "Clear history",
                set_halign: gtk::Align::Start,
                set_tooltip_text: Some("Forget every clipboard history entry"),
                connect_clicked[sender] => move |_| {
                    sender.input(QuickCopyMsg::ClearHistoryClicked);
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
        _root: Self::Root,
        sender: ComponentSender<Self>,
    ) -> ComponentParts<Self> {
        let projects = init.source.projects();
        let skills = match projects.first() {
            Some(project) => init.source.skills_for(&project.id),
            None => Vec::new(),
        };

        // Project dropdown from source labels (imperative: dynamic model).
        let labels: Vec<String> = projects.iter().map(|p| p.name.clone()).collect();
        let label_refs: Vec<&str> = labels.iter().map(|s| s.as_str()).collect();
        let string_list = gtk4::StringList::new(&label_refs);
        let project_dropdown_widget = gtk4::DropDown::builder()
            .model(&string_list)
            .selected(0)
            .build();
        let dropdown_sender = sender.input_sender().clone();
        project_dropdown_widget.connect_notify(Some("selected"), move |dropdown, _param| {
            dropdown_sender.emit(QuickCopyMsg::ProjectChanged(dropdown.selected()));
        });

        // Skill rows box (imperative rows; see `skill_row`).
        let skills_box_widget = gtk4::ListBox::new();
        skills_box_widget.set_selection_mode(gtk4::SelectionMode::None);
        fill_skills_list(&skills_box_widget, &skills, sender.input_sender());
        {
            let activated_sender = sender.input_sender().clone();
            skills_box_widget.connect_row_activated(move |_list, row| {
                let index = row.index();
                if index >= 0 {
                    activated_sender.emit(QuickCopyMsg::SkillActivated(index as u32));
                }
            });
        }

        // Commands section widgets.
        let command_rows = init.commands.commands();
        let commands_dropdown_widget = {
            let labels: Vec<String> = command_rows.iter().map(|c| c.name.clone()).collect();
            let label_refs: Vec<&str> = labels.iter().map(|s| s.as_str()).collect();
            let string_list = gtk4::StringList::new(&label_refs);
            let dropdown = gtk4::DropDown::builder()
                .model(&string_list)
                .selected(0)
                .build();
            let dropdown_sender = sender.input_sender().clone();
            dropdown.connect_notify(Some("selected"), move |dropdown, _param| {
                dropdown_sender.emit(QuickCopyMsg::CommandChanged(dropdown.selected()));
            });
            dropdown.update_property(&[gtk4::accessible::Property::Label("Command")]);
            dropdown.set_tooltip_text(Some("Command bundle to edit"));
            dropdown
        };
        let command_entry_widget = gtk4::Entry::new();
        command_entry_widget.set_placeholder_text(Some("New command name…"));
        command_entry_widget.set_hexpand(true);
        command_entry_widget
            .update_property(&[gtk4::accessible::Property::Label("New command name")]);
        let create_command_box_widget = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
        {
            let create_button = gtk4::Button::new();
            create_button.set_label("Create");
            create_button.set_tooltip_text(Some("Create a command with this name"));
            let entry_for_button = command_entry_widget.clone();
            let create_sender = sender.input_sender().clone();
            create_button.connect_clicked(move |_| {
                create_sender.emit(QuickCopyMsg::CreateCommand(
                    entry_for_button.text().to_string(),
                ));
            });
            create_command_box_widget.append(&create_button);
        }
        let command_skills_box_widget = gtk4::ListBox::new();
        command_skills_box_widget.set_selection_mode(gtk4::SelectionMode::None);
        let all_skills = init.source.all_skills();
        {
            let first_ids: Vec<String> = command_rows
                .first()
                .map(|c| c.skill_ids.clone())
                .unwrap_or_default();
            fill_command_skills(
                &command_skills_box_widget,
                &first_ids,
                &skills,
                &all_skills,
                sender.input_sender(),
            );
        }

        // Deploy section widgets.
        let deploy_skill_dropdown_widget = {
            let labels: Vec<String> = all_skills.iter().map(|s| s.name.clone()).collect();
            let label_refs: Vec<&str> = labels.iter().map(|s| s.as_str()).collect();
            let string_list = gtk4::StringList::new(&label_refs);
            let dropdown = gtk4::DropDown::builder()
                .model(&string_list)
                .selected(0)
                .build();
            let dropdown_sender = sender.input_sender().clone();
            dropdown.connect_notify(Some("selected"), move |dropdown, _param| {
                dropdown_sender.emit(QuickCopyMsg::DeploySkillChanged(dropdown.selected()));
            });
            dropdown.update_property(&[gtk4::accessible::Property::Label("Skill to deploy")]);
            dropdown.set_tooltip_text(Some("Skill to deploy"));
            dropdown
        };
        let deploy_project_dropdown_widget = {
            let labels: Vec<String> = projects.iter().map(|p| p.name.clone()).collect();
            let label_refs: Vec<&str> = labels.iter().map(|s| s.as_str()).collect();
            let string_list = gtk4::StringList::new(&label_refs);
            let dropdown = gtk4::DropDown::builder()
                .model(&string_list)
                .selected(0)
                .build();
            let dropdown_sender = sender.input_sender().clone();
            dropdown.connect_notify(Some("selected"), move |dropdown, _param| {
                dropdown_sender.emit(QuickCopyMsg::DeployProjectChanged(dropdown.selected()));
            });
            dropdown.update_property(&[gtk4::accessible::Property::Label("Deploy target project")]);
            dropdown.set_tooltip_text(Some("Project to deploy into"));
            dropdown
        };
        let deploy_pills_box_widget = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
        deploy_pills_box_widget.add_css_class("linked");
        {
            let copy_pill = gtk4::ToggleButton::new();
            copy_pill.set_label("Copy");
            copy_pill.set_active(true);
            copy_pill.set_tooltip_text(Some("Deploy as a copy"));
            let copy_sender = sender.input_sender().clone();
            copy_pill.connect_toggled(move |btn| {
                if btn.is_active() {
                    copy_sender.emit(QuickCopyMsg::DeployModeChanged(false));
                }
            });
            let symlink_pill = gtk4::ToggleButton::new();
            symlink_pill.set_label("Symlink");
            symlink_pill.set_group(Some(&copy_pill));
            symlink_pill.set_tooltip_text(Some("Deploy as a symlink to the source"));
            let symlink_sender = sender.input_sender().clone();
            symlink_pill.connect_toggled(move |btn| {
                if btn.is_active() {
                    symlink_sender.emit(QuickCopyMsg::DeployModeChanged(true));
                }
            });
            deploy_pills_box_widget.append(&copy_pill);
            deploy_pills_box_widget.append(&symlink_pill);
        }

        // Format pills: one radio-grouped toggle per ClientKind,
        // inside a linked box (text-only: no fake brand icons exist
        // for these clients in Adwaita).
        let pills_box_widget = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
        pills_box_widget.add_css_class("linked");
        let mut first_pill: Option<gtk4::ToggleButton> = None;
        let mut pills: Vec<(ClientKind, gtk4::ToggleButton)> = Vec::new();
        for kind in ClientKind::ALL {
            let pill = gtk4::ToggleButton::new();
            // Real brand logo in a chip box (dark backing only for
            // the white-recoloured marks) + text label.
            let logo = client_logo(kind);
            let chip = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
            chip.add_css_class("sm-chip");
            if logo.dark_chip {
                chip.add_css_class("sm-chip-dark");
            }
            chip.append(&client_logo_image(kind));
            let content = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
            content.append(&chip);
            let pill_text = gtk4::Label::new(Some(kind.label()));
            content.append(&pill_text);
            pill.set_child(Some(&content));
            pill.update_property(&[gtk4::accessible::Property::Label(kind.label())]);
            pill.set_tooltip_text(Some(&format!(
                "Copy skill references in {} format",
                kind.label()
            )));
            match &first_pill {
                Some(first) => pill.set_group(Some(first)),
                None => {
                    pill.set_active(true);
                    pill.add_css_class("sm-pill-selected");
                }
            }
            let pill_sender = sender.input_sender().clone();
            pill.connect_toggled(move |btn| {
                if btn.is_active() {
                    pill_sender.emit(QuickCopyMsg::ClientSelected(kind));
                }
            });
            if first_pill.is_none() {
                first_pill = Some(pill.clone());
            }
            pills.push((kind, pill.clone()));
            pills_box_widget.append(&pill);
        }

        // Clipboard history list (imperative rows; see fill_history).
        let history_rows = init.source.history(50);
        let history_box_widget = gtk4::ListBox::new();
        history_box_widget.set_selection_mode(gtk4::SelectionMode::None);
        fill_history(&history_box_widget, &history_rows, sender.input_sender());

        let model = QuickCopy {
            source: init.source,
            commands_source: init.commands,
            projects,
            skills,
            client: ClientKind::ClaudeCode,
            status: String::new(),
            sync_overview: String::new(),
            skills_list: skills_box_widget.clone(),
            pills,
            selected_skill_idx: 0,
            command_rows,
            selected_command: 0,
            all_skills,
            selected_deploy_skill: 0,
            selected_deploy_project: 0,
            deploy_symlink: false,
            command_skills_list: command_skills_box_widget.clone(),
            commands_dropdown: commands_dropdown_widget.clone(),
            command_entry: command_entry_widget.clone(),
            history_list: history_box_widget.clone(),
            history_rows,
        };

        let history_box = &history_box_widget;
        let project_dropdown = &project_dropdown_widget;
        let skills_box = &skills_box_widget;
        let pills_box = &pills_box_widget;
        let commands_dropdown = &commands_dropdown_widget;
        let command_entry = &command_entry_widget;
        let create_command_box = &create_command_box_widget;
        let command_skills_box = &command_skills_box_widget;
        let deploy_skill_dropdown = &deploy_skill_dropdown_widget;
        let deploy_project_dropdown = &deploy_project_dropdown_widget;
        let deploy_pills_box = &deploy_pills_box_widget;
        let widgets = view_output!();

        // Accessibility: the dropdown has no visible label; the status
        // line is text (never colour-only) and ellipsises on overflow
        // (set in view!).
        project_dropdown.update_property(&[gtk4::accessible::Property::Label("Project")]);
        project_dropdown.set_tooltip_text(Some("Project to copy skills from"));

        ComponentParts { model, widgets }
    }

    fn update(&mut self, msg: Self::Input, sender: ComponentSender<Self>) {
        match msg {
            QuickCopyMsg::ProjectChanged(index) => {
                self.skills = self.skills_for_project(index as usize);
                self.selected_skill_idx = 0;
                self.status.clear();
                self.sync_overview.clear();
                fill_skills_list(&self.skills_list, &self.skills, sender.input_sender());
            }
            QuickCopyMsg::ClientSelected(client) => {
                self.client = client;
                self.status.clear();
                for (kind, pill) in &self.pills {
                    if *kind == client {
                        pill.add_css_class("sm-pill-selected");
                    } else {
                        pill.remove_css_class("sm-pill-selected");
                    }
                }
            }
            QuickCopyMsg::CopySkill(skill_id) => {
                if let Some(position) = self.skills.iter().position(|s| s.id == skill_id) {
                    self.selected_skill_idx = position;
                }
                if let Some(skill) = self.skills.iter().find(|s| s.id == skill_id) {
                    let reference = reference_for(skill, self.client);
                    let result = self.source.copy(&reference);
                    let succeeded = result.is_ok();
                    self.status = copy_status_for(&result, &reference);
                    if succeeded {
                        self.refresh_history(sender.input_sender());
                    }
                    let _ = sender.output(QuickCopyOutput::Toast(self.status.clone()));
                }
            }
            QuickCopyMsg::SkillActivated(index) => {
                self.selected_skill_idx = index as usize;
            }
            QuickCopyMsg::CommandChanged(index) => {
                self.selected_command = index as usize;
                self.refresh_command_skills(sender.input_sender());
            }
            QuickCopyMsg::CreateCommand(name) => match self.commands_source.create_command(&name) {
                Ok(new_id) => {
                    self.command_entry.set_text("");
                    self.status = format!("Created command '{}'.", name.trim());
                    self.refresh_commands(sender.input_sender());
                    if let Some(position) = self.command_rows.iter().position(|c| c.id == new_id) {
                        self.selected_command = position;
                        let labels: Vec<String> =
                            self.command_rows.iter().map(|c| c.name.clone()).collect();
                        fill_dropdown(&self.commands_dropdown, &labels, position);
                        self.refresh_command_skills(sender.input_sender());
                    }
                }
                Err(error) => self.status = error,
            },
            QuickCopyMsg::AddSelectedSkillToCommand => {
                let Some(skill_id) = self.selected_skill_id() else {
                    self.status = "No skill selected.".to_string();
                    return;
                };
                let Some(command_id) = self.selected_command_row().map(|c| c.id.clone()) else {
                    self.status = "No command selected.".to_string();
                    return;
                };
                let skill_name = skill_display_name(&skill_id, &self.skills, &self.all_skills);
                let command_name = self
                    .selected_command_row()
                    .map(|c| c.name.clone())
                    .unwrap_or_default();
                match self.commands_source.add_skills(&command_id, &[skill_id]) {
                    Ok(()) => {
                        self.status = format!("Added {skill_name} to {command_name}.");
                        self.refresh_commands(sender.input_sender());
                    }
                    Err(error) => self.status = error,
                }
            }
            QuickCopyMsg::RemoveCommandSkill(skill_id) => {
                let Some(command_id) = self.selected_command_row().map(|c| c.id.clone()) else {
                    self.status = "No command selected.".to_string();
                    return;
                };
                let display = skill_display_name(&skill_id, &self.skills, &self.all_skills);
                match self.commands_source.remove_skill(&command_id, &skill_id) {
                    Ok(()) => {
                        self.status = format!("Removed {display}.");
                        self.refresh_commands(sender.input_sender());
                    }
                    Err(error) => self.status = error,
                }
            }
            QuickCopyMsg::DeploySkillChanged(index) => {
                self.selected_deploy_skill = index as usize;
            }
            QuickCopyMsg::DeployProjectChanged(index) => {
                self.selected_deploy_project = index as usize;
            }
            QuickCopyMsg::DeployModeChanged(symlink) => {
                self.deploy_symlink = symlink;
            }
            QuickCopyMsg::DeployCheckClicked => {
                self.sync_overview.clear();
                let skill_id = self
                    .all_skills
                    .get(self.selected_deploy_skill)
                    .map(|s| s.id.clone());
                let project_id = self
                    .projects
                    .get(self.selected_deploy_project)
                    .map(|p| p.id.clone());
                match (skill_id, project_id) {
                    (Some(skill_id), Some(project_id)) => {
                        self.status = match self.source.check_sync(&skill_id, &project_id) {
                            Ok(text) => text,
                            Err(error) => error,
                        };
                    }
                    _ => self.status = "Nothing to check yet.".to_string(),
                }
            }
            QuickCopyMsg::DeployClicked => {
                self.sync_overview.clear();
                let skill_id = self
                    .all_skills
                    .get(self.selected_deploy_skill)
                    .map(|s| s.id.clone());
                let project_id = self
                    .projects
                    .get(self.selected_deploy_project)
                    .map(|p| p.id.clone());
                match (skill_id, project_id) {
                    (Some(skill_id), Some(project_id)) => {
                        self.status =
                            match self
                                .source
                                .deploy(&skill_id, &project_id, self.deploy_symlink)
                            {
                                Ok(dest) => format!("Deployed: {dest}"),
                                Err(error) => error,
                            };
                    }
                    _ => self.status = "Nothing to deploy yet.".to_string(),
                }
                let _ = sender.output(QuickCopyOutput::Toast(self.status.clone()));
            }
            QuickCopyMsg::CheckAllClicked => {
                let summaries = self.source.sync_summaries();
                self.sync_overview = sync_overview_text(&summaries);
                self.status = sync_overview_headline(&summaries);
                let _ = sender.output(QuickCopyOutput::Toast(self.status.clone()));
            }
            QuickCopyMsg::HistoryEntryClicked(text) => {
                let result = self.source.copy_history_text(&text);
                self.status = copy_status_for(&result, &history_preview(&text));
                self.refresh_history(sender.input_sender());
                let _ = sender.output(QuickCopyOutput::Toast(self.status.clone()));
            }
            QuickCopyMsg::ClearHistoryClicked => {
                self.source.clear_history();
                self.refresh_history(sender.input_sender());
                self.status = "Clipboard history cleared.".to_string();
                let _ = sender.output(QuickCopyOutput::Toast(self.status.clone()));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skill_display_name_lookup_and_shortening() {
        let skills = vec![QuickSkillRow::new("id-1", "alpha", "/a/SKILL.md")];
        let all = vec![QuickSkillRow::new("id-2", "beta", "/b/SKILL.md")];
        assert_eq!(skill_display_name("id-1", &skills, &all), "alpha");
        assert_eq!(skill_display_name("id-2", &skills, &all), "beta");
        assert_eq!(
            skill_display_name("1234567890abcdef", &skills, &all),
            "12345678"
        );
    }
}
