use serde::Serialize;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum MinDropError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Database error: {0}")]
    Db(#[from] rusqlite::Error),

    #[error("Serialization error: {0}")]
    Serde(#[from] serde_json::Error),

    #[error("Invalid path: {0}")]
    InvalidPath(String),

    #[error("P2P network error: {0}")]
    Network(String),

    #[error("Transfer error: {0}")]
    Transfer(String),

    #[error("Integrity check failed on chunk {chunk_index}")]
    IntegrityMismatch { chunk_index: u64 },

    #[error("Web Share error: {0}")]
    WebShare(String),

    #[error("Tunnel error: {0}")]
    Tunnel(String),

    #[error("Not found: {0}")]
    NotFound(String),

    #[error("Unauthorized: {0}")]
    Unauthorized(String),

    #[error("Insufficient disk space: required {required} bytes, available {available} bytes")]
    InsufficientDiskSpace { required: u64, available: u64 },
}

#[derive(Debug, Serialize)]
pub struct SerializedError {
    pub code: &'static str,
    pub message: String,
}

impl Serialize for MinDropError {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        let code = match self {
            MinDropError::Io(_) => "IO_ERROR",
            MinDropError::Db(_) => "DB_ERROR",
            MinDropError::Serde(_) => "SERDE_ERROR",
            MinDropError::InvalidPath(_) => "INVALID_PATH",
            MinDropError::Network(_) => "NETWORK_ERROR",
            MinDropError::Transfer(_) => "TRANSFER_ERROR",
            MinDropError::IntegrityMismatch { .. } => "INTEGRITY_MISMATCH",
            MinDropError::WebShare(_) => "WEBSHARE_ERROR",
            MinDropError::Tunnel(_) => "TUNNEL_ERROR",
            MinDropError::NotFound(_) => "NOT_FOUND",
            MinDropError::Unauthorized(_) => "UNAUTHORIZED",
            MinDropError::InsufficientDiskSpace { .. } => "INSUFFICIENT_DISK_SPACE",
        };
        SerializedError {
            code,
            message: self.to_string(),
        }
        .serialize(serializer)
    }
}

pub type AppResult<T> = Result<T, MinDropError>;
