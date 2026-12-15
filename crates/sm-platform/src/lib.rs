//! Ubuntu/Wayland adapters — the **only** crate allowed to touch portals,
//! D-Bus, the keyring, and helper subprocesses (`wl-copy`, `ydotool`,
//! `git`). Consumers program against the frozen traits in
//! `sm-domain::ports`.
//!
//! Lanes 03a+03b ship:
//!
//! * [`command`] — `CommandRunner` abstraction (real + recording fake) so
//!   tests never spawn real `wl-copy`/`wl-paste`/`ydotool`/`git` except
//!   the one documented temp-dir real-git integration test.
//! * [`clipboard`] — `WlClipboard`: `wl-copy` write + `wl-paste` verified
//!   read-back with bounded retries and newline normalization.
//! * [`input_guard`] — single source of truth for injection permission
//!   (`SM_ALLOW_INJECTION=1` opt-in; test/offscreen markers refuse).
//! * [`paste`] — `YdotoolPaste`: guarded `ydotool key` Ctrl+V with an
//!   explicit press/release sequence.
//! * [`process`] — `StdProcess`: `ProcessPort` over a `CommandRunner`
//!   (captured stdout, explicit cwd; e.g. `npx` installs).
//! * [`hotkeys`] — GlobalShortcuts portal detection from `*.portal`
//!   files, `UnavailableHotkeyPort` with the GNOME custom-shortcut
//!   fallback explanation, and `AshpdHotkeyPort`: the live ashpd
//!   session on a dedicated thread (debounced wholesale binds,
//!   `drain_events` activation polling).
//! * [`git`] — `StdGit`: `GitPort` over `CommandRunner` (rev-parse,
//!   status/porcelain parsing, clone, fetch).
//! * [`secrets`] — `KeyringSecrets`: `SecretPort` via keyring v3's
//!   synchronous Secret Service store; values never in errors.
//! * [`notify`] — `DbusNotifications`: `NotifyPort` via zbus blocking
//!   `org.freedesktop.Notifications.Notify`, session-bus guarded.
//! * [`opener`] — `XdgOpener`: `OpenerPort` via `xdg-open` (open a path,
//!   reveal its parent directory).
//! * [`screenshot`] — `PortalScreenshot`: `ScreenshotPort` via the ashpd
//!   Screenshot portal on a per-call current-thread runtime.
//!
//! Remaining honest TODOs: the ashpd GlobalShortcuts session (Phase 7,
//! trait amendment planned), the GTK-clipboard dual-write adapter
//! (container UI lane), and any `SecretPort` crypto-in-transit upgrade
//! (`crypto-rust` feature) if the threat model ever demands it.

pub mod clipboard;
pub mod command;
pub mod git;
pub mod hotkeys;
pub mod input_guard;
pub mod notify;
pub mod opener;
pub mod paste;
pub mod process;
pub mod screenshot;
pub mod secrets;

pub use clipboard::{
    DEFAULT_VERIFY_ATTEMPTS, DEFAULT_VERIFY_DELAY, WlClipboard, clipboard_texts_match,
    normalize_newlines,
};
pub use command::{
    CommandError, CommandOutput, CommandRequest, CommandRunner, FakeCommandRunner, RecordedCall,
    StdCommandRunner,
};
pub use git::{GIT, StdGit, parse_porcelain_status};
pub use hotkeys::{
    AshpdHotkeyPort, DEFAULT_PORTALS_DIR, GLOBAL_SHORTCUTS_INTERFACE, UnavailableHotkeyPort,
    default_portals_dir, detect_global_shortcuts_portal,
};
pub use input_guard::{
    ALLOW_INJECTION_ENV, TEST_MODE_ENV, injection_allowed, injection_allowed_with_env,
    injection_refused_reason, injection_refused_reason_with,
};
pub use notify::{DbusNotifications, EnvGetter, SESSION_BUS_ENV, require_session_bus_with};
pub use opener::{XDG_OPEN, XdgOpener};
pub use paste::{
    CTRL_V_SEQUENCE, InjectionGuard, KEY_CTRL, KEY_V, YdotoolHealth, YdotoolPaste,
    ydotool_daemon_health, ydotool_socket_path,
};
pub use process::StdProcess;
pub use screenshot::{PortalScreenshot, screenshot_uri_to_path};
pub use secrets::KeyringSecrets;

#[cfg(test)]
pub(crate) mod test_support {
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU32, Ordering};

    static COUNTER: AtomicU32 = AtomicU32::new(0);

    pub fn temp_dir(tag: &str) -> PathBuf {
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("sm-platform-{tag}-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }
}
