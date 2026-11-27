use thiserror::Error;

#[derive(Debug, Error)]
pub enum TpcbError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("JSON serialization error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("ZIP archive error: {0}")]
    Zip(#[from] zip::result::ZipError),

    #[error("Asset not found: {0}")]
    AssetNotFound(String),

    #[error("Invalid project archive: {0}")]
    InvalidArchive(String),
}

pub type Result<T> = std::result::Result<T, TpcbError>;
