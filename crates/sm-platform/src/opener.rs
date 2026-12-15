//! `xdg-open` opener implementing [`sm_domain::OpenerPort`] (parity P3:
//! reveal/open skill files in the file manager / default app).
//!
//! All process execution goes through [`CommandRunner`] (never
//! `std::process` directly), so tests script a `FakeCommandRunner`
//! and no real `xdg-open` ever spawns under test.
//!
//! * `open_path` runs exactly `xdg-open <path>` — one argument, output
//!   captured (so a failure's stderr can be reported, truncated).
//! * `reveal` opens the path's parent directory the same way (the
//!   portable `xdg-open` equivalent of "show in file manager" —
//!   there is no standard reveal verb). A path with no parent
//!   component (`"/"`, `""`, or a bare relative file name whose
//!   parent is empty) is [`DomainError::InvalidInput`]; callers pass
//!   canonical absolute paths from the inventory, which always have
//!   parents.
//!
//! Error mapping follows the clipboard adapter's pattern: missing
//! binary → [`DomainError::PlatformUnavailable`]; spawn/I/O failures
//! and non-zero exits → [`DomainError::Storage`] with a truncated
//! stderr tail. Paths are passed as a single argv entry (never a
//! shell string), so spaces/shell metacharacters in skill paths are
//! inert. Non-UTF-8 paths are rejected as `InvalidInput` rather than
//! lossily mangled (argv here is `String`-typed).

use crate::command::{
    CommandError, CommandOutput, CommandRequest, CommandRunner, StdCommandRunner,
};
use sm_domain::{DomainError, DomainResult, OpenerPort};
use std::path::Path;
use std::sync::Arc;

pub const XDG_OPEN: &str = "xdg-open";

const MAX_STDERR_DETAIL: usize = 200;

/// Open files/folders with the desktop's default handler via `xdg-open`.
pub struct XdgOpener {
    runner: Arc<dyn CommandRunner>,
}

impl XdgOpener {
    pub fn new(runner: Arc<dyn CommandRunner>) -> Self {
        Self { runner }
    }

    /// Production constructor using the real subprocess runner.
    pub fn with_std_runner() -> Self {
        Self::new(Arc::new(StdCommandRunner::new()))
    }

    fn run_xdg_open(&self, target: &Path) -> DomainResult<()> {
        let target_arg = target.to_str().ok_or_else(|| {
            DomainError::InvalidInput(format!(
                "path is not valid UTF-8 and cannot be passed to {XDG_OPEN}: {}",
                target.display()
            ))
        })?;
        let request = CommandRequest::new(XDG_OPEN).args(&[target_arg]);
        let output = self.runner.run(&request).map_err(map_command_error)?;
        if output.success {
            Ok(())
        } else {
            Err(failed_output_error(&output))
        }
    }
}

impl OpenerPort for XdgOpener {
    /// `xdg-open <path>`.
    fn open_path(&self, path: &Path) -> DomainResult<()> {
        self.run_xdg_open(path)
    }

    /// `xdg-open <parent dir>` — the portable reveal (see module docs).
    fn reveal(&self, path: &Path) -> DomainResult<()> {
        let parent = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .ok_or_else(|| {
                DomainError::InvalidInput(format!(
                    "cannot reveal path with no parent directory: {}",
                    path.display()
                ))
            })?;
        self.run_xdg_open(parent)
    }
}

fn map_command_error(error: CommandError) -> DomainError {
    match error {
        CommandError::NotFound { .. } => DomainError::PlatformUnavailable(format!(
            "{XDG_OPEN} not found: install the xdg-utils package providing {XDG_OPEN}"
        )),
        CommandError::Spawn { message, .. } | CommandError::Io { message, .. } => {
            DomainError::Storage(format!("{XDG_OPEN} failed: {message}"))
        }
    }
}

fn failed_output_error(output: &CommandOutput) -> DomainError {
    let detail = short_stderr(&output.stderr);
    if detail.is_empty() {
        DomainError::Storage(format!("{XDG_OPEN} failed (exit {:?})", output.code))
    } else {
        DomainError::Storage(format!(
            "{XDG_OPEN} failed (exit {:?}): {detail}",
            output.code
        ))
    }
}

