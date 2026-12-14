//! Updates page (lane 04d, spec F11) — deliberately minimal and
//! honest: it shows the app name/version and a "Check for Updates"
//! button whose status line explains that update checks arrive with
//! the packaging lane. No pretend network behaviour.
//!
//! The version comes from the tiny [`UpdatesSource`] trait rather
//! than reusing `SettingsSource`: the Updates page needs nothing from
//! the projects machinery, and `StoreSettingsSource` (production) and
//! `InMemorySettingsSource` (demo) both implement this trait alongside
//! `SettingsSource`, so `sm-app` composition constructs the
//! Store-backed impl twice over the same `Arc<Store>` (cheap — the
//! store handle itself is shared).

use gtk4::prelude::*;
use relm4::prelude::*;

/// Just enough for this page: the running app's version string.
pub trait UpdatesSource {
    fn app_version(&self) -> String;
}

/// Status text shown when "Check for Updates" is clicked. Pure
/// helper so the copy is unit-testable and single-sourced.
pub fn updates_status_text() -> &'static str {
    "Update checks arrive with the packaging lane."
}

/// Initialisation payload: the version source.
pub struct UpdatesInit {
    pub source: Box<dyn UpdatesSource>,
}

#[derive(Debug)]
pub enum UpdatesMsg {
    CheckClicked,
}

pub struct Updates {
    version_text: String,
    status: String,
}

#[relm4::component(pub)]
impl SimpleComponent for Updates {
    type Init = UpdatesInit;
    type Input = UpdatesMsg;
    type Output = ();

    view! {
        gtk::Box {
            set_orientation: gtk::Orientation::Vertical,
            set_spacing: 12,
            set_margin_all: 18,
            set_focusable: true,

            gtk::Label {
                set_label: "Updates",
                set_xalign: 0.0,
                add_css_class: "title-1",
            },

            gtk::Label {
                set_label: &model.version_text,
                set_xalign: 0.0,
                add_css_class: "sm-page-subtitle",
            },

            gtk::Button {
                set_label: "Check for Updates",
                set_halign: gtk::Align::Start,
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
                set_xalign: 0.0,
                set_wrap: true,
                set_selectable: true,
                add_css_class: "sm-page-subtitle",
            },
        }
    }

    fn init(
        init: Self::Init,
        _root: Self::Root,
        // Named `sender` (not `_sender`): the view! macro binds it.
        sender: ComponentSender<Self>,
    ) -> ComponentParts<Self> {
        let _ = &sender;
        let model = Updates {
            version_text: format!("SkillManager {}", init.source.app_version()),
            status: String::new(),
        };
        let widgets = view_output!();
        ComponentParts { model, widgets }
    }

    fn update(&mut self, msg: Self::Input, _sender: ComponentSender<Self>) {
        match msg {
            UpdatesMsg::CheckClicked => {
                self.status = updates_status_text().to_string();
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
}
