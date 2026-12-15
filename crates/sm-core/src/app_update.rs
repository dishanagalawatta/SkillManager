//! App release check + verified asset download (feature-parity P1/P5,
//! spec F11 core half).
//!
//! Pure pieces ([`parse_latest_release`], [`is_newer`],
//! [`asset_for_install_type`], [`parse_sha256sums`]) are fully
//! unit-tested offline. Networked entry points: [`check_latest_release`]
//! (single blocking HTTPS GET of the GitHub "latest release" endpoint
//! with a 5-second timeout — a non-blocking *check* only, ADR-0028
//! intent), [`download_asset`] (streaming download, 120 s budget,
//! partial file removed on error), and [`fetch_sha256sums`]. Downloads
//! are verified with [`verify_sha256`] against the release's
//! `SHA256SUMS` *before* any install step (ADR-0050) — actual
//! installation (deb/AppImage hand-off) belongs to the packaging/UI
//! lanes, not here, and nothing here executes what it downloads.
//!
//! HTTP is done with `ureq` (rustls) directly in this module: sm-core
//! has no async runtime, and short blocking requests do not justify
//! one. Callers on a UI thread must run these off-thread (the app
//! layer's `spawn_blocking`).

use sha2::{Digest, Sha256};
use std::io::{self, Read};
use std::path::Path;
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

/// Whole-request budget for downloading a release asset (release
/// binaries are tens of MB; the *check* stays at 5 s, downloads must
/// not inherit it).
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(120);

/// Budget for fetching the small `SHA256SUMS` text file.
const SUMS_FETCH_TIMEOUT: Duration = Duration::from_secs(30);

/// Cap on network-error text embedded in [`AppUpdateError::Network`]
/// prefixes — enough to diagnose, never a wall of transport internals.
const MAX_ERROR_CHARS: usize = 200;

/// One downloadable file attached to a GitHub release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseAsset {
    /// File name as published (e.g. `"SkillManager_2.15.2_amd64.deb"`).
    pub name: String,
    /// `browser_download_url` for the asset.
    pub url: String,
    /// Size in bytes as reported by GitHub (`0` when absent).
    pub size: u64,
}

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
    /// Downloadable assets. Lenient on parse: a missing/non-array
    /// `assets` field (or entries lacking name/url) yields fewer or
    /// zero assets, never an error — the tag is the authoritative
    /// field, assets are enrichment.
    pub assets: Vec<ReleaseAsset>,
}

/// Typed failures for release parsing/checking/downloading. Nothing
/// here panics.
#[derive(Debug, Error)]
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
    /// Local filesystem failure (creating/writing the download
    /// destination, reading a file to verify).
    #[error("app update i/o error: {0}")]
    Io(io::Error),
    /// Downloaded bytes do not match the expected SHA-256 (hex
    /// digests in the message; never proceed to install).
    #[error("sha256 checksum mismatch: {0}")]
    ChecksumMismatch(String),
}

/// Manual equality (same pattern as [`crate::copier::CopyError`]):
/// `io::Error` is not `Eq`, so its variant compares by kind/OS error
/// and `ChecksumMismatch` by its message payload.
impl PartialEq for AppUpdateError {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Network(a), Self::Network(b))
            | (Self::Parse(a), Self::Parse(b))
            | (Self::ChecksumMismatch(a), Self::ChecksumMismatch(b)) => a == b,
            (Self::Http(a), Self::Http(b)) => a == b,
            (Self::Io(a), Self::Io(b)) => {
                a.kind() == b.kind() && a.raw_os_error() == b.raw_os_error()
            }
            _ => false,
        }
    }
}

impl Eq for AppUpdateError {}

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
    let assets = value
        .get("assets")
        .and_then(serde_json::Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| {
                    let name = item.get("name")?.as_str()?.to_string();
                    let url = item.get("browser_download_url")?.as_str()?.to_string();
                    let size = item
                        .get("size")
                        .and_then(serde_json::Value::as_u64)
                        .unwrap_or(0);
                    Some(ReleaseAsset { name, url, size })
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(ReleaseInfo {
        tag: tag.to_string(),
        html_url: html_url.to_string(),
        body,
        assets,
    })
}

/// Pick the downloadable asset for an install type.
///
/// Preference order: the preferred suffix first (`.deb` when
/// `prefer_deb`, else `.AppImage`), then the other suffix as
/// fallback; `None` when neither exists. Matching is by file-name
/// suffix, first match in slice order wins — callers publish
/// arch-specific names (e.g. `…_amd64.deb`) and pick the host arch
/// upstream of this function.
#[allow(clippy::needless_lifetimes)] // explicit 'a is the contractual signature
pub fn asset_for_install_type<'a>(
    assets: &'a [ReleaseAsset],
    prefer_deb: bool,
) -> Option<&'a ReleaseAsset> {
    let deb = assets.iter().find(|asset| asset.name.ends_with(".deb"));
    let appimage = assets
        .iter()
        .find(|asset| asset.name.ends_with(".AppImage"));
    if prefer_deb {
        deb.or(appimage)
    } else {
        appimage.or(deb)
    }
}

