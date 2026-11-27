// src-tauri/src/connectors/traits.rs
use anyhow::Result;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SafetyLevel {
    Read,     // Safe, no data change (e.g., list emails)
    Write,    // Data change, needs careful handling (e.g., draft email)
    Admin,    // High risk, always needs confirmation (e.g., delete file)
    Critical, // System level risk (e.g., account disconnect)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolDefinition {
    pub name: String,
    pub description: String,
    pub parameters: serde_json::Value, // JSON Schema
    pub safety_level: SafetyLevel,
    pub requires_confirmation: bool,
    pub label: String, // Human label (e.g., "Search Gmail")
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ConnectorState {
    Disconnected,
    Connecting,
    Connected,
    NeedsUserAction,
    Expired,
    Error,
    PermissionLimited,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConnectorMetadata {
    pub id: String,           // e.g., "google-personal"
    pub provider: String,     // e.g., "google"
    pub account_name: String, // e.g., "user@gmail.com"
    pub display_name: String, // e.g., "Personal Google"
    pub icon: Option<String>,
    pub state: ConnectorState,
    pub is_default: bool,
    pub capabilities: Vec<String>,
    pub tools_summary: Vec<String>,  // e.g., ["email.search(query)"]
    pub missing_scopes: Vec<String>, // if state == PermissionLimited
    pub last_checked_at: i64,        // Unix timestamp
}

#[async_trait]
pub trait Connector: Send + Sync {
    /// Unique identifier for this specific instance (account)
    fn id(&self) -> String;

    /// Provider branding
    fn provider(&self) -> String;

    /// Metadata for UI rendering
    fn metadata(&self) -> ConnectorMetadata;

    /// List of supported capabilities (e.g., ["core.email.read.v1", "core.calendar.read.v1"])
    fn capabilities(&self) -> Vec<String>;

    /// Returns exposed tools/apps definitions when connected
    fn get_available_apps(&self) -> Vec<ToolDefinition>;

    /// Execute a specific action
    async fn execute(&self, action: &str, params: serde_json::Value) -> Result<serde_json::Value>;

    /// Initiate connection/authentication flow
    async fn connect(&self, app: tauri::AppHandle) -> Result<()>;
}
