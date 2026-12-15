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
//! The real ashpd session ([`AshpdHotkeyPort`], parity P5) now sits
//! behind the same trait — the domain amendment added
//! `drain_events` polling for activations. It owns a dedicated
//! thread with a current-thread tokio runtime holding the portal
//! session for the port's lifetime:
//!
//! * `CreateSession` must stay alive for the app's lifetime; closing
//!   it drops every binding, so the thread owns the session.
//! * Activations arrive on the portal's `Activated` signal stream
//!   and are queued for [`HotkeyPort::drain_events`].
//! * `BindShortcuts` replaces the *entire* shortcut list on every
//!   call, so the thread keeps a local registry and re-binds the
//!   whole list (debounced 300 ms) on any change.
//! * The first bind may show a system permission dialog with no
//!   bounded latency, so `register` only acknowledges *session
//!   readiness* (5 s timeout); the bind itself completes
//!   asynchronously on the watcher thread. Bind failures after the
//!   ack are retained in a last-bind-error slot (no accessor in v1 —
//!   see the type docs).
//!
//! Hosts without the portal (or without a session bus) still use
//! [`UnavailableHotkeyPort`]; [`detect_global_shortcuts_portal`]
//! probes advertisement without creating a session.

use ashpd::desktop::global_shortcuts::{GlobalShortcuts, NewShortcut};
use futures_util::StreamExt;
use sm_domain::{DomainError, DomainResult, HotkeyEvent, HotkeyPort};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use crate::notify::{EnvGetter, require_session_bus_with};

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

/// Quiet period after the last register/unregister before the
/// thread issues one wholesale `BindShortcuts` with the full list.
const BIND_DEBOUNCE: Duration = Duration::from_millis(300);

/// How long `register` waits for session readiness (and for the
/// thread's acknowledgement) before failing typed.
const SESSION_READY_TIMEOUT: Duration = Duration::from_secs(5);

const ERROR_DETAIL_CHARS: usize = 200;

/// Commands from the sync handle to the session thread.
enum HotkeyCommand {
    Register {
        id: String,
        sequence: String,
        reply: mpsc::Sender<Result<(), String>>,
    },
    Unregister {
        id: String,
        reply: mpsc::Sender<()>,
    },
}

/// Live ashpd `GlobalShortcuts` session behind the synchronous
/// [`HotkeyPort`] trait (parity P5).
///
/// Construction spawns the session thread immediately; it never
/// blocks the caller and never panics on a missing bus/portal —
/// failures land in the session-error slot, surfaced by `register`
/// as [`DomainError::PlatformUnavailable`] (fast, no hang).
/// `is_available` turns true only once `CreateSession` succeeded.
///
/// Limitations (v1, deliberate): bind failures *after* a successful
/// `register` ack (e.g. the user dismisses the portal dialog) are
/// kept in a last-bind-error slot with no accessor — the trait has
/// no error channel for them; a subsequent `register` re-attempts
/// the bind with the full registry. The shortcut *description*
/// shown by the portal is the registered id (the trait carries no
/// description parameter).
pub struct AshpdHotkeyPort {
    ready: Arc<AtomicBool>,
    session_error: Arc<Mutex<Option<String>>>,
    // NOTE: the last-bind-error slot is deliberately thread-owned
    // only (created in `with_env`, moved into the session thread);
    // with no accessor ever reading it through the handle, a struct
    // field would be dead code.
    events: Arc<Mutex<VecDeque<HotkeyEvent>>>,
    commands: Mutex<Option<mpsc::Sender<HotkeyCommand>>>,
    thread: Mutex<Option<std::thread::JoinHandle<()>>>,
}

impl AshpdHotkeyPort {
    /// Production constructor: spawns the session thread against the
    /// real environment (session-bus guard applied there).
    pub fn new() -> Self {
        Self::with_env(crate::notify::real_env_getter())
    }

