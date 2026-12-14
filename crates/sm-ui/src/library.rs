//! Library page (lane 04b, spec F1/F2): searchable virtualised skill list
//! plus an inspector pane, driven by a [`crate::library_model::LibrarySource`].
//!
//! Layout: heading, `GtkSearchEntry`, then a horizontal split —
//! `GtkListView` (virtualised; rows show a star indicator when starred, a
//! bold-ish name and an ellipsised path/description line; archived rows
//! carry the `sm-archived` CSS class) beside an inspector card (name,
//! monospace path, wrapped description, Star/Archive toggles and a
//! "Copy reference" placeholder button).
//!
//! Model approach: the component keeps the full row set
//! (`Rc<RefCell<Vec<LibraryRow>>>`, shared with the factory bind closure)
//! and the `gio::ListStore` holds only the filtered subset as
//! `StringObject(id)` items. Rebuilding that subset on each keystroke is
//! fine at this scale; the integrator step swaps the subset rebuild for a
//! `GtkFilter`/`GtkCustomFilter` over the real Store rows if inventories
//! grow large.
//!
//! Star/Archive toggles call the injected source's mutators and
//! splice-refresh the one affected row. In production the source is
//! the Store-backed `store_source::StoreLibrarySource`, so the mutators
//! are durable `UserSkillState` writes with no widget changes; tests
//! and dev runs can inject the in-memory demo fake instead.
//! "Copy reference" copies the selected skill's path (the Claude Code
//! format — the format picker UI lives in QuickCopy, lane 04c) through
//! the injected `ClipboardPort` and reports the outcome in the
//! inspector status line.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::Arc;

use gtk4::prelude::*;
use relm4::adw::prelude::*;
use relm4::prelude::*;

use sm_core::formats::{ClientKind, format_reference};
use sm_domain::ClipboardPort;

use crate::library_model::{LibraryRow, LibrarySource, filter_rows, secondary_text};

/// Initialisation payload: the data source the view reads through,
/// plus the clipboard the inspector's "Copy reference" writes to.
/// Production passes a Store-backed source and the Wayland clipboard.
pub struct LibraryInit {
    pub source: Box<dyn LibrarySource>,
    pub clipboard: Arc<dyn ClipboardPort>,
}

#[derive(Debug)]
pub enum LibraryMsg {
    /// Search text changed (also sent, empty, when Esc clears the entry).
    SearchChanged(String),
    /// `GtkSingleSelection` moved (keyboard or pointer); `None` = no row.
    SelectRow(Option<String>),
    /// Inspector Star toggle flipped to the carried value.
    StarToggled(bool),
    /// Inspector Archive toggle flipped to the carried value.
    ArchiveToggled(bool),
    /// "Copy reference" clicked — copies via the injected ClipboardPort.
    CopyReference,
    /// Re-read rows from the source and rebuild (sent by the shell on
    /// navigating back to Library, so skills indexed while on another
    /// page — e.g. Settings add-project — appear without a restart).
    Refresh,
}

/// Pure inspector snapshot for one row (or the empty state). Split out of
/// the component so the label/toggle derivation is unit-testable headless.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct InspectorSnapshot {
    pub name: String,
    pub path: String,
    pub description: String,
    pub starred: bool,
    pub archived: bool,
    pub star_label: String,
    pub archive_label: String,
}

pub fn snapshot_for(row: Option<&LibraryRow>) -> InspectorSnapshot {
    match row {
        Some(row) => InspectorSnapshot {
            name: row.name.clone(),
            path: row.path.clone(),
            description: row.description.clone(),
            starred: row.starred,
            archived: row.archived,
            star_label: if row.starred {
                "Starred".to_string()
            } else {
                "Star".to_string()
            },
            archive_label: if row.archived {
                "Archived".to_string()
            } else {
                "Archive".to_string()
            },
        },
        None => InspectorSnapshot {
            star_label: "Star".to_string(),
            archive_label: "Archive".to_string(),
            ..InspectorSnapshot::default()
        },
    }
}