/// Fetch the latest published release of this repository.
///
/// `Ok(None)` means exactly one thing: GitHub answered 404 (no
/// releases published yet). A found release is `Ok(Some(_))` whether
/// or not it is newer than the running build — compare with
/// [`is_newer`]. Other HTTP statuses and transport failures are
/// typed errors.
pub fn check_latest_release() -> Result<Option<ReleaseInfo>, AppUpdateError> {
    let agent = http_agent(RELEASE_CHECK_TIMEOUT);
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

/// Blocking-download a release asset from `url` to `dest`
/// (create/truncate). The body is streamed to disk (never buffered
/// whole in memory); on *any* error after the file is created —
/// transport failure mid-stream included — the partial file is
/// removed, so a failed download never leaves a truncated asset
/// that could be mistaken for a complete one. Callers must still
/// [`verify_sha256`] before installing (ADR-0050). The parent
/// directory of `dest` must already exist.
pub fn download_asset(url: &str, dest: &Path) -> Result<(), AppUpdateError> {
    let agent = http_agent(DOWNLOAD_TIMEOUT);
    let mut response = agent
        .get(url)
        .header("User-Agent", USER_AGENT)
        .call()
        .map_err(map_ureq_error)?;

    let mut file = std::fs::File::create(dest).map_err(AppUpdateError::Io)?;
    let mut reader = response.body_mut().as_reader();
    if let Err(error) = io::copy(&mut reader, &mut file) {
        drop(file);
        let _ = std::fs::remove_file(dest);
        return Err(AppUpdateError::Io(error));
    }
    Ok(())
}

/// Fetch a `SHA256SUMS`-style text file (see [`parse_sha256sums`]).
/// Any HTTP status (404 included) is a typed error here — unlike the
/// release check, there is no meaningful "absent" result: callers
/// must not install unverified bytes.
pub fn fetch_sha256sums(url: &str) -> Result<String, AppUpdateError> {
    let agent = http_agent(SUMS_FETCH_TIMEOUT);
    let mut response = agent
        .get(url)
        .header("User-Agent", USER_AGENT)
        .call()
        .map_err(map_ureq_error)?;
    response.body_mut().read_to_string().map_err(map_ureq_error)
}

/// Verify `path` against an expected SHA-256 digest, streaming the
/// file through the hasher in chunks. Mismatch is
/// [`AppUpdateError::ChecksumMismatch`] (hex digests in the message);
/// unreadable files are [`AppUpdateError::Io`].
pub fn verify_sha256(path: &Path, expected: &[u8; 32]) -> Result<(), AppUpdateError> {
    let mut file = std::fs::File::open(path).map_err(AppUpdateError::Io)?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 8192];
    loop {
        let read = file.read(&mut buffer).map_err(AppUpdateError::Io)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    let actual: [u8; 32] = hasher.finalize().into();
    if actual == *expected {
        Ok(())
    } else {
        Err(AppUpdateError::ChecksumMismatch(format!(
            "{}: expected {}, actual {}",
            path.display(),
            to_hex(expected),
            to_hex(&actual)
        )))
    }
}

/// Parse `SHA256SUMS` text: lines of `<64-hex>  <filename>`
/// (the `*filename` binary-marker form is also accepted). Malformed
/// lines (short/non-hex digest, missing filename, blank) are
/// skipped. Returns `(filename, digest)` pairs in file order.
pub fn parse_sha256sums(text: &str) -> Vec<(String, [u8; 32])> {
    let mut entries = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Some(split) = line.find([' ', '\t']) else {
            continue;
        };
        let (hex_part, rest) = line.split_at(split);
        let Some(digest) = decode_sha256_hex(hex_part) else {
            continue;
        };
        let filename = rest
            .trim_start()
            .strip_prefix('*')
            .unwrap_or(rest.trim_start());
        let filename = filename.trim();
        if filename.is_empty() {
            continue;
        }
        entries.push((filename.to_string(), digest));
    }
    entries
}

/// Decode exactly 64 hex characters into a 32-byte digest.
fn decode_sha256_hex(hex: &str) -> Option<[u8; 32]> {
    let bytes = hex.as_bytes();
    if bytes.len() != 64 {
        return None;
    }
    let mut digest = [0u8; 32];
    for (index, pair) in bytes.as_chunks::<2>().0.iter().enumerate() {
        let hi = hex_value(pair[0])?;
        let lo = hex_value(pair[1])?;
        digest[index] = (hi << 4) | lo;
    }
    Some(digest)
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn to_hex(bytes: &[u8; 32]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(64);
    for &byte in bytes {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0x0f) as usize] as char);
    }
    out
}

