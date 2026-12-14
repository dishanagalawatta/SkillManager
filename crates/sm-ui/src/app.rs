//! Root Relm4 component: the 04a application shell.
//!
//! Lane 04b/04c/04d: all four pages are real components (`library`,
//! `quick_copy`, `settings`, `updates`) hosted here via their
//! `Controller`s. What is meant to survive
//! from this module is the shell shape: `AdwApplicationWindow` +
//! `AdwHeaderBar` + `AdwNavigationSplitView` sidebar of labelled toggle
//! buttons driving an `AdwViewStack`, plus the `Theme` CSS installed at
//! startup.
//!
//! Accessibility spike-level: the window and header carry the
//! "SkillManager" title, every sidebar destination is a labelled toggle
//! button (never an icon-only button), the toggles form a radio group so
//! assistive tech sees one active page, and the stack/pages are focusable
//! widgets reachable by keyboard.

use std::sync::Arc;

use relm4::Controller;
use relm4::adw::prelude::*; // NavigationPage/ViewStack/HeaderBar setters used by view!
use relm4::prelude::*;

/// The four shell destinations, in sidebar order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Library,
    QuickCopy,
    Settings,
    Updates,
}

impl Page {
    /// All destinations in sidebar order (also the `AdwViewStack` order).
    pub const ALL: [Page; 4] = [
        Page::Library,
        Page::QuickCopy,
        Page::Settings,
        Page::Updates,
    ];

    /// Stable `AdwViewStack` child name.
    pub const fn name(self) -> &'static str {
        match self {
            Page::Library => "library",
            Page::QuickCopy => "quickcopy",
            Page::Settings => "settings",
            Page::Updates => "updates",
        }
    }

    /// Sidebar/header title — always a text label, never icon-only.
    pub const fn title(self) -> &'static str {
        match self {
            Page::Library => "Library",
            Page::QuickCopy => "QuickCopy",
            Page::Settings => "Settings",
            Page::Updates => "Updates",
        }
    }

    /// Large empty-state heading shown on the spike page.
    pub const fn heading(self) -> &'static str {
        match self {
            Page::Library => "Library",
            Page::QuickCopy => "QuickCopy",
            Page::Settings => "Settings",
            Page::Updates => "Updates",
        }
    }

    /// Large empty-state body line shown under the heading.
    pub const fn placeholder(self) -> &'static str {
        match self {
            Page::Library => {
                "Search and browse every discovered skill; inspect, star \
                 and archive from the side pane."
            }
            Page::QuickCopy => {
                "Pick a project and a client format, then copy a skill \
                 reference in one click."
            }
            Page::Settings => "Manage projects, keyboard shortcuts and project tasks.",
            Page::Updates => "See the app version and check for updates.",
        }
    }
}

#[derive(Debug)]
pub enum AppMsg {
    SelectPage(Page),
}

/// Root init payload: the page data sources plus the clipboard,
/// injected by `crate::run`. Production passes the Store-backed
/// sources (`store_source`) and the Wayland clipboard; demo fakes
/// remain available for tests/dev.
pub struct AppInit {
    pub source: Box<dyn crate::library_model::LibrarySource>,
    pub quick_source: Box<dyn crate::quick_copy_model::QuickCopySource>,
    pub settings_source: Box<dyn crate::settings_model::SettingsSource>,
    pub tasks_source: Box<dyn crate::tasks_model::TasksSource>,
    pub updates_source: Box<dyn crate::updates::UpdatesSource>,
    pub clipboard: Arc<dyn sm_domain::ClipboardPort>,
}

pub struct App {
    page: Page,
    /// Keeps the Library child component alive for the window's lifetime.
    library: Controller<crate::library::Library>,
    /// Keeps the QuickCopy child component alive likewise.
    quick_copy: Controller<crate::quick_copy::QuickCopy>,
    /// Keeps the Settings child component alive likewise.
    settings: Controller<crate::settings::Settings>,
    /// Keeps the Updates child component alive likewise.
    updates: Controller<crate::updates::Updates>,
    /// Handle to the view stack, driven imperatively from `update`
    /// (pages are registered in `init` before any child is named, so
    /// startup never warns about a missing child — see `init`).
    stack: adw::ViewStack,
}

#[relm4::component(pub)]
impl SimpleComponent for App {
    type Init = AppInit;
    type Input = AppMsg;
    type Output = ();