/// Copy `row`'s reference through `clipboard` and return the status
/// line text: `Copied: <reference>` on success, `Copy failed: <error>`
/// on failure.
///
/// The Library button is the quick path, so it always uses the Claude
/// Code format (verbatim canonical path); the per-client format picker
/// lives in QuickCopy (lane 04c). Pure apart from the injected
/// clipboard — unit-testable with `FakeClipboard`, never touches the
/// real clipboard in tests.
pub fn copy_reference_status(row: &LibraryRow, clipboard: &dyn ClipboardPort) -> String {
    let reference = format_reference(&row.name, &row.path, ClientKind::ClaudeCode);
    match clipboard.set_text(&reference) {
        Ok(()) => format!("Copied: {reference}"),
        Err(error) => format!("Copy failed: {error}"),
    }
}

/// Empty-state line for the list pane, or `None` when rows are showing.
///
/// An empty inventory (`total == 0`, e.g. a fresh install before any
/// discovery/add-project flow has run — that flow comes in a later
/// lane) reads "No skills found yet."; a non-empty inventory whose
/// current filter matches nothing reads "No skills match your
/// search.". Pure function of the two counts.
pub fn empty_state_text(total: usize, filtered: usize) -> Option<&'static str> {
    if filtered > 0 {
        None
    } else if total == 0 {
        Some("No skills found yet.")
    } else {
        Some("No skills match your search.")
    }
}

/// Pure selection restoration for a rebuilt filtered subset: keep the
/// previously selected row when it is still visible, else fall back
/// to the first visible row, else `None`. Returns the position within
/// `filtered`. Shared by search rebuilds and `Refresh`.
pub fn restored_position(
    rows: &[LibraryRow],
    filtered: &[usize],
    selected_id: Option<&str>,
) -> Option<usize> {
    if let Some(id) = selected_id
        && let Some(position) = filtered.iter().position(|&i| rows[i].id == id)
    {
        return Some(position);
    }
    if filtered.is_empty() { None } else { Some(0) }
}

pub struct Library {
    source: Box<dyn LibrarySource>,
    clipboard: Arc<dyn ClipboardPort>,
    /// Full row set, shared with the list factory's bind closure so rows
    /// always render the latest starred/archived state.
    rows: Rc<RefCell<Vec<LibraryRow>>>,
    query: String,
    /// Indices into `rows` currently shown; the ListStore mirrors these.
    filtered: Vec<usize>,
    selected_id: Option<String>,
    /// Filtered subset only (`StringObject` per row id) — see module docs.
    store: gtk4::gio::ListStore,
    selection: gtk4::SingleSelection,
    // Inspector snapshot fields, watched by the view.
    inspector_name: String,
    inspector_path: String,
    inspector_description: String,
    inspector_starred: bool,
    inspector_archived: bool,
    star_label: String,
    archive_label: String,
    copy_status: String,
    // Programmatic `#[watch] set_active` flips on the inspector toggles
    // emit `toggled` just like a user click. Queues of expected echo
    // values let `update` tell echoes (ignore) from genuine clicks
    // (apply). See `sync_inspector`.
    expected_star_echoes: VecDeque<bool>,
    expected_archive_echoes: VecDeque<bool>,
}

impl Library {
    fn row_by_id(&self, id: &str) -> Option<LibraryRow> {
        self.rows.borrow().iter().find(|r| r.id == id).cloned()
    }

    fn selected_row(&self) -> Option<LibraryRow> {
        self.selected_id
            .as_deref()
            .and_then(|id| self.row_by_id(id))
    }

