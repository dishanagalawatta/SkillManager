//! `wl-copy` / `wl-paste` clipboard adapter implementing
//! [`sm_domain::ClipboardPort`] (ADR-0024 pattern, spec §4.1).
//!
//! On Wayland only the owning client can serve a selection, so the write
//! path is: spawn `wl-copy` (its default mode forks a short-lived owner
//! process that inherits nothing from us because stdout/stderr are
//! discarded — see [`crate::command`] module docs), feed the payload on
//! stdin, close stdin, wait for the parent to exit, then **verify** by
//! reading the selection back with `wl-paste` and comparing. Verification
//! retries a bounded number of times with a small backoff to absorb the
//! window between the `wl-copy` parent exiting and the forked child
//! registering the selection (measured at ~0.17 s in the Python service).
//!
//! Errors are typed: missing binaries →
//! [`DomainError::PlatformUnavailable`]; empty/non-PNG image payloads →
//! [`DomainError::InvalidInput`]; spawn/I/O failures and unverified
//! read-backs → [`DomainError::Storage`]. Clipboard content itself is
//! never included in error messages (lengths only), since copied text may
//! be a token.

use sm_domain::{ClipboardPort, DomainError, DomainResult};
use std::sync::Arc;
use std::time::Duration;

use crate::command::{
    CommandError, CommandOutput, CommandRequest, CommandRunner, StdCommandRunner,
};

pub const WL_COPY: &str = "wl-copy";
pub const WL_PASTE: &str = "wl-paste";

/// Bounded verification attempts after the write (Python used 10×50 ms;
/// the Rust lane specifies ~5).
pub const DEFAULT_VERIFY_ATTEMPTS: usize = 5;
pub const DEFAULT_VERIFY_DELAY: Duration = Duration::from_millis(50);

const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
const MAX_STDERR_DETAIL: usize = 200;

/// Normalize CRLF/CR line endings to LF (Python
/// `clipboard_service.normalize_newlines` parity).
pub fn normalize_newlines(text: &str) -> String {
    text.replace("\r\n", "\n").replace("\r", "\n")
}

