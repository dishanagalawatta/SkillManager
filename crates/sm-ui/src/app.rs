//! Root Relm4 component: the 04a application shell.
//!
//! Lane 04b/04c/04d: all four pages are real components (`library`,
//! `quick_copy`, `settings`, `updates`) hosted here via their
//! `Controller`s. What is meant to survive
//! from this module is the shell shape: `AdwApplicationWindow` +
//! `AdwToolbarView` whose header bar carries the brand block and
//! four labelled nav pills (radio-grouped toggle buttons) driving
//! an `AdwViewStack`, plus the `Theme` CSS installed at startup.
//! (The Library page keeps its own internal adaptive split; the
//! app shell itself is a flat top bar.)
//!
//! Accessibility spike-level: the window and header carry the
//! "SkillManager" title, every header destination is a labelled toggle
//! button (never an icon-only button), the toggles form a radio group so
//! assistive tech sees one active page, and the stack/pages are focusable
//! widgets reachable by keyboard.

use std::path::PathBuf;
use std::sync::Arc;

use gtk4::prelude::*;
use relm4::Controller;
use relm4::prelude::*;

/// The four shell destinations, in header order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Library,
    QuickCopy,
    Settings,
    Updates,
}

impl Page {
    /// All destinations in header order (also the `AdwViewStack` order).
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

    /// Header pill title — always a text label, never icon-only.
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

    /// Parse a persisted page name (see `name()`); unknown -> None.
    pub fn from_name(name: &str) -> Option<Page> {
        Self::ALL.iter().copied().find(|p| p.name() == name)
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

#[derive(Debug, Clone)]
pub enum AppMsg {
    SelectPage(Page),
    /// Show a transient toast (forwarded component feedback).
    ShowToast(String),
    /// QuickCopy heading "Snap" button: open the Snap-to-Project dialog
    /// via the Library component (which owns the snap service wiring).
    OpenSnap,
    /// Ctrl+F: go to Library and focus its search entry.
    FocusSearch,
    /// F5: refresh the Library inventory.
    RefreshLibrary,
    /// Ctrl+T: cycle appearance System -> Dark -> Light.
    CycleAppearance,
    /// Escape (global fallback): clear Library search when visible.
    ClearSearch,
    /// Density changed in Settings: forward to the Library list.
    CompactRowsChanged(bool),
    /// Project roots changed (Settings add/remove): rebuild the watcher.
    WatcherRootsChanged(Vec<PathBuf>),
    /// Periodic watcher poll (1000ms local timeout).
    PollWatcher,
}

/// Watcher bootstrap supplied by the integrator: initial roots to
/// watch. An empty `roots` means "derive from the configured
/// projects" (shell reads them via its settings handle at init).
/// `None` at the AppInit level disables watching entirely.
#[derive(Debug, Clone, Default)]
pub struct WatcherInit {
    pub roots: Vec<PathBuf>,
}

/// Decide whether a watcher rebuild is needed (roots changed).
/// Pure — unit-tested.
pub fn watcher_rebuild_needed(current: &[PathBuf], next: &[PathBuf]) -> bool {
    current != next
}

/// Project paths -> watcher roots: drop empties, de-duplicate keeping
/// first-seen order. Pure — unit-tested.
pub fn watcher_roots_from_paths<'a>(paths: impl Iterator<Item = &'a str>) -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = Vec::new();
    for path in paths {
        if path.trim().is_empty() {
            continue;
        }
        let candidate = PathBuf::from(path);
        if !roots.contains(&candidate) {
            roots.push(candidate);
        }
    }
    roots
}

/// Next appearance in the Ctrl+T cycle: system -> dark -> light ->
/// system. Unknown values reset to `system`. Pure.
pub fn appearance_next(current: &str) -> &'static str {
    match current {
        "system" => "dark",
        "dark" => "light",
        "light" => "system",
        _ => "system",
    }
}

