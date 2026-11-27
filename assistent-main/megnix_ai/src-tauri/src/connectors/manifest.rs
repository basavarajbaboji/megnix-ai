// src-tauri/src/connectors/manifest.rs
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum AuthType {
    OAuth2Pkce,
    Session,
    ApiKey,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConnectorManifest {
    pub id: String,
    pub provider: String,
    pub display_name: String,
    pub icon: String,
    pub auth_type: AuthType,
    pub supported_capabilities: Vec<String>,
    pub default_scopes: Vec<String>,
}