/// Shared `ureq` agent: rustls, explicit global timeout, no cookies
/// or redirects beyond ureq defaults.
fn http_agent(timeout: Duration) -> ureq::Agent {
    ureq::Agent::new_with_config(
        ureq::config::Config::builder()
            .timeout_global(Some(timeout))
            .build(),
    )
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

    #[test]
    fn parse_payload_with_assets() {
        let payload = r###"{
            "tag_name": "v2.16.0",
            "html_url": "https://example.invalid/releases/v2.16.0",
            "assets": [
                {"name": "SkillManager_2.16.0_amd64.deb", "browser_download_url": "https://example.invalid/SkillManager_amd64.deb", "size": 1234567},
                {"name": "SkillManager_2.16.0_x86_64.AppImage", "browser_download_url": "https://example.invalid/SkillManager.AppImage"},
                {"name": "no-url-asset.deb", "size": 42}
            ]
        }"###;
        let info = parse_latest_release(payload).unwrap();
        // The url-less entry is skipped; missing size defaults to 0.
        assert_eq!(
            info.assets,
            vec![
                ReleaseAsset {
                    name: "SkillManager_2.16.0_amd64.deb".to_string(),
                    url: "https://example.invalid/SkillManager_amd64.deb".to_string(),
                    size: 1234567,
                },
                ReleaseAsset {
                    name: "SkillManager_2.16.0_x86_64.AppImage".to_string(),
                    url: "https://example.invalid/SkillManager.AppImage".to_string(),
                    size: 0,
                },
            ]
        );
        // No assets field at all -> empty vec, not an error.
        assert!(
            parse_latest_release(FULL_PAYLOAD)
                .unwrap()
                .assets
                .is_empty()
        );
    }

    #[test]
    fn asset_selection_matrix() {
        let deb = ReleaseAsset {
            name: "app_1.0_amd64.deb".to_string(),
            url: "https://example.invalid/app.deb".to_string(),
            size: 1,
        };
        let appimage = ReleaseAsset {
            name: "app_1.0_x86_64.AppImage".to_string(),
            url: "https://example.invalid/app.AppImage".to_string(),
            size: 2,
        };
        let tarball = ReleaseAsset {
            name: "app_1.0.tar.gz".to_string(),
            url: "https://example.invalid/app.tar.gz".to_string(),
            size: 3,
        };
        let both = vec![deb.clone(), appimage.clone(), tarball.clone()];
        assert_eq!(asset_for_install_type(&both, true), Some(&deb));
        assert_eq!(asset_for_install_type(&both, false), Some(&appimage));

        // Fallback: preferred type absent -> the other type wins.
        assert_eq!(
            asset_for_install_type(std::slice::from_ref(&appimage), true),
            Some(&appimage)
        );
        assert_eq!(
            asset_for_install_type(std::slice::from_ref(&deb), false),
            Some(&deb)
        );

        // Neither suffix present (or no assets) -> None.
        assert_eq!(asset_for_install_type(&[tarball], true), None);
        assert_eq!(asset_for_install_type(&[], false), None);
    }

    #[test]
    fn parse_sha256sums_valid_and_malformed_lines() {
        let text = format!(
            "{0}  SkillManager_amd64.deb\n{0} *SkillManager.AppImage\n{0}\tTABBED.deb\n\nshort  nope.deb\n{1}  no-hex.deb\n{0}  \nno-separator-line\n",
            "ab".repeat(32),
            "zz".repeat(32),
        );
        let parsed = parse_sha256sums(&text);
        assert_eq!(parsed.len(), 3, "{parsed:?}");
        assert_eq!(
            parsed[0],
            ("SkillManager_amd64.deb".to_string(), [0xab; 32])
        );
        // The `*binary` marker is stripped from the filename.
        assert_eq!(parsed[1].0, "SkillManager.AppImage");
        assert_eq!(parsed[2].0, "TABBED.deb");
        assert!(parse_sha256sums("").is_empty());
    }

    /// Unique temp file path (created by the test), removed on drop.
    use std::path::PathBuf;

    struct TempFile(PathBuf);

    impl TempFile {
        fn new(label: &str) -> Self {
            use std::sync::atomic::{AtomicU64, Ordering};
            static COUNTER: AtomicU64 = AtomicU64::new(0);
            let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos());
            TempFile(std::env::temp_dir().join(format!(
                "sm-core-appupdate-{label}-{}-{nanos}-{seq}",
                std::process::id()
            )))
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempFile {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    fn sha256_of(bytes: &[u8]) -> [u8; 32] {
        let mut hasher = Sha256::new();
        hasher.update(bytes);
        hasher.finalize().into()
    }

    #[test]
    fn verify_sha256_match_mismatch_and_missing() {
        let file = TempFile::new("verify");
        let content = b"release asset bytes \x00\x01\x02";
        std::fs::write(file.path(), content).unwrap();

        verify_sha256(file.path(), &sha256_of(content)).expect("matching digest");
        // Also verify through the text/hex round-trip used by callers.
        let hex = to_hex(&sha256_of(content));
        let parsed = parse_sha256sums(&format!("{hex}  asset.deb"));
        verify_sha256(file.path(), &parsed[0].1).expect("parsed digest matches");

        let err = verify_sha256(file.path(), &[0u8; 32]).unwrap_err();
        assert!(
            matches!(err, AppUpdateError::ChecksumMismatch(_)),
            "{err:?}"
        );
        assert!(err.to_string().contains("expected"), "{err}");

        let missing = TempFile::new("verify-missing");
        let err = verify_sha256(missing.path(), &[0u8; 32]).unwrap_err();
        assert!(matches!(err, AppUpdateError::Io(_)), "{err:?}");
    }

    /// One-shot localhost HTTP stub: serves `response` verbatim to the
    /// first request, then exits. Returns the base URL.
    fn serve_http_once(response: Vec<u8>) -> (String, std::thread::JoinHandle<()>) {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind stub");
        let addr = listener.local_addr().expect("stub addr");
        let handle = std::thread::spawn(move || {
            listener.set_nonblocking(true).expect("nonblocking");
            let deadline = std::time::Instant::now() + Duration::from_secs(10);
            let mut stream = loop {
                match listener.accept() {
                    Ok((stream, _)) => break stream,
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                        assert!(std::time::Instant::now() < deadline, "stub accept timeout");
                        std::thread::sleep(Duration::from_millis(10));
                    }
                    Err(e) => panic!("stub accept failed: {e}"),
                }
            };
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .expect("read timeout");
            // Drain the request head (discard; ureq is the only client).
            let mut seen = Vec::new();
            let mut buf = [0u8; 1024];
            while !seen.windows(4).any(|w| w == b"\r\n\r\n") && seen.len() < 64 * 1024 {
                match stream.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => seen.extend_from_slice(&buf[..n]),
                }
            }
            stream.write_all(&response).expect("stub write");
            let _ = stream.flush();
            let _ = stream.shutdown(std::net::Shutdown::Both);
        });
        (format!("http://{addr}/asset.bin"), handle)
    }

    fn http_response(status: &str, body: &[u8]) -> Vec<u8> {
        let mut out = format!(
            "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        )
        .into_bytes();
        out.extend_from_slice(body);
        out
    }

    #[test]
    fn download_asset_streams_body_to_dest() {
        let body: Vec<u8> = (0u8..=255).collect();
        let (url, server) = serve_http_once(http_response("200 OK", &body));
        let dest = TempFile::new("download-ok");

        download_asset(&url, dest.path()).expect("download over localhost stub");

        assert_eq!(std::fs::read(dest.path()).unwrap(), body);
        server.join().expect("stub thread");
    }

    #[test]
    fn download_asset_404_creates_no_file() {
        let (url, server) = serve_http_once(http_response("404 Not Found", b"nope"));
        let dest = TempFile::new("download-404");

        let err = download_asset(&url, dest.path()).unwrap_err();

        assert!(matches!(err, AppUpdateError::Http(404)), "{err:?}");
        assert!(!dest.path().exists(), "failed download leaves no file");
        server.join().expect("stub thread");
    }

    #[test]
    fn download_asset_truncated_body_removes_partial() {
        // Advertise 100 bytes, deliver 5, then close: the copy must
        // fail and the partial dest must be removed.
        let mut response =
            b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\nConnection: close\r\n\r\n".to_vec();
        response.extend_from_slice(b"short");
        let (url, server) = serve_http_once(response);
        let dest = TempFile::new("download-truncated");

        let err = download_asset(&url, dest.path()).unwrap_err();

        assert!(
            matches!(err, AppUpdateError::Io(_) | AppUpdateError::Network(_)),
            "{err:?}"
        );
        assert!(!dest.path().exists(), "partial download must be removed");
        server.join().expect("stub thread");
    }

    #[test]
    fn fetch_sha256sums_returns_body_text() {
        let text = format!("{}  SkillManager_amd64.deb\n", "cd".repeat(32));
        let (url, server) = serve_http_once(http_response("200 OK", text.as_bytes()));

        let fetched = fetch_sha256sums(&url).expect("fetch sums");

        assert_eq!(fetched, text);
        server.join().expect("stub thread");
    }
}