    /// Current empty-state line (see [`empty_state_text`]), computed
    /// from the live row/filter counts so the label text and visibility
    /// both track search edits and inventory changes via `#[watch]`.
    fn empty_state(&self) -> Option<&'static str> {
        empty_state_text(self.rows.borrow().len(), self.filtered.len())
    }

    /// Refresh the inspector snapshot fields from the selected row.
    ///
    /// `programmatic_echo` is true for selection/search-driven syncs: if a
    /// toggle field flips, the following widget refresh will emit a
    /// `toggled` echo carrying the new value, so record it as expected.
    /// Genuine-toggle handling passes false because the user already
    /// flipped the widget — the watch refresh sets the same value back
    /// and emits nothing.
    fn sync_inspector(&mut self, programmatic_echo: bool) {
        let snapshot = snapshot_for(self.selected_row().as_ref());
        if programmatic_echo {
            if snapshot.starred != self.inspector_starred {
                self.expected_star_echoes.push_back(snapshot.starred);
            }
            if snapshot.archived != self.inspector_archived {
                self.expected_archive_echoes.push_back(snapshot.archived);
            }
        }
        self.inspector_name = snapshot.name;
        self.inspector_path = snapshot.path;
        self.inspector_description = snapshot.description;
        self.inspector_starred = snapshot.starred;
        self.inspector_archived = snapshot.archived;
        self.star_label = snapshot.star_label;
        self.archive_label = snapshot.archive_label;
    }

    fn refresh_rows(&mut self) {
        *self.rows.borrow_mut() = self.source.rows();
    }

    /// Rebuild the ListStore subset after a search change, restoring the
    /// selection to the same row when visible, else the first visible row.
    ///
    /// Uses one whole-range `splice` so the selection position survives
    /// whenever it still points inside the new subset (no transient
    /// INVALID selection, no inspector flicker).
    fn rebuild_store(&mut self) {
        let old_len = self.filtered.len() as u32;
        self.filtered = filter_rows(&self.rows.borrow(), &self.query);
        let items: Vec<gtk4::StringObject> = {
            let rows = self.rows.borrow();
            self.filtered
                .iter()
                .map(|&i| gtk4::StringObject::new(&rows[i].id))
                .collect()
        };
        self.store.splice(0, old_len, &items);

        let desired = {
            let rows = self.rows.borrow();
            restored_position(&rows, &self.filtered, self.selected_id.as_deref())
        };

        match desired {
            Some(pos) => {
                let id = self.rows.borrow()[self.filtered[pos]].id.clone();
                self.selected_id = Some(id);
                if self.selection.selected() != pos as u32 {
                    self.selection.set_selected(pos as u32);
                }
            }
            None => {
                self.selected_id = None;
            }
        }
    }

    /// Re-bind one visible row in place (star/archived changed) without
    /// disturbing the selection.
    fn refresh_visible_row(&self, id: &str) {
        let visible = self
            .filtered
            .iter()
            .position(|&i| self.rows.borrow()[i].id == id);
        if let Some(pos) = visible {
            let item = gtk4::StringObject::new(id);
            self.store.splice(pos as u32, 1, &[item]);
        }
    }

    fn set_starred(&mut self, starred: bool) {
        if self.expected_star_echoes.front() == Some(&starred) {
            self.expected_star_echoes.pop_front();
            self.sync_inspector(false);
            return;
        }
        let Some(id) = self.selected_id.clone() else {
            return;
        };
        let Some(row) = self.row_by_id(&id) else {
            return;
        };
        if row.starred == starred {
            // Echo from initial widget construction or a selection sync.
            self.sync_inspector(false);
            return;
        }
        // Durable when the injected source is Store-backed (production);
        // session-local only under the in-memory demo fake (tests/dev).
        self.source.set_starred(&id, starred);
        self.refresh_rows();
        self.refresh_visible_row(&id);
        self.sync_inspector(false);
    }

    fn set_archived(&mut self, archived: bool) {
        if self.expected_archive_echoes.front() == Some(&archived) {
            self.expected_archive_echoes.pop_front();
            self.sync_inspector(false);
            return;
        }
        let Some(id) = self.selected_id.clone() else {
            return;
        };
        let Some(row) = self.row_by_id(&id) else {
            return;
        };
        if row.archived == archived {
            self.sync_inspector(false);
            return;
        }
        // See `set_starred` re: durability of the injected source.
        self.source.set_archived(&id, archived);
        self.refresh_rows();
        self.refresh_visible_row(&id);
        self.sync_inspector(false);
    }
}

