// src-tauri/src/microsoft/errors.rs
use serde::Serialize;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum MicrosoftError {
    #[error("OAuth error: {0}")]
    AuthError(String),

    #[error("Token error: {0}")]
    TokenError(String),

    #[error("Network error: {0}")]
    NetworkError(#[from] reqwest::Error),

    #[error("Storage error: {0}")]
    StorageError(String),

    #[error("Operation cancelled by user")]
    Cancelled,

    #[error("Microsoft API error: {0}")]
    ApiError(String),

    #[error("Unknown error: {0}")]
    Unknown(String),
}

impl Serialize for MicrosoftError {
    fn serialize<S>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str(&self.to_string())
    }
}

pub type Result<T> = std::result::Result<T, MicrosoftError>;
