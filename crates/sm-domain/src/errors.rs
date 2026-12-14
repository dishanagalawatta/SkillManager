use thiserror::Error;

/// Errors that are meaningful across all layers. Lower crates map their
/// concrete errors (rusqlite, io) into these at the boundary where needed.
#[derive(Debug, Error)]
pub enum DomainError {
    #[error("{entity} not found: {id}")]
    NotFound { entity: &'static str, id: String },

    #[error("conflict: {0}")]
    Conflict(String),

    #[error("invalid input: {0}")]
    InvalidInput(String),

    #[error("storage error: {0}")]
    Storage(String),

    #[error("platform unavailable: {0}")]
    PlatformUnavailable(String),
}

pub type DomainResult<T> = Result<T, DomainError>;
