//! `ydotool` paste adapter implementing [`sm_domain::PastePort`].
//!
//! Ported from Python `utils/linux.py` (`send_ctrl_v`,
//! `_ydotool_daemon_socket`, `ydotool_daemon_health`, `_CTRL_V_SEQUENCE`):
//! synthetic Ctrl+V via uinput with an **explicit key press/release
//! sequence** — never `ydotool` `+` combos, which can leave modifiers
//! stuck when a key event is dropped.
//!
//! Safety: [`paste`](YdotoolPaste) refuses before touching any subprocess
//! unless the central [`crate::input_guard`] allows injection. The guard
//! is injectable (a closure returning a refusal reason) so tests and
//! downstream callers can substitute it without mutating process env;
//! production code uses [`crate::input_guard::injection_refused_reason`],
//! the single source of truth.
//!
//! Availability checks mirror the Python path: binary presence first
//! (actionable install hint), then the daemon socket
//! (`$YDOTOOL_SOCKET`, else `$XDG_RUNTIME_DIR/.ydotool_socket`, else
//! `/tmp/.ydotool_socket`). Both failures are
//! [`DomainError::PlatformUnavailable`] — the caller falls back to the
//! "copied — press Ctrl+V yourself" UX.

use sm_domain::{DomainError, DomainResult, PastePort};
use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::Arc;

use crate::command::{CommandRequest, CommandRunner, StdCommandRunner};

/// ydotool key code for `KEY_LEFTCTRL`.
pub const KEY_CTRL: u32 = 29;
/// ydotool key code for `KEY_V`.
pub const KEY_V: u32 = 47;

/// Explicit Ctrl+V press/release sequence (`29:1` = Ctrl down, …).
/// Never collapse into a `"29+47"` combo argument.
pub const CTRL_V_SEQUENCE: [&str; 4] = ["29:1", "47:1", "47:0", "29:0"];

/// Guard predicate: returns `Some(reason)` to refuse injection.
pub type InjectionGuard = Arc<dyn Fn() -> Option<String> + Send + Sync>;

fn short_stderr(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    text.trim().chars().take(200).collect()
}

fn ydotool_socket_path_with_env<F: Fn(&str) -> Option<OsString>>(get: F) -> PathBuf {
    if let Some(path) = get("YDOTOOL_SOCKET").filter(|v| !v.is_empty()) {
        return PathBuf::from(path);
    }
    if let Some(runtime) = get("XDG_RUNTIME_DIR").filter(|v| !v.is_empty()) {
        return PathBuf::from(runtime).join(".ydotool_socket");
    }
    PathBuf::from("/tmp/.ydotool_socket")
}

/// Default ydotool daemon socket path from the real environment
/// (Python `_ydotool_daemon_socket` parity).
pub fn ydotool_socket_path() -> PathBuf {
    ydotool_socket_path_with_env(|key| std::env::var_os(key))
}

/// Daemon health, porting Python `ydotool_daemon_health`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum YdotoolHealth {
    Ok,
    NotInstalled,
    DaemonDown,
}

/// Probe via `runner`: binary missing → `NotInstalled`; `ydotool debug`
/// exits 0 → `Ok`; anything else → `DaemonDown`.
pub fn ydotool_daemon_health(runner: &dyn CommandRunner) -> YdotoolHealth {
    if runner.find_binary("ydotool").is_none() {
        return YdotoolHealth::NotInstalled;
    }
    match runner.run(&CommandRequest::new("ydotool").args(&["debug"])) {
        Ok(out) if out.success => YdotoolHealth::Ok,
        _ => YdotoolHealth::DaemonDown,
    }
}

/// Paste via `ydotool key` Ctrl+V sequence.
pub struct YdotoolPaste {
    runner: Arc<dyn CommandRunner>,
    guard: InjectionGuard,
    socket_path: Option<PathBuf>,
}

impl YdotoolPaste {
    /// Production constructor: real subprocess runner, real env socket
    /// path, and the crate's [`crate::input_guard`] as the guard.
    pub fn new(runner: Arc<dyn CommandRunner>) -> Self {
        Self::with_parts(
            runner,
            Arc::new(crate::input_guard::injection_refused_reason),
            None,
        )
    }

    /// Production constructor with the real subprocess runner.
    pub fn with_std_runner() -> Self {
        Self::new(Arc::new(StdCommandRunner::new()))
    }

    /// Substitute the injection guard (tests, MCP bridge checks).
    pub fn with_guard(runner: Arc<dyn CommandRunner>, guard: InjectionGuard) -> Self {
        Self::with_parts(runner, guard, None)
    }

    /// Pin the daemon socket path (tests); guard stays the real env guard.
    pub fn with_socket_path(runner: Arc<dyn CommandRunner>, socket_path: PathBuf) -> Self {
        Self::with_parts(
            runner,
            Arc::new(crate::input_guard::injection_refused_reason),
            Some(socket_path),
        )
    }

