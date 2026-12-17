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
.sm-icon-tile { background-color: alpha(@accent_color, 0.15); border-radius: 8px; padding: 6px; }
.sm-nav-selected { background-color: @accent_bg_color; color: @accent_fg_color; transition: background 150ms ease; }
.sm-pill-selected { background-color: @accent_bg_color; color: @accent_fg_color; transition: background 150ms ease; }
.sm-metadata-label { color: alpha(@view_fg_color, 0.55); font-weight: 600; }
.sm-row-selected { background-color: alpha(@accent_color, 0.12); box-shadow: inset 3px 0 0 @accent_color; transition: background 150ms ease; }
.sm-row-error { background-color: alpha(@error_color, 0.08); }
.sm-package-error { color: @error_color; }
.sm-group-header { background-color: alpha(@view_fg_color, 0.06); }
.sm-batch-bar { background-color: alpha(@accent_color, 0.12); border-radius: 8px; padding: 6px; }
.sm-picked-swatch { border-radius: 6px; border: 1px solid alpha(@view_fg_color, 0.35); }
.sm-compact .sk-row { padding: 2px 0; }
.sm-compact .sm-icon-tile { min-height: 24px; min-width: 24px; padding: 3px; }
.sm-nav-library { color: @blue_3; }
.sm-nav-quickcopy { color: @purple_3; }
.sm-nav-settings { color: alpha(@view_fg_color, 0.55); }
.sm-nav-updates { color: @green_5; }
.sm-nav-selected image { color: @accent_fg_color; }
.sm-chip { border-radius: 6px; padding: 1px 6px; }
.sm-chip-dark { background-color: black; }
.sm-empty-icon { color: @accent_color; }
.sm-status-icon { color: @accent_color; }

