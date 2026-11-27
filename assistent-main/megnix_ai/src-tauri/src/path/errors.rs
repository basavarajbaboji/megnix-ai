// src-tauri/src/path/errors.rs
use thiserror::Error;

#[derive(Error, Debug, Clone, serde::Serialize, serde::Deserialize)]
pub enum PathError {
    #[error("Path expansion error: {0}")]
    ExpansionError(String),

    #[error("Normalization error: {0}")]
    NormalizationError(String),

    #[error("Security policy block: {0}")]
    SecurityBlock(String),

    #[error("Invalid path format: {0}")]
    InvalidPath(String),

    #[error("Path resolution failed: {0}")]
    ResolutionFailed(String),
}

pub type PathResult<T> = Result<T, PathError>;
