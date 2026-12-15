//! Subprocess abstraction: the **only** way platform adapters in this crate
//! spawn external tools (`wl-copy`, `wl-paste`, `ydotool`, later `git`).
//!
//! Two implementations exist:
//!
//! * [`StdCommandRunner`] — the real `std::process` implementation.
//! * [`FakeCommandRunner`] — a recording, scriptable fake for tests, so no
//!   unit test ever spawns a real clipboard/paste tool against the user's
//!   live session.
//!
//! The `capture_output` flag on [`CommandRequest`] exists because of a
//! Wayland subtlety ported from the Python implementation
//! (`utils/linux.py::set_clipboard`): `wl-copy` forks a child that keeps
//! owning the selection. If the child's stdout/stderr are pipes inherited
//! from us, a capturing wait blocks until that child exits — i.e. until the
//! selection is lost. Forking owners therefore run with stdout/stderr
//! discarded (`DEVNULL` in Python, [`std::process::Stdio::null`] here).

use std::collections::{HashMap, HashSet, VecDeque};
use std::fmt;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, MutexGuard};

/// Completed-process result returned by a [`CommandRunner`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandOutput {
    pub success: bool,
    pub code: Option<i32>,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

impl CommandOutput {
    pub fn success(stdout: Vec<u8>) -> Self {
        Self {
            success: true,
            code: Some(0),
            stdout,
            stderr: Vec::new(),
        }
    }

    pub fn text_success(stdout: &str) -> Self {
        Self::success(stdout.as_bytes().to_vec())
    }

    pub fn failure(code: i32, stderr: Vec<u8>) -> Self {
        Self {
            success: false,
            code: Some(code),
            stdout: Vec::new(),
            stderr,
        }
    }

    pub fn text_failure(code: i32, stderr: &str) -> Self {
        Self::failure(code, stderr.as_bytes().to_vec())
    }
}

/// Why a subprocess call could not be completed at all (as opposed to the
/// process running and exiting non-zero, which is a [`CommandOutput`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommandError {
    /// The executable was not found on `PATH` or in the fallback bin dirs.
    NotFound { program: String },
    /// The process could not be spawned (permission, exec format, …).
    Spawn { program: String, message: String },
    /// I/O failed while writing stdin or waiting for the child.
    Io { program: String, message: String },
}

impl fmt::Display for CommandError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CommandError::NotFound { program } => write!(f, "{program} not found"),
            CommandError::Spawn { program, message } => {
                write!(f, "failed to spawn {program}: {message}")
            }
            CommandError::Io { program, message } => {
                write!(f, "I/O talking to {program}: {message}")
            }
        }
    }
}

impl std::error::Error for CommandError {}

/// One subprocess invocation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandRequest {
    pub program: String,
    pub args: Vec<String>,
    pub stdin: Option<Vec<u8>>,
    /// `true` captures stdout/stderr; `false` discards them (required for
    /// forking selection owners such as `wl-copy` — see module docs).
    pub capture_output: bool,
    /// Working directory for the child process; `None` inherits ours.
    pub cwd: Option<PathBuf>,
}

impl CommandRequest {
    pub fn new(program: impl Into<String>) -> Self {
        Self {
            program: program.into(),
            args: Vec::new(),
            stdin: None,
            capture_output: true,
            cwd: None,
        }
    }

    pub fn args(mut self, args: &[&str]) -> Self {
        self.args = args.iter().map(|a| a.to_string()).collect();
        self
    }

    pub fn stdin(mut self, bytes: Vec<u8>) -> Self {
        self.stdin = Some(bytes);
        self
    }

    pub fn capture_output(mut self, capture: bool) -> Self {
        self.capture_output = capture;
        self
    }

    /// Run the child with `path` as its working directory.
    pub fn current_dir(mut self, path: impl Into<PathBuf>) -> Self {
        self.cwd = Some(path.into());
        self
    }
}

/// Runs external commands. Adapters depend on this trait, never on
/// `std::process` directly, so tests can substitute [`FakeCommandRunner`].
pub trait CommandRunner: Send + Sync {
    fn run(&self, request: &CommandRequest) -> Result<CommandOutput, CommandError>;

