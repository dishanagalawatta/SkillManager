//! Screenshot capture implementing [`sm_domain::ScreenshotPort`] via the
//! ashpd Screenshot portal (`org.freedesktop.portal.Screenshot`).
//!
//! Flow per call: guard on a session bus being present → start a
//! **per-call** current-thread tokio runtime → ashpd builder
//! (`Screenshot::request().interactive(false).send()`; ashpd opens its
//! own session connection internally, so the "zbus session connection"
//! step lives inside ashpd's `Proxy::new_desktop`) → portal response URI
//! → local file path → PNG bytes read from disk.
//!
//! Why a per-call runtime is acceptable here: `ScreenshotPort` is a
//! synchronous trait (see `sm-domain::ports`), capture is rare and
//! user-initiated (the snap hotkey), and the dominant latency is the
//! portal dialog/user interaction, not runtime setup (microseconds).
//! `sm-core` already runs ports via `spawn_blocking`, so blocking a
//! worker thread on a private current-thread runtime is safe and keeps
//! no executor alive between captures. If capture ever becomes frequent
//! or batched, runtime ownership should move up to the app/core layer
//! (pass a shared `Handle` in) instead of building one per call.
//!
//! Errors: no session bus or portal-not-found/cancelled →
//! [`DomainError::PlatformUnavailable`]; portal failures, unreadable
//! result files, and empty captures → [`DomainError::Storage`].
//! Full-frame capture requests `interactive(false)` per the sub-plan
//! (permission-store pre-authorization gives the dialog-free path
//! once granted; first use may still show the portal's own
//! confirmation outside our control). Interactive capture
//! ([`ScreenshotPort::capture_interactive_png`]) passes
//! `interactive(true)`, letting the portal offer its region-selection
//! UI (parity P4). Both share one [`PortalScreenshot::capture`] core;
//! only the ashpd request flag differs.

use ashpd::desktop::ResponseError;
use ashpd::desktop::screenshot::Screenshot;
use sm_domain::{DomainError, DomainResult, ScreenshotPort};
use std::path::PathBuf;

use crate::notify::{EnvGetter, require_session_bus_with};

/// `ScreenshotPort` backed by the ashpd Screenshot portal.
pub struct PortalScreenshot {
    env: EnvGetter,
}

impl Default for PortalScreenshot {
    fn default() -> Self {
        Self::new()
    }
}

impl PortalScreenshot {
    /// Production constructor reading the real environment each call.
    pub fn new() -> Self {
        Self {
            env: crate::notify::real_env_getter(),
        }
    }

    /// Substitute the env getter (tests).
    pub fn with_env(env: EnvGetter) -> Self {
        Self { env }
    }

    /// Shared capture core: session-bus guard → per-call runtime →
    /// portal request (interactive or not) → PNG bytes. The
    /// `interactive` flag is the *only* difference between the
    /// full-frame and interactive trait entries.
    fn capture(&self, interactive: bool) -> DomainResult<Vec<u8>> {
        require_session_bus_with(&*self.env)?;

        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_io()
            .enable_time()
            .build()
            .map_err(|e| {
                DomainError::Storage(format!(
                    "failed to start runtime for portal screenshot: {e}"
                ))
            })?;
        let path = runtime.block_on(capture_via_portal(interactive))?;

        let bytes = std::fs::read(&path).map_err(|e| {
            DomainError::Storage(format!(
                "portal screenshot file {} could not be read: {e}",
                path.display()
            ))
        })?;
        if bytes.is_empty() {
            return Err(DomainError::Storage(format!(
                "portal returned an empty screenshot file at {}",
                path.display()
            )));
        }
        Ok(bytes)
    }
}

fn map_portal_error(error: ashpd::Error) -> DomainError {
    match error {
        ashpd::Error::PortalNotFound(_interface) => DomainError::PlatformUnavailable(
            "screenshot portal not available: no portal frontend implements \
             org.freedesktop.portal.Screenshot on this system"
                .to_string(),
        ),
        ashpd::Error::Response(ResponseError::Cancelled) => {
            DomainError::PlatformUnavailable("screenshot cancelled by the user".to_string())
        }
        ashpd::Error::Portal(ashpd::PortalError::Cancelled(detail)) => {
            DomainError::PlatformUnavailable(format!("screenshot cancelled by the user ({detail})"))
        }
        other => DomainError::Storage(format!("screenshot portal failed: {other}")),
    }
}

