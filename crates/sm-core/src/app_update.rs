//! App release check (feature-parity P1, spec F11 core half).
//!
//! Pure pieces ([`parse_latest_release`], [`is_newer`]) are fully
//! unit-tested offline. The one networked entry point,
//! [`check_latest_release`], performs a single blocking HTTPS GET of
//! the GitHub "latest release" endpoint for this repository with a
//! 5-second global timeout — a non-blocking *check* only (ADR-0028
//! intent): it never downloads or installs anything. Verified
//! download/install (host allow-list, SHA256SUMS — ADR-0050) belongs
//! to the packaging/UI lanes, not here.
//!
//! HTTP is done with `ureq` (rustls) directly in this module: sm-core
//! has no async runtime, and a single short GET does not justify one.
//! Callers on a UI thread must run this off-thread (the app layer's
//! `spawn_blocking`).

use std::time::Duration;
use thiserror::Error;

/// GitHub latest-release endpoint for the SkillManager repository.
const LATEST_RELEASE_URL: &str =
    "https://api.github.com/repos/dishanagalawatta/SkillManager/releases/latest";

/// GitHub's API requires a `User-Agent` header on every request.
const USER_AGENT: &str = "skill-manager";

/// Whole-request budget for the check: a release check must never
/// hang startup or a settings pane.
const RELEASE_CHECK_TIMEOUT: Duration = Duration::from_secs(5);

/// Cap on network-error text embedded in [`AppUpdateError::Network`]
/// prefixes — enough to diagnose, never a wall of transport internals.
const MAX_ERROR_CHARS: usize = 200;

/// The latest published GitHub release, as the check needs it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseInfo {
    /// `tag_name` verbatim (e.g. `"v2.15.2"`).
    pub tag: String,
    /// `html_url` of the release page.
    pub html_url: String,
    /// Release-notes body, when the payload carries one (GitHub
    /// sends `null` for releases without notes).
    pub body: Option<String>,
}

/// Typed failures for release parsing/checking. Nothing here panics.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum AppUpdateError {
    /// Transport-level failure (DNS, TLS, timeout, reset, …). The
    /// message is truncated to [`MAX_ERROR_CHARS`] characters.
    #[error("release check network error: {0}")]
    Network(String),
    /// GitHub answered a non-2xx status other than 404 (404 is the
    /// "no releases published yet" signal, mapped to `Ok(None)` by
    /// [`check_latest_release`]).
    #[error("release check HTTP status: {0}")]
    Http(u16),
    /// The payload was not the expected latest-release JSON (invalid
    /// JSON, missing/empty `tag_name`, missing `html_url`, …).
    #[error("release payload parse error: {0}")]
    Parse(String),
}

/// Parse a GitHub latest-release payload.
///
/// Requires a string `tag_name` (trimmed; missing/empty is a
/// [`AppUpdateError::Parse`]) and a string `html_url`; `body` is
/// optional (`null`/absent → `None`). Pure — no I/O.
pub fn parse_latest_release(json: &str) -> Result<ReleaseInfo, AppUpdateError> {
    let value: serde_json::Value = serde_json::from_str(json)
        .map_err(|e| AppUpdateError::Parse(format!("invalid release JSON: {e}")))?;
    let tag = value
        .get("tag_name")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|tag| !tag.is_empty())
        .ok_or_else(|| {
            AppUpdateError::Parse("missing or empty tag_name in release payload".to_string())
        })?;
    let html_url = value
        .get("html_url")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| AppUpdateError::Parse("missing html_url in release payload".to_string()))?;
    let body = value
        .get("body")
        .and_then(serde_json::Value::as_str)
        .map(str::to_string);
    Ok(ReleaseInfo {
        tag: tag.to_string(),
        html_url: html_url.to_string(),
        body,
    })
}

/// Fetch the latest published release of this repository.
///
/// `Ok(None)` means exactly one thing: GitHub answered 404 (no
/// releases published yet). A found release is `Ok(Some(_))` whether
/// or not it is newer than the running build — compare with
/// [`is_newer`]. Other HTTP statuses and transport failures are
/// typed errors.
pub fn check_latest_release() -> Result<Option<ReleaseInfo>, AppUpdateError> {
    let agent = ureq::Agent::new_with_config(
        ureq::config::Config::builder()
            .timeout_global(Some(RELEASE_CHECK_TIMEOUT))
            .build(),
    );
    let mut response = match agent
        .get(LATEST_RELEASE_URL)
        .header("User-Agent", USER_AGENT)
        .call()
    {
        Ok(response) => response,
        Err(ureq::Error::StatusCode(404)) => return Ok(None),
        Err(e) => return Err(map_ureq_error(e)),
    };
    let text = response
        .body_mut()
        .read_to_string()
        .map_err(map_ureq_error)?;
    parse_latest_release(&text).map(Some)
}

