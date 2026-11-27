// src-tauri/src/oauth/token_manager.rs
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OAuthCredential {
    pub provider: String,
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub expires_at: Option<DateTime<Utc>>,
    pub token_type: String,
    pub scopes: Vec<String>,
}

impl OAuthCredential {
    pub fn is_expired(&self) -> bool {
        if let Some(exp) = self.expires_at {
            // Buffer 5 minutes before actual expiration
            Utc::now() + chrono::Duration::minutes(5) >= exp
        } else {
            false
        }
    }
}

pub struct TokenManager;

impl TokenManager {
    pub fn is_expired(cred: &OAuthCredential) -> bool {
        cred.is_expired()
    }
}
