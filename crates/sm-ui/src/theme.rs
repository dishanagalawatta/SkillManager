//! Semantic theme tokens for the GTK UI (lane 04a spike of the 04b pipeline).
//!
//! This is the ONLY module allowed to contain colour literals. Widgets
//! reference the generated CSS classes / `@define-color` names instead —
//! the same rule the Python era enforced with `Theme.qml` tokens
//! (AGENTS.md: "no hardcoded colors/sizes in QML"), carried over to GTK.
//!
//! Lane 04b replaces these three spike colours with the palette extracted
//! from the old `Theme.qml`; the plumbing (`install()` + class names) is
//! the part meant to survive.

/// Primary accent (petrol teal) — spike headings and the active sidebar page.
pub const COLOR_ACCENT: &str = "#0e7a6d";
/// Warm paper surface tint — spike page backgrounds.
pub const COLOR_SURFACE: &str = "#f7f5f0";
/// Muted secondary text — spike subtitles and hints.
pub const COLOR_MUTED: &str = "#6f6a61";

/// The generated stylesheet: token definitions first, then the handful of
/// semantic classes widgets may use. Pure function so the token pipeline is
/// unit-testable headless (no display, no GTK initialisation).
pub fn css() -> String {
    format!(
        "\
@define-color sm_accent {accent};
@define-color sm_surface {surface};
@define-color sm_muted {muted};

.sm-spike-title {{ color: @sm_accent; }}
.sm-page-subtitle {{ color: @sm_muted; }}
.sm-spike-page {{ background-color: @sm_surface; }}
.sm-skill-name {{ font-weight: 700; }}
.sm-skill-detail {{ color: @sm_muted; font-family: monospace; }}
.sm-archived {{ opacity: 0.55; }}
.sm-done {{ text-decoration-line: line-through; }}
.sm-sidebar {{ background-color: @sm_surface; }}
.sm-icon-tile {{ background-color: @sm_surface; border-radius: 8px; padding: 6px; }}
.sm-nav-selected {{ background-color: @sm_accent; color: white; }}
.sm-pill-selected {{ background-color: @sm_accent; color: white; }}
.sm-metadata-label {{ color: @sm_muted; font-weight: 600; }}
",
        accent = COLOR_ACCENT,
        surface = COLOR_SURFACE,
        muted = COLOR_MUTED,
    )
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
    fn css_defines_every_token() {
        let css = css();
        for token in [
            "@define-color sm_accent",
            "@define-color sm_surface",
            "@define-color sm_muted",
        ] {
            assert!(css.contains(token), "missing token {token} in:\n{css}");
        }
        // The literal colours live in the token definitions and nowhere else.
        for colour in [COLOR_ACCENT, COLOR_SURFACE, COLOR_MUTED] {
            assert_eq!(
                css.matches(colour).count(),
                1,
                "{colour} leaked outside its token"
            );
        }
    }

    #[test]
    fn css_defines_widget_classes() {
        let css = css();
        for class in [
            ".sm-spike-title",
            ".sm-page-subtitle",
            ".sm-spike-page",
            ".sm-skill-name",
            ".sm-skill-detail",
            ".sm-archived",
            ".sm-done",
            ".sm-sidebar",
            ".sm-icon-tile",
            ".sm-nav-selected",
            ".sm-pill-selected",
            ".sm-metadata-label",
        ] {
            assert!(css.contains(class), "missing class {class}");
        }
        // Classes reference tokens, never raw colours.
        assert!(css.contains("color: @sm_accent"));
        assert!(css.contains("color: @sm_muted"));
        assert!(css.contains("background-color: @sm_surface"));
        // Lane 04b skill rows: bold name, monospace muted detail, dimmed archive.
        assert!(css.contains("font-weight: 700"));
        assert!(css.contains("font-family: monospace"));
        assert!(css.contains("opacity: 0.55"));
        assert!(css.contains("text-decoration-line: line-through"));
        // Stage A: sidebar surface, icon tiles, selected nav/pill accents.
        assert!(css.contains("padding: 6px"));
        assert!(css.contains("border-radius: 8px"));
        assert_eq!(css.matches("background-color: @sm_accent").count(), 2);
        assert!(css.contains("font-weight: 600"));
    }
}