fn short_stderr(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    let trimmed = text.trim();
    if trimmed.chars().count() > MAX_STDERR_DETAIL {
        let prefix: String = trimmed.chars().take(MAX_STDERR_DETAIL).collect();
        format!("{prefix}…")
    } else {
        trimmed.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::FakeCommandRunner;
    use std::path::PathBuf;

    /// Opener over a fake runner (never the real `xdg-open`).
    fn fake_opener(scripted: Option<CommandOutput>) -> (XdgOpener, Arc<FakeCommandRunner>) {
        let runner = Arc::new(FakeCommandRunner::new());
        if let Some(output) = scripted {
            runner.script(XDG_OPEN, output);
        }
        (XdgOpener::new(runner.clone()), runner)
    }

    #[test]
    fn open_path_runs_xdg_open_with_exactly_one_path_arg() {
        let (opener, runner) = fake_opener(None);
        let target = Path::new("/home/test/project/.agents/skills/alpha/SKILL.md");

        opener.open_path(target).expect("fake xdg-open succeeds");

        let calls = runner.calls();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].program, "xdg-open");
        assert_eq!(
            calls[0].args,
            vec!["/home/test/project/.agents/skills/alpha/SKILL.md".to_string()]
        );
        assert!(calls[0].capture_output);
        assert_eq!(calls[0].stdin, None);
    }

    #[test]
    fn reveal_opens_the_parent_directory() {
        let (opener, runner) = fake_opener(None);

        opener
            .reveal(Path::new(
                "/home/test/project/.agents/skills/alpha/SKILL.md",
            ))
            .expect("fake xdg-open succeeds");

        let calls = runner.calls();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].program, "xdg-open");
        assert_eq!(
            calls[0].args,
            vec!["/home/test/project/.agents/skills/alpha".to_string()]
        );
    }

    #[test]
    fn reveal_without_parent_is_invalid_input_and_runs_nothing() {
        let (opener, runner) = fake_opener(None);

        for path in [
            PathBuf::from("/"),
            PathBuf::from(""),
            PathBuf::from("bare-file.txt"),
        ] {
            let err = opener.reveal(&path).expect_err("no parent to reveal");
            assert!(
                matches!(err, DomainError::InvalidInput(_)),
                "{path:?}: {err:?}"
            );
        }
        assert!(runner.calls().is_empty(), "nothing may be spawned");
    }

    #[test]
    fn missing_binary_is_platform_unavailable() {
        let runner = Arc::new(FakeCommandRunner::new());
        runner.script_error(
            XDG_OPEN,
            CommandError::NotFound {
                program: XDG_OPEN.to_string(),
            },
        );
        let opener = XdgOpener::new(runner);

        let err = opener
            .open_path(Path::new("/tmp/whatever.txt"))
            .expect_err("missing xdg-open must fail");

        assert!(
            matches!(&err, DomainError::PlatformUnavailable(msg) if msg.contains("xdg-open")),
            "{err:?}"
        );
    }

    #[test]
    fn spawn_failure_is_storage_error() {
        let runner = Arc::new(FakeCommandRunner::new());
        runner.script_error(
            XDG_OPEN,
            CommandError::Spawn {
                program: XDG_OPEN.to_string(),
                message: "permission denied".to_string(),
            },
        );
        let opener = XdgOpener::new(runner);

        let err = opener
            .open_path(Path::new("/tmp/whatever.txt"))
            .expect_err("spawn failure must fail");

        assert!(
            matches!(&err, DomainError::Storage(msg) if msg.contains("permission denied")),
            "{err:?}"
        );
    }

    #[test]
    fn nonzero_exit_is_storage_error_with_truncated_stderr_tail() {
        let long_stderr = "e".repeat(1000);
        let (opener, _runner) = fake_opener(Some(CommandOutput::text_failure(3, &long_stderr)));

        let err = opener
            .open_path(Path::new("/tmp/whatever.txt"))
            .expect_err("non-zero exit must fail");

        let DomainError::Storage(message) = &err else {
            panic!("expected Storage error, got {err:?}");
        };
        assert!(message.contains("exit Some(3)"), "{message}");
        // 200-char stderr cap (+ ellipsis) inside the message.
        assert!(message.contains(&"e".repeat(200)), "{message}");
        assert!(
            !message.contains(&"e".repeat(201)),
            "stderr must be truncated"
        );
    }

    #[test]
    fn nonzero_exit_without_stderr_still_reports_exit_code() {
        let (opener, _runner) = fake_opener(Some(CommandOutput::failure(2, Vec::new())));

        let err = opener
            .open_path(Path::new("/tmp/whatever.txt"))
            .expect_err("non-zero exit must fail");

        assert!(
            matches!(&err, DomainError::Storage(msg) if msg.contains("exit Some(2)")),
            "{err:?}"
        );
    }
}