/// Build the virtualised list: factory rows (star indicator + name +
/// ellipsised detail), single-selection model and the initial store.
/// Adapted from the removed 04a spike (`spike_list.rs`), which proved
/// this path against the 24.04 headers.
fn build_list_view(
    rows: Rc<RefCell<Vec<LibraryRow>>>,
    filtered: &[usize],
) -> (gtk4::ListView, gtk4::SingleSelection, gtk4::gio::ListStore) {
    let store = gtk4::gio::ListStore::new::<gtk4::StringObject>();
    {
        let rows = rows.borrow();
        for &i in filtered {
            store.append(&gtk4::StringObject::new(&rows[i].id));
        }
    }

    let factory = gtk4::SignalListItemFactory::new();

    factory.connect_setup(|_factory, item| {
        let list_item = item
            .downcast_ref::<gtk4::ListItem>()
            .expect("factory item is a GtkListItem");

        let row_box = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
        row_box.set_margin_start(12);
        row_box.set_margin_end(12);
        row_box.set_margin_top(6);
        row_box.set_margin_bottom(6);

        let star = gtk4::Image::from_icon_name("starred-symbolic");
        star.set_visible(false);
        star.set_valign(gtk4::Align::Center);
        // Decorative only: the row name/details carry the meaning.
        star.set_accessible_role(gtk4::AccessibleRole::Presentation);

        let text_box = gtk4::Box::new(gtk4::Orientation::Vertical, 2);
        text_box.set_hexpand(true);

        let name_label = gtk4::Label::new(None);
        name_label.set_xalign(0.0);
        name_label.set_hexpand(true);
        name_label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        name_label.add_css_class("sm-skill-name");

        let detail_label = gtk4::Label::new(None);
        detail_label.set_xalign(0.0);
        detail_label.set_hexpand(true);
        detail_label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        detail_label.add_css_class("sm-skill-detail");

        text_box.append(&name_label);
        text_box.append(&detail_label);
        row_box.append(&star);
        row_box.append(&text_box);

        list_item.set_child(Some(&row_box));
    });

    factory.connect_bind(move |_factory, item| {
        let list_item = item
            .downcast_ref::<gtk4::ListItem>()
            .expect("factory item is a GtkListItem");
        let Some(object) = list_item.item() else {
            return;
        };
        let Some(id_object) = object.downcast_ref::<gtk4::StringObject>() else {
            return;
        };
        let id = id_object.string().to_string();

        let Some(row_box) = list_item
            .child()
            .and_then(|child| child.downcast::<gtk4::Box>().ok())
        else {
            return;
        };
        let Some(star) = row_box
            .first_child()
            .and_then(|child| child.downcast::<gtk4::Image>().ok())
        else {
            return;
        };
        let Some(text_box) = star
            .next_sibling()
            .and_then(|child| child.downcast::<gtk4::Box>().ok())
        else {
            return;
        };
        let Some(name_label) = text_box
            .first_child()
            .and_then(|child| child.downcast::<gtk4::Label>().ok())
        else {
            return;
        };
        let Some(detail_label) = name_label
            .next_sibling()
            .and_then(|child| child.downcast::<gtk4::Label>().ok())
        else {
            return;
        };

        let Some(row) = rows.borrow().iter().find(|r| r.id == id).cloned() else {
            return;
        };
        name_label.set_text(&row.name);
        detail_label.set_text(&secondary_text(&row));
        star.set_visible(row.starred);
        if row.archived {
            row_box.add_css_class("sm-archived");
        } else {
            row_box.remove_css_class("sm-archived");
        }
    });

    let selection = gtk4::SingleSelection::new(store.clone().into());
    let list_view = gtk4::ListView::new(Some(selection.clone()), Some(factory));
    // Stock GtkListView keyboard navigation (arrows/Home/End/PageUp/Down)
    // once focused; make sure it can take focus.
    list_view.set_focusable(true);
    (list_view, selection, store)
}

#[relm4::component(pub)]
impl SimpleComponent for Library {
    type Init = LibraryInit;
    type Input = LibraryMsg;
    type Output = ();