    /// Locate an executable by bare name (`"wl-copy"`), or `None` if absent.
    fn find_binary(&self, name: &str) -> Option<PathBuf>;
}

/// Fallback bin dirs probed after `PATH` (mirrors the Python
/// `find_system_binary` behaviour, minus `~/.local/bin` which is appended
/// from `$HOME` when set).
const FALLBACK_BIN_DIRS: &[&str] = &["/usr/bin", "/usr/local/bin", "/bin", "/snap/bin"];

fn is_executable_file(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        match std::fs::metadata(path) {
            Ok(md) => md.is_file() && md.permissions().mode() & 0o111 != 0,
            Err(_) => false,
        }
    }
    #[cfg(not(unix))]
    {
        path.is_file()
    }
}

/// Search `search_dirs` (in order) for an executable called `name`.
/// A `name` containing a path separator is checked directly.
pub(crate) fn find_binary_in(name: &str, search_dirs: &[PathBuf]) -> Option<PathBuf> {
    if name.contains('/') {
        let candidate = PathBuf::from(name);
        return is_executable_file(&candidate).then_some(candidate);
    }
    search_dirs
        .iter()
        .map(|dir| dir.join(name))
        .find(|candidate| is_executable_file(candidate))
}

/// Real runner backed by `std::process`.
#[derive(Debug, Default)]
pub struct StdCommandRunner;

impl StdCommandRunner {
    pub fn new() -> Self {
        Self
    }
}

impl CommandRunner for StdCommandRunner {
    fn run(&self, request: &CommandRequest) -> Result<CommandOutput, CommandError> {
        let program_path = if request.program.contains('/') {
            Some(PathBuf::from(&request.program))
        } else {
            self.find_binary(&request.program)
        };
        let Some(program_path) = program_path else {
            return Err(CommandError::NotFound {
                program: request.program.clone(),
            });
        };

        let mut cmd = Command::new(&program_path);
        cmd.args(&request.args);
        if let Some(cwd) = &request.cwd {
            cmd.current_dir(cwd);
        }
        // Port of Python `linux.get_clean_env`: bundled-appimages/frozen
        // builds leak a private LD_LIBRARY_PATH that breaks host binaries.
        match std::env::var_os("LD_LIBRARY_PATH_ORIG") {
            Some(orig) => {
                cmd.env("LD_LIBRARY_PATH", orig);
            }
            None => {
                cmd.env_remove("LD_LIBRARY_PATH");
            }
        }
        cmd.stdin(if request.stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        });
        if request.capture_output {
            cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
        } else {
            cmd.stdout(Stdio::null()).stderr(Stdio::null());
        }

        let mut child = cmd.spawn().map_err(|e| CommandError::Spawn {
            program: request.program.clone(),
            message: e.to_string(),
        })?;

        let mut stdin_handle = child.stdin.take();
        let output = std::thread::scope(|scope| {
            if let (Some(data), Some(mut stdin)) = (request.stdin.as_ref(), stdin_handle.take()) {
                // Scoped thread: writing stdin can block on a full pipe
                // buffer while the child writes captured output.
                scope.spawn(move || {
                    let _ = stdin.write_all(data);
                    // `stdin` drops here, closing the pipe.
                });
            }
            child.wait_with_output()
        });
        match output {
            Ok(out) => Ok(CommandOutput {
                success: out.status.success(),
                code: out.status.code(),
                stdout: out.stdout,
                stderr: out.stderr,
            }),
            Err(e) => Err(CommandError::Io {
                program: request.program.clone(),
                message: e.to_string(),
            }),
        }
    }

    fn find_binary(&self, name: &str) -> Option<PathBuf> {
        if name.contains('/') {
            return find_binary_in(name, &[]);
        }
        let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
            .map(|p| std::env::split_paths(&p).collect())
            .unwrap_or_default();
        dirs.extend(FALLBACK_BIN_DIRS.iter().map(PathBuf::from));
        if let Some(home) = std::env::var_os("HOME")
            && !home.is_empty()
        {
            dirs.push(PathBuf::from(home).join(".local/bin"));
        }
        find_binary_in(name, &dirs)
    }
}