/// Is `tag` a newer version than `current`?
///
/// Comparison rules (deliberate, simple):
///
/// * A leading `v`/`V` is stripped from both sides; whitespace is
///   trimmed. Identical normalized strings are never newer.
/// * If every dot-separated part of both versions starts with ASCII
///   digits, parts compare *numerically* (so `1.10 > 1.2`, and
///   `1.2 == 1.2.0` via zero-padding). A part's trailing non-digit
///   suffix is ignored (`"3-beta"` compares as `3`).
/// * Otherwise (a part has no leading digits — e.g. `"garbage"`,
///   `"1..2"`, `""`) the fallback is a plain lexical string compare
///   of the normalized versions: newer iff `tag > current`
///   lexically. This is intentionally crude — such inputs are not
///   real versions — but deterministic and total.
pub fn is_newer(current: &str, tag: &str) -> bool {
    let current = normalize_version(current);
    let tag = normalize_version(tag);
    if current == tag {
        return false;
    }
    match (numeric_parts(current), numeric_parts(tag)) {
        (Some(current_parts), Some(tag_parts)) => {
            let len = current_parts.len().max(tag_parts.len());
            for index in 0..len {
                let current_part = current_parts.get(index).copied().unwrap_or(0);
                let tag_part = tag_parts.get(index).copied().unwrap_or(0);
                if tag_part != current_part {
                    return tag_part > current_part;
                }
            }
            false
        }
        _ => tag > current,
    }
}

/// Trim whitespace and strip one leading `v`/`V`.
fn normalize_version(version: &str) -> &str {
    let trimmed = version.trim();
    trimmed
        .strip_prefix('v')
        .or_else(|| trimmed.strip_prefix('V'))
        .unwrap_or(trimmed)
}

/// Leading-digit value of every dot part, or `None` if any part has
/// no leading digits (or overflows `u64`).
fn numeric_parts(version: &str) -> Option<Vec<u64>> {
    version
        .split('.')
        .map(|part| {
            let digits: String = part.chars().take_while(|c| c.is_ascii_digit()).collect();
            if digits.is_empty() {
                None
            } else {
                digits.parse::<u64>().ok()
            }
        })
        .collect()
}

fn map_ureq_error(error: ureq::Error) -> AppUpdateError {
    match error {
        ureq::Error::StatusCode(status) => AppUpdateError::Http(status),
        other => AppUpdateError::Network(truncate(&other.to_string(), MAX_ERROR_CHARS)),
    }
}

/// Char-safe truncation to at most `max_chars` characters (no marker:
/// error strings stay single-line diagnostics).
fn truncate(text: &str, max_chars: usize) -> String {
    text.chars().take(max_chars).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const FULL_PAYLOAD: &str = r###"{
        "tag_name": "v2.15.2",
        "html_url": "https://github.com/dishanagalawatta/SkillManager/releases/tag/v2.15.2",
        "body": "## What's changed\n- things"
    }"###;

    #[test]
    fn parse_full_payload() {
        let info = parse_latest_release(FULL_PAYLOAD).unwrap();
        assert_eq!(info.tag, "v2.15.2");
        assert_eq!(
            info.html_url,
            "https://github.com/dishanagalawatta/SkillManager/releases/tag/v2.15.2"
        );
        assert_eq!(info.body.as_deref(), Some("## What's changed\n- things"));
    }

    #[test]
    fn parse_missing_or_null_body_is_none() {
        let missing =
            parse_latest_release(r#"{"tag_name":"v1.0.0","html_url":"https://example.invalid/r"}"#)
                .unwrap();
        assert_eq!(missing.body, None);

        let null_body = parse_latest_release(
            r#"{"tag_name":"v1.0.0","html_url":"https://example.invalid/r","body":null}"#,
        )
        .unwrap();
        assert_eq!(null_body.body, None);
    }

    #[test]
    fn parse_missing_or_empty_tag_is_typed_error() {
        for payload in [
            r#"{"html_url":"https://example.invalid/r"}"#,
            r#"{"tag_name":"","html_url":"https://example.invalid/r"}"#,
            r#"{"tag_name":"   ","html_url":"https://example.invalid/r"}"#,
            r#"{"tag_name":42,"html_url":"https://example.invalid/r"}"#,
            r#"{"tag_name":"v1.0.0"}"#, // missing html_url
            "not json at all",
            "{}",
        ] {
            let err = parse_latest_release(payload).unwrap_err();
            assert!(
                matches!(err, AppUpdateError::Parse(_)),
                "{payload}: {err:?}"
            );
        }
    }

    #[test]
    fn is_newer_equal_versions_are_never_newer() {
        assert!(!is_newer("1.0.0", "v1.0.0"));
        assert!(!is_newer("v1.0.0", "1.0.0"));
        assert!(!is_newer(" V2.0 ", "2.0"));
        // Zero-padding: missing trailing parts compare as 0.
        assert!(!is_newer("1.2", "1.2.0"));
        assert!(!is_newer("1.2.0", "1.2"));
    }

    #[test]
    fn is_newer_compares_parts_numerically() {
        assert!(is_newer("1.2", "1.10"), "10 > 2 numerically, not lexically");
        assert!(!is_newer("1.10", "1.2"));
        assert!(is_newer("1.9.9", "v2.0.0"));
        assert!(is_newer("2.15.1", "v2.15.2"));
        assert!(!is_newer("2.15.2", "v2.15.1"));
        // Suffix after digits in a part is ignored for the numeric value.
        assert!(is_newer("1.9.9", "2.0.0-beta"));
    }

    #[test]
    fn is_newer_garbage_falls_back_to_lexical_compare() {
        assert!(!is_newer("garbage", "garbage"));
        // Documented fallback: plain lexical '>' on normalized strings.
        assert!(is_newer("1.0.0", "garbage"), "'g' > '1' lexically");
        assert!(!is_newer("garbage", "1.0.0"));
        assert!(is_newer("dev-a", "dev-b"));
        assert!(!is_newer("", ""));
    }

    #[test]
    fn error_truncation_is_char_safe() {
        let long = "é".repeat(500);
        let truncated = truncate(&long, 200);
        assert_eq!(truncated.chars().count(), 200);
        assert_eq!(truncate("short", 200), "short");
    }
}
