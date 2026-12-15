//! Generic subprocess execution implementing
//! [`sm_domain::ProcessPort`] (parity P5 follow-up: `npx` package
//! installs and similar tool invocations on behalf of `sm-core`).
//!
//! All execution goes through [`CommandRunner`] (never
//! `std::process` directly), so tests script a `FakeCommandRunner`
//! and never spawn a real tool. The working directory is always set
//! explicitly from the trait's `cwd` argument.
//!
//! Error mapping follows the crate's established patterns
//! (clipboard/git adapters): missing binary →
//! [`DomainError::PlatformUnavailable`]; spawn/I/O failures and
//! non-zero exits → [`DomainError::Storage`] carrying only a bounded
//! (≤200-char) tail of stderr. On success the captured stdout is
//! returned as text (lossy UTF-8 — tool output here is diagnostic
//! text, not binary data).

use crate::command::{
    CommandError, CommandOutput, CommandRequest, CommandRunner, StdCommandRunner,
};
use sm_domain::{DomainError, DomainResult, ProcessPort};
use std::path::Path;
use std::sync::Arc;

const STDERR_TAIL_CHARS: usize = 200;

/// `ProcessPort` backed by any [`CommandRunner`].
pub struct StdProcess {
    runner: Arc<dyn CommandRunner>,
}

impl StdProcess {
    pub fn new(runner: Arc<dyn CommandRunner>) -> Self {
        Self { runner }
    }

    /// Production constructor using the real subprocess runner.
    pub fn with_std_runner() -> Self {
        Self::new(Arc::new(StdCommandRunner::new()))
    }
}

impl ProcessPort for StdProcess {
    fn run(&self, program: &str, args: &[&str], cwd: &Path) -> DomainResult<String> {
        let request = CommandRequest::new(program)
            .args(args)
            .current_dir(cwd.to_path_buf());
        let output = self
            .runner
            .run(&request)
            .map_err(|e| map_command_error(program, e))?;
        if output.success {
            Ok(String::from_utf8_lossy(&output.stdout).into_owned())
        } else {
            Err(failed_output_error(program, &output))
        }
    }
}

fn map_command_error(program: &str, error: CommandError) -> DomainError {
    match error {
        CommandError::NotFound { .. } => DomainError::PlatformUnavailable(format!(
            "{program} not found: the command is not installed or not on PATH"
        )),
        CommandError::Spawn { message, .. } | CommandError::Io { message, .. } => {
            DomainError::Storage(format!("{program} failed: {message}"))
        }
    }
}

fn failed_output_error(program: &str, output: &CommandOutput) -> DomainError {
    let detail = stderr_tail(&output.stderr);
    if detail.is_empty() {
        DomainError::Storage(format!("{program} failed (exit {:?})", output.code))
    } else {
        DomainError::Storage(format!(
            "{program} failed (exit {:?}): {detail}",
            output.code
        ))
    }
}

/// Last ≤200 chars of stderr (the actionable part is at the end for
/// most tools), char-boundary safe.
fn stderr_tail(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    let trimmed = text.trim();
    let count = trimmed.chars().count();
    if count > STDERR_TAIL_CHARS {
        trimmed
            .chars()
            .skip(count - STDERR_TAIL_CHARS)
            .collect::<String>()
            .trim_start()
            .to_string()
    } else {
        trimmed.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::FakeCommandRunner;
    use std::path::PathBuf;

    fn fake_process() -> (Arc<FakeCommandRunner>, StdProcess) {
        let runner = Arc::new(FakeCommandRunner::new());
        let process = StdProcess::new(runner.clone());
        (runner, process)
    }

    #[test]
    fn run_records_program_args_and_cwd_and_returns_stdout() {
        let (runner, process) = fake_process();
        runner.script_text("npx", "installed ok\n");
        let cwd = Path::new("/work/proj");

        let stdout = process
            .run("npx", &["-y", "some-package"], cwd)
            .expect("scripted success");

        assert_eq!(stdout, "installed ok\n");
        let calls = runner.calls();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].program, "npx");
        assert_eq!(
            calls[0].args,
            vec!["-y".to_string(), "some-package".to_string()]
        );
        assert_eq!(calls[0].cwd, Some(PathBuf::from("/work/proj")));
        assert!(calls[0].capture_output, "stdout must be captured");
        assert_eq!(calls[0].stdin, None);
    }

    #[test]
    fn missing_binary_maps_to_platform_unavailable() {
        let (runner, process) = fake_process();
        runner.script_error(
            "npx",
            CommandError::NotFound {
                program: "npx".to_string(),
            },
        );

        let err = process
            .run("npx", &["-y", "some-package"], Path::new("/work/proj"))
            .expect_err("missing binary must fail");

        assert!(
            matches!(&err, DomainError::PlatformUnavailable(msg) if msg.contains("npx not found")),
            "{err:?}"
        );
    }

    #[test]
    fn spawn_failure_maps_to_storage() {
        let (runner, process) = fake_process();
        runner.script_error(
            "npx",
            CommandError::Spawn {
                program: "npx".to_string(),
                message: "permission denied".to_string(),
            },
        );

        let err = process
            .run("npx", &[], Path::new("/work/proj"))
            .expect_err("spawn failure must fail");

        assert!(
            matches!(&err, DomainError::Storage(msg) if msg.contains("permission denied")),
            "{err:?}"
        );
    }

    #[test]
    fn nonzero_exit_maps_to_storage_with_stderr_tail() {
        let (runner, process) = fake_process();
        let long_stderr = format!("{}TAILEND", "x".repeat(500));
        runner.script("npx", CommandOutput::text_failure(1, &long_stderr));

        let err = process
            .run("npx", &["-y", "broken"], Path::new("/work/proj"))
            .expect_err("non-zero exit must fail");

        let DomainError::Storage(message) = &err else {
            panic!("expected Storage error, got {err:?}");
        };
        assert!(message.contains("npx failed (exit Some(1))"), "{message}");
        // Tail semantics: the end of stderr survives, the head is cut.
        assert!(message.contains("TAILEND"), "{message}");
        assert!(
            !message.contains(&"x".repeat(201)),
            "stderr must be tail-truncated"
        );
    }

    #[test]
    fn nonzero_exit_without_stderr_still_reports_exit_code() {
        let (runner, process) = fake_process();
        runner.script("npx", CommandOutput::failure(3, Vec::new()));

        let err = process
            .run("npx", &[], Path::new("/work/proj"))
            .expect_err("non-zero exit must fail");

        assert!(
            matches!(&err, DomainError::Storage(msg) if msg.contains("exit Some(3)")),
            "{err:?}"
        );
    }
}
