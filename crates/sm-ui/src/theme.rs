//! Semantic theme tokens for the GTK UI.
//!
//! This is the ONLY module allowed to contain colour values. Widgets
//! reference the generated CSS classes instead — the same rule the
//! Python era enforced with `Theme.qml` tokens (AGENTS.md: "no
//! hardcoded colors/sizes in QML"), carried over to GTK.
//!
//! Scheme adaptation (Stage-A-dark audit): every colour below is a
//! libadwaita/GTK *named* colour that flips with the light/dark
//! scheme — there are deliberately **no hex literals at all** in the
//! generated CSS (unit-tested invariant). Names verified against the
//! container's libadwaita 1.5 stylesheets
//! (`/org/gnome/Adwaita/styles/*` in the gresource): `sidebar_bg_color`,
//! `view_bg_color`, `card_bg_color`, `accent_bg_color`,
//! `accent_fg_color` (white in both schemes), `view_fg_color`.
//! (`dim_label_color` does not exist in adw 1.5, so muted text uses
//! `alpha(@view_fg_color, 0.55)`.) The previous hardcoded surface /
//! muted hex tokens are gone: on a dark system they produced a cream
//! sidebar with white-on-cream text.

/// The generated stylesheet: semantic classes only, all colours from
/// adaptive named colours. Pure function so the token pipeline is
/// unit-testable headless (no display, no GTK initialisation).
pub fn css() -> String {
    "\
.sm-page-subtitle { color: alpha(@view_fg_color, 0.55); }
.sm-skill-name { font-weight: 700; }
.sm-skill-detail { color: alpha(@view_fg_color, 0.55); font-family: monospace; }
.sm-archived { opacity: 0.55; }
.sm-done { text-decoration-line: line-through; }
.sm-sidebar { background-color: @sidebar_bg_color; }
.sm-icon-tile { background-color: alpha(@accent_color, 0.15); border-radius: 8px; padding: 6px; }
.sm-nav-selected { background-color: @accent_bg_color; color: @accent_fg_color; transition: background 150ms ease; }
.sm-pill-selected { background-color: @accent_bg_color; color: @accent_fg_color; transition: background 150ms ease; }
.sm-metadata-label { color: alpha(@view_fg_color, 0.55); font-weight: 600; }
.sm-row-selected { background-color: alpha(@accent_color, 0.12); box-shadow: inset 3px 0 0 @accent_color; transition: background 150ms ease; }
.sm-nav-library { color: @blue_3; }
.sm-nav-quickcopy { color: @purple_3; }
.sm-nav-settings { color: alpha(@view_fg_color, 0.55); }
.sm-nav-updates { color: @green_5; }
.sm-nav-selected image { color: @accent_fg_color; }
.sm-chip { border-radius: 6px; padding: 1px 6px; font-weight: 700; }
.sm-chip-claude { background-color: @purple_4; color: white; }
.sm-chip-codex { background-color: @blue_4; color: white; }
.sm-chip-cursor { background-color: @dark_3; color: white; }
.sm-chip-opencode { background-color: @orange_4; color: white; }
.sm-chip-gemini { background-color: @blue_3; color: white; }
.sm-chip-antigravity { background-color: @green_5; color: white; }
.sm-empty-icon { color: @accent_color; }
.sm-status-icon { color: @accent_color; }
"
    .to_string()
}

/// Install the generated CSS on the default display.
///
/// Called once from the root component's `init` (i.e. after Relm4 has
/// initialised GTK). Guarded on a display being present so accidental
/// headless construction can never panic.
pub fn install() {
    let Some(display) = gtk4::gdk::Display::default() else {
        return;
    };
    let provider = gtk4::CssProvider::new();
    provider.load_from_string(&css());
    gtk4::style_context_add_provider_for_display(
        &display,
        &provider,
        gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn css_contains_no_hardcoded_hex_or_rgb_colors() {
        // Scheme-adaptation invariant: NO literal colours anywhere in
        // the generated CSS — every colour is an adaptive named
        // colour defined by libadwaita/GTK, so light and dark both
        // render correctly. (The old cream-surface token broke dark
        // mode: white text on a hardcoded light background.)
        let css = css();
        assert!(
            !css.contains('#'),
            "hex colour literal leaked into CSS:\n{css}"
        );
        assert!(
            !css.contains("rgb("),
            "rgb() colour literal leaked into CSS:\n{css}"
        );
        // No dangling references to removed custom tokens.
        assert!(
            !css.contains("@sm_"),
            "stale custom token reference in CSS:\n{css}"
        );
    }

    #[test]
    fn css_uses_adaptive_named_colors() {
        let css = css();
        for name in [
            "@sidebar_bg_color",
            "@accent_bg_color",
            "@accent_color",
            "@accent_fg_color",
            "@view_fg_color",
        ] {
            assert!(css.contains(name), "missing adaptive colour {name}");
        }
    }

    #[test]
    fn css_defines_widget_classes() {
        let css = css();
        for class in [
            ".sm-page-subtitle",
            ".sm-skill-name",
            ".sm-skill-detail",
            ".sm-archived",
            ".sm-done",
            ".sm-sidebar",
            ".sm-icon-tile",
            ".sm-nav-selected",
            ".sm-pill-selected",
            ".sm-metadata-label",
            ".sm-row-selected",
            ".sm-nav-library",
            ".sm-nav-quickcopy",
            ".sm-nav-settings",
            ".sm-nav-updates",
            ".sm-chip",
            ".sm-chip-claude",
            ".sm-chip-codex",
            ".sm-chip-cursor",
            ".sm-chip-opencode",
            ".sm-chip-gemini",
            ".sm-chip-antigravity",
            ".sm-empty-icon",
            ".sm-status-icon",
        ] {
            assert!(css.contains(class), "missing class {class}");
        }
        // Classes reference adaptive named colours, never literals.
        assert!(css.contains("background-color: @sidebar_bg_color"));
        assert!(css.contains("background-color: @accent_bg_color"));
        assert!(css.contains("color: @accent_fg_color"));
        assert!(css.contains("color: alpha(@view_fg_color, 0.55)"));
        assert!(css.contains("font-weight: 700"));
        assert!(css.contains("font-family: monospace"));
        assert!(css.contains("opacity: 0.55"));
        assert!(css.contains("text-decoration-line: line-through"));
        assert!(css.contains("padding: 6px"));
        assert!(css.contains("border-radius: 8px"));
        assert!(css.contains("font-weight: 600"));
        // Polish pass: soft accent tile tint, palette tints, transitions
        // (GTK 4.14 honours `transition:` — Adwaita's own stylesheet
        // uses it for button state animation).
        assert!(css.contains("background-color: alpha(@accent_color, 0.15)"));
        assert!(css.contains("background-color: alpha(@accent_color, 0.12)"));
        assert!(css.contains("box-shadow: inset 3px 0 0 @accent_color"));
        assert!(css.contains("transition: background 150ms ease"));
        assert!(css.contains("@blue_3") && css.contains("@purple_3"));
        assert!(css.contains("@green_5") && css.contains("@orange_4"));
        assert!(css.contains("@purple_4") && css.contains("@dark_3"));
    }
}