/// Apply an appearance value (`system`|`light`|`dark`) via the
/// libadwaita style manager (unknown values follow the system).
pub fn apply_appearance(value: &str) {
    let scheme = match value {
        "dark" => adw::ColorScheme::ForceDark,
        "light" => adw::ColorScheme::ForceLight,
        _ => adw::ColorScheme::Default,
    };
    adw::StyleManager::default().set_color_scheme(scheme);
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
    /// Separate SettingsSource handle for window-state/appearance/
    /// last-page persistence owned by the shell itself (the Settings
    /// page holds its own instance over the same store).
    pub window_source: Box<dyn crate::settings_model::SettingsSource>,
    /// System-wide hotkey port (portal-backed in production).
    pub hotkeys: Arc<dyn sm_domain::HotkeyPort>,
    pub snap: Arc<dyn crate::library_model::SnapSource>,
    pub initial: crate::InitialAction,
    pub clipboard: Arc<dyn sm_domain::ClipboardPort>,
    /// Filesystem watcher bootstrap (`None` = watching disabled).
    pub watcher: Option<WatcherInit>,
    /// Opens/reveals skill files in the desktop file manager.
    pub opener: Arc<dyn sm_domain::OpenerPort>,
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
    /// Currently showing toast, if any. A new toast dismisses the
    /// previous one first, matching the design's single-overlay model
    /// (the overlay would otherwise queue toasts back-to-back).
    current_toast: Option<adw::Toast>,
    /// Shell-owned settings handle (window state, appearance, last page).
    window_source: std::rc::Rc<std::cell::RefCell<Box<dyn crate::settings_model::SettingsSource>>>,
    appearance: String,
    /// Live filesystem watcher + notice receiver (dropped/rebuilt on
    /// project-root changes).
    watcher: Option<(
        sm_core::watcher::ProjectWatcher,
        std::sync::mpsc::Receiver<sm_core::watcher::RefreshNotice>,
    )>,
    watcher_roots: Vec<PathBuf>,
    hotkeys: Arc<dyn sm_domain::HotkeyPort>,
    /// Persistent banner under the header while the watcher is off.
    watcher_banner: adw::Banner,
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

/// Persistent banner shown while filesystem watching is off: the
/// durable counterpart to the one-shot failure toast (GNOME HIG:
/// never rely on transient notifications alone).
pub const WATCHING_OFF_BANNER: &str =
    "File watching is off — new skills appear after you rescan a project.";

/// Toast copy when starting/restarting the watcher fails (action
/// named first, matching the other failure strings).
pub fn watcher_failure_toast(error: &str) -> String {
    format!("File watching failed: {error}")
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

/// Apply a persisted UI font family via `GtkSettings`
/// (`gtk-font-name`, the standard mechanism — verified present in
/// GTK 4.14). Empty restores the value captured before our first
/// change (the platform default). No-op without a display.
pub fn apply_font_family(family: &str) {
    use std::sync::OnceLock;
    static DEFAULT_FONT: OnceLock<String> = OnceLock::new();
    let Some(settings) = gtk4::Settings::default() else {
        return;
    };
    // Capture the platform default BEFORE any change (first call).
    let captured = DEFAULT_FONT.get_or_init(|| settings.property::<String>("gtk-font-name"));
    let trimmed = family.trim();
    if trimmed.is_empty() {
        settings.set_property("gtk-font-name", captured.as_str());
    } else {
        settings.set_property(
            "gtk-font-name",
            crate::settings_model::font_name_value(trimmed),
        );
    }
}

/// Install window keyboard shortcuts from the persisted bindings
/// (`(action_key, stored_trigger, msg)` per rebindable action):
/// Alt+1..4 page switch (QuickCopy/Library/Updates/Settings — the
/// legacy order), Ctrl+F search focus, F5 Library refresh, Ctrl+T
/// appearance cycle. An unparseable stored trigger falls back to
/// the action's default. Escape (clear Library search) is always
/// bound and not rebindable; the entry's own stop-search consumes
/// Esc first when focused.
fn install_shortcuts(
    root: &gtk4::Window,
    sender: &relm4::Sender<AppMsg>,
    bindings: &[(&'static str, String, AppMsg)],
) {
    let controller = gtk4::ShortcutController::new();
    controller.set_scope(gtk4::ShortcutScope::Managed);
    let mut shortcuts: Vec<(String, AppMsg)> = bindings
        .iter()
        .map(|(key, stored, msg)| {
            let resolved = if gtk4::ShortcutTrigger::parse_string(stored).is_some() {
                stored.clone()
            } else {
                crate::settings_model::default_shortcut(key)
                    .unwrap_or_default()
                    .to_string()
            };
            (resolved, msg.clone())
        })
        .collect();
    shortcuts.push(("Escape".to_string(), AppMsg::ClearSearch));
    for (trigger_str, msg) in shortcuts {
        let Some(trigger) = gtk4::ShortcutTrigger::parse_string(&trigger_str) else {
            continue;
        };
        let msg_sender = sender.clone();
        let action = gtk4::CallbackAction::new(move |_widget, _args| {
            msg_sender.emit(msg.clone());
            gtk4::glib::Propagation::Stop
        });
        controller.add_shortcut(gtk4::Shortcut::new(Some(trigger), Some(action)));
    }
    root.add_controller(controller);
}

/// Persist current window geometry now (synchronous).
fn save_window_state_now(
    window: &gtk4::Window,
    source: &std::rc::Rc<std::cell::RefCell<Box<dyn crate::settings_model::SettingsSource>>>,
) {
    let _ = source.borrow_mut().save_window_state(
        window.default_width(),
        window.default_height(),
        window.is_maximized(),
    );
}

/// Debounced save: bursts of resize notifications collapse into one
/// write 500ms after the last change.
fn schedule_window_save(
    window: gtk4::Window,
    source: std::rc::Rc<std::cell::RefCell<Box<dyn crate::settings_model::SettingsSource>>>,
    pending: std::rc::Rc<std::cell::RefCell<Option<gtk4::glib::SourceId>>>,
) {
    if let Some(id) = pending.borrow_mut().take() {
        id.remove();
    }
    let save_window = window.clone();
    let save_source = std::rc::Rc::clone(&source);
    let save_pending = std::rc::Rc::clone(&pending);
    let id = gtk4::glib::timeout_add_local_once(std::time::Duration::from_millis(500), move || {
        save_window_state_now(&save_window, &save_source);
        *save_pending.borrow_mut() = None;
    });
    *pending.borrow_mut() = Some(id);
}

impl App {
    fn show_toast(&mut self, text: &str) {
        // Single-toast model (verified design): dismiss the showing
        // toast before adding the new one instead of queueing behind
        // it. Dismissing an already-timed-out toast is a no-op.
        if let Some(previous) = self.current_toast.take() {
            previous.dismiss();
        }
        let toast = adw::Toast::new(&toast_text(text));
        toast.set_timeout(3);
        self.toast_overlay.add_toast(toast.clone());
        self.current_toast = Some(toast);
    }

    /// Show or hide the persistent watching-off banner (tooltip
    /// carries the concrete error when there is one).
    fn show_watcher_banner(&self, revealed: bool, detail: Option<&str>) {
        if revealed {
            self.watcher_banner.set_title(WATCHING_OFF_BANNER);
            self.watcher_banner.set_tooltip_text(detail);
        } else {
            self.watcher_banner.set_tooltip_text(None);
        }
        self.watcher_banner.set_revealed(revealed);
    }

    /// (Re)start the filesystem watcher with `roots` (dropping the old
    /// watcher first). Failures toast, reveal the persistent banner
    /// and continue without watching; a successful rebuild hides the
    /// banner.
    fn rebuild_watcher(&mut self, roots: Vec<PathBuf>) {
        if !watcher_rebuild_needed(&self.watcher_roots, &roots) && self.watcher.is_some() {
            return;
        }
        self.watcher = None;
        self.watcher_roots = roots.clone();
        match sm_core::watcher::start_watching(roots) {
            Ok(pair) => {
                self.watcher = Some(pair);
                self.show_watcher_banner(false, None);
            }
            Err(error) => {
                let error_text = error.to_string();
                self.show_watcher_banner(true, Some(&error_text));
                self.show_toast(&watcher_failure_toast(&error_text));
            }
        }
    }

    /// Single page-switch path (header pills, shortcuts, outputs):
    /// stack + header-pills sync + last-page persistence +
    /// refresh-on-navigate for the source-backed pages.
    fn select_page(&mut self, page: Page) {
        let changed = self.page != page;
        self.page = page;
        // The stack name always resolves: all pages were
        // registered in `init` before this handle was stored.
        self.stack.set_visible_child_name(page.name());
        let _ = self.window_source.borrow_mut().save_last_page(page.name());
        if changed {
            // Sync header pill active state + accent (covers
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
        if page == Page::QuickCopy {
            // Same refresh-on-navigate as Library: projects/skills/
            // commands indexed while elsewhere must show up here.
            self.quick_copy
                .sender()
                .emit(crate::quick_copy::QuickCopyMsg::Refresh);
        }
        if page == Page::Updates {
            self.updates
                .sender()
                .emit(crate::updates::UpdatesMsg::Refresh);
        }
    }
}

/// Header brand block: app icon tile + name + version caption.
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
    texts.set_valign(gtk4::Align::Center);
    let title = gtk4::Label::new(Some("SkillManager"));
    title.set_xalign(0.0);
    title.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    title.add_css_class("title-2");
    title.add_css_class("sm-brand-title");
    let version = gtk4::Label::new(Some(&format!("Version {}", env!("CARGO_PKG_VERSION"))));
    version.set_xalign(0.0);
    version.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    version.add_css_class("caption");
    version.add_css_class("sm-page-subtitle");
    texts.append(&title);
    texts.append(&version);

    root.append(&tile);
    root.append(&texts);
    root
}

/// One header destination pill: icon+label toggle. The label text is
/// the accessible name (also set explicitly); the icon is decorative.
/// The label ellipsizes first at narrow widths so the header row
/// squeezes instead of overflowing.
fn nav_button(
    icon_name: &str,
    tint_class: &str,
    page: Page,
    active: bool,
    sender: &relm4::Sender<AppMsg>,
) -> gtk4::ToggleButton {
    let label = page.title();
    let button = gtk4::ToggleButton::new();
    button.add_css_class("sm-nav-button");
    let content = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
    let image = gtk4::Image::from_icon_name(icon_name);
    image.add_css_class(tint_class);
    image.set_valign(gtk4::Align::Center);
    image.set_accessible_role(gtk4::AccessibleRole::Presentation);
    let text = gtk4::Label::new(Some(label));
    text.set_xalign(0.0);
    text.set_hexpand(true);
    text.set_ellipsize(gtk4::pango::EllipsizeMode::End);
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
            set_default_size: (1280, 800),
            add_css_class: "sm-app-window",

            #[name(app_toolbar)]
            adw::ToolbarView {
                // Top bar (brand + nav pills) is added imperatively
                // in `init` after view_output! (the header widgets
                // are built imperatively); content is the toast
                // overlay over the page stack.
                set_content: Some(&toast_overlay),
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
        library_page -> adw::NavigationSplitView {},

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
        root: Self::Root,
        sender: ComponentSender<Self>,
    ) -> ComponentParts<Self> {
        crate::theme::install();

        // Shell-owned settings handle + persisted appearance (applied
        // before any page renders so first frame is already themed).
        let window_source: std::rc::Rc<
            std::cell::RefCell<Box<dyn crate::settings_model::SettingsSource>>,
        > = std::rc::Rc::new(std::cell::RefCell::new(init.window_source));
        let appearance = window_source.borrow().appearance();
        apply_appearance(&appearance);
        // Persisted accent + font (applied before first frame).
        crate::theme::apply_accent(&window_source.borrow().accent());
        apply_font_family(&window_source.borrow().font_family());
        // System-wide hotkeys (portal): register persisted triggers.
        // Errors toast once widgets exist (only when the port claims
        // availability — an unavailable port keeps the Settings
        // guidance text accurate by design).
        let hotkey_register_error = if init.hotkeys.is_available() {
            let mut first_error: Option<String> = None;
            for (action, _, _) in crate::settings_model::GLOBAL_HOTKEY_ACTIONS {
                if let Some(id) = crate::settings_model::global_hotkey_id(action) {
                    let trigger = window_source.borrow().global_hotkey(action);
                    if let Err(error) = init.hotkeys.register(id, &trigger)
                        && first_error.is_none()
                    {
                        first_error = Some(error.to_string());
                    }
                }
            }
            first_error
        } else {
            None
        };
        let initial_compact_rows = window_source.borrow().compact_rows();
        // Persisted shortcut bindings for the window controller
        // (invalid stored triggers fall back to defaults there).
        let shortcut_bindings: Vec<(&'static str, String, AppMsg)> =
            crate::settings_model::SHORTCUT_ACTIONS
                .iter()
                .map(|(key, _, _)| {
                    let msg = match *key {
                        "library" => AppMsg::SelectPage(Page::Library),
                        "quickcopy" => AppMsg::SelectPage(Page::QuickCopy),
                        "updates" => AppMsg::SelectPage(Page::Updates),
                        "settings" => AppMsg::SelectPage(Page::Settings),
                        "focus_search" => AppMsg::FocusSearch,
                        "refresh_library" => AppMsg::RefreshLibrary,
                        "cycle_theme" => AppMsg::CycleAppearance,
                        _ => AppMsg::RefreshLibrary,
                    };
                    (*key, window_source.borrow().shortcut(key), msg)
                })
                .collect();

        // Filesystem watcher bootstrap: explicit roots win; an empty
        // list derives roots from the configured projects. Start
        // failures are stashed and toasted once widgets exist below.
        let (initial_watcher, initial_watcher_roots, watcher_error) = match &init.watcher {
            None => (None, Vec::new(), None),
            Some(watcher_init) => {
                let roots = if watcher_init.roots.is_empty() {
                    let projects = window_source.borrow().projects();
                    let source_paths = window_source.borrow().sources();
                    watcher_roots_from_paths(
                        projects
                            .iter()
                            .map(|p| p.path.as_str())
                            .chain(source_paths.iter().map(|s| s.as_str())),
                    )
                } else {
                    watcher_init.roots.clone()
                };
                match sm_core::watcher::start_watching(roots.clone()) {
                    Ok(pair) => (Some(pair), roots, None),
                    Err(error) => (None, roots, Some(error.to_string())),
                }
            }
        };

        // Initial page: explicit InitialAction (except Library, the
        // normal-launch default) overrides the persisted last page.
        let explicit_page = match init.initial {
            crate::InitialAction::Library | crate::InitialAction::Snap => None,
            crate::InitialAction::QuickCopy => Some(Page::QuickCopy),
            crate::InitialAction::Settings => Some(Page::Settings),
            crate::InitialAction::Updates => Some(Page::Updates),
        };
        let open_snap_on_launch = matches!(init.initial, crate::InitialAction::Snap);
        let restored_page = window_source
            .borrow()
            .last_page()
            .and_then(|name| Page::from_name(&name));
        let initial_page = explicit_page.or(restored_page).unwrap_or(Page::Library);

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
                compact_rows: initial_compact_rows,
                opener: Arc::clone(&init.opener),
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
                crate::quick_copy::QuickCopyOutput::OpenSnap => AppMsg::OpenSnap,
            });

        let settings = crate::settings::Settings::builder()
            .launch(crate::settings::SettingsInit {
                source: init.settings_source,
                tasks: init.tasks_source,
                clipboard: Arc::clone(&init.clipboard),
            })
            .forward(sender.input_sender(), |output| match output {
                crate::settings::SettingsOutput::Toast(text) => AppMsg::ShowToast(text),
                crate::settings::SettingsOutput::ProjectsChanged(roots) => {
                    AppMsg::WatcherRootsChanged(roots)
                }
                crate::settings::SettingsOutput::CompactRowsChanged(compact) => {
                    AppMsg::CompactRowsChanged(compact)
                }
            });

        let updates = crate::updates::Updates::builder()
            .launch(crate::updates::UpdatesInit {
                source: init.updates_source,
                packages: init.packages_source,
                opener: Arc::clone(&init.opener),
            })
            .forward(sender.input_sender(), |output| match output {
                crate::updates::UpdatesOutput::Toast(text) => AppMsg::ShowToast(text),
            });

        // Header brand + nav pills (imperative icon+label toggles).
        let brand_block_widget = brand_block();
        let nav_sender = sender.input_sender().clone();
        let library_btn_widget = nav_button(
            "folder-open-symbolic",
            "sm-nav-library",
            Page::Library,
            initial_page == Page::Library,
            &nav_sender,
        );
        let quickcopy_btn_widget = nav_button(
            "edit-copy-symbolic",
            "sm-nav-quickcopy",
            Page::QuickCopy,
            initial_page == Page::QuickCopy,
            &nav_sender,
        );
        let settings_btn_widget = nav_button(
            "preferences-system-symbolic",
            "sm-nav-settings",
            Page::Settings,
            initial_page == Page::Settings,
            &nav_sender,
        );
        let updates_btn_widget = nav_button(
            "software-update-available-symbolic",
            "sm-nav-updates",
            Page::Updates,
            initial_page == Page::Updates,
            &nav_sender,
        );

        let watcher_banner = adw::Banner::new(WATCHING_OFF_BANNER);
        watcher_banner.set_revealed(false);
        watcher_banner.add_css_class("sm-watching-banner");

        let mut model = App {
            page: initial_page,
            library,
            quick_copy,
            settings,
            updates,
            // Replaced with the real stack widget after `view_output!`.
            stack: adw::ViewStack::new(),
            toast_overlay: adw::ToastOverlay::new(),
            current_toast: None,
            nav_buttons: Vec::new(),
            window_source: std::rc::Rc::clone(&window_source),
            appearance,
            watcher: initial_watcher,
            watcher_roots: initial_watcher_roots,
            hotkeys: Arc::clone(&init.hotkeys),
            watcher_banner: watcher_banner.clone(),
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
        let pages: [(&gtk4::Widget, Page); 4] = [
            (widgets.library_page.upcast_ref(), Page::Library),
            (widgets.quickcopy_page.upcast_ref(), Page::QuickCopy),
            (widgets.settings_page.upcast_ref(), Page::Settings),
            (widgets.updates_page.upcast_ref(), Page::Updates),
        ];
        for (child, page) in pages {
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

        // Assemble the top bar: brand block (start), then the four
        // nav pills in one box (start, 12px after the brand).
        // Window controls stay the header bar's own end-side widgets.
        {
            let nav_box = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
            nav_box.set_margin_start(12);
            nav_box.append(&library_btn_widget);
            nav_box.append(&quickcopy_btn_widget);
            nav_box.append(&settings_btn_widget);
            nav_box.append(&updates_btn_widget);

            let header_bar = adw::HeaderBar::new();
            header_bar.set_show_title(false);
            header_bar.add_css_class("sm-header-bar");
            header_bar.pack_start(&brand_block_widget);
            header_bar.pack_start(&nav_box);

            widgets.app_toolbar.add_top_bar(&header_bar);
            // Added after the header so it renders directly below it
            // (AdwToolbarView stacks top bars in insertion order).
            widgets.app_toolbar.add_top_bar(&watcher_banner);
        }

        // Radio-group the header pills so exactly one page is active
        // (and assistive tech reports a single checked destination).
        quickcopy_btn_widget.set_group(Some(&library_btn_widget));
        settings_btn_widget.set_group(Some(&library_btn_widget));
        updates_btn_widget.set_group(Some(&library_btn_widget));

        model.nav_buttons = vec![
            (Page::Library, library_btn_widget.clone()),
            (Page::QuickCopy, quickcopy_btn_widget.clone()),
            (Page::Settings, settings_btn_widget.clone()),
            (Page::Updates, updates_btn_widget.clone()),
        ];

        // Window state restore + persistence wiring.
        let root_window: gtk4::Window = root.clone().upcast();
        {
            let (stored_w, stored_h, stored_max) = window_source.borrow().window_state();
            if let (Some(w), Some(h)) = (stored_w, stored_h) {
                root.set_default_size(w, h);
            }
            if stored_max {
                root.maximize();
            }
        }
        install_shortcuts(&root_window, sender.input_sender(), &shortcut_bindings);

        // Watcher startup failure (if any) + notice polling: 1s local
        // timeout for the model's lifetime (intentionally never
        // removed — the source lives as long as the app).
        if let Some(error) = &watcher_error {
            model.show_watcher_banner(true, Some(error));
            model.show_toast(&watcher_failure_toast(error));
        }
        if let Some(error) = &hotkey_register_error {
            model.show_toast(&format!("Global hotkeys unavailable: {error}"));
        }
        if model.watcher.is_some() || model.hotkeys.is_available() {
            let poll_sender = sender.input_sender().clone();
            gtk4::glib::timeout_add_local(std::time::Duration::from_millis(1000), move || {
                poll_sender.emit(AppMsg::PollWatcher);
                gtk4::glib::ControlFlow::Continue
            });
        }
        {
            let pending: std::rc::Rc<std::cell::RefCell<Option<gtk4::glib::SourceId>>> =
                std::rc::Rc::new(std::cell::RefCell::new(None));
            for property in ["default-width", "default-height", "maximized"] {
                let window = root_window.clone();
                let source = std::rc::Rc::clone(&window_source);
                let pending = std::rc::Rc::clone(&pending);
                root_window.connect_notify_local(Some(property), move |_, _| {
                    schedule_window_save(window.clone(), source.clone(), pending.clone());
                });
            }
            let source = std::rc::Rc::clone(&window_source);
            let pending = std::rc::Rc::clone(&pending);
            root_window.connect_close_request(move |window| {
                if let Some(id) = pending.borrow_mut().take() {
                    id.remove();
                }
                save_window_state_now(window, &source);
                gtk4::glib::Propagation::Proceed
            });
        }

        if open_snap_on_launch {
            model
                .library
                .sender()
                .emit(crate::library::LibraryMsg::OpenSnapDialog);
        }

        ComponentParts { model, widgets }
    }

    fn update(&mut self, msg: Self::Input, _sender: ComponentSender<Self>) {
        match msg {
            AppMsg::SelectPage(page) => self.select_page(page),
            AppMsg::ShowToast(text) => self.show_toast(&text),
            AppMsg::OpenSnap => {
                self.library
                    .sender()
                    .emit(crate::library::LibraryMsg::OpenSnapDialog);
            }
            AppMsg::WatcherRootsChanged(roots) => {
                self.rebuild_watcher(roots);
            }
            AppMsg::CompactRowsChanged(compact) => {
                self.library
                    .sender()
                    .emit(crate::library::LibraryMsg::SetCompactRows(compact));
            }
            AppMsg::PollWatcher => {
                // System-wide hotkey activations first.
                for event in self.hotkeys.drain_events() {
                    match event.id.as_str() {
                        "snap" => {
                            self.library
                                .sender()
                                .emit(crate::library::LibraryMsg::OpenSnapDialog);
                        }
                        "library" => self.select_page(Page::Library),
                        "quickcopy" => self.select_page(Page::QuickCopy),
                        _ => {}
                    }
                }
                // Drain every pending notice, then one refresh+toast.
                let mut noticed = false;
                let mut disconnected = false;
                if let Some((_watcher, receiver)) = &self.watcher {
                    loop {
                        match receiver.try_recv() {
                            Ok(_notice) => noticed = true,
                            Err(std::sync::mpsc::TryRecvError::Empty) => break,
                            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                                disconnected = true;
                                break;
                            }
                        }
                    }
                }
                if disconnected {
                    self.watcher = None;
                    self.watcher_roots.clear();
                    self.show_watcher_banner(true, Some("the watcher stopped"));
                } else if noticed {
                    self.library
                        .sender()
                        .emit(crate::library::LibraryMsg::Refresh);
                    self.show_toast("Library updated");
                }
            }
            AppMsg::FocusSearch => {
                self.select_page(Page::Library);
                self.library
                    .sender()
                    .emit(crate::library::LibraryMsg::FocusSearch);
            }
            AppMsg::RefreshLibrary => {
                self.library
                    .sender()
                    .emit(crate::library::LibraryMsg::Refresh);
            }
            AppMsg::ClearSearch => {
                if self.page == Page::Library {
                    self.library
                        .sender()
                        .emit(crate::library::LibraryMsg::ClearSearch);
                }
            }
            AppMsg::CycleAppearance => {
                let next = appearance_next(&self.appearance);
                self.appearance = next.to_string();
                apply_appearance(next);
                let _ = self.window_source.borrow_mut().set_appearance(next);
                self.settings
                    .sender()
                    .emit(crate::settings::SettingsMsg::AppearanceChanged(
                        next.to_string(),
                    ));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn appearance_next_cycles_system_dark_light() {
        assert_eq!(appearance_next("system"), "dark");
        assert_eq!(appearance_next("dark"), "light");
        assert_eq!(appearance_next("light"), "system");
        assert_eq!(appearance_next("bogus"), "system");
        assert_eq!(appearance_next(""), "system");
    }

    #[test]
    fn watcher_failure_copy_and_banner() {
        assert_eq!(
            watcher_failure_toast("inotify watch limit reached"),
            "File watching failed: inotify watch limit reached"
        );
        assert_eq!(
            WATCHING_OFF_BANNER,
            "File watching is off — new skills appear after you rescan a project."
        );
    }

    #[test]
    fn watcher_helpers_rebuild_decision_and_roots() {
        let a = PathBuf::from("/a");
        let b = PathBuf::from("/b");
        assert!(!watcher_rebuild_needed(&[], &[]));
        assert!(!watcher_rebuild_needed(
            std::slice::from_ref(&a),
            std::slice::from_ref(&a)
        ));
        assert!(watcher_rebuild_needed(
            std::slice::from_ref(&a),
            std::slice::from_ref(&b)
        ));
        assert!(watcher_rebuild_needed(&[], std::slice::from_ref(&a)));
        assert!(watcher_rebuild_needed(&[a.clone(), b.clone()], &[b, a]));

        assert_eq!(
            watcher_roots_from_paths(
                [
                    "/x".to_string(),
                    "/y".to_string(),
                    "/x".to_string(),
                    "".to_string(),
                    "  ".to_string()
                ]
                .iter()
                .map(|s| s.as_str())
            ),
            [PathBuf::from("/x"), PathBuf::from("/y")]
        );
        assert!(watcher_roots_from_paths(std::iter::empty::<&str>()).is_empty());
    }

    #[test]
    fn page_from_name_round_trips() {
        for page in Page::ALL {
            assert_eq!(Page::from_name(page.name()), Some(page));
        }
        assert_eq!(Page::from_name("nope"), None);
        assert_eq!(Page::from_name(""), None);
    }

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
    fn four_destinations_in_header_order() {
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