/// One invocation observed by [`FakeCommandRunner`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordedCall {
    pub program: String,
    pub args: Vec<String>,
    pub stdin: Option<Vec<u8>>,
    pub capture_output: bool,
    pub cwd: Option<PathBuf>,
}

/// Recording, scriptable [`CommandRunner`] for tests.
///
/// * Every `run` is recorded (see [`FakeCommandRunner::calls`]).
/// * Results are scripted per exact program string (`"wl-copy"`,
///   `"wl-paste"`, …) and consumed FIFO. Unscripted calls succeed with
///   empty output.
/// * `find_binary` only reports names registered via
///   [`FakeCommandRunner::add_binary`]; by default nothing is "installed",
///   so missing-binary paths are exercised by default.
///
/// Methods take `&self` (interior mutability) so a test can hand
/// `Arc<FakeCommandRunner>` to an adapter and keep scripting/asserting
/// through the same handle.
#[derive(Debug, Default)]
pub struct FakeCommandRunner {
    calls: Mutex<Vec<RecordedCall>>,
    scripts: Mutex<HashMap<String, VecDeque<Result<CommandOutput, CommandError>>>>,
    binaries: Mutex<HashSet<String>>,
}

impl FakeCommandRunner {
    pub fn new() -> Self {
        Self::default()
    }

    /// Mark `name` as installed for `find_binary`.
    pub fn add_binary(&self, name: &str) -> &Self {
        self.lock_binaries().insert(name.to_string());
        self
    }

    /// Queue a successful/failed process result for the next `run` of
    /// `program`.
    pub fn script(&self, program: &str, output: CommandOutput) -> &Self {
        self.lock_scripts()
            .entry(program.to_string())
            .or_default()
            .push_back(Ok(output));
        self
    }

    /// Shorthand for scripting a succeeding call with text stdout.
    pub fn script_text(&self, program: &str, stdout: &str) -> &Self {
        self.script(program, CommandOutput::text_success(stdout))
    }

    /// Queue a runner-level failure (e.g. binary vanished between the
    /// presence check and the spawn).
    pub fn script_error(&self, program: &str, error: CommandError) -> &Self {
        self.lock_scripts()
            .entry(program.to_string())
            .or_default()
            .push_back(Err(error));
        self
    }

    pub fn calls(&self) -> Vec<RecordedCall> {
        self.lock_calls().clone()
    }

    pub fn calls_for(&self, program: &str) -> Vec<RecordedCall> {
        self.lock_calls()
            .iter()
            .filter(|c| c.program == program)
            .cloned()
            .collect()
    }

    pub fn call_count(&self, program: &str) -> usize {
        self.calls_for(program).len()
    }