/// Convert a portal result URI string (`file:///…`) to a local path.
/// The primary path in [`PortalScreenshot`] is `Url::to_file_path`;
/// this helper is the fallback for URIs that conversion rejects and is
/// unit-tested directly. Percent-decoding is *not* repeated here beyond
/// what `to_file_path` already handled on the primary path.
pub fn screenshot_uri_to_path(uri: &str) -> DomainResult<PathBuf> {
    let rest = uri.strip_prefix("file://").ok_or_else(|| {
        DomainError::Storage(format!("portal returned a non-file screenshot URI: {uri}"))
    })?;
    let path = rest.strip_prefix("localhost").unwrap_or(rest);
    if path.is_empty() {
        return Err(DomainError::Storage(format!(
            "portal returned an empty screenshot URI: {uri}"
        )));
    }
    Ok(PathBuf::from(path))
}

async fn capture_via_portal(interactive: bool) -> DomainResult<PathBuf> {
    // ashpd 0.11 builder: `.interactive(bool)` (Into<Option<bool>>).
    let request = Screenshot::request()
        .interactive(interactive)
        .send()
        .await
        .map_err(map_portal_error)?;
    let shot = request.response().map_err(map_portal_error)?;
    match shot.uri().to_file_path() {
        Ok(path) => Ok(path),
        Err(()) => screenshot_uri_to_path(shot.uri().as_str()),
    }
}

impl ScreenshotPort for PortalScreenshot {
    /// Full-frame capture, dialog-free once pre-authorized
    /// (`interactive(false)` — unchanged behaviour).
    fn capture_full_png(&self) -> DomainResult<Vec<u8>> {
        self.capture(false)
    }

    /// Interactive capture: the portal may show its region-selection
    /// UI (`interactive(true)`, parity P4). Overrides the trait's
    /// default (which delegates to full-frame) so the portal — not
    /// us — owns the interaction.
    fn capture_interactive_png(&self) -> DomainResult<Vec<u8>> {
        self.capture(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn no_session_bus_fails_fast_without_runtime_or_portal() {
        let shot = PortalScreenshot::with_env(Arc::new(|_| None));
        let err = shot.capture_full_png().expect_err("no session bus");
        assert!(matches!(err, DomainError::PlatformUnavailable(_)), "{err}");
        assert!(
            err.to_string().contains("DBUS_SESSION_BUS_ADDRESS"),
            "{err}"
        );
    }

    #[test]
    fn interactive_capture_without_session_bus_fails_fast() {
        // Parity P4: the interactive entry point hits the same
        // session-bus guard before any runtime/portal work.
        let shot = PortalScreenshot::with_env(Arc::new(|_| None));
        let err = shot.capture_interactive_png().expect_err("no session bus");
        assert!(matches!(err, DomainError::PlatformUnavailable(_)), "{err}");
        assert!(
            err.to_string().contains("DBUS_SESSION_BUS_ADDRESS"),
            "{err}"
        );
    }

    #[test]
    fn screenshot_uri_to_path_handles_file_uris() {
        assert_eq!(
            screenshot_uri_to_path("file:///tmp/shot.png").expect("tmp uri"),
            PathBuf::from("/tmp/shot.png")
        );
        assert_eq!(
            screenshot_uri_to_path("file://localhost/tmp/shot.png").expect("localhost uri"),
            PathBuf::from("/tmp/shot.png")
        );
        let err =
            screenshot_uri_to_path("https://example.invalid/shot.png").expect_err("non-file uri");
        assert!(matches!(err, DomainError::Storage(_)), "{err}");
        let err = screenshot_uri_to_path("file://").expect_err("empty uri");
        assert!(matches!(err, DomainError::Storage(_)), "{err}");
    }

    /// Live: summons the portal screenshot flow (first use shows a
    /// system dialog). Ignored — manual verification only.
    #[test]
    #[ignore = "live: summons the screenshot portal dialog"]
    fn live_portal_screenshot() {
        let shot = PortalScreenshot::new();
        if require_session_bus_with(&*crate::notify::real_env_getter()).is_err() {
            return;
        }
        let bytes = shot.capture_full_png().expect("live portal screenshot");
        assert!(!bytes.is_empty(), "empty screenshot bytes");
        assert!(
            bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
            "portal result is not a PNG ({} bytes)",
            bytes.len()
        );
    }

    /// Live interactive: summons the portal's region-selection UI.
    /// Ignored — manual verification only (would block on a human
    /// picking a region; never run unattended/in CI).
    #[test]
    #[ignore = "live: summons the interactive screenshot portal UI"]
    fn live_portal_screenshot_interactive() {
        let shot = PortalScreenshot::new();
        if require_session_bus_with(&*crate::notify::real_env_getter()).is_err() {
            return;
        }
        let bytes = shot
            .capture_interactive_png()
            .expect("live interactive portal screenshot");
        assert!(!bytes.is_empty(), "empty screenshot bytes");
        assert!(
            bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
            "portal result is not a PNG ({} bytes)",
            bytes.len()
        );
    }
}
