//! Pure domain types, port traits, and errors for SkillManager.
//!
//! This crate has **no I/O, no async runtime, and no GUI dependencies**:
//! everything here is data and contracts. Adapters live in `sm-store`
//! (persistence) and `sm-platform` (Ubuntu/Wayland), services in `sm-core`.

pub mod errors;
pub mod paths;
pub mod ports;
pub mod types;

pub use errors::{DomainError, DomainResult};
pub use ports::*;
pub use types::*;
