//! Shared view helpers for the redesigned pages.
//!
//! These keep repeated card / avatar / icon-button markup out of the
//! per-page `view!` blocks. All styling lives in [`crate::theme`] via
//! semantic CSS classes; helpers only assemble widgets and accessible
//! names (never colour literals).

use gtk4::prelude::*;

/// One-letter avatar text for a skill or package name.
///
/// Pure so it can be unit-tested without a display. Skips leading
/// punctuation/whitespace and falls back to `•` for names with no
/// alphanumeric character.
pub fn initials(name: &str) -> String {
    name.chars()
        .find(|ch| ch.is_alphanumeric())
        .map(|ch| ch.to_uppercase().collect())
        .unwrap_or_else(|| "•".to_string())
}

/// Deterministic avatar tint, derived from the name so a row keeps its
/// colour across rebuilds. Classes are defined in `theme::css()`.
pub fn avatar_class(name: &str) -> &'static str {
    const CLASSES: [&str; 5] = [
        "sm-avatar-blue",
        "sm-avatar-green",
        "sm-avatar-orange",
        "sm-avatar-purple",
        "sm-avatar-yellow",
    ];
    let hash = name.bytes().fold(0u32, |acc, byte| {
        acc.wrapping_mul(31).wrapping_add(byte as u32)
    });
    CLASSES[(hash as usize) % CLASSES.len()]
}

/// All avatar tint classes (mirrors [`avatar_class`]).
pub const AVATAR_CLASSES: [&str; 5] = [
    "sm-avatar-blue",
    "sm-avatar-green",
    "sm-avatar-orange",
    "sm-avatar-purple",
    "sm-avatar-yellow",
];

/// Retint an existing avatar label for `name` (used by recycled list
/// rows, where the widget outlives a single row).
pub fn apply_avatar(label: &gtk4::Label, name: &str) {
    label.set_text(&initials(name));
    for class in AVATAR_CLASSES {
        label.remove_css_class(class);
    }
    label.add_css_class(avatar_class(name));
}

/// Rounded initial tile used by list rows and package cards.
pub fn avatar_tile(name: &str, size: i32) -> gtk4::Label {
    let label = gtk4::Label::new(None);
    label.add_css_class("sm-avatar");
    apply_avatar(&label, name);
    label.set_size_request(size, size);
    label.set_halign(gtk4::Align::Center);
    label.set_valign(gtk4::Align::Center);
    // Decorative: the adjacent name label carries the meaning.
    label.set_accessible_role(gtk4::AccessibleRole::Presentation);
    label
}

/// Rounded icon badge for status pages (download / update / empty).
pub fn icon_badge(icon_name: &str, tint_class: &str, pixel_size: i32) -> gtk4::Box {
    let badge = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
    badge.add_css_class("sm-badge");
    if !tint_class.is_empty() {
        badge.add_css_class(tint_class);
    }
    badge.set_halign(gtk4::Align::Center);
    badge.set_valign(gtk4::Align::Center);
    let icon = gtk4::Image::from_icon_name(icon_name);
    icon.set_pixel_size(pixel_size);
    icon.set_halign(gtk4::Align::Center);
    icon.set_valign(gtk4::Align::Center);
    icon.set_accessible_role(gtk4::AccessibleRole::Presentation);
    badge.append(&icon);
    badge
}

/// Button with a leading symbolic icon and a text label.
///
/// The label is also the accessible name; callers add tooltips and any
/// extra CSS classes (`suggested-action`, `sm-outline`, …).
pub fn icon_button(label: &str, icon_name: &str, classes: &[&str]) -> gtk4::Button {
    let button = gtk4::Button::new();
    let content = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    content.set_halign(gtk4::Align::Center);
    let icon = gtk4::Image::from_icon_name(icon_name);
    icon.set_valign(gtk4::Align::Center);
    icon.set_accessible_role(gtk4::AccessibleRole::Presentation);
    let text = gtk4::Label::new(Some(label));
    content.append(&icon);
    content.append(&text);
    button.set_child(Some(&content));
    button.set_valign(gtk4::Align::Center);
    button.update_property(&[gtk4::accessible::Property::Label(label)]);
    for class in classes {
        button.add_css_class(class);
    }
    button
}

/// Inline heading: leading icon + bold section label.
pub fn section_heading(icon_name: &str, text: &str) -> gtk4::Box {
    let row = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    row.set_halign(gtk4::Align::Start);
    let icon = gtk4::Image::from_icon_name(icon_name);
    icon.set_valign(gtk4::Align::Center);
    icon.set_accessible_role(gtk4::AccessibleRole::Presentation);
    let label = gtk4::Label::new(Some(text));
    label.set_xalign(0.0);
    label.add_css_class("sm-section-heading");
    row.append(&icon);
    row.append(&label);
    row
}

/// A rounded content card with vertical spacing.
pub fn card(spacing: i32) -> gtk4::Box {
    let card = gtk4::Box::new(gtk4::Orientation::Vertical, spacing);
    card.add_css_class("sm-card");
    card.set_hexpand(true);
    card
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initials_skip_punctuation_and_upper_case() {
        assert_eq!(initials("seo-audit"), "S");
        assert_eq!(initials("  @anthropic/skills"), "A");
        assert_eq!(initials("émile"), "É");
        assert_eq!(initials("---"), "•");
    }

    #[test]
    fn avatar_class_is_deterministic_and_in_range() {
        for name in ["seo-audit", "social", "copywriting", "superpowers", ""] {
            let first = avatar_class(name);
            assert_eq!(first, avatar_class(name));
            assert!(first.starts_with("sm-avatar-"));
        }
        assert_ne!(avatar_class("seo-audit"), avatar_class("copywriting"));
    }
}