/// Read-back comparison for text selections.
///
/// Both sides are newline-normalized and trailing newlines are trimmed
/// from *both* sides: `wl-paste` follows the terminal convention of
/// appending one trailing newline, and trimming symmetrically means a
/// payload that genuinely ends with a newline still verifies (the same
/// tradeoff the Python `_verify_system` shipped). Interior content must
/// match exactly after normalization.
pub fn clipboard_texts_match(expected: &str, actual: &str) -> bool {
    let normalized = |text: &str| normalize_newlines(text).trim_end_matches('\n').to_owned();
    normalized(expected) == normalized(actual)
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

fn map_command_error(program: &str, error: CommandError) -> DomainError {
    match error {
        CommandError::NotFound { .. } => DomainError::PlatformUnavailable(format!(
            "{program} not found: install the wl-clipboard package providing wl-copy/wl-paste"
        )),
        CommandError::Spawn { message, .. } | CommandError::Io { message, .. } => {
            DomainError::Storage(format!("{program} failed: {message}"))
        }
    }
}

fn run_request(
    runner: &dyn CommandRunner,
    request: &CommandRequest,
) -> DomainResult<CommandOutput> {
    runner
        .run(request)
        .map_err(|e| map_command_error(&request.program, e))
}

fn failed_output_error(program: &str, output: &CommandOutput) -> DomainError {
    let detail = short_stderr(&output.stderr);
    if detail.is_empty() {
        DomainError::Storage(format!("{program} failed (exit {:?})", output.code))
    } else {
        DomainError::Storage(format!(
            "{program} failed (exit {:?}): {detail}",
            output.code
        ))
    }
}

/// Clipboard via `wl-copy` + verified `wl-paste` read-back.
pub struct WlClipboard {
    runner: Arc<dyn CommandRunner>,
    verify_attempts: usize,
    verify_delay: Duration,
}

impl WlClipboard {
    pub fn new(runner: Arc<dyn CommandRunner>) -> Self {
        Self::with_retry_config(runner, DEFAULT_VERIFY_ATTEMPTS, DEFAULT_VERIFY_DELAY)
    }

    /// Production constructor using the real subprocess runner.
    pub fn with_std_runner() -> Self {
        Self::new(Arc::new(StdCommandRunner::new()))
    }

    pub fn with_retry_config(
        runner: Arc<dyn CommandRunner>,
        verify_attempts: usize,
        verify_delay: Duration,
    ) -> Self {
        Self {
            runner,
            verify_attempts: verify_attempts.max(1),
            verify_delay,
        }
    }

    fn sleep_between_attempts(&self, attempt: usize) {
        if attempt + 1 < self.verify_attempts && !self.verify_delay.is_zero() {
            std::thread::sleep(self.verify_delay);
        }
    }
}

impl ClipboardPort for WlClipboard {
    fn set_text(&self, text: &str) -> DomainResult<()> {
        // capture_output=false is load-bearing: wl-copy's forked owner
        // inherits our stdio; capturing would block the wait until the
        // selection is lost (Python DEVNULL rationale).
        let write = CommandRequest::new(WL_COPY)
            .stdin(text.as_bytes().to_vec())
            .capture_output(false);
        let out = run_request(self.runner.as_ref(), &write)?;
        if !out.success {
            return Err(failed_output_error(WL_COPY, &out));
        }

        let mut last_detail = "wl-paste did not return the expected text".to_string();
        for attempt in 0..self.verify_attempts {
            let read = CommandRequest::new(WL_PASTE);
            let out = run_request(self.runner.as_ref(), &read)?;
            if out.success {
                let actual = String::from_utf8_lossy(&out.stdout);
                if clipboard_texts_match(text, &actual) {
                    return Ok(());
                }
                last_detail = format!(
                    "read-back mismatch on attempt {} (got {} chars, expected {})",
                    attempt + 1,
                    actual.chars().count(),
                    text.chars().count()
                );
            } else {
                let detail = short_stderr(&out.stderr);
                last_detail = if detail.is_empty() {
                    format!("wl-paste exited {:?} on attempt {}", out.code, attempt + 1)
                } else {
                    format!(
                        "wl-paste exited {:?} on attempt {}: {detail}",
                        out.code,
                        attempt + 1
                    )
                };
            }
            self.sleep_between_attempts(attempt);
        }
        Err(DomainError::Storage(format!(
            "clipboard write verification failed after {} attempts: {last_detail}",
            self.verify_attempts
        )))
    }

    fn set_image_png(&self, png_bytes: &[u8]) -> DomainResult<()> {
        if png_bytes.is_empty() {
            return Err(DomainError::InvalidInput(
                "empty PNG payload: nothing to copy".to_string(),
            ));
        }
        if !png_bytes.starts_with(PNG_SIGNATURE) {
            return Err(DomainError::InvalidInput(
                "payload is not a PNG (missing PNG signature)".to_string(),
            ));
        }

        let write = CommandRequest::new(WL_COPY)
            .args(&["--type", "image/png"])
            .stdin(png_bytes.to_vec())
            .capture_output(false);
        let out = run_request(self.runner.as_ref(), &write)?;
        if !out.success {
            return Err(failed_output_error(WL_COPY, &out));
        }

        let mut last_detail = "wl-paste did not return the copied PNG".to_string();
        for attempt in 0..self.verify_attempts {
            let read = CommandRequest::new(WL_PASTE).args(&["--type", "image/png"]);
            let out = run_request(self.runner.as_ref(), &read)?;
            if out.success {
                if out.stdout == png_bytes {
                    return Ok(());
                }
                last_detail = format!(
                    "PNG read-back mismatch on attempt {} (got {} bytes, expected {})",
                    attempt + 1,
                    out.stdout.len(),
                    png_bytes.len()
                );
            } else {
                let detail = short_stderr(&out.stderr);
                last_detail = if detail.is_empty() {
                    format!("wl-paste exited {:?} on attempt {}", out.code, attempt + 1)
                } else {
                    format!(
                        "wl-paste exited {:?} on attempt {}: {detail}",
                        out.code,
                        attempt + 1
                    )
                };
            }
            self.sleep_between_attempts(attempt);
        }
        Err(DomainError::Storage(format!(
            "clipboard write verification failed after {} attempts: {last_detail}",
            self.verify_attempts
        )))
    }
}

/// Tiny valid-signature PNG payload for tests (opaque to wl-copy).
#[cfg(test)]
pub(crate) fn error_kind(err: &DomainError) -> &'static str {
    match err {
        DomainError::PlatformUnavailable(_) => "platform-unavailable",
        DomainError::Storage(_) => "storage",
        DomainError::InvalidInput(_) => "invalid-input",
        DomainError::NotFound { .. } => "not-found",
        DomainError::Conflict(_) => "conflict",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::FakeCommandRunner;
    use std::sync::Arc;

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\nfake-payload-bytes";

    fn fake_clipboard() -> (Arc<FakeCommandRunner>, WlClipboard) {
        let fake = Arc::new(FakeCommandRunner::new());
        let clip = WlClipboard::with_retry_config(
            fake.clone() as Arc<dyn CommandRunner>,
            5,
            Duration::ZERO,
        );
        (fake, clip)
    }

    #[test]
    fn normalize_newlines_converts_crlf_and_cr() {
        assert_eq!(normalize_newlines("a\r\nb\rc\nd"), "a\nb\nc\nd");
        assert_eq!(normalize_newlines(""), "");
        assert_eq!(normalize_newlines("plain"), "plain");
    }

    #[test]
    fn texts_match_trims_trailing_newline_convention() {
        // wl-paste appends/records a trailing newline.
        assert!(clipboard_texts_match("hello", "hello\n"));
        assert!(clipboard_texts_match("hello\n", "hello"));
        assert!(clipboard_texts_match("hello\n", "hello\n"));
        assert!(clipboard_texts_match("hello", "hello"));
        // CRLF from the compositor still matches an LF payload.
        assert!(clipboard_texts_match("a\nb", "a\r\nb\r\n"));
        assert!(clipboard_texts_match("a\rb", "a\nb\n"));
        // Interior content must match exactly.
        assert!(!clipboard_texts_match("hello", "hellx\n"));
        assert!(!clipboard_texts_match("a\nb", "a\n\nb\n"));
        assert!(!clipboard_texts_match("", "x\n"));
        assert!(clipboard_texts_match("", "\n"));
    }

    #[test]
    fn set_text_success_first_try_and_call_shape() {
        let (fake, clip) = fake_clipboard();
        fake.script_text(WL_PASTE, "copy me\n");

        clip.set_text("copy me").expect("verified");

        let copies = fake.calls_for(WL_COPY);
        assert_eq!(copies.len(), 1);
        assert_eq!(copies[0].stdin.as_deref(), Some(b"copy me".as_slice()));
        assert!(!copies[0].capture_output, "wl-copy must not capture");
        assert!(copies[0].args.is_empty());
        assert_eq!(fake.call_count(WL_PASTE), 1);
    }

    #[test]
    fn set_text_success_after_retries() {
        let (fake, clip) = fake_clipboard();
        fake.script_text(WL_PASTE, "stale selection\n");
        fake.script_text(WL_PASTE, "still stale\n");
        fake.script_text(WL_PASTE, "fresh text\r\n");

        clip.set_text("fresh text").expect("verified after retries");
        assert_eq!(fake.call_count(WL_PASTE), 3);
    }

    #[test]
    fn set_text_permanent_mismatch_is_storage_error() {
        let (fake, clip) = fake_clipboard();
        for _ in 0..5 {
            fake.script_text(WL_PASTE, "someone else's text\n");
        }
        let err = clip
            .set_text("my text")
            .expect_err("must fail verification");
        assert_eq!(error_kind(&err), "storage");
        let msg = err.to_string();
        assert!(msg.contains("verification failed"), "msg: {msg}");
        assert!(msg.contains("5 attempts"), "msg: {msg}");
        // Content must never leak into the error (tokens could be copied).
        assert!(!msg.contains("my text"), "msg leaked payload: {msg}");
        assert!(!msg.contains("someone else"), "msg leaked read-back: {msg}");
        assert_eq!(fake.call_count(WL_COPY), 1);
        assert_eq!(fake.call_count(WL_PASTE), 5);
    }

    #[test]
    fn set_text_missing_wl_copy_is_platform_unavailable() {
        let (fake, clip) = fake_clipboard();
        fake.script_error(
            WL_COPY,
            CommandError::NotFound {
                program: WL_COPY.to_string(),
            },
        );
        let err = clip.set_text("x").expect_err("missing tool");
        assert_eq!(error_kind(&err), "platform-unavailable");
        assert!(err.to_string().contains("wl-clipboard"), "err: {err}");
        assert_eq!(fake.call_count(WL_PASTE), 0);
    }

    #[test]
    fn set_text_missing_wl_paste_during_verify_is_platform_unavailable() {
        let (fake, clip) = fake_clipboard();
        fake.script_error(
            WL_PASTE,
            CommandError::NotFound {
                program: WL_PASTE.to_string(),
            },
        );
        let err = clip.set_text("x").expect_err("missing verifier");
        assert_eq!(error_kind(&err), "platform-unavailable");
    }

    #[test]
    fn set_text_wl_copy_nonzero_is_storage_error() {
        let (fake, clip) = fake_clipboard();
        fake.script(WL_COPY, CommandOutput::text_failure(1, "wayland gone"));
        let err = clip.set_text("x").expect_err("wl-copy failed");
        assert_eq!(error_kind(&err), "storage");
        assert!(err.to_string().contains("wl-copy failed"), "err: {err}");
        assert_eq!(fake.call_count(WL_PASTE), 0);
    }

    #[test]
    fn set_text_wl_paste_failure_retries_then_storage() {
        let (fake, clip) = fake_clipboard();
        for _ in 0..5 {
            fake.script(WL_PASTE, CommandOutput::text_failure(1, "no selection"));
        }
        let err = clip.set_text("x").expect_err("paste never succeeds");
        assert_eq!(error_kind(&err), "storage");
        assert_eq!(fake.call_count(WL_PASTE), 5);
    }

    #[test]
    fn set_image_png_success_and_call_shape() {
        let (fake, clip) = fake_clipboard();
        fake.script(WL_PASTE, CommandOutput::success(PNG.to_vec()));

        clip.set_image_png(PNG).expect("verified");

        let copies = fake.calls_for(WL_COPY);
        assert_eq!(copies.len(), 1);
        assert_eq!(copies[0].args, vec!["--type", "image/png"]);
        assert_eq!(copies[0].stdin.as_deref(), Some(PNG));
        assert!(!copies[0].capture_output);
        let pastes = fake.calls_for(WL_PASTE);
        assert_eq!(pastes.len(), 1);
        assert_eq!(pastes[0].args, vec!["--type", "image/png"]);
    }

    #[test]
    fn set_image_png_mismatch_is_storage_error() {
        let (fake, clip) = fake_clipboard();
        for _ in 0..5 {
            fake.script(WL_PASTE, CommandOutput::success(b"\x89PNG short".to_vec()));
        }
        let err = clip.set_image_png(PNG).expect_err("mismatch");
        assert_eq!(error_kind(&err), "storage");
        assert!(
            err.to_string().contains("verification failed"),
            "err: {err}"
        );
        assert_eq!(fake.call_count(WL_PASTE), 5);
    }

    #[test]
    fn set_image_png_rejects_empty_and_non_png_without_spawning() {
        let (fake, clip) = fake_clipboard();

        let err = clip.set_image_png(&[]).expect_err("empty");
        assert_eq!(error_kind(&err), "invalid-input");

        let err = clip.set_image_png(b"GIF89a....").expect_err("not png");
        assert_eq!(error_kind(&err), "invalid-input");

        assert_eq!(fake.calls().len(), 0, "validation happens before spawn");
    }

    #[test]
    fn set_image_png_missing_wl_copy_is_platform_unavailable() {
        let (fake, clip) = fake_clipboard();
        fake.script_error(
            WL_COPY,
            CommandError::NotFound {
                program: WL_COPY.to_string(),
            },
        );
        let err = clip.set_image_png(PNG).expect_err("missing tool");
        assert_eq!(error_kind(&err), "platform-unavailable");
    }

    #[test]
    fn default_constructor_uses_five_attempts() {
        let fake = Arc::new(FakeCommandRunner::new());
        for _ in 0..5 {
            fake.script_text(WL_PASTE, "nope\n");
        }
        let clip = WlClipboard::new(fake.clone() as Arc<dyn CommandRunner>);
        // Default delay (50 ms) applies between attempts here.
        let err = clip.set_text("mine").expect_err("unverified");
        assert_eq!(error_kind(&err), "storage");
        assert_eq!(fake.call_count(WL_PASTE), DEFAULT_VERIFY_ATTEMPTS);
    }
}