    /// Substitute the env getter (tests) — same pattern as
    /// [`crate::screenshot::PortalScreenshot::with_env`].
    pub fn with_env(env: EnvGetter) -> Self {
        let ready = Arc::new(AtomicBool::new(false));
        let session_error = Arc::new(Mutex::new(None));
        let last_bind_error = Arc::new(Mutex::new(None));
        let events = Arc::new(Mutex::new(VecDeque::new()));
        let (cmd_tx, cmd_rx) = mpsc::channel::<HotkeyCommand>();

        let thread_ready = ready.clone();
        let thread_error = session_error.clone();
        let thread_bind_error = last_bind_error.clone();
        let thread_events = events.clone();
        let spawned = std::thread::Builder::new()
            .name("sm-platform-ashpd-hotkeys".to_string())
            .spawn(move || {
                run_hotkey_thread(
                    env,
                    thread_ready,
                    thread_error,
                    thread_bind_error,
                    thread_events,
                    cmd_rx,
                );
            });

        let (commands, thread) = match spawned {
            Ok(handle) => (Some(cmd_tx), Some(handle)),
            Err(e) => {
                set_error_text(
                    &session_error,
                    &format!("failed to spawn hotkey session thread: {e}"),
                );
                (None, None)
            }
        };
        Self {
            ready,
            session_error,
            events,
            commands: Mutex::new(commands),
            thread: Mutex::new(thread),
        }
    }

    fn session_error_text(&self) -> Option<String> {
        lock_string_slot(&self.session_error).clone()
    }

    fn register_unavailable(&self, detail: String) -> DomainError {
        DomainError::PlatformUnavailable(format!(
            "global hotkey registration unavailable: {detail}. \
             Fallback: bind a GNOME custom shortcut running \
             `skill-manager --activate <id>` (Settings → Keyboard → Custom Shortcuts); \
             in-app accelerators always work"
        ))
    }
}

impl Default for AshpdHotkeyPort {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for AshpdHotkeyPort {
    fn drop(&mut self) {
        // Closing the command channel is the thread's exit signal;
        // drop the sender BEFORE joining (same rule as sm-core's
        // watcher handle).
        let commands = self
            .commands
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take();
        drop(commands);
        let thread = self.thread.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some(thread) = thread {
            let _ = thread.join();
        }
    }
}

impl HotkeyPort for AshpdHotkeyPort {
    fn is_available(&self) -> bool {
        self.ready.load(Ordering::SeqCst)
    }

    fn register(&self, id: &str, sequence: &str) -> DomainResult<()> {
        if let Some(message) = self.session_error_text() {
            return Err(self.register_unavailable(message));
        }
        // Wait (bounded) for the session thread to finish setup.
        let deadline = Instant::now() + SESSION_READY_TIMEOUT;
        loop {
            if self.ready.load(Ordering::SeqCst) {
                break;
            }
            if let Some(message) = self.session_error_text() {
                return Err(self.register_unavailable(message));
            }
            if Instant::now() >= deadline {
                return Err(self.register_unavailable(
                    "timed out waiting for the GlobalShortcuts portal session".to_string(),
                ));
            }
            std::thread::sleep(Duration::from_millis(10));
        }

        let (reply_tx, reply_rx) = mpsc::channel();
        let sent = {
            let commands = self.commands.lock().unwrap_or_else(|e| e.into_inner());
            commands.as_ref().map(|tx| {
                tx.send(HotkeyCommand::Register {
                    id: id.to_string(),
                    sequence: sequence.to_string(),
                    reply: reply_tx,
                })
            })
        };
        match sent {
            Some(Ok(())) => {}
            _ => {
                let detail = self
                    .session_error_text()
                    .unwrap_or_else(|| "hotkey session thread has exited".to_string());
                return Err(self.register_unavailable(detail));
            }
        }
        match reply_rx.recv_timeout(SESSION_READY_TIMEOUT) {
            Ok(Ok(())) => Ok(()),
            Ok(Err(message)) => Err(self.register_unavailable(message)),
            Err(_) => Err(self.register_unavailable(
                "timed out waiting for hotkey registration acknowledgement".to_string(),
            )),
        }
    }

