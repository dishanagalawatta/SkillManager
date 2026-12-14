//! Desktop notifications implementing [`sm_domain::NotifyPort`] over the
//! session bus via `zbus::blocking` (`org.freedesktop.Notifications.Notify`).
//!
//! Guard: when `DBUS_SESSION_BUS_ADDRESS` is absent/empty the call fails
//! fast with [`DomainError::PlatformUnavailable`] — no connection attempt,
//! no hang. The env lookup is injectable (same pure-core pattern as
//! [`crate::input_guard`]) so tests never mutate the process environment
//! (unsafe under edition 2024) and never touch the real bus.

use sm_domain::{DomainError, DomainResult, NotifyPort};
use std::collections::HashMap;
use std::ffi::OsString;
use std::sync::Arc;

/// Env var naming the session bus address.
pub const SESSION_BUS_ENV: &str = "DBUS_SESSION_BUS_ADDRESS";

/// Shared guard (also used by the screenshot portal adapter): `Ok` iff
/// the session-bus env getter yields a non-empty address.
pub fn require_session_bus_with<F: Fn(&str) -> Option<OsString> + ?Sized>(
    get: &F,
) -> DomainResult<()> {
    match get(SESSION_BUS_ENV) {
        Some(value) if !value.is_empty() => Ok(()),
        _ => Err(DomainError::PlatformUnavailable(format!(
            "no session bus ({SESSION_BUS_ENV} is not set): desktop integration \
             requires a running D-Bus session (start from a desktop login session)"
        ))),
    }
}

/// Env getter used by the adapters: a name → optional value lookup.
pub type EnvGetter = Arc<dyn Fn(&str) -> Option<OsString> + Send + Sync>;

pub fn real_env_getter() -> EnvGetter {
    Arc::new(|key| std::env::var_os(key))
}

/// `NotifyPort` via `org.freedesktop.Notifications` on the session bus.
pub struct DbusNotifications {
    env: EnvGetter,
}

impl Default for DbusNotifications {
    fn default() -> Self {
        Self::new()
    }
}

impl DbusNotifications {
    /// Production constructor reading the real environment each call.
    pub fn new() -> Self {
        Self {
            env: real_env_getter(),
        }
    }

    /// Substitute the env getter (tests).
    pub fn with_env(env: EnvGetter) -> Self {
        Self { env }
    }
}

impl NotifyPort for DbusNotifications {
    fn notify(&self, title: &str, body: &str) -> DomainResult<()> {
        require_session_bus_with(&*self.env)?;
        notify_via_bus(title, body).map_err(|e| match e {
            zbus::Error::MethodError(_, _, _) | zbus::Error::InputOutput(_) => {
                DomainError::Storage(format!("desktop notification failed: {e}"))
            }
            other => DomainError::Storage(format!("desktop notification failed: {other}")),
        })
    }
}

fn notify_via_bus(title: &str, body: &str) -> zbus::Result<()> {
    let connection = zbus::blocking::Connection::session()?;
    let no_actions: Vec<String> = Vec::new();
    let no_hints: HashMap<String, zbus::zvariant::Value> = HashMap::new();
    let reply = connection.call_method(
        Some("org.freedesktop.Notifications"),
        "/org/freedesktop/Notifications",
        Some("org.freedesktop.Notifications"),
        "Notify",
        &(
            "SkillManager", // app_name
            0u32,           // replaces_id (0 = new notification)
            "",             // app_icon
            title,          // summary
            body,           // body
            &no_actions,    // actions
            &no_hints,      // hints
            -1i32,          // expire_timeout (-1 = server default)
        ),
    )?;
    // The reply carries the new notification id (u32); we do not track
    // ids (no replace/close API in this port), so just drain it.
    let _ = reply.body().deserialize::<u32>();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_session_bus_fails_fast_without_connecting() {
        // Pure-core: env getter that reports nothing set. This must
        // return PlatformUnavailable immediately — if the guard were
        // skipped, zbus would attempt a connection and could create a
        // bus or hang.
        let notify = DbusNotifications::with_env(Arc::new(|_| None));
        let err = notify.notify("title", "body").expect_err("no bus");
        assert!(matches!(err, DomainError::PlatformUnavailable(_)), "{err}");
        assert!(err.to_string().contains(SESSION_BUS_ENV), "{err}");
    }

    #[test]
    fn empty_session_bus_address_fails_fast() {
        let notify = DbusNotifications::with_env(Arc::new(|_| Some(OsString::new())));
        let err = notify.notify("title", "body").expect_err("empty bus addr");
        assert!(matches!(err, DomainError::PlatformUnavailable(_)), "{err}");
    }

    #[test]
    fn present_session_bus_address_passes_guard() {
        let address: EnvGetter = Arc::new(|key| {
            (key == SESSION_BUS_ENV).then(|| OsString::from("unix:path=/tmp/fake-bus"))
        });
        assert!(require_session_bus_with(&*address).is_ok());
        let none: EnvGetter = Arc::new(|_| None);
        assert!(require_session_bus_with(&*none).is_err());
    }

    /// Live: sends a real notification to the user's desktop. Ignored —
    /// run manually inside a graphical session.
    #[test]
    #[ignore = "live: sends a real desktop notification"]
    fn live_notification() {
        let notify = DbusNotifications::new();
        if require_session_bus_with(&*real_env_getter()).is_err() {
            // No session bus in this environment: nothing to test live.
            return;
        }
        notify
            .notify(
                "SkillManager (sm-platform live test)",
                "This is a test notification from the ignored live test.",
            )
            .expect("live notification");
    }
}