    view! {
        gtk::Box {
            set_orientation: gtk::Orientation::Vertical,
            set_spacing: 12,
            set_margin_all: 18,
            set_focusable: true,

            gtk::Label {
                set_label: "Library",
                set_xalign: 0.0,
                add_css_class: "title-1",
            },

            #[name(search_entry)]
            gtk::SearchEntry {
                set_placeholder_text: Some("Search skills…"),
                set_tooltip_text: Some("Search by name, path or description. Esc clears."),
                connect_search_changed[sender] => move |entry| {
                    sender.input(LibraryMsg::SearchChanged(entry.text().to_string()));
                },
                connect_stop_search[sender] => move |entry| {
                    entry.set_text("");
                    sender.input(LibraryMsg::SearchChanged(String::new()));
                },
            },

            gtk::Box {
                set_orientation: gtk::Orientation::Horizontal,
                set_spacing: 12,

                gtk::Box {
                    set_orientation: gtk::Orientation::Vertical,
                    set_spacing: 8,
                    set_hexpand: true,

                    gtk::ScrolledWindow {
                        set_vexpand: true,
                        set_hexpand: true,
                        #[local_ref]
                        list_view -> gtk::ListView {}
                    },

                    gtk::Label {
                        #[watch]
                        set_label: model.empty_state().unwrap_or(""),
                        #[watch]
                        set_visible: model.empty_state().is_some(),
                        set_wrap: true,
                        set_halign: gtk::Align::Center,
                        add_css_class: "sm-page-subtitle",
                    },
                },

                adw::Bin {
                    set_size_request: (300, -1),
                    #[wrap(Some)]
                    set_child = &gtk::Box {
                        set_orientation: gtk::Orientation::Vertical,
                        set_spacing: 10,
                        set_margin_all: 14,
                        add_css_class: "card",

                        gtk::Label {
                            set_label: "Select a skill",
                            set_halign: gtk::Align::Center,
                            set_valign: gtk::Align::Center,
                            set_vexpand: true,
                            set_wrap: true,
                            #[watch]
                            set_visible: model.selected_id.is_none(),
                            add_css_class: "sm-page-subtitle",
                        },

                        gtk::Box {
                            set_orientation: gtk::Orientation::Vertical,
                            set_spacing: 10,
                            #[watch]
                            set_visible: model.selected_id.is_some(),

                            gtk::Label {
                                #[watch]
                                set_label: &model.inspector_name,
                                set_xalign: 0.0,
                                set_wrap: true,
                                add_css_class: "title-2",
                            },
                            gtk::Label {
                                #[watch]
                                set_label: &model.inspector_path,
                                set_xalign: 0.0,
                                set_wrap: true,
                                add_css_class: "sm-skill-detail",
                                add_css_class: "caption",
                            },
                            gtk::Label {
                                #[watch]
                                set_label: &model.inspector_description,
                                set_xalign: 0.0,
                                set_wrap: true,
                                set_justify: gtk::Justification::Left,
                            },

                            gtk::Separator {},

                            #[name(star_toggle)]
                            gtk::ToggleButton {
                                #[watch]
                                set_active: model.inspector_starred,
                                #[watch]
                                set_label: &model.star_label,
                                set_tooltip_text: Some("Star or unstar this skill"),
                                connect_toggled[sender] => move |btn| {
                                    sender.input(LibraryMsg::StarToggled(btn.is_active()));
                                },
                            },
                            #[name(archive_toggle)]
                            gtk::ToggleButton {
                                #[watch]
                                set_active: model.inspector_archived,
                                #[watch]
                                set_label: &model.archive_label,
                                set_tooltip_text: Some("Archive or restore this skill"),
                                connect_toggled[sender] => move |btn| {
                                    sender.input(LibraryMsg::ArchiveToggled(btn.is_active()));
                                },
                            },
                            gtk::Button {
                                set_label: "Copy reference",
                                add_css_class: "suggested-action",
                                set_tooltip_text: Some("Copy a reference to this skill"),
                                connect_clicked[sender] => move |_| {
                                    sender.input(LibraryMsg::CopyReference);
                                },
                            },
                            gtk::Label {
                                #[watch]
                                set_label: &model.copy_status,
                                #[watch]
                                set_visible: !model.copy_status.is_empty(),
                                set_xalign: 0.0,
                                set_wrap: true,
                                add_css_class: "sm-page-subtitle",
                            },
                        },
                    },
                },
            },
        }
    }