    view! {
        #[root]
        adw::ApplicationWindow {
            set_title: Some("SkillManager"),
            set_default_size: (1120, 720),

            adw::NavigationSplitView {
                #[wrap(Some)]
                set_sidebar = &adw::NavigationPage {
                    set_title: "Sections",

                    #[wrap(Some)]
                    set_child = &adw::ToolbarView {
                        add_top_bar = &adw::HeaderBar {},

                        #[wrap(Some)]
                        set_content = &gtk::Box {
                            set_orientation: gtk::Orientation::Vertical,
                            set_spacing: 6,
                            set_margin_all: 12,

                            gtk::Label {
                                set_label: "SkillManager",
                                set_xalign: 0.0,
                                add_css_class: "title-2",
                            },
                            gtk::Label {
                                set_label: "lane 04b shell",
                                set_xalign: 0.0,
                                add_css_class: "sm-page-subtitle",
                            },

                            #[name(library_btn)]
                            gtk::ToggleButton {
                                set_label: Page::Library.title(),
                                set_active: true,
                                set_tooltip_text: Some("Library"),
                                connect_toggled[sender] => move |btn| {
                                    if btn.is_active() {
                                        sender.input(AppMsg::SelectPage(Page::Library));
                                    }
                                },
                            },
                            #[name(quickcopy_btn)]
                            gtk::ToggleButton {
                                set_label: Page::QuickCopy.title(),
                                set_tooltip_text: Some("QuickCopy"),
                                connect_toggled[sender] => move |btn| {
                                    if btn.is_active() {
                                        sender.input(AppMsg::SelectPage(Page::QuickCopy));
                                    }
                                },
                            },
                            #[name(settings_btn)]
                            gtk::ToggleButton {
                                set_label: Page::Settings.title(),
                                set_tooltip_text: Some("Settings"),
                                connect_toggled[sender] => move |btn| {
                                    if btn.is_active() {
                                        sender.input(AppMsg::SelectPage(Page::Settings));
                                    }
                                },
                            },
                            #[name(updates_btn)]
                            gtk::ToggleButton {
                                set_label: Page::Updates.title(),
                                set_tooltip_text: Some("Updates"),
                                connect_toggled[sender] => move |btn| {
                                    if btn.is_active() {
                                        sender.input(AppMsg::SelectPage(Page::Updates));
                                    }
                                },
                            },
                        },
                    },
                },

                #[wrap(Some)]
                set_content = &adw::NavigationPage {
                    set_title: "SkillManager",

                    #[wrap(Some)]
                    set_child = &adw::ToolbarView {
                        add_top_bar = &adw::HeaderBar {
                            #[wrap(Some)]
                            set_title_widget = &adw::WindowTitle {
                                set_title: "SkillManager",
                                set_subtitle: "lane 04b shell",
                            },
                        },
                        set_content: Some(&stack),
                    },
                },
            },
        },

        // No #[watch] visible-child here: Relm4 applies watched setters
        // at construction, before `init` registers the pages below,
        // which warned "Child name … not found". The visible child is
        // named imperatively in `init` (after registration) and on
        // every `SelectPage` in `update` via the model's stack handle.
        stack = adw::ViewStack {
            set_focusable: true,
        },

        // --- Library page: real component (lane 04b), root widget
        // provided from init via its Controller (see below) ---
        #[local_ref]
        library_page -> gtk::Box {},

        // --- QuickCopy page: real component (lane 04c), root widget
        // provided from init via its Controller (see below) ---
        #[local_ref]
        quickcopy_page -> gtk::Box {},

        // --- Settings page: real component (lane 04d), root widget
        // provided from init via its Controller (see below) ---
        #[local_ref]
        settings_page -> gtk::Box {},

        // --- Updates page: real component (lane 04d), root widget
        // provided from init via its Controller (see below) ---
        #[local_ref]
        updates_page -> gtk::Box {},
    }

