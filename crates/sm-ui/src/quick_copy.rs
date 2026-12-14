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

use crate::quick_copy_model::{
    QuickCopySource, QuickProjectRow, QuickSkillRow, copy_status_for, reference_for,
};

/// Initialisation payload: the data source the view reads through.
pub struct QuickCopyInit {
    pub source: Box<dyn QuickCopySource>,
}

#[derive(Debug)]
pub enum QuickCopyMsg {
    /// Project dropdown selection changed (index into `projects`).
    ProjectChanged(u32),
    /// A format pill became active.
    ClientSelected(ClientKind),
    /// A row's "Copy" button was clicked (skill id).
    CopySkill(String),
}

pub struct QuickCopy {
    source: Box<dyn QuickCopySource>,
    projects: Vec<QuickProjectRow>,
    /// Skills of the currently selected project (mirrors the ListBox).
    skills: Vec<QuickSkillRow>,
    client: ClientKind,
    status: String,
    /// Kept so project changes can rebuild the rows in place.
    skills_list: gtk4::ListBox,
}

impl QuickCopy {
    fn skills_for_project(&mut self, index: usize) -> Vec<QuickSkillRow> {
        match self.projects.get(index) {
            Some(project) => self.source.skills_for(&project.id),
            None => Vec::new(),
        }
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
    copy_button.set_label("Copy");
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

    content.append(&text_box);
    content.append(&copy_button);

    let row = gtk4::ListBoxRow::new();
    row.set_child(Some(&content));
    row.set_focusable(true);
    row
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
    type Output = ();

    view! {
        gtk::Box {
            set_orientation: gtk::Orientation::Vertical,
            set_spacing: 12,
            set_margin_all: 18,
            set_focusable: true,

            gtk::Label {
                set_label: "QuickCopy",
                set_xalign: 0.0,
                add_css_class: "title-1",
            },

            gtk::Box {
                set_orientation: gtk::Orientation::Horizontal,
                set_spacing: 12,

                #[local_ref]
                project_dropdown -> gtk::DropDown {},

                #[local_ref]
                pills_box -> gtk::Box {},
            },

            gtk::ScrolledWindow {
                set_vexpand: true,
                set_hexpand: true,
                #[local_ref]
                skills_box -> gtk::ListBox {}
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

        // Format pills: one radio-grouped toggle per ClientKind.
        let pills_box_widget = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
        let mut first_pill: Option<gtk4::ToggleButton> = None;
        for kind in ClientKind::ALL {
            let pill = gtk4::ToggleButton::new();
            pill.set_label(kind.label());
            pill.set_tooltip_text(Some(&format!(
                "Copy skill references in {} format",
                kind.label()
            )));
            match &first_pill {
                Some(first) => pill.set_group(Some(first)),
                None => pill.set_active(true),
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
            pills_box_widget.append(&pill);
        }

        let model = QuickCopy {
            source: init.source,
            projects,
            skills,
            client: ClientKind::ClaudeCode,
            status: String::new(),
            skills_list: skills_box_widget.clone(),
        };

        let project_dropdown = &project_dropdown_widget;
        let skills_box = &skills_box_widget;
        let pills_box = &pills_box_widget;
        let widgets = view_output!();

        // Accessibility: the dropdown has no visible label; the status
        // line is text (never colour-only) and ellipsises on overflow.
        project_dropdown.update_property(&[gtk4::accessible::Property::Label("Project")]);
        project_dropdown.set_tooltip_text(Some("Project to copy skills from"));
        widgets
            .status_label
            .set_ellipsize(gtk4::pango::EllipsizeMode::End);

        ComponentParts { model, widgets }
    }

    fn update(&mut self, msg: Self::Input, sender: ComponentSender<Self>) {
        match msg {
            QuickCopyMsg::ProjectChanged(index) => {
                self.skills = self.skills_for_project(index as usize);
                self.status.clear();
                fill_skills_list(&self.skills_list, &self.skills, sender.input_sender());
            }
            QuickCopyMsg::ClientSelected(client) => {
                self.client = client;
                self.status.clear();
            }
            QuickCopyMsg::CopySkill(skill_id) => {
                if let Some(skill) = self.skills.iter().find(|s| s.id == skill_id) {
                    let reference = reference_for(skill, self.client);
                    let result = self.source.copy(&reference);
                    self.status = copy_status_for(&result, &reference);
                }
            }
        }
    }
}