    fn init(
        init: Self::Init,
        _root: Self::Root,
        sender: ComponentSender<Self>,
    ) -> ComponentParts<Self> {
        let initial_rows = init.source.rows();
        let filtered = filter_rows(&initial_rows, "");
        let selected_id = filtered.first().map(|&i| initial_rows[i].id.clone());
        let snapshot = snapshot_for(
            selected_id
                .as_deref()
                .and_then(|id| initial_rows.iter().find(|r| r.id == id)),
        );

        let rows = Rc::new(RefCell::new(initial_rows));
        let (list_view, selection, store) = build_list_view(rows.clone(), &filtered);

        let mut model = Library {
            source: init.source,
            clipboard: init.clipboard,
            rows,
            query: String::new(),
            filtered,
            selected_id,
            store,
            selection,
            inspector_name: snapshot.name,
            inspector_path: snapshot.path,
            inspector_description: snapshot.description,
            inspector_starred: snapshot.starred,
            inspector_archived: snapshot.archived,
            star_label: snapshot.star_label,
            archive_label: snapshot.archive_label,
            copy_status: String::new(),
            expected_star_echoes: VecDeque::new(),
            expected_archive_echoes: VecDeque::new(),
        };

        // Selection -> message. `selected` is a GObject property on
        // GtkSingleSelection; position == INVALID means "no selection".
        let selection_sender = sender.input_sender().clone();
        model
            .selection
            .connect_notify(Some("selected"), move |selection, _param| {
                let position = selection.selected();
                let id = if position == gtk4::INVALID_LIST_POSITION {
                    None
                } else {
                    // Read the id through the selection's own model so the
                    // closure captures only the (Send) message sender.
                    selection
                        .model()
                        .and_then(|list_model| list_model.item(position))
                        .and_then(|item| item.downcast::<gtk4::StringObject>().ok())
                        .map(|id_object| id_object.string().to_string())
                };
                selection_sender.emit(LibraryMsg::SelectRow(id));
            });

        let list_view = &list_view;
        let widgets = view_output!();

        // Accessibility (GTK 4.14 GtkAccessible API): the search entry has
        // no visible label, so give it one explicitly; the inspector
        // toggles are persistent state switches, so expose checkbox
        // semantics (their visible Star/Archive text remains the
        // accessible name). The Copy button carries visible text, which
        // GTK uses as its accessible name automatically.
        widgets
            .search_entry
            .update_property(&[gtk4::accessible::Property::Label("Search skills")]);
        widgets
            .star_toggle
            .set_accessible_role(gtk4::AccessibleRole::Checkbox);
        widgets
            .archive_toggle
            .set_accessible_role(gtk4::AccessibleRole::Checkbox);

        // Pre-select the first row so the inspector opens populated
        // (subject to the empty-library case, where the placeholder shows).
        if model.selected_id.is_some() {
            model.selection.set_selected(0);
            model.sync_inspector(true);
        }

        ComponentParts { model, widgets }
    }

