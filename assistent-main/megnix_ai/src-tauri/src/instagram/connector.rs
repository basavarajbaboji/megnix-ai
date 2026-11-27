// src-tauri/src/instagram/connector.rs
//
// Implements the Connector trait for InstagramManager, making it a first-class
// connected application alongside Google, Microsoft, Telegram, and WhatsApp.

use crate::connectors::traits::{
    Connector, ConnectorMetadata, ConnectorState, ToolDefinition,
};
use anyhow::{anyhow, Result};
use async_trait::async_trait;

use super::{InstagramManager, InstagramStatus};

#[async_trait]
impl Connector for InstagramManager {
    fn id(&self) -> String {
        "instagram-default".to_string()
    }

    fn provider(&self) -> String {
        "instagram".to_string()
    }

    fn metadata(&self) -> ConnectorMetadata {
        let (account_name, state, display_name) = match self.status.try_lock() {
            Ok(status) => match &*status {
                InstagramStatus::Connected { username, full_name, .. } => {
                    let display = if !full_name.is_empty() {
                        format!("{} (@{})", full_name, username)
                    } else {
                        format!("@{}", username)
                    };
                    (display.clone(), ConnectorState::Connected, display)
                }
                InstagramStatus::Authenticating => (
                    "Authenticating...".to_string(),
                    ConnectorState::Connecting,
                    "Instagram".to_string(),
                ),
                InstagramStatus::Awaiting2FA { .. }
                | InstagramStatus::AwaitingCheckpoint { .. } => (
                    "Awaiting verification...".to_string(),
                    ConnectorState::NeedsUserAction,
                    "Instagram".to_string(),
                ),
                InstagramStatus::Error { message } => (
                    format!("Error: {}", message),
                    ConnectorState::Error,
                    "Instagram".to_string(),
                ),
                InstagramStatus::Disconnected => (
                    "Not connected".to_string(),
                    ConnectorState::Disconnected,
                    "Instagram".to_string(),
                ),
            },
            Err(_) => (
                "Not connected".to_string(),
                ConnectorState::Disconnected,
                "Instagram".to_string(),
            ),
        };

        let tools_summary = if state == ConnectorState::Connected {
            vec!["Instagram Connected Apps: [instagram]".to_string()]
        } else {
            vec![]
        };

        ConnectorMetadata {
            id: self.id(),
            provider: "instagram".to_string(),
            account_name,
            display_name,
            icon: None,
            state,
            is_default: true,
            capabilities: self.capabilities(),
            tools_summary,
            missing_scopes: vec![],
            last_checked_at: chrono::Utc::now().timestamp(),
        }
    }

    fn capabilities(&self) -> Vec<String> {
        let Ok(status) = self.status.try_lock() else {
            return Vec::new();
        };

        if !matches!(&*status, InstagramStatus::Connected { .. }) {
            return Vec::new();
        }

        vec![
            "messaging.read".to_string(),
            "messaging.write".to_string(),
            "profiles.read".to_string(),
            "feed.read".to_string(),
            "media.interact".to_string(),
            "enterprise.broadcast".to_string(),
        ]
    }

    fn get_available_apps(&self) -> Vec<ToolDefinition> {
        Vec::new()
    }

    async fn execute(&self, action: &str, params: serde_json::Value) -> Result<serde_json::Value> {
        tracing::info!(
            "[Instagram] execute action: '{}', params: {:?}",
            action, params
        );

        let clean_action = if action.contains('.') {
            action.split('.').last().unwrap_or(action)
        } else {
            action
        };

        match clean_action {
            "get_direct_inbox" => {
                let limit = params.get("limit").and_then(|v| v.as_u64()).unwrap_or(20) as usize;
                self.get_direct_inbox(limit).await
            }
            "get_thread_messages" => {
                let thread_id = params.get("thread_id").and_then(|v| v.as_str())
                    .ok_or_else(|| anyhow!("Missing 'thread_id' parameter"))?;
                let limit = params.get("limit").and_then(|v| v.as_u64()).unwrap_or(20) as usize;
                self.get_thread_messages(thread_id, limit).await
            }
            "get_unread_messages" => {
                let limit = params.get("limit_per_thread").and_then(|v| v.as_u64()).unwrap_or(5) as usize;
                self.get_unread_messages(limit).await
            }
            "send_direct_message" => {
                let recipient = extract_recipient(&params)?;
                let text = params.get("text").and_then(|v| v.as_str())
                    .ok_or_else(|| anyhow!("Missing 'text' parameter"))?;
                self.send_direct_message(&recipient, text).await
            }
            "send_direct_media" => {
                let recipient = extract_recipient(&params)?;
                let file_path = params.get("file_path").and_then(|v| v.as_str())
                    .ok_or_else(|| anyhow!("Missing 'file_path' parameter"))?;
                let caption = params.get("caption").and_then(|v| v.as_str());
                self.send_direct_media(&recipient, file_path, caption).await
            }
            "search_users" => {
                let query = params.get("query").and_then(|v| v.as_str()).unwrap_or("");
                self.search_users(query).await
            }
            "get_user_profile" => {
                let username = params.get("username").and_then(|v| v.as_str())
                    .ok_or_else(|| anyhow!("Missing 'username' parameter"))?;
                self.get_user_profile(username).await
            }
            "get_user_posts" => {
                let username = params.get("username").and_then(|v| v.as_str())
                    .ok_or_else(|| anyhow!("Missing 'username' parameter"))?;
                let limit = params.get("limit").and_then(|v| v.as_u64()).unwrap_or(12) as usize;
                self.get_user_posts(username, limit).await
            }
            "get_feed_timeline" => {
                let limit = params.get("limit").and_then(|v| v.as_u64()).unwrap_or(20) as usize;
                self.get_feed_timeline(limit).await
            }
            "post_comment" => {
                let media_id = params.get("media_id").and_then(|v| v.as_str())
                    .ok_or_else(|| anyhow!("Missing 'media_id' parameter"))?;
                let text = params.get("text").and_then(|v| v.as_str())
                    .ok_or_else(|| anyhow!("Missing 'text' parameter"))?;
                self.post_comment(media_id, text).await
            }
            "like_post" => {
                let media_id = params.get("media_id").and_then(|v| v.as_str())
                    .ok_or_else(|| anyhow!("Missing 'media_id' parameter"))?;
                let action_type = params.get("action").and_then(|v| v.as_str()).unwrap_or("like");
                self.like_post(media_id, action_type).await
            }
            "send_bulk_direct_messages" => {
                let recipients: Vec<String> = params.get("recipients").and_then(|v| v.as_array())
                    .map(|arr| arr.iter().filter_map(|r| r.as_str().map(|s| s.to_string())).collect())
                    .ok_or_else(|| anyhow!("Missing 'recipients' array parameter"))?;
                let text = params.get("text").and_then(|v| v.as_str())
                    .ok_or_else(|| anyhow!("Missing 'text' parameter"))?;
                let delay = params.get("delay_seconds").and_then(|v| v.as_u64());
                self.send_bulk_direct_messages(recipients, text, delay).await
            }
            _ => Err(anyhow!("Unknown Instagram operation '{}'", action)),
        }
    }

    async fn connect(&self, app: tauri::AppHandle) -> Result<()> {
        self.init_session(Some(app)).await.map(|_| ())
    }
}

fn extract_recipient(params: &serde_json::Value) -> Result<String> {
    params
        .get("recipient")
        .or_else(|| params.get("to"))
        .or_else(|| params.get("username"))
        .or_else(|| params.get("thread_id"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .ok_or_else(|| anyhow!("Missing recipient identifier ('recipient', 'to', or 'username')"))
}
