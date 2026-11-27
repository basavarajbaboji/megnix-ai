// credentials.rs
// Local convenience storage for account credentials
// WARNING: Uses Base64 encoding (NOT encryption). For convenience only.

use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use chrono::{DateTime, Utc};
use dirs_next;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

/// A stored credential
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Credential {
    pub id: String,
    pub name: String,     // Account name (e.g., "Gmail", "Netflix")
    pub username: String, // Username or email
    password_b64: String, // Base64-encoded password (NOT encrypted)
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl Credential {
    /// Create a new credential (password will be base64-encoded)
    pub fn new(name: &str, username: &str, password: &str) -> Self {
        let now = Utc::now();
        Self {
            id: uuid::Uuid::new_v4().to_string(),
            name: name.to_string(),
            username: username.to_string(),
            password_b64: BASE64.encode(password.as_bytes()),
            created_at: now,
            updated_at: now,
        }
    }

    /// Get the decoded password
    pub fn password(&self) -> Option<String> {
        BASE64
            .decode(&self.password_b64)
            .ok()
            .and_then(|bytes| String::from_utf8(bytes).ok())
    }

    /// Update the password
    pub fn set_password(&mut self, password: &str) {
        self.password_b64 = BASE64.encode(password.as_bytes());
        self.updated_at = Utc::now();
    }

    /// Mask the password for display (e.g., "••••••••")
    pub fn masked_password(&self) -> String {
        self.password()
            .map(|p| "•".repeat(p.len().min(12)))
            .unwrap_or_else(|| "••••••••".to_string())
    }
}

/// Credentials storage manager
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct CredentialStore {
    pub credentials: Vec<Credential>,
}

impl CredentialStore {
    /// Get the credentials file path in the per-user app data directory (OS-resolved).
    fn get_path() -> PathBuf {
        let path = crate::app_paths::credentials_file_path();
        let legacy = crate::app_paths::legacy_app_data_dir().join("credentials.json");
        if !path.exists() && legacy.exists() {
            let _ = fs::copy(&legacy, &path);
        }
        path
    }

    /// Load credentials from disk
    pub fn load() -> Self {
        let path = Self::get_path();
        if path.exists() {
            fs::read_to_string(&path)
                .ok()
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_default()
        } else {
            Self::default()
        }
    }

    /// Save credentials to disk
    pub fn save(&self) -> anyhow::Result<()> {
        let path = Self::get_path();
        let json = serde_json::to_string_pretty(self)?;
        fs::write(path, json)?;
        Ok(())
    }

    /// Add or update a credential
    pub fn upsert(&mut self, name: &str, username: &str, password: &str) -> Credential {
        // Check if credential with same name exists
        if let Some(existing) = self
            .credentials
            .iter_mut()
            .find(|c| c.name.to_lowercase() == name.to_lowercase())
        {
            existing.username = username.to_string();
            existing.set_password(password);
            existing.updated_at = Utc::now();
            existing.clone()
        } else {
            let cred = Credential::new(name, username, password);
            self.credentials.push(cred.clone());
            cred
        }
    }

    /// Get all credentials (passwords masked)
    pub fn list(&self) -> Vec<serde_json::Value> {
        self.credentials
            .iter()
            .map(|c| {
                serde_json::json!({
                    "id": c.id,
                    "name": c.name,
                    "username": c.username,
                    "password": c.masked_password(),
                    "created_at": c.created_at.to_rfc3339(),
                    "updated_at": c.updated_at.to_rfc3339(),
                })
            })
            .collect()
    }

    /// Get a single credential with actual password
    pub fn get(&self, id: &str) -> Option<serde_json::Value> {
        self.credentials.iter().find(|c| c.id == id).map(|c| {
            serde_json::json!({
                "id": c.id,
                "name": c.name,
                "username": c.username,
                "password": c.password().unwrap_or_default(),
                "created_at": c.created_at.to_rfc3339(),
                "updated_at": c.updated_at.to_rfc3339(),
            })
        })
    }

    /// Delete a credential by ID
    pub fn delete(&mut self, id: &str) -> bool {
        let before = self.credentials.len();
        self.credentials.retain(|c| c.id != id);
        self.credentials.len() < before
    }
}

// Global credential store using lazy_static
lazy_static::lazy_static! {
    pub static ref CREDENTIAL_STORE: std::sync::Mutex<CredentialStore> =
        std::sync::Mutex::new(CredentialStore::load());
}