    fn init(
        init: Self::Init,
        _root: Self::Root,
        sender: ComponentSender<Self>,
    ) -> ComponentParts<Self> {
        crate::theme::install();

        // Lane 04b/04c/04d: launch the four real page components with
        // the injected sources/clipboard (see `AppInit`). The
        // Controllers are stored in the model (dropping one stops its
        // component) and their root widgets are handed to the view via
        // `#[local_ref]`.
        let library = crate::library::Library::builder()
            .launch(crate::library::LibraryInit {
                source: init.source,
                clipboard: Arc::clone(&init.clipboard),
            })
            .detach();

        let quick_copy = crate::quick_copy::QuickCopy::builder()
            .launch(crate::quick_copy::QuickCopyInit {
                source: init.quick_source,
            })
            .detach();

        let settings = crate::settings::Settings::builder()
            .launch(crate::settings::SettingsInit {
                source: init.settings_source,
                tasks: init.tasks_source,
                clipboard: Arc::clone(&init.clipboard),
            })
            .detach();

        let updates = crate::updates::Updates::builder()
            .launch(crate::updates::UpdatesInit {
                source: init.updates_source,
            })
            .detach();

        let mut model = App {
            page: Page::Library,
            library,
            quick_copy,
            settings,
            updates,
            // Replaced with the real stack widget after `view_output!`.
            stack: adw::ViewStack::new(),
        };

        let library_page_widget = model.library.widget().clone();
        let library_page = &library_page_widget;
        let quickcopy_page_widget = model.quick_copy.widget().clone();
        let quickcopy_page = &quickcopy_page_widget;
        let settings_page_widget = model.settings.widget().clone();
        let settings_page = &settings_page_widget;
        let updates_page_widget = model.updates.widget().clone();
        let updates_page = &updates_page_widget;

        let widgets = view_output!();

        // Register the four pages with the stack. Done imperatively
        // (`add_named` + page title) because libadwaita 1.5 has no
        // `add_titled_named` — that binding needs a newer libadwaita.
        for (child, page) in [
            (&widgets.library_page, Page::Library),
            (&widgets.quickcopy_page, Page::QuickCopy),
            (&widgets.settings_page, Page::Settings),
            (&widgets.updates_page, Page::Updates),
        ] {
            widgets
                .stack
                .add_named(child, Some(page.name()))
                .set_title(Some(page.title()));
        }

        // Only now — with every page registered — name the initial
        // visible child. This is what keeps startup warning-free:
        // the name provably exists when it is set.
        model.stack = widgets.stack.clone();
        model.stack.set_visible_child_name(model.page.name());

        // Radio-group the sidebar toggles so exactly one page is active
        // (and assistive tech reports a single checked destination).
        widgets.quickcopy_btn.set_group(Some(&widgets.library_btn));
        widgets.settings_btn.set_group(Some(&widgets.library_btn));
        widgets.updates_btn.set_group(Some(&widgets.library_btn));

        ComponentParts { model, widgets }
    }

    fn update(&mut self, msg: Self::Input, _sender: ComponentSender<Self>) {
        match msg {
            AppMsg::SelectPage(page) => {
                self.page = page;
                // The stack name always resolves: all pages were
                // registered in `init` before this handle was stored.
                self.stack.set_visible_child_name(page.name());
                if page == Page::Library {
                    // Re-read the inventory so skills indexed while on
                    // another page (e.g. Settings add/rescan) appear
                    // here without an app restart.
                    self.library
                        .sender()
                        .emit(crate::library::LibraryMsg::Refresh);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn four_destinations_in_sidebar_order() {
        assert_eq!(Page::ALL.len(), 4);
        assert_eq!(
            Page::ALL,
            [
                Page::Library,
                Page::QuickCopy,
                Page::Settings,
                Page::Updates
            ]
        );
    }

    #[test]
    fn page_names_and_titles_are_unique_and_labelled() {
        let names: HashSet<&str> = Page::ALL.iter().map(|p| p.name()).collect();
        let titles: HashSet<&str> = Page::ALL.iter().map(|p| p.title()).collect();
        assert_eq!(names.len(), 4);
        assert_eq!(titles.len(), 4);
        for page in Page::ALL {
            assert!(!page.title().is_empty());
            assert!(!page.heading().is_empty());
            assert!(!page.placeholder().is_empty());
        }
    }

    #[test]
    fn library_placeholder_describes_real_view() {
        assert!(Page::Library.placeholder().contains("Search"));
        assert!(!Page::Library.placeholder().contains("SPIKE"));
    }

    #[test]
    fn quickcopy_placeholder_describes_real_view() {
        assert!(Page::QuickCopy.placeholder().contains("copy"));
        assert!(!Page::QuickCopy.placeholder().contains("Placeholder"));
    }

    #[test]
    fn settings_and_updates_placeholders_describe_real_views() {
        assert!(Page::Settings.placeholder().contains("projects"));
        assert!(Page::Updates.placeholder().contains("version"));
        assert!(!Page::Settings.placeholder().contains("Placeholder"));
        assert!(!Page::Updates.placeholder().contains("Placeholder"));
    }
}
