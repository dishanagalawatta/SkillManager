//! Input-injection guard — the **single source of truth** for whether this
//! process may send synthetic keystrokes/mouse events to the user's live
//! desktop (ported from Python `utils/input_guard.injection_allowed`,
//! adapted to the Rust opt-in model in sub-plan 03).
//!
//! Every injection path (`ydotool` paste now, MCP input tools later) MUST
//! consult this module before acting. Injection is allowed only when **all**
//! of the following hold:
//!
//! 1. `SM_ALLOW_INJECTION=1` is set (explicit opt-in; the Python version
//!    defaulted to allowed outside tests, the Rust rewrite fails closed).
//! 2. `SM_MANAGER_TEST_MODE` is **not** set (any value; test harnesses and
//!    CI set this — see below).
//! 3. `PYTEST_CURRENT_TEST` is not set (legacy marker, honoured for parity
//!    with the Python guard when processes are mixed).
//! 4. `QT_QPA_PLATFORM` is not `offscreen` (headless marker from the Python
//!    guard; kept so offscreen test runs can never inject).
//!
//! `cfg!(test)` / `CARGO_PKG_NAME` are compile-time only and are *not* used:
//! they are absent in a test binary's runtime environment and present in
//! unrelated contexts, so they cannot express "this run is a test".
//!
//! The decision logic is factored over an env getter
//! ([`injection_refused_reason_with`]) so tests can exercise every
//! transition deterministically in one serialized test function instead of
//! mutating the process environment (which is `unsafe` in edition 2024 and
//! racy under parallel test execution).

use std::ffi::OsString;

/// Explicit opt-in marker: injection requires this to be exactly `"1"`.
pub const ALLOW_INJECTION_ENV: &str = "SM_ALLOW_INJECTION";
/// Set (to anything) by test harnesses/CI to force-refuse injection.
pub const TEST_MODE_ENV: &str = "SM_MANAGER_TEST_MODE";
/// Legacy Python test marker, honoured for parity.
const PYTEST_CURRENT_TEST_ENV: &str = "PYTEST_CURRENT_TEST";
/// Headless/offscreen marker (Python guard parity).
const QT_QPA_PLATFORM_ENV: &str = "QT_QPA_PLATFORM";

fn refused_reason_with<F: Fn(&str) -> Option<OsString>>(get: &F) -> Option<String> {
    if get(TEST_MODE_ENV).is_some() {
        return Some(format!(
            "input injection disabled in test mode ({TEST_MODE_ENV} is set)"
        ));
    }
    if get(PYTEST_CURRENT_TEST_ENV).is_some() {
        return Some(format!(
            "input injection disabled under pytest ({PYTEST_CURRENT_TEST_ENV} is set)"
        ));
    }
    if get(QT_QPA_PLATFORM_ENV).is_some_and(|v| v.to_str() == Some("offscreen")) {
        return Some(format!(
            "input injection disabled in offscreen mode ({QT_QPA_PLATFORM_ENV}=offscreen)"
        ));
    }
    let opted_in = get(ALLOW_INJECTION_ENV).is_some_and(|v| v.to_str() == Some("1"));
    if !opted_in {
        return Some(format!(
            "input injection disabled: set {ALLOW_INJECTION_ENV}=1 to allow synthetic keystrokes"
        ));
    }
    None
}

/// `Some(reason)` when injection must be refused, evaluated against `get`
/// (an environment lookup by name). Pure: safe to call from any thread,
/// any number of times.
pub fn injection_refused_reason_with<F: Fn(&str) -> Option<OsString>>(get: F) -> Option<String> {
    refused_reason_with(&get)
}

/// Convenience wrapper: `true` iff [`injection_refused_reason_with`] over
/// the real environment returns `None`.
pub fn injection_allowed_with_env<F: Fn(&str) -> Option<OsString>>(get: F) -> bool {
    refused_reason_with(&get).is_none()
}

/// Why injection is refused in this process, or `None` when allowed.
pub fn injection_refused_reason() -> Option<String> {
    refused_reason_with(&|key| std::env::var_os(key))
}