    fn unregister(&self, id: &str) -> DomainResult<()> {
        // Best-effort and idempotent (like the unavailable port):
        // the command queues in order behind any pending registers.
        let (reply_tx, _reply_rx) = mpsc::channel();
        let commands = self.commands.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(tx) = commands.as_ref() {
            let _ = tx.send(HotkeyCommand::Unregister {
                id: id.to_string(),
                reply: reply_tx,
            });
        }
        Ok(())
    }

    fn drain_events(&self) -> Vec<HotkeyEvent> {
        let mut queue = self.events.lock().unwrap_or_else(|e| e.into_inner());
        queue.drain(..).collect()
    }
}

fn lock_string_slot(slot: &Mutex<Option<String>>) -> std::sync::MutexGuard<'_, Option<String>> {
    slot.lock().unwrap_or_else(|e| e.into_inner())
}

fn set_error_text(slot: &Mutex<Option<String>>, message: &str) {
    *lock_string_slot(slot) = Some(short_detail(message));
}

fn short_detail(message: &str) -> String {
    if message.chars().count() > ERROR_DETAIL_CHARS {
        let prefix: String = message.chars().take(ERROR_DETAIL_CHARS).collect();
        format!("{prefix}…")
    } else {
        message.to_string()
    }
}

/// Thread entry: current-thread runtime driving the async session
/// loop (zbus tasks and the command poll share that one runtime).
fn run_hotkey_thread(
    env: EnvGetter,
    ready: Arc<AtomicBool>,
    session_error: Arc<Mutex<Option<String>>>,
    last_bind_error: Arc<Mutex<Option<String>>>,
    events: Arc<Mutex<VecDeque<HotkeyEvent>>>,
    commands: mpsc::Receiver<HotkeyCommand>,
) {
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(e) => {
            set_error_text(
                &session_error,
                &format!("failed to start hotkey runtime: {e}"),
            );
            return;
        }
    };
    runtime.block_on(run_session(
        env,
        ready,
        session_error,
        last_bind_error,
        events,
        commands,
    ));
}

