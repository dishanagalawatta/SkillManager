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

use gtk4::prelude::*;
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
    /// Show a transient toast (forwarded component feedback).
    ShowToast(String),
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
    pub commands_source: Box<dyn crate::commands_model::CommandsSource>,
    pub packages_source: Box<dyn crate::updates::PackagesSource>,
    pub snap: Arc<dyn crate::library_model::SnapSource>,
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
    /// Sidebar buttons by page, synced (active + accent class) on
    /// every page change, including output-driven switches.
    nav_buttons: Vec<(Page, gtk4::ToggleButton)>,
    /// Toast overlay wrapping the stack (real handle assigned in init).
    toast_overlay: adw::ToastOverlay,
}

/// Shipped app icon name (installed by the .deb into
/// hicolor `*/apps/` at 16–512px).
pub const BRAND_ICON_APP: &str = "app.skillmanager.SkillManager";
/// Fallback when the app icon is not installed (dev runs from a
/// bare checkout): the previous symbolic gear.
pub const BRAND_ICON_FALLBACK: &str = "applications-system-symbolic";

/// Pure brand-icon selection: real app logo at 32px when the icon
/// theme provides it, else the symbolic gear at its previous size.
pub fn brand_icon_name(theme_has_app_icon: bool) -> (&'static str, i32) {
    if theme_has_app_icon {
        (BRAND_ICON_APP, 32)
    } else {
        (BRAND_ICON_FALLBACK, 16)
    }
}

/// Clamp a toast message to a displayable length: trim, and if the
/// text exceeds 110 chars, truncate at a char boundary to 110 chars
/// plus `…` (111 chars max). Applied to EVERY toast at the single
/// `ShowToast` choke point so no long absolute path or wrapped error
/// can produce a giant full-width toast (status lines keep the full
/// text). Pure — unit-tested incl. boundary and multibyte cases.
pub fn toast_text(msg: &str) -> String {
    let trimmed = msg.trim();
    if trimmed.chars().count() <= 110 {
        return trimmed.to_string();
    }
    let mut out: String = trimmed.chars().take(110).collect();
    out.push('…');
    out
}

/// Sidebar brand header: app icon tile + name + version caption.
/// Built imperatively (icon tiles stay out of `view!`). The icon is
/// resolved against the live icon theme at construction: the
/// shipped full-colour logo when installed, the symbolic gear
/// otherwise (never a broken-image glyph).
fn brand_block() -> gtk4::Box {
    let root = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
    let tile = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
    let has_app_icon = gtk4::IconTheme::default().has_icon(BRAND_ICON_APP);
    // Full-bleed logo carries its own background — no tile ground
    // behind it (that would double-frame the squircle). The tile
    // styling stays for the small symbolic fallback glyph.
    if !has_app_icon {
        tile.add_css_class("sm-icon-tile");
    }
    tile.set_valign(gtk4::Align::Center);
    let (icon_name, pixel_size) = brand_icon_name(has_app_icon);
    let icon = gtk4::Image::from_icon_name(icon_name);
    icon.set_pixel_size(pixel_size);
    icon.set_valign(gtk4::Align::Center);
    icon.set_accessible_role(gtk4::AccessibleRole::Presentation);
    tile.append(&icon);

    let texts = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    texts.set_hexpand(true);
    texts.set_valign(gtk4::Align::Center);
    let title = gtk4::Label::new(Some("SkillManager"));
    title.set_xalign(0.0);
    title.add_css_class("title-2");
    let version = gtk4::Label::new(Some(&format!("Version {}", env!("CARGO_PKG_VERSION"))));
    version.set_xalign(0.0);
    version.add_css_class("caption");
    version.add_css_class("sm-page-subtitle");
    texts.append(&title);
    texts.append(&version);

    root.append(&tile);
    root.append(&texts);
    root
}

