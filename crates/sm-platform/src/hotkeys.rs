//! Global-hotkey capability detection and the unavailable fallback port.
//!
//! Ubuntu 24.04/GNOME 46 has no `org.freedesktop.portal.GlobalShortcuts`;
//! GNOME 49+ (Ubuntu 25.10/26.04) does. This crate detects portal
//! advertisement by scanning `*.portal` files
//! ([`detect_global_shortcuts_portal`]) and provides
//! [`UnavailableHotkeyPort`], which honestly reports unavailable and
//! explains the GNOME custom-shortcut fallback
//! (`skill-manager --activate snap`). There is deliberately **no**
//! fake-success ashpd shim.
//!
//! Why the real ashpd `GlobalShortcuts` session is Phase-7 work:
//! the portal API is session-oriented and streaming, which does not fit
//! the current synchronous `HotkeyPort` trait (`register`/`unregister`
//! one-shots, no event channel):
//!
//! * `CreateSession` must stay alive for the app's lifetime; closing it
//!   drops every binding. A long-lived async session object (owned by
//!   *someone's* runtime, currently nobody's in the sync port design)
//!   has to own it.
//! * Activations arrive as an `Activated` signal stream that must be
//!   forwarded into a typed event channel consumed by `sm-core`/the UI.
//!   The trait doc says activations "arrive on the platform event
//!   channel", but no such channel exists in the frozen v1 ports yet.
//! * `BindShortcuts` replaces the *entire* shortcut list on every call,
//!   so registration must be serialized against a local registry —
//!   stateful session management, not a stateless call.
//! * The first bind may show a system permission dialog with no bounded
//!   latency; `register` would block indefinitely inside the portal (or
//!   need an async completion path the sync trait cannot express).
//!
//! The integrator's planned Phase-7 trait amendment (event subscription
//! on `HotkeyPort`, or an ashpd session type constructed with an event
//! sender) is the prerequisite. Until then: probe with
//! [`detect_global_shortcuts_portal`], fall back to
//! [`UnavailableHotkeyPort`] + the GNOME custom-shortcut guidance.

use sm_domain::{DomainError, DomainResult, HotkeyPort};
use std::path::{Path, PathBuf};

/// The portal interface whose advertisement we're detecting.
pub const GLOBAL_SHORTCUTS_INTERFACE: &str = "org.freedesktop.portal.GlobalShortcuts";

/// Standard system portals directory.
pub const DEFAULT_PORTALS_DIR: &str = "/usr/share/xdg-desktop-portal/portals";

pub fn default_portals_dir() -> PathBuf {
    PathBuf::from(DEFAULT_PORTALS_DIR)
}

/// Does `portals_dir` contain a `*.portal` file advertising
/// `org.freedesktop.portal.GlobalShortcuts`?
///
/// Recognised advertisements (per file, non-recursive):
///
/// * an `[interfaces]` section entry naming the interface — either the
///   interface as the key (`org.freedesktop.portal.GlobalShortcuts=…`) or
///   a `DBusName=org.freedesktop.portal.GlobalShortcuts` entry in that
///   section;
/// * an `Interfaces=…;org.freedesktop.portal.GlobalShortcuts;…` list
///   (the form real backend files such as `gnome.portal` use under
///   `[portal]`).
///
/// A missing/unreadable directory is simply "not advertised" (`false`),
/// never an error — detection must be safe to call on any host.
pub fn detect_global_shortcuts_portal(portals_dir: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(portals_dir) else {
        return false;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().is_some_and(|ext| ext == "portal")
            && portal_file_advertises_global_shortcuts(&path)
        {
            return true;
        }
    }
    false
}

fn portal_file_advertises_global_shortcuts(path: &Path) -> bool {
    let Ok(bytes) = std::fs::read(path) else {
        return false;
    };
    let content = String::from_utf8_lossy(&bytes);
    let mut section = String::new();
    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            section = line[1..line.len() - 1].trim().to_ascii_lowercase();
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let value = value.trim();
        // [interfaces] org.freedesktop.portal.GlobalShortcuts=…
        if section == "interfaces" && key == GLOBAL_SHORTCUTS_INTERFACE {
            return true;
        }
        // Spec form: DBusName entry under [interfaces].
        if section == "interfaces" && key == "DBusName" && value == GLOBAL_SHORTCUTS_INTERFACE {
            return true;
        }
        // Real backend form: Interfaces=a;b;org.freedesktop.portal.GlobalShortcuts
        if key == "Interfaces"
            && value
                .split(';')
                .any(|item| item.trim() == GLOBAL_SHORTCUTS_INTERFACE)
        {
            return true;
        }
    }
    false
}