async fn run_session(
    env: EnvGetter,
    ready: Arc<AtomicBool>,
    session_error: Arc<Mutex<Option<String>>>,
    last_bind_error: Arc<Mutex<Option<String>>>,
    events: Arc<Mutex<VecDeque<HotkeyEvent>>>,
    commands: mpsc::Receiver<HotkeyCommand>,
) {
    if let Err(e) = require_session_bus_with(&*env) {
        set_error_text(&session_error, &e.to_string());
        return;
    }
    let portal = match GlobalShortcuts::new().await {
        Ok(portal) => portal,
        Err(e) => {
            set_error_text(
                &session_error,
                &format!("GlobalShortcuts portal unavailable: {e}"),
            );
            return;
        }
    };
    let session = match portal.create_session().await {
        Ok(session) => session,
        Err(e) => {
            set_error_text(
                &session_error,
                &format!("GlobalShortcuts session failed: {e}"),
            );
            return;
        }
    };
    let mut activated = match portal.receive_activated().await {
        Ok(stream) => stream,
        Err(e) => {
            set_error_text(
                &session_error,
                &format!("GlobalShortcuts activation stream failed: {e}"),
            );
            return;
        }
    };
    ready.store(true, Ordering::SeqCst);

    // Local registry: BindShortcuts replaces the whole list per call.
    let mut registry: Vec<(String, String)> = Vec::new();
    let mut pending_bind = false;
    let mut last_change: Option<Instant> = None;

    loop {
        // Drain every pending command before judging debounce.
        let mut disconnected = false;
        loop {
            match commands.try_recv() {
                Ok(HotkeyCommand::Register {
                    id,
                    sequence,
                    reply,
                }) => {
                    match registry.iter_mut().find(|(existing, _)| *existing == id) {
                        Some(slot) => slot.1 = sequence,
                        None => registry.push((id.clone(), sequence)),
                    }
                    pending_bind = true;
                    last_change = Some(Instant::now());
                    let _ = reply.send(Ok(()));
                }
                Ok(HotkeyCommand::Unregister { id, reply }) => {
                    registry.retain(|(existing, _)| existing != &id);
                    pending_bind = true;
                    last_change = Some(Instant::now());
                    let _ = reply.send(());
                }
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    disconnected = true;
                    break;
                }
            }
        }
        if disconnected {
            break;
        }

        if pending_bind && last_change.is_some_and(|since| since.elapsed() >= BIND_DEBOUNCE) {
            // One wholesale bind with the full registry (ashpd 0.11:
            // NewShortcut::new(id, description).preferred_trigger(..);
            // bind_shortcuts(session, shortcuts, window_identifier)).
            let shortcuts: Vec<NewShortcut> = registry
                .iter()
                .map(|(id, sequence)| {
                    NewShortcut::new(id.clone(), id.clone())
                        .preferred_trigger(Some(sequence.as_str()))
                })
                .collect();
            // NOTE: `response()` blocks until the portal answers
            // (possibly a user dialog) — the same synchronous-wait
            // pattern the screenshot adapter uses. Event polling
            // resumes once the bind settles; failures land in
            // last_bind_error (documented type-level limitation).
            let bind_result = match portal.bind_shortcuts(&session, &shortcuts, None).await {
                Ok(request) => request.response().map(|_| ()),
                Err(e) => Err(e),
            };
            match bind_result {
                Ok(()) => *lock_string_slot(&last_bind_error) = None,
                Err(e) => set_error_text(
                    &last_bind_error,
                    &format!("GlobalShortcuts bind failed: {e}"),
                ),
            }
            pending_bind = false;
        }

        match tokio::time::timeout(Duration::from_millis(20), activated.next()).await {
            Ok(Some(activated)) => {
                events
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push_back(HotkeyEvent {
                        id: activated.shortcut_id().to_string(),
                    });
            }
            Ok(None) => {
                ready.store(false, Ordering::SeqCst);
                set_error_text(
                    &session_error,
                    "global shortcuts activation stream ended (portal session closed)",
                );
                break;
            }
            Err(_) => {}
        }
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
    fn ashpd_port_without_session_bus_is_unavailable_and_fails_fast() {
        // Deterministic no-bus path: env getter yields nothing, so
        // the session thread records the guard failure and exits.
        let port = AshpdHotkeyPort::with_env(Arc::new(|_| None));

        let started = Instant::now();
        let err = port
            .register("snap", "ctrl+alt+s")
            .expect_err("register without a session bus must fail");

        assert!(matches!(err, DomainError::PlatformUnavailable(_)), "{err}");
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "register must fail fast, took {:?}",
            started.elapsed()
        );
        assert!(!port.is_available());
        assert!(port.drain_events().is_empty());
        assert!(port.unregister("snap").is_ok());
    }

    /// Live: needs a GNOME 49+ GlobalShortcuts portal (may show a
    /// permission dialog on bind). Ignored — manual verification only.
    #[test]
    #[ignore = "live: needs the GlobalShortcuts portal (GNOME 49+) and may show a dialog"]
    fn live_ashpd_hotkey_port() {
        let port = AshpdHotkeyPort::new();
        // Poll briefly for session readiness; hosts without the
        // portal legitimately never become ready.
        let deadline = Instant::now() + Duration::from_secs(2);
        while !port.is_available() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        if !port.is_available() {
            return;
        }
        port.register("snap", "Control+alt+s")
            .expect("live register");
        assert!(port.drain_events().is_empty());
        assert!(port.unregister("snap").is_ok());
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
