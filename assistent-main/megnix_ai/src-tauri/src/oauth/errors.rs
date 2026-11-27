// src-tauri/src/oauth/errors.rs
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Error, Debug, Clone, Serialize, Deserialize)]
pub enum AuthError {
    #[error("Authentication failed: {0}")]
    AuthFailed(String),

    #[error("Token expired: {0}")]
    TokenExpired(String),

    #[error("Network unavailable: {0}")]
    NetworkUnavailable(String),

    #[error("Rate limit exceeded: {0}")]
    RateLimited(String),

    #[error("Permission denied: {0}")]
    PermissionDenied(String),

    #[error("Provider unavailable: {0}")]
    ProviderUnavailable(String),

    #[error("User cancelled authentication")]
    UserCancelled,

    #[error("Invalid CSRF state matching")]
    InvalidState,

    #[error("PKCE verification failed: {0}")]
    PkceFailed(String),

    #[error("Configuration error: {0}")]
    ConfigError(String),
}

pub type Result<T> = std::result::Result<T, AuthError>;