    fn update(&mut self, msg: Self::Input, _sender: ComponentSender<Self>) {
        match msg {
            LibraryMsg::SearchChanged(query) => {
                self.query = query;
                self.copy_status.clear();
                self.rebuild_store();
                self.sync_inspector(true);
            }
            LibraryMsg::SelectRow(id) => {
                self.selected_id = id.filter(|id| self.row_by_id(id).is_some());
                self.copy_status.clear();
                self.sync_inspector(true);
            }
            LibraryMsg::StarToggled(starred) => self.set_starred(starred),
            LibraryMsg::ArchiveToggled(archived) => self.set_archived(archived),
            LibraryMsg::CopyReference => {
                if let Some(row) = self.selected_row() {
                    self.copy_status = copy_reference_status(&row, &*self.clipboard);
                }
            }
            LibraryMsg::Refresh => {
                // Same path as a search rebuild (rows re-read from the
                // source first): selection restoration and the
                // toggle-echo queues behave exactly as for SearchChanged.
                self.refresh_rows();
                self.copy_status.clear();
                self.rebuild_store();
                self.sync_inspector(true);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(starred: bool, archived: bool) -> LibraryRow {
        LibraryRow::new(
            "id-1",
            "pdf-processing",
            "Extract text from PDFs.",
            "~/.agents/skills/pdf-processing/SKILL.md",
            starred,
            archived,
        )
    }

    #[test]
    fn snapshot_for_selected_row_labels_toggles_by_state() {
        let snap = snapshot_for(Some(&row(true, false)));
        assert_eq!(snap.name, "pdf-processing");
        assert_eq!(snap.path, "~/.agents/skills/pdf-processing/SKILL.md");
        assert_eq!(snap.description, "Extract text from PDFs.");
        assert_eq!(snap.star_label, "Starred");
        assert_eq!(snap.archive_label, "Archive");
        assert!(snap.starred && !snap.archived);

        let snap = snapshot_for(Some(&row(false, true)));
        assert_eq!(snap.star_label, "Star");
        assert_eq!(snap.archive_label, "Archived");
        assert!(!snap.starred && snap.archived);
    }

    #[test]
    fn snapshot_for_no_selection_is_the_placeholder_state() {
        let snap = snapshot_for(None);
        assert!(snap.name.is_empty() && snap.path.is_empty());
        assert!(!snap.starred && !snap.archived);
        // Toggle labels stay non-empty even with nothing selected, so the
        // controls never render an empty accessible name.
        assert_eq!(snap.star_label, "Star");
        assert_eq!(snap.archive_label, "Archive");
    }

    #[test]
    fn copy_reference_copies_path_and_reports_success() {
        // FakeClipboard only — the real clipboard is never touched in tests.
        let clipboard = crate::library_model::FakeClipboard::new();
        let status = copy_reference_status(&row(false, false), &clipboard);
        // Claude Code format = canonical path verbatim (quick path; the
        // format picker lives in QuickCopy).
        assert_eq!(status, "Copied: ~/.agents/skills/pdf-processing/SKILL.md");
        assert_eq!(
            clipboard.texts(),
            ["~/.agents/skills/pdf-processing/SKILL.md".to_string()]
        );
    }

    #[test]
    fn copy_reference_reports_clipboard_failure() {
        let clipboard = crate::library_model::FakeClipboard::failing("wl-copy exited 1");
        let status = copy_reference_status(&row(false, false), &clipboard);
        assert!(status.starts_with("Copy failed: "), "status was: {status}");
        assert!(status.contains("wl-copy exited 1"), "status was: {status}");
        assert!(clipboard.texts().is_empty());
    }

    #[test]
    fn empty_state_text_empty_inventory() {
        // Fresh install / nothing discovered yet: no search involved.
        assert_eq!(empty_state_text(0, 0), Some("No skills found yet."));
    }

    #[test]
    fn empty_state_text_no_match_when_filtered_out() {
        // Inventory exists but the current filter matches nothing.
        assert_eq!(
            empty_state_text(12, 0),
            Some("No skills match your search.")
        );
    }

    #[test]
    fn empty_state_text_none_when_results_exist() {
        assert_eq!(empty_state_text(12, 1), None);
        assert_eq!(empty_state_text(12, 12), None);
    }

    #[test]
    fn restored_position_keeps_visible_selection() {
        let rows = vec![
            LibraryRow::new("a", "A", "", "/a", false, false),
            LibraryRow::new("b", "B", "", "/b", false, false),
            LibraryRow::new("c", "C", "", "/c", false, false),
        ];
        // "c" still visible (filtered subset [0, 2]) -> its position.
        assert_eq!(restored_position(&rows, &[0, 2], Some("c")), Some(1));
        assert_eq!(restored_position(&rows, &[0, 2], Some("a")), Some(0));
    }

    #[test]
    fn restored_position_falls_back_to_first_visible() {
        let rows = vec![
            LibraryRow::new("a", "A", "", "/a", false, false),
            LibraryRow::new("b", "B", "", "/b", false, false),
        ];
        // Selected row filtered out (or never selected) -> first visible.
        assert_eq!(restored_position(&rows, &[1], Some("a")), Some(0));
        assert_eq!(restored_position(&rows, &[1], None), Some(0));
    }

    #[test]
    fn restored_position_none_when_nothing_visible() {
        let rows = vec![LibraryRow::new("a", "A", "", "/a", false, false)];
        assert_eq!(restored_position(&rows, &[], Some("a")), None);
        assert_eq!(restored_position(&rows, &[], None), None);
        assert_eq!(restored_position(&[], &[], None), None);
    }
}