/// `HotkeyPort` for hosts without the GlobalShortcuts portal — and,
/// until the Phase-7 trait amendment lands (see module docs), for all
/// hosts: it never pretends a binding exists.
#[derive(Debug, Default, Clone, Copy)]
pub struct UnavailableHotkeyPort;

impl HotkeyPort for UnavailableHotkeyPort {
    fn is_available(&self) -> bool {
        false
    }

    fn register(&self, id: &str, sequence: &str) -> DomainResult<()> {
        Err(DomainError::PlatformUnavailable(format!(
            "global hotkey '{id}' ({sequence}) cannot be registered: the \
             {GLOBAL_SHORTCUTS_INTERFACE} portal is unavailable on this system. \
             Fallback: bind a GNOME custom shortcut running \
             `skill-manager --activate {id}` (Settings → Keyboard → Custom Shortcuts); \
             in-app accelerators always work"
        )))
    }

    fn unregister(&self, _id: &str) -> DomainResult<()> {
        // Nothing was ever registered; unregistering is idempotent.
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_portal(dir: &Path, name: &str, content: &str) {
        std::fs::write(dir.join(name), content).expect("write fake portal file");
    }

    #[test]
    fn detects_dbusname_entry_under_interfaces() {
        let dir = crate::test_support::temp_dir("portal-dbusname");
        write_portal(
            &dir,
            "gnome.portal",
            "[portal]\nDBusName=org.freedesktop.impl.portal.gnome\n\n\
             [interfaces]\nDBusName=org.freedesktop.portal.GlobalShortcuts\n",
        );
        assert!(detect_global_shortcuts_portal(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn detects_interfaces_list_form() {
        let dir = crate::test_support::temp_dir("portal-iflist");
        write_portal(
            &dir,
            "gnome.portal",
            "[portal]\nDBusName=org.freedesktop.impl.portal.gnome\n\
             Interfaces=org.freedesktop.portal.FileChooser;\
             org.freedesktop.portal.GlobalShortcuts;\
             org.freedesktop.portal.Screenshot\nUseIn=gnome;\n",
        );
        assert!(detect_global_shortcuts_portal(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn detects_interface_as_key_under_interfaces() {
        let dir = crate::test_support::temp_dir("portal-ifkey");
        write_portal(
            &dir,
            "kde.portal",
            "[interfaces]\norg.freedesktop.portal.GlobalShortcuts=\n",
        );
        assert!(detect_global_shortcuts_portal(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn absent_when_no_portal_advertises_it() {
        let dir = crate::test_support::temp_dir("portal-absent");
        write_portal(
            &dir,
            "gnome.portal",
            "[portal]\nDBusName=org.freedesktop.impl.portal.gnome\n\
             Interfaces=org.freedesktop.portal.Screenshot;org.freedesktop.portal.Notification\n",
        );
        write_portal(
            &dir,
            "gtk.portal",
            "[interfaces]\norg.freedesktop.portal.Screenshot=\n",
        );
        assert!(!detect_global_shortcuts_portal(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn absent_for_missing_dir_and_non_portal_files() {
        let missing = PathBuf::from("/nonexistent/sm-platform-portals");
        assert!(!detect_global_shortcuts_portal(&missing));

        let dir = crate::test_support::temp_dir("portal-nonportal");
        // Right content, wrong extension: must be ignored.
        write_portal(
            &dir,
            "gnome.txt",
            "[interfaces]\nDBusName=org.freedesktop.portal.GlobalShortcuts\n",
        );
        assert!(!detect_global_shortcuts_portal(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn second_file_can_advertise() {
        let dir = crate::test_support::temp_dir("portal-second");
        write_portal(&dir, "aaa.portal", "[portal]\nDBusName=x\n");
        write_portal(
            &dir,
            "zzz.portal",
            "[interfaces]\nDBusName = org.freedesktop.portal.GlobalShortcuts \n",
        );
        assert!(detect_global_shortcuts_portal(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn dbusname_outside_interfaces_does_not_count() {
        // A [portal] DBusName names the backend implementation bus name,
        // not an advertised frontend interface.
        let dir = crate::test_support::temp_dir("portal-wrongsection");
        write_portal(
            &dir,
            "fake.portal",
            "[portal]\nDBusName=org.freedesktop.portal.GlobalShortcuts\n",
        );
        assert!(!detect_global_shortcuts_portal(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn unavailable_port_reports_fallback() {
        let port = UnavailableHotkeyPort;
        assert!(!port.is_available());
        let err = port
            .register("snap", "ctrl+alt+s")
            .expect_err("unavailable");
        assert!(matches!(err, DomainError::PlatformUnavailable(_)), "{err}");
        let msg = err.to_string();
        assert!(msg.contains("skill-manager --activate snap"), "msg: {msg}");
        assert!(msg.contains("GlobalShortcuts"), "msg: {msg}");
        assert!(port.unregister("snap").is_ok());
    }
}