    fn with_parts(
        runner: Arc<dyn CommandRunner>,
        guard: InjectionGuard,
        socket_path: Option<PathBuf>,
    ) -> Self {
        Self {
            runner,
            guard,
            socket_path,
        }
    }

    fn socket(&self) -> PathBuf {
        self.socket_path.clone().unwrap_or_else(ydotool_socket_path)
    }
}

impl PastePort for YdotoolPaste {
    fn paste(&self) -> DomainResult<()> {
        if let Some(reason) = (self.guard)() {
            return Err(DomainError::PlatformUnavailable(reason));
        }
        if self.runner.find_binary("ydotool").is_none() {
            return Err(DomainError::PlatformUnavailable(
                "ydotool not found on PATH: install it (e.g. `sudo apt install ydotool`) \
                 and ensure your user is in the `input` group"
                    .to_string(),
            ));
        }
        let socket = self.socket();
        if !socket.exists() {
            return Err(DomainError::PlatformUnavailable(format!(
                "ydotool daemon socket not found at {}: start the daemon \
                 (`ydotoold`, or `systemctl --user enable --now ydotool`)",
                socket.display()
            )));
        }

        let mut args: Vec<&str> = vec!["key"];
        args.extend(CTRL_V_SEQUENCE.iter().copied());
        let request = CommandRequest::new("ydotool").args(&args);
        let out = self.runner.run(&request).map_err(|e| match e {
            crate::command::CommandError::NotFound { .. } => DomainError::PlatformUnavailable(
                "ydotool disappeared between the presence check and spawn: \
                     ensure it is installed and on PATH"
                    .to_string(),
            ),
            crate::command::CommandError::Spawn { message, .. }
            | crate::command::CommandError::Io { message, .. } => {
                DomainError::Storage(format!("ydotool failed: {message}"))
            }
        })?;
        if out.success {
            Ok(())
        } else {
            let detail = short_stderr(&out.stderr);
            if detail.is_empty() {
                Err(DomainError::Storage(format!(
                    "ydotool key failed (exit {:?})",
                    out.code
                )))
            } else {
                Err(DomainError::Storage(format!(
                    "ydotool key failed (exit {:?}): {detail}",
                    out.code
                )))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::{CommandError, CommandOutput, FakeCommandRunner};
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::sync::Arc;

    fn allow_guard() -> InjectionGuard {
        Arc::new(|| None)
    }

    fn refuse_guard() -> InjectionGuard {
        Arc::new(|| Some("input injection disabled: test refusal".to_string()))
    }

    fn paste_with_socket(
        fake: &Arc<FakeCommandRunner>,
        guard: InjectionGuard,
        socket: PathBuf,
    ) -> YdotoolPaste {
        let mut paste = YdotoolPaste::with_guard(fake.clone() as Arc<dyn CommandRunner>, guard);
        paste.socket_path = Some(socket);
        paste
    }

    fn touch_socket(dir: &std::path::Path) -> PathBuf {
        let socket = dir.join(".ydotool_socket");
        std::fs::write(&socket, b"placeholder").expect("create fake socket file");
        socket
    }

    #[test]
    fn guard_refusal_short_circuits_before_any_subprocess() {
        let fake = Arc::new(FakeCommandRunner::new());
        fake.add_binary("ydotool");
        let dir = crate::test_support::temp_dir("paste-guard");
        let socket = touch_socket(&dir);
        let paste = paste_with_socket(&fake, refuse_guard(), socket);

        let err = paste.paste().expect_err("guard must refuse");
        assert!(matches!(err, DomainError::PlatformUnavailable(_)), "{err}");
        assert!(err.to_string().contains("test refusal"), "{err}");
        assert_eq!(fake.calls().len(), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_binary_is_platform_unavailable_with_install_hint() {
        let fake = Arc::new(FakeCommandRunner::new()); // no binaries added
        let dir = crate::test_support::temp_dir("paste-nobin");
        let socket = touch_socket(&dir);
        let paste = paste_with_socket(&fake, allow_guard(), socket);

        let err = paste.paste().expect_err("ydotool missing");
        assert!(matches!(err, DomainError::PlatformUnavailable(_)), "{err}");
        let msg = err.to_string();
        assert!(msg.contains("ydotool not found"), "{msg}");
        assert!(msg.contains("input"), "{msg}");
        assert_eq!(fake.calls().len(), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_socket_is_platform_unavailable_with_daemon_hint() {
        let fake = Arc::new(FakeCommandRunner::new());
        fake.add_binary("ydotool");
        let dir = crate::test_support::temp_dir("paste-nosock");
        let socket = dir.join(".ydotool_socket"); // deliberately not created
        let paste = paste_with_socket(&fake, allow_guard(), socket.clone());

        let err = paste.paste().expect_err("daemon down");
        assert!(matches!(err, DomainError::PlatformUnavailable(_)), "{err}");
        let msg = err.to_string();
        assert!(msg.contains("daemon socket not found"), "{msg}");
        assert!(msg.contains(&socket.display().to_string()), "{msg}");
        assert!(msg.contains("ydotoold"), "{msg}");
        assert_eq!(fake.calls().len(), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn paste_sends_explicit_ctrl_v_sequence() {
        let fake = Arc::new(FakeCommandRunner::new());
        fake.add_binary("ydotool");
        fake.script("ydotool", CommandOutput::success(Vec::new()));
        let dir = crate::test_support::temp_dir("paste-ok");
        let socket = touch_socket(&dir);
        let paste = paste_with_socket(&fake, allow_guard(), socket);

        paste.paste().expect("paste succeeds");

        let calls = fake.calls_for("ydotool");
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].args, vec!["key", "29:1", "47:1", "47:0", "29:0"]);
        assert!(
            calls[0].args.iter().all(|a| !a.contains('+')),
            "must never use '+' combos: {:?}",
            calls[0].args
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ydotool_nonzero_exit_is_storage_error() {
        let fake = Arc::new(FakeCommandRunner::new());
        fake.add_binary("ydotool");
        fake.script("ydotool", CommandOutput::text_failure(3, "uinput busy"));
        let dir = crate::test_support::temp_dir("paste-fail");
        let socket = touch_socket(&dir);
        let paste = paste_with_socket(&fake, allow_guard(), socket);

        let err = paste.paste().expect_err("ydotool failed");
        assert!(matches!(err, DomainError::Storage(_)), "{err}");
        assert!(err.to_string().contains("uinput busy"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ydotool_vanishing_after_check_is_platform_unavailable() {
        let fake = Arc::new(FakeCommandRunner::new());
        fake.add_binary("ydotool");
        fake.script_error(
            "ydotool",
            CommandError::NotFound {
                program: "ydotool".to_string(),
            },
        );
        let dir = crate::test_support::temp_dir("paste-vanish");
        let socket = touch_socket(&dir);
        let paste = paste_with_socket(&fake, allow_guard(), socket);

        let err = paste.paste().expect_err("vanished");
        assert!(matches!(err, DomainError::PlatformUnavailable(_)), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn default_guard_refuses_without_opt_in_env() {
        // In the test environment SM_ALLOW_INJECTION is unset, so the real
        // guard must refuse (PlatformUnavailable) before any subprocess.
        // If a developer exports SM_ALLOW_INJECTION=1 globally this still
        // expects PlatformUnavailable from the missing-binary check when
        // ydotool is absent in the fake, so it stays deterministic.
        let fake = Arc::new(FakeCommandRunner::new());
        let paste = YdotoolPaste::new(fake.clone() as Arc<dyn CommandRunner>);
        let err = paste.paste().expect_err("must not paste");
        assert!(matches!(err, DomainError::PlatformUnavailable(_)), "{err}");
        assert_eq!(fake.calls().len(), 0);
    }

    #[test]
    fn daemon_health_states() {
        let fake = FakeCommandRunner::new();
        assert_eq!(ydotool_daemon_health(&fake), YdotoolHealth::NotInstalled);

        fake.add_binary("ydotool");
        fake.script("ydotool", CommandOutput::text_failure(1, "socket gone"));
        assert_eq!(ydotool_daemon_health(&fake), YdotoolHealth::DaemonDown);

        fake.script("ydotool", CommandOutput::success(Vec::new()));
        assert_eq!(ydotool_daemon_health(&fake), YdotoolHealth::Ok);

        fake.script_error(
            "ydotool",
            CommandError::Io {
                program: "ydotool".to_string(),
                message: "boom".to_string(),
            },
        );
        assert_eq!(ydotool_daemon_health(&fake), YdotoolHealth::DaemonDown);
    }

    #[test]
    fn socket_path_precedence() {
        let env: RefCell<HashMap<String, String>> = RefCell::new(HashMap::new());
        let get = |key: &str| env.borrow().get(key).map(OsString::from);

        // Fallback.
        assert_eq!(
            ydotool_socket_path_with_env(get),
            PathBuf::from("/tmp/.ydotool_socket")
        );
        // XDG_RUNTIME_DIR.
        env.borrow_mut()
            .insert("XDG_RUNTIME_DIR".to_string(), "/run/user/1000".to_string());
        assert_eq!(
            ydotool_socket_path_with_env(get),
            PathBuf::from("/run/user/1000/.ydotool_socket")
        );
        // Explicit YDOTOOL_SOCKET wins.
        env.borrow_mut()
            .insert("YDOTOOL_SOCKET".to_string(), "/custom/sock".to_string());
        assert_eq!(
            ydotool_socket_path_with_env(get),
            PathBuf::from("/custom/sock")
        );
        // Empty values are ignored.
        env.borrow_mut()
            .insert("YDOTOOL_SOCKET".to_string(), String::new());
        assert_eq!(
            ydotool_socket_path_with_env(get),
            PathBuf::from("/run/user/1000/.ydotool_socket")
        );
    }
}