/// `true` only in a real interactive desktop session that opted in via
/// `SM_ALLOW_INJECTION=1` — never from tests, CI, or headless processes.
pub fn injection_allowed() -> bool {
    injection_refused_reason().is_none()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::HashMap;

    /// One serialized test exercising every guard transition against a
    /// fake env map — no process-env mutation, no races with parallel
    /// tests (edition 2024 made `env::set_var` unsafe, and the workspace
    /// forbids unsafe code).
    #[test]
    fn guard_transitions_serialized() {
        let env: RefCell<HashMap<String, String>> = RefCell::new(HashMap::new());
        let get = |key: &str| env.borrow().get(key).map(OsString::from);

        // 1. Nothing set -> refused (fail closed, opt-in required).
        let reason = injection_refused_reason_with(get).expect("refused");
        assert!(reason.contains(ALLOW_INJECTION_ENV), "reason: {reason}");
        assert!(!injection_allowed_with_env(get));

        // 2. Opt in -> allowed.
        env.borrow_mut()
            .insert(ALLOW_INJECTION_ENV.to_string(), "1".to_string());
        assert_eq!(injection_refused_reason_with(get), None);
        assert!(injection_allowed_with_env(get));

        // 3. Test-mode marker wins over opt-in.
        env.borrow_mut()
            .insert(TEST_MODE_ENV.to_string(), "1".to_string());
        let reason = injection_refused_reason_with(get).expect("refused in test mode");
        assert!(reason.contains(TEST_MODE_ENV), "reason: {reason}");
        assert!(!injection_allowed_with_env(get));
        env.borrow_mut().remove(TEST_MODE_ENV);

        // 4. Pytest marker wins over opt-in.
        env.borrow_mut()
            .insert(PYTEST_CURRENT_TEST_ENV.to_string(), "test_x".to_string());
        let reason = injection_refused_reason_with(get).expect("refused under pytest");
        assert!(reason.contains(PYTEST_CURRENT_TEST_ENV), "reason: {reason}");
        env.borrow_mut().remove(PYTEST_CURRENT_TEST_ENV);

        // 5. Offscreen wins over opt-in.
        env.borrow_mut()
            .insert(QT_QPA_PLATFORM_ENV.to_string(), "offscreen".to_string());
        let reason = injection_refused_reason_with(get).expect("refused offscreen");
        assert!(reason.contains("offscreen"), "reason: {reason}");
        assert!(!injection_allowed_with_env(get));

        // 6. Non-offscreen Qt platform does not block.
        env.borrow_mut()
            .insert(QT_QPA_PLATFORM_ENV.to_string(), "wayland".to_string());
        assert!(injection_allowed_with_env(get));
        env.borrow_mut().remove(QT_QPA_PLATFORM_ENV);

        // 7. Only the exact value "1" opts in.
        env.borrow_mut()
            .insert(ALLOW_INJECTION_ENV.to_string(), "0".to_string());
        assert!(!injection_allowed_with_env(get));
        env.borrow_mut()
            .insert(ALLOW_INJECTION_ENV.to_string(), "true".to_string());
        assert!(!injection_allowed_with_env(get));
        env.borrow_mut()
            .insert(ALLOW_INJECTION_ENV.to_string(), " 1".to_string());
        assert!(!injection_allowed_with_env(get));

        // 8. Clearing everything refuses again.
        env.borrow_mut().clear();
        assert!(!injection_allowed_with_env(get));
    }

    #[test]
    fn real_env_wrapper_agrees_with_pure_core() {
        // Read-only: snapshot the real env for the guard's keys and check
        // the live wrapper computes the same verdict. No mutation.
        let snapshot: HashMap<String, OsString> = [
            ALLOW_INJECTION_ENV,
            TEST_MODE_ENV,
            PYTEST_CURRENT_TEST_ENV,
            QT_QPA_PLATFORM_ENV,
        ]
        .iter()
        .filter_map(|k| std::env::var_os(k).map(|v| ((*k).to_string(), v)))
        .collect();
        let get = |key: &str| snapshot.get(key).cloned();
        assert_eq!(injection_allowed(), injection_allowed_with_env(get));
        assert_eq!(
            injection_refused_reason(),
            injection_refused_reason_with(get)
        );
    }
}