/* Redesign design system: adaptive named colours only. */
window.sm-app-window { background-color: @window_bg_color; }
headerbar.sm-header-bar { background-color: @window_bg_color; border-bottom: 1px solid alpha(@view_fg_color, 0.08); box-shadow: none; }
.sm-brand-title { font-size: 16px; font-weight: 800; }
.sm-page-heading { font-size: 24px; font-weight: 800; }
.sm-card { background-color: @card_bg_color; border: 1px solid alpha(@view_fg_color, 0.10); border-radius: 12px; padding: 16px; }
.sm-card-title { font-size: 15px; font-weight: 700; }
.sm-section-heading { font-size: 15px; font-weight: 700; }
.sm-card-list { background-color: transparent; }
.sm-card-row { background-color: @card_bg_color; border: 1px solid alpha(@view_fg_color, 0.10); border-radius: 10px; margin-bottom: 8px; }
.sm-card-row:hover { background-color: alpha(@view_fg_color, 0.04); }
.sm-card-row.sm-row-error { background-color: alpha(@error_color, 0.08); }
.sm-avatar { border-radius: 10px; font-weight: 700; font-size: 15px; }
.sm-avatar-blue { background-color: alpha(@blue_3, 0.18); color: @view_fg_color; }
.sm-avatar-green { background-color: alpha(@green_3, 0.20); color: @view_fg_color; }
.sm-avatar-orange { background-color: alpha(@orange_3, 0.18); color: @view_fg_color; }
.sm-avatar-purple { background-color: alpha(@purple_3, 0.18); color: @view_fg_color; }
.sm-avatar-yellow { background-color: alpha(@yellow_3, 0.22); color: @view_fg_color; }
.sm-badge { border-radius: 16px; padding: 14px; background-color: alpha(@accent_color, 0.15); color: @accent_color; }
.sm-badge-success { background-color: alpha(@success_color, 0.16); color: @success_color; }
.sm-badge-warning { background-color: alpha(@warning_color, 0.18); color: @warning_color; }
.sm-badge-error { background-color: alpha(@error_color, 0.12); color: @error_color; }
.sm-badge-neutral { background-color: alpha(@view_fg_color, 0.08); color: @view_fg_color; }
button.sm-nav-button { background-image: none; background-color: alpha(@view_fg_color, 0.06); border: 1px solid transparent; border-radius: 999px; padding: 6px 16px; box-shadow: none; }
button.sm-nav-button:hover { background-color: alpha(@view_fg_color, 0.10); }
button.sm-nav-button.sm-nav-selected { background-image: none; background-color: @accent_bg_color; color: @accent_fg_color; border-color: @accent_bg_color; }
button.sm-pill { border-radius: 999px; padding: 6px 14px; }
button.sm-outline { background-image: none; background-color: @card_bg_color; border: 1px solid alpha(@view_fg_color, 0.14); }
button.sm-outline:hover { background-color: alpha(@view_fg_color, 0.04); }
button.sm-soft-destructive { background-image: none; background-color: alpha(@error_color, 0.10); color: @error_color; }
button.sm-soft-destructive:hover { background-color: alpha(@error_color, 0.16); }
button.sm-soft-accent { background-image: none; background-color: alpha(@accent_color, 0.12); color: @accent_color; }
button.sm-starred-on { background-image: none; background-color: alpha(@warning_color, 0.18); color: @view_fg_color; }
button.sm-format-button { border-radius: 999px; padding: 5px 12px; background-image: none; background-color: @card_bg_color; border: 1px solid alpha(@view_fg_color, 0.12); }
button.sm-format-button.sm-pill-selected { background-color: @accent_bg_color; color: @accent_fg_color; border-color: @accent_bg_color; }
.sm-placeholder-card { background-color: alpha(@view_fg_color, 0.03); border: 1px dashed alpha(@view_fg_color, 0.16); border-radius: 10px; padding: 16px; }
.sm-watching-banner { background-color: alpha(@error_color, 0.08); border-bottom: 1px solid alpha(@error_color, 0.25); }
.sk-row { background-color: @card_bg_color; border: 1px solid alpha(@view_fg_color, 0.10); border-radius: 10px; padding: 2px 6px; }
.sk-row.sm-row-selected { background-color: alpha(@accent_color, 0.12); border: 1px solid alpha(@accent_color, 0.55); box-shadow: inset 3px 0 0 @accent_color; }
.sk-row.sm-group-header { background-color: alpha(@view_fg_color, 0.05); border-color: transparent; border-radius: 8px; box-shadow: none; }
.sm-card-row.sm-row-selected { background-color: alpha(@accent_color, 0.10); border: 1px solid alpha(@accent_color, 0.55); box-shadow: inset 3px 0 0 @accent_color; }
.sm-update-pill { background-color: alpha(@warning_color, 0.20); color: @view_fg_color; border-radius: 999px; padding: 1px 10px; font-size: 11px; font-weight: 700; }
.sm-status-panel { background-color: alpha(@view_fg_color, 0.045); border: 1px solid alpha(@view_fg_color, 0.10); border-radius: 10px; padding: 4px; }
.sm-command-chip { background-color: alpha(@view_fg_color, 0.06); border: 1px solid alpha(@view_fg_color, 0.10); border-radius: 999px; padding: 2px 4px 2px 12px; margin-right: 6px; margin-bottom: 6px; }
.sm-command-chip button { padding: 2px 6px; min-height: 0; min-width: 0; background: none; border: none; box-shadow: none; }
button.sm-pill { background-image: none; background-color: transparent; border: 1px solid alpha(@view_fg_color, 0.12); border-radius: 999px; padding: 5px 14px; }
button.sm-pill:checked { background-color: @accent_bg_color; color: @accent_fg_color; border-color: @accent_bg_color; }
button.sm-pill:checked image { color: @accent_fg_color; }
button.sm-link-button { background-image: none; background-color: transparent; border: none; box-shadow: none; padding: 0; min-height: 0; color: @accent_color; }
button.sm-link-button:hover { text-decoration-line: underline; }
button.sm-link-destructive { background-image: none; background-color: transparent; border: none; box-shadow: none; padding: 0; min-height: 0; color: @error_color; }
button.sm-link-destructive:hover { text-decoration-line: underline; }
.sm-avatar-large { border-radius: 12px; font-size: 20px; }
.sm-row-star { color: alpha(@view_fg_color, 0.20); }
.sm-row-star.sm-row-star-on { color: @warning_color; }
.sm-inspector-title { font-size: 20px; font-weight: 800; }
.sm-file-chip { background-color: alpha(@view_fg_color, 0.06); border: 1px solid alpha(@view_fg_color, 0.12); border-radius: 999px; padding: 2px 10px; }
.sm-content-card { background-color: alpha(@view_fg_color, 0.025); border: 1px solid alpha(@view_fg_color, 0.09); border-radius: 10px; padding: 12px; }
.sm-search-entry { border-radius: 10px; }
.sm-compact .sm-avatar { font-size: 12px; border-radius: 8px; }
.sm-dialog-window { background-color: @window_bg_color; }
.sm-dialog-surface { background-color: @card_bg_color; border-radius: 14px; padding: 20px; }
.sm-field-label { font-size: 11px; font-weight: 700; color: alpha(@view_fg_color, 0.55); }
button.sm-outline:checked { background-color: alpha(@accent_color, 0.14); border-color: alpha(@accent_color, 0.55); }
button.sm-star-toggle:checked { background-color: alpha(@warning_color, 0.22); color: @view_fg_color; border-color: alpha(@warning_color, 0.55); }
"
    .to_string()
}