    fn lock_calls(&self) -> MutexGuard<'_, Vec<RecordedCall>> {
        self.calls.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn lock_scripts(
        &self,
    ) -> MutexGuard<'_, HashMap<String, VecDeque<Result<CommandOutput, CommandError>>>> {
        self.scripts.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn lock_binaries(&self) -> MutexGuard<'_, HashSet<String>> {
        self.binaries.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl CommandRunner for FakeCommandRunner {
    fn run(&self, request: &CommandRequest) -> Result<CommandOutput, CommandError> {
        self.lock_calls().push(RecordedCall {
            program: request.program.clone(),
            args: request.args.clone(),
            stdin: request.stdin.clone(),
            capture_output: request.capture_output,
            cwd: request.cwd.clone(),
        });
        let scripted = self
            .lock_scripts()
            .get_mut(&request.program)
            .and_then(|queue| queue.pop_front());
        match scripted {
            Some(result) => result,
            None => Ok(CommandOutput::success(Vec::new())),
        }
    }

    fn find_binary(&self, name: &str) -> Option<PathBuf> {
        self.lock_binaries()
            .contains(name)
            .then(|| PathBuf::from(name))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fake_records_calls_and_consumes_script_fifo() {
        let fake = FakeCommandRunner::new();
        fake.add_binary("wl-paste");
        fake.script_text("wl-paste", "first");
        fake.script("wl-paste", CommandOutput::text_failure(2, "nope"));

        let req = CommandRequest::new("wl-paste");
        let a = fake.run(&req).expect("scripted");
        let b = fake.run(&req).expect("scripted");
        let c = fake.run(&req).expect("unscripted defaults to success");

        assert_eq!(a.stdout, b"first");
        assert!(!b.success);
        assert_eq!(b.code, Some(2));
        assert!(c.success && c.stdout.is_empty());
        assert_eq!(fake.call_count("wl-paste"), 3);
        assert_eq!(
            fake.find_binary("wl-paste"),
            Some(PathBuf::from("wl-paste"))
        );
        assert_eq!(fake.find_binary("wl-copy"), None);
    }

    #[test]
    fn fake_script_error_surfaces() {
        let fake = FakeCommandRunner::new();
        fake.script_error(
            "wl-copy",
            CommandError::NotFound {
                program: "wl-copy".to_string(),
            },
        );
        let err = fake
            .run(&CommandRequest::new("wl-copy").capture_output(false))
            .expect_err("scripted error");
        assert!(matches!(err, CommandError::NotFound { .. }));
        assert!(!fake.calls()[0].capture_output);
    }

    #[test]
    fn std_runner_executes_only_harmless_system_binaries() {
        // Covers the real plumbing with /usr/bin/true, false and echo —
        // never wl-copy/wl-paste/ydotool (those run only via the ignored
        // live test in tests/live_clipboard.rs).
        let runner = StdCommandRunner::new();
        assert!(runner.find_binary("true").is_some());

        let out = runner.run(&CommandRequest::new("true")).expect("true runs");
        assert!(out.success);

        let out = runner
            .run(&CommandRequest::new("false"))
            .expect("false runs");
        assert!(!out.success);
        assert_eq!(out.code, Some(1));

        // The wl-copy call shape: stdin fed, output discarded.
        let out = runner
            .run(
                &CommandRequest::new("true")
                    .stdin(b"payload".to_vec())
                    .capture_output(false),
            )
            .expect("true with stdin runs");
        assert!(out.success && out.stdout.is_empty());

        let out = runner
            .run(&CommandRequest::new("echo").args(&["hello"]))
            .expect("echo runs");
        assert_eq!(out.stdout, b"hello\n");

        let err = runner
            .run(&CommandRequest::new("sm-platform-no-such-binary-xyz"))
            .expect_err("missing binary");
        assert!(matches!(err, CommandError::NotFound { .. }), "{err}");
    }

    #[test]
    fn std_runner_applies_current_dir() {
        let dir = crate::test_support::temp_dir("cwd");
        let runner = StdCommandRunner::new();

        let out = runner
            .run(&CommandRequest::new("pwd").current_dir(dir.clone()))
            .expect("pwd runs");
        assert!(out.success);
        let reported = String::from_utf8_lossy(&out.stdout);
        assert_eq!(
            reported.trim(),
            dir.canonicalize()
                .expect("canonical temp dir")
                .display()
                .to_string()
        );

        // Default (no cwd) records None on the fake side too.
        let fake = FakeCommandRunner::new();
        let _ = fake.run(&CommandRequest::new("true"));
        assert_eq!(fake.calls()[0].cwd, None);
        let _ = fake.run(&CommandRequest::new("true").current_dir(dir.join("sub")));
        assert_eq!(fake.calls()[1].cwd, Some(dir.join("sub")));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn find_binary_in_skips_non_executables() {
        use std::io::Write as _;
        let dir = crate::test_support::temp_dir("findbin");
        let plain = dir.join("tool-plain");
        std::fs::File::create(&plain)
            .expect("create")
            .write_all(b"x")
            .expect("write");

        // Not executable -> not found.
        assert_eq!(
            find_binary_in("tool-plain", std::slice::from_ref(&dir)),
            None
        );

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&plain, std::fs::Permissions::from_mode(0o755))
                .expect("chmod");
            assert_eq!(
                find_binary_in("tool-plain", std::slice::from_ref(&dir)),
                Some(plain.clone())
            );
            // Path-like names are checked directly.
            assert_eq!(
                find_binary_in(plain.to_str().expect("utf8"), &[]),
                Some(plain)
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
