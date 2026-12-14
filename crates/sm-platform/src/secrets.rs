//! OS-keyring secret storage implementing [`sm_domain::SecretPort`] via
//! the `keyring` crate.
//!
//! Backend choice (documented per lane instructions): `keyring` **v3**
//! with the `sync-secret-service` feature — the synchronous freedesktop
//! Secret Service store (`dbus-secret-service`), reached over the session
//! bus (gnome-keyring / KWallet). The v3 `Entry::new(service, user)` API
//! matches this port's `(service, account)` shape exactly.
//!
//! Trade-offs accepted with v3 on Linux:
//!
//! * `dbus-secret-service` pulls the C `dbus` and OpenSSL crates
//!   (system `libdbus-1`/`libssl` development libraries are needed at
//!   build time; the 24.04 build container must provide them). keyring
//!   v4 + `zbus-secret-service-keyring-store` would be pure-Rust/zbus 5,
//!   but changes the API to a globally-registered credential store and
//!   was not the prescribed v3 path — revisit if the C deps hurt.
//! * Without a `crypto-*` feature the v3 sync store does not encrypt
//!   secrets in transit. The session bus is a per-user UNIX socket, so
//!   this matches the Secret Service threat model for a desktop app;
//!   enable `crypto-rust` on the keyring dep if that ever changes.
//!
//! Safety rules:
//!
//! * Empty service/account (and, for `set`, empty value) are rejected
//!   with [`DomainError::InvalidInput`] **before** any backend call.
//! * Secret values are never included in error messages — backend error
//!   text only (keyring errors do not embed the secret; `BadEncoding`
//!   carries bytes internally but its `Display` does not print them).
//! * `get` on a missing entry is `Ok(None)`; `delete` of a missing entry
//!   is idempotent `Ok(())`.

use sm_domain::{DomainError, DomainResult, SecretPort};

/// `SecretPort` backed by the freedesktop Secret Service via `keyring` v3.
#[derive(Debug, Default, Clone, Copy)]
pub struct KeyringSecrets;

fn validate_service_account(service: &str, account: &str) -> DomainResult<()> {
    if service.trim().is_empty() {
        return Err(DomainError::InvalidInput(
            "secret storage: service name is empty".to_string(),
        ));
    }
    if account.trim().is_empty() {
        return Err(DomainError::InvalidInput(
            "secret storage: account name is empty".to_string(),
        ));
    }
    Ok(())
}

fn map_entry_error(error: keyring::Error) -> DomainError {
    // Callers that treat NoEntry specially match before calling this.
    match error {
        keyring::Error::NoEntry => {
            DomainError::Storage("secret storage: entry changed concurrently".to_string())
        }
        other => DomainError::Storage(format!("secret storage failed: {other}")),
    }
}

fn entry(service: &str, account: &str) -> DomainResult<keyring::Entry> {
    keyring::Entry::new(service, account).map_err(map_entry_error)
}

impl SecretPort for KeyringSecrets {
    fn get(&self, service: &str, account: &str) -> DomainResult<Option<String>> {
        validate_service_account(service, account)?;
        match entry(service, account)?.get_password() {
            Ok(value) => Ok(Some(value)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(other) => Err(map_entry_error(other)),
        }
    }

    fn set(&self, service: &str, account: &str, value: &str) -> DomainResult<()> {
        validate_service_account(service, account)?;
        if value.is_empty() {
            return Err(DomainError::InvalidInput(
                "secret storage: value is empty (delete the entry instead)".to_string(),
            ));
        }
        entry(service, account)?
            .set_password(value)
            .map_err(map_entry_error)
    }

    fn delete(&self, service: &str, account: &str) -> DomainResult<()> {
        validate_service_account(service, account)?;
        match entry(service, account)?.delete_credential() {
            Ok(()) => Ok(()),
            // Idempotent: deleting what is already gone is success.
            Err(keyring::Error::NoEntry) => Ok(()),
            Err(other) => Err(map_entry_error(other)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_service_or_account_is_invalid_input() {
        let secrets = KeyringSecrets;
        // Every case must fail validation BEFORE any backend call: in an
        // environment without a keyring these still return InvalidInput
        // rather than a backend Storage error, which is exactly the
        // ordering guarantee.
        for (service, account) in [("", "acct"), ("svc", ""), ("", ""), ("  ", "acct")] {
            let err = secrets
                .get(service, account)
                .expect_err("empty get must be invalid");
            assert!(
                matches!(err, DomainError::InvalidInput(_)),
                "get({service:?},{account:?}): {err}"
            );
            let err = secrets
                .set(service, account, "value")
                .expect_err("empty set must be invalid");
            assert!(
                matches!(err, DomainError::InvalidInput(_)),
                "set({service:?},{account:?}): {err}"
            );
            let err = secrets
                .delete(service, account)
                .expect_err("empty delete must be invalid");
            assert!(
                matches!(err, DomainError::InvalidInput(_)),
                "delete({service:?},{account:?}): {err}"
            );
        }
    }

    #[test]
    fn empty_value_is_invalid_input() {
        let secrets = KeyringSecrets;
        let err = secrets
            .set("svc", "acct", "")
            .expect_err("empty value must be invalid");
        assert!(matches!(err, DomainError::InvalidInput(_)), "{err}");
    }

    /// Live round-trip against the real Secret Service (gnome-keyring).
    /// Ignored: needs an unlocked keyring on the session bus. Uses a
    /// unique service name and deletes its entry afterwards.
    #[test]
    #[ignore = "live: talks to the user secret service (needs unlocked gnome-keyring)"]
    fn live_secret_service_roundtrip() {
        use std::sync::atomic::{AtomicU32, Ordering};
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or_default();
        let service = format!(
            "sm-platform-live-test-{}-{nonce}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        );
        let account = "roundtrip";
        let probe = "sm-platform probe secret (not a real credential)";

        let secrets = KeyringSecrets;
        let cleanup = secrets.delete(&service, account);
        assert!(cleanup.is_ok(), "pre-clean delete failed");
        secrets
            .set(&service, account, probe)
            .expect("live set against secret service");
        let got = secrets
            .get(&service, account)
            .expect("live get against secret service");
        // Boolean assert: never print the secret value, even on failure.
        assert!(got.as_deref() == Some(probe), "round-trip value mismatch");
        secrets
            .delete(&service, account)
            .expect("live delete against secret service");
        let after = secrets
            .get(&service, account)
            .expect("live get after delete");
        assert!(after.is_none(), "entry must be gone after delete");
    }
}