/// Accent override CSS (`@define-color` for `accent_color` +
/// `accent_bg_color`): libadwaita 1.5's bindings expose the accent
/// *getter* but no `set_accent_color`, so the picker applies through
/// this dedicated provider (kept OUT of `css()` so the no-hex
/// invariant on the main stylesheet still holds — hex lives here in
/// `theme.rs`, the only colour-literal module, as everywhere else).
/// Values mirror libadwaita's own accent palette (measured from the
/// 24.04 container's stylesheet). `system`/unknown -> empty (no
/// override; libadwaita follows the desktop). Pure.
pub fn accent_css(value: &str) -> String {
    let pair = match value {
        "blue" => ("#3584e4", "#0073E5"),
        "teal" => ("#2f7f7d", "#308280"),
        "green" => ("#04ad75", "#03875B"),
        "yellow" => ("#757557", "#787859"),
        "orange" => ("#e95420", "#E95420"),
        "pink" => ("#B34CB3", "#B34CB3"),
        "purple" => ("#7562d7", "#7764D8"),
        "red" => ("#DA3450", "#DA3450"),
        "slate" => ("#637967", "#657B69"),
        _ => return String::new(),
    };
    format!(
        "@define-color accent_color {};\n@define-color accent_bg_color {};\n",
        pair.0, pair.1
    )
}

/// Apply (or, for `system`, remove) the accent override. The
/// provider is replaced wholesale on every call; guarded on a
/// display being present so headless calls are no-ops.
pub fn apply_accent(value: &str) {
    use std::cell::RefCell;
    // Gtk objects are not Sync; the provider lives in thread-local
    // storage (all callers are the UI thread by construction).
    thread_local! {
        static PROVIDER: RefCell<Option<gtk4::CssProvider>> = const { RefCell::new(None) };
    }
    let Some(display) = gtk4::gdk::Display::default() else {
        return;
    };
    PROVIDER.with(|slot| {
        let mut guard = slot.borrow_mut();
        if let Some(old) = guard.take() {
            gtk4::style_context_remove_provider_for_display(&display, &old);
        }
        let css = accent_css(value);
        if !css.is_empty() {
            let provider = gtk4::CssProvider::new();
            provider.load_from_string(&css);
            gtk4::style_context_add_provider_for_display(
                &display,
                &provider,
                gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
            );
            *guard = Some(provider);
        }
    });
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
            ".sm-icon-tile",
            ".sm-nav-selected",
            ".sm-pill-selected",
            ".sm-metadata-label",
            ".sm-row-selected",
            ".sm-row-error",
            ".sm-package-error",
            ".sm-group-header",
            ".sm-batch-bar",
            ".sm-picked-swatch",
            ".sm-compact",
            ".sk-row",
            ".sm-nav-library",
            ".sm-nav-quickcopy",
            ".sm-nav-settings",
            ".sm-nav-updates",
            ".sm-chip",
            ".sm-chip-dark",
            ".sm-empty-icon",
            ".sm-status-icon",
        ] {
            assert!(css.contains(class), "missing class {class}");
        }
        // Classes reference adaptive named colours, never literals.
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
        assert!(css.contains("@green_5"));
        // Intentional exception to "no literal colours": the named
        // colour `black` backs the white-recoloured client logos
        // (codex/cursor/opencode) in format-pill chips. It is a CSS
        // colour keyword, not a hex/rgb literal, and is scheme-
        // independent by design (white marks need black in BOTH
        // schemes) — hence allowed alongside the no-hex invariant.
        assert!(css.contains("background-color: black"));
    }

    #[test]
    fn accent_css_covers_every_named_accent_and_system_is_empty() {
        for name in [
            "blue", "teal", "green", "yellow", "orange", "pink", "purple", "red", "slate",
        ] {
            let css = accent_css(name);
            assert!(
                css.contains("@define-color accent_color #"),
                "{name}: {css}"
            );
            assert!(
                css.contains("@define-color accent_bg_color #"),
                "{name}: {css}"
            );
        }
        assert_eq!(accent_css("system"), "");
        assert_eq!(accent_css("bogus"), "");
        assert_eq!(accent_css(""), "");
        // Distinct hues per accent (the picker must visibly do something).
        let mut seen = std::collections::BTreeSet::new();
        for name in ["blue", "purple", "red", "green"] {
            assert!(
                seen.insert(accent_css(name)),
                "{name} duplicates another accent"
            );
        }
    }
}
