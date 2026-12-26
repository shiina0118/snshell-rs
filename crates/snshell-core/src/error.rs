use thiserror::Error;

/// Unified domain error type shared across `snshell-rs` crates.
#[derive(Debug, Error)]
pub enum CoreError {
    #[error("Host profile not found: {0}")]
    HostNotFound(String),

    #[error("Invalid network endpoint `{0}`: {1}")]
    InvalidEndpoint(String, String),

    #[error("Configuration serialization error: {0}")]
    Serialization(#[from] serde_json::Error),

    #[error("I/O failure: {0}")]
    Io(#[from] std::io::Error),
}

pub type CoreResult<T> = Result<T, CoreError>;