/// One sidebar destination: icon+label toggle row. The label text is
/// the accessible name (also set explicitly); the icon is decorative.
fn nav_button(
    icon_name: &str,
    tint_class: &str,
    page: Page,
    active: bool,
    sender: &relm4::Sender<AppMsg>,
) -> gtk4::ToggleButton {
    let label = page.title();
    let button = gtk4::ToggleButton::new();
    let content = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
    let image = gtk4::Image::from_icon_name(icon_name);
    image.add_css_class(tint_class);
    image.set_valign(gtk4::Align::Center);
    image.set_accessible_role(gtk4::AccessibleRole::Presentation);
    let text = gtk4::Label::new(Some(label));
    text.set_xalign(0.0);
    text.set_hexpand(true);
    content.append(&image);
    content.append(&text);
    button.set_child(Some(&content));
    button.set_halign(gtk4::Align::Fill);
    button.set_tooltip_text(Some(label));
    button.update_property(&[gtk4::accessible::Property::Label(label)]);
    if active {
        button.set_active(true);
        button.add_css_class("sm-nav-selected");
    }
    let button_sender = sender.clone();
    button.connect_toggled(move |btn| {
        if btn.is_active() {
            button_sender.emit(AppMsg::SelectPage(page));
        }
    });
    button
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
            set_default_size: (1200, 760),

            adw::NavigationSplitView {
                set_sidebar_width_fraction: 0.2,
                set_min_sidebar_width: 180.0,
                set_max_sidebar_width: 300.0,
                #[wrap(Some)]
                set_sidebar = &adw::NavigationPage {
                    // Title kept (split-view naming + no
                    // "missing a title" warning) but hidden in the
                    // header bar: the brand block inside is the
                    // sidebar's visual header.
                    set_title: "Sections",

                    #[wrap(Some)]
                    set_child = &adw::ToolbarView {
                        add_top_bar = &adw::HeaderBar {
                            set_show_title: false,
                        },

                        #[wrap(Some)]
                        set_content = &gtk::Box {
                            set_orientation: gtk::Orientation::Vertical,
                            set_spacing: 6,
                            set_margin_all: 12,
                            add_css_class: "sm-sidebar",

                            #[local_ref]
                            brand_block -> gtk::Box {},

                            #[local_ref]
                            library_btn -> gtk::ToggleButton {},
                            #[local_ref]
                            quickcopy_btn -> gtk::ToggleButton {},
                            #[local_ref]
                            settings_btn -> gtk::ToggleButton {},
                            #[local_ref]
                            updates_btn -> gtk::ToggleButton {},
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
                            },
                        },
                        set_content: Some(&toast_overlay),
                    },
                },
            },
        },

        // No #[watch] visible-child here: Relm4 applies watched setters
        // at construction, before `init` registers the pages below,
        // which warned "Child name … not found". The visible child is
        // named imperatively in `init` (after registration) and on
        // every `SelectPage` in `update` via the model's stack handle.
        // AdwViewStack page switches animate by default in
        // libadwaita 1.5 (built-in crossfade). The
        // enable-transitions/transition-duration setters (and the
        // Squeezer transition-type enum) only exist from 1.7, so
        // there is nothing to configure at the 24.04 floor.
        stack = adw::ViewStack {
            set_focusable: true,
        },

        toast_overlay = adw::ToastOverlay {
            set_child: Some(&stack),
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
                snap: Arc::clone(&init.snap),
            })
            .forward(sender.input_sender(), |output| match output {
                crate::library::LibraryOutput::GoToSettings => AppMsg::SelectPage(Page::Settings),
                crate::library::LibraryOutput::Toast(text) => AppMsg::ShowToast(text),
            });

        let quick_copy = crate::quick_copy::QuickCopy::builder()
            .launch(crate::quick_copy::QuickCopyInit {
                source: init.quick_source,
                commands: init.commands_source,
            })
            .forward(sender.input_sender(), |output| match output {
                crate::quick_copy::QuickCopyOutput::Toast(text) => AppMsg::ShowToast(text),
            });

        let settings = crate::settings::Settings::builder()
            .launch(crate::settings::SettingsInit {
                source: init.settings_source,
                tasks: init.tasks_source,
                clipboard: Arc::clone(&init.clipboard),
            })
            .forward(sender.input_sender(), |output| match output {
                crate::settings::SettingsOutput::Toast(text) => AppMsg::ShowToast(text),
            });

        let updates = crate::updates::Updates::builder()
            .launch(crate::updates::UpdatesInit {
                source: init.updates_source,
                packages: init.packages_source,
            })
            .forward(sender.input_sender(), |output| match output {
                crate::updates::UpdatesOutput::Toast(text) => AppMsg::ShowToast(text),
            });

        // Sidebar brand + nav buttons (imperative icon+label rows).
        let brand_block_widget = brand_block();
        let nav_sender = sender.input_sender().clone();
        let library_btn_widget = nav_button(
            "folder-open-symbolic",
            "sm-nav-library",
            Page::Library,
            true,
            &nav_sender,
        );
        let quickcopy_btn_widget = nav_button(
            "edit-copy-symbolic",
            "sm-nav-quickcopy",
            Page::QuickCopy,
            false,
            &nav_sender,
        );
        let settings_btn_widget = nav_button(
            "preferences-system-symbolic",
            "sm-nav-settings",
            Page::Settings,
            false,
            &nav_sender,
        );
        let updates_btn_widget = nav_button(
            "software-update-available-symbolic",
            "sm-nav-updates",
            Page::Updates,
            false,
            &nav_sender,
        );

        let mut model = App {
            page: Page::Library,
            library,
            quick_copy,
            settings,
            updates,
            // Replaced with the real stack widget after `view_output!`.
            stack: adw::ViewStack::new(),
            toast_overlay: adw::ToastOverlay::new(),
            nav_buttons: Vec::new(),
        };

        let brand_block = &brand_block_widget;
        let library_btn = &library_btn_widget;
        let quickcopy_btn = &quickcopy_btn_widget;
        let settings_btn = &settings_btn_widget;
        let updates_btn = &updates_btn_widget;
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
        model.toast_overlay = widgets.toast_overlay.clone();
        model.stack.set_visible_child_name(model.page.name());

        // Radio-group the sidebar toggles so exactly one page is active
        // (and assistive tech reports a single checked destination).
        widgets.quickcopy_btn.set_group(Some(&widgets.library_btn));
        widgets.settings_btn.set_group(Some(&widgets.library_btn));
        widgets.updates_btn.set_group(Some(&widgets.library_btn));

        model.nav_buttons = vec![
            (Page::Library, widgets.library_btn.clone()),
            (Page::QuickCopy, widgets.quickcopy_btn.clone()),
            (Page::Settings, widgets.settings_btn.clone()),
            (Page::Updates, widgets.updates_btn.clone()),
        ];

        ComponentParts { model, widgets }
    }

    fn update(&mut self, msg: Self::Input, _sender: ComponentSender<Self>) {
        match msg {
            AppMsg::SelectPage(page) => {
                let changed = self.page != page;
                self.page = page;
                // The stack name always resolves: all pages were
                // registered in `init` before this handle was stored.
                self.stack.set_visible_child_name(page.name());
                if changed {
                    // Sync sidebar active state + accent (covers
                    // output-driven switches, e.g. Library's
                    // GoToSettings). The `changed` guard keeps the
                    // toggled->SelectPage echo from looping: the
                    // second pass finds the page unchanged.
                    for (button_page, button) in &self.nav_buttons {
                        let selected = *button_page == page;
                        button.set_active(selected);
                        if selected {
                            button.add_css_class("sm-nav-selected");
                        } else {
                            button.remove_css_class("sm-nav-selected");
                        }
                    }
                }
                if page == Page::Library {
                    // Re-read the inventory so skills indexed while on
                    // another page (e.g. Settings add/rescan) appear
                    // here without an app restart.
                    self.library
                        .sender()
                        .emit(crate::library::LibraryMsg::Refresh);
                }
            }
            AppMsg::ShowToast(text) => {
                let toast = adw::Toast::new(&toast_text(&text));
                toast.set_timeout(3);
                self.toast_overlay.add_toast(toast);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn toast_text_trims_and_clamps() {
        // Short passthrough (trimmed).
        assert_eq!(toast_text("  Copied: /x  "), "Copied: /x");
        assert_eq!(toast_text(""), "");
        // Exact boundary: 110 chars, no ellipsis.
        let exact = "a".repeat(110);
        assert_eq!(toast_text(&exact), exact);
        // One over: 110 chars + ellipsis = 111 chars total.
        let over = "a".repeat(111);
        let clamped = toast_text(&over);
        assert_eq!(clamped.chars().count(), 111);
        assert!(clamped.ends_with('…'));
        // Long path-style error (the original defect shape) clamps.
        let long_path = format!(
            "package destination already exists: /home/tester/.local/share/skill-manager/packages/{}",
            "x".repeat(60)
        );
        let clamped = toast_text(&long_path);
        assert!(clamped.chars().count() <= 111, "was: {clamped}");
        assert!(clamped.ends_with('…'));
        // Multibyte safe: counts chars, not bytes, no panic mid-char.
        let unicode = "é".repeat(150);
        let clamped = toast_text(&unicode);
        assert_eq!(clamped.chars().count(), 111);
        assert!(clamped.starts_with("éééé"));
    }

    #[test]
    fn brand_icon_prefers_shipped_logo_else_gear_fallback() {
        assert_eq!(brand_icon_name(true), ("app.skillmanager.SkillManager", 32));
        assert_eq!(brand_icon_name(false), ("applications-system-symbolic", 16));
    }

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
