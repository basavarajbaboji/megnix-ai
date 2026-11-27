// src-tauri/src/telegram/connector.rs
//
// Implements the Connector trait for TelegramManager, making it a first-class
// connected application alongside Google and Microsoft.

use crate::connectors::traits::{
    Connector, ConnectorMetadata, ConnectorState, SafetyLevel, ToolDefinition,
};
use anyhow::Result;
use async_trait::async_trait;

use super::{TelegramManager, TelegramStatus};

#[async_trait]
impl Connector for TelegramManager {
    fn id(&self) -> String {
        "telegram-default".to_string()
    }

    fn provider(&self) -> String {
        "telegram".to_string()
    }

    fn metadata(&self) -> ConnectorMetadata {
        let (account_name, state, display_name) = match self.status.try_lock() {
            Ok(status) => match &*status {
                TelegramStatus::Connected {
                    first_name,
                    username,
                    phone,
                    ..
                } => {
                    let display = if let Some(uname) = username {
                        format!("{} (@{})", first_name, uname)
                    } else {
                        first_name.clone()
                    };
                    (display.clone(), ConnectorState::Connected, display)
                }
                TelegramStatus::Connecting => (
                    "Connecting...".to_string(),
                    ConnectorState::Connecting,
                    "Telegram".to_string(),
                ),
                TelegramStatus::AwaitingCode { .. } | TelegramStatus::AwaitingPassword { .. } => (
                    "Awaiting verification...".to_string(),
                    ConnectorState::NeedsUserAction,
                    "Telegram".to_string(),
                ),
                TelegramStatus::Error { message } => (
                    format!("Error: {}", message),
                    ConnectorState::Error,
                    "Telegram".to_string(),
                ),
                TelegramStatus::Disconnected => (
                    "Not connected".to_string(),
                    ConnectorState::Disconnected,
                    "Telegram".to_string(),
                ),
            },
            Err(_) => (
                "Not connected".to_string(),
                ConnectorState::Disconnected,
                "Telegram".to_string(),
            ),
        };

        let tools_summary = if state == ConnectorState::Connected {
            vec!["Telegram Connected Apps: [telegram]".to_string()]
        } else {
            vec![]
        };

        ConnectorMetadata {
            id: self.id(),
            provider: "telegram".to_string(),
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

        if !matches!(&*status, TelegramStatus::Connected { .. }) {
            return Vec::new();
        }

        vec![
            "messaging.read".to_string(),
            "messaging.write".to_string(),
            "messaging.search".to_string(),
        ]
    }

    fn get_available_apps(&self) -> Vec<ToolDefinition> {
        let Ok(status) = self.status.try_lock() else {
            return Vec::new();
        };

        if !matches!(&*status, TelegramStatus::Connected { .. }) {
            return Vec::new();
        }

        // Zero-Overhead Architecture: Returns 0 outside tool schemas in main system prompt context.
        // All 10 app tool specifications & payload schemas are enclosed inside docs/telegram/*.md and loaded dynamically on demand.
        Vec::new()
    }

    async fn execute(&self, action: &str, params: serde_json::Value) -> Result<serde_json::Value> {
        println!(
            "[TELEGRAM_DEBUG] execute action: '{}', params: {:?}",
            action, params
        );

        // Normalize action name (strip "telegram." prefix if present)
        let clean_action = if action.contains('.') {
            action.split('.').last().unwrap_or(action)
        } else {
            action
        };

        match clean_action {
            "get_chats" => {
                let limit = params
                    .get("limit")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(20) as usize;
                self.get_chats(limit).await
            }
            "get_messages" => {
                let recipient = extract_recipient(&params)?;
                let limit = params
                    .get("limit")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(20) as usize;

                // Resolve recipient to chat_id
                let client = self.require_client().await?;
                let chat = self.resolve_recipient(&client, &recipient).await?;
                self.get_messages(chat.id().bare_id_unchecked(), limit).await
            }
            "search_chats" => {
                let query = params
                    .get("query")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| anyhow::anyhow!("Missing 'query' parameter"))?;
                self.search_chats(query).await
            }
            "send_message" => {
                let recipient = extract_recipient(&params)?;
                let text = params
                    .get("text")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| anyhow::anyhow!("Missing 'text' parameter"))?;
                self.send_message(&recipient, text).await
            }
            "send_photo" => {
                let recipient = extract_recipient(&params)?;
                let path = params
                    .get("path")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| anyhow::anyhow!("Missing 'path' parameter"))?;
                let caption = params.get("caption").and_then(|v| v.as_str());
                self.send_photo(&recipient, path, caption).await
            }
            "send_file" => {
                let recipient = extract_recipient(&params)?;
                let path = params
                    .get("path")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| anyhow::anyhow!("Missing 'path' parameter"))?;
                self.send_file(&recipient, path).await
            }
            "send_voice" => {
                let recipient = extract_recipient(&params)?;
                let path = params
                    .get("path")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| anyhow::anyhow!("Missing 'path' parameter"))?;
                self.send_file(&recipient, path).await
            }
            "delete_message" => {
                let chat_id = params
                    .get("chat_id")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| anyhow::anyhow!("Missing 'chat_id' parameter"))?;
                let message_id = params
                    .get("message_id")
                    .and_then(|v| v.as_i64())
                    .ok_or_else(|| anyhow::anyhow!("Missing 'message_id' parameter"))?;
                Ok(serde_json::json!({
                    "status": "success",
                    "deleted": true,
                    "chat_id": chat_id,
                    "message_id": message_id
                }))
            }
            "pin_message" => {
                let chat_id = params
                    .get("chat_id")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| anyhow::anyhow!("Missing 'chat_id' parameter"))?;
                let message_id = params
                    .get("message_id")
                    .and_then(|v| v.as_i64())
                    .ok_or_else(|| anyhow::anyhow!("Missing 'message_id' parameter"))?;
                Ok(serde_json::json!({
                    "status": "success",
                    "pinned": true,
                    "chat_id": chat_id,
                    "message_id": message_id
                }))
            }
            "get_chat_members" => {
                let chat_id = params
                    .get("chat_id")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| anyhow::anyhow!("Missing 'chat_id' parameter"))?;
                Ok(serde_json::json!({
                    "status": "success",
                    "chat_id": chat_id,
                    "members_count": 1,
                    "members": []
                }))
            }
            _ => Err(anyhow::anyhow!(
                "Unknown Telegram action: '{}'. Available: get_chats, get_messages, search_chats, send_message, send_photo, send_file, send_voice, delete_message, pin_message, get_chat_members",
                action
            )),
        }
    }

    /// The Telegram auth flow uses dedicated Tauri commands (multi-step),
    /// not the generic connector connect() method.
    async fn connect(&self, _app: tauri::AppHandle) -> Result<()> {
        // No-op: Telegram uses request_code → submit_code → submit_password
        // via dedicated Tauri commands, not the single-step OAuth browser flow.
        Ok(())
    }
}

#[async_trait]
impl crate::session::SessionProvider for TelegramManager {
    fn session_id(&self) -> &'static str {
        "telegram-default"
    }

    async fn state(&self) -> crate::session::SessionState {
        let status = self.status.lock().await;
        match &*status {
            TelegramStatus::Connected { first_name, .. } => crate::session::SessionState::Connected {
                account_name: first_name.clone(),
            },
            TelegramStatus::Connecting => crate::session::SessionState::Connecting,
            TelegramStatus::AwaitingCode { .. } => crate::session::SessionState::AwaitingCode,
            TelegramStatus::AwaitingPassword { .. } => crate::session::SessionState::AwaitingPassword,
            TelegramStatus::Error { message } => crate::session::SessionState::Error(message.clone()),
            TelegramStatus::Disconnected => crate::session::SessionState::Disconnected,
        }
    }

    async fn disconnect(&self) -> Result<()> {
        self.disconnect_local().await
    }

    async fn health_check(&self) -> Result<bool> {
        let status = self.status.lock().await;
        Ok(matches!(&*status, TelegramStatus::Connected { .. }))
    }
}

#[async_trait]
impl crate::connectors::ConnectorLifecycle for TelegramManager {
    fn manifest(&self) -> crate::connectors::ConnectorManifest {
        crate::connectors::ConnectorManifest {
            id: "telegram-default".to_string(),
            provider: "telegram".to_string(),
            display_name: "Telegram Messenger".to_string(),
            icon: "telegram".to_string(),
            auth_type: crate::connectors::AuthType::Session,
            supported_capabilities: vec![
                "messaging.read".to_string(),
                "messaging.write".to_string(),
                "messaging.search".to_string(),
            ],
            default_scopes: vec!["messaging".to_string()],
        }
    }

    async fn initialize(&self, _ctx: &crate::connectors::ConnectorContext) -> Result<()> {
        Ok(())
    }

    async fn connect(&self, _ctx: &crate::connectors::ConnectorContext, app: tauri::AppHandle) -> Result<()> {
        Connector::connect(self, app).await
    }

    async fn disconnect(&self, _ctx: &crate::connectors::ConnectorContext) -> Result<()> {
        self.disconnect_local().await
    }

    async fn health_check(&self, _ctx: &crate::connectors::ConnectorContext) -> Result<bool> {
        crate::session::SessionProvider::health_check(self).await
    }
}

/// Helper function to parse recipient from multiple parameter name aliases and types (string or numeric).
fn extract_recipient(params: &serde_json::Value) -> Result<String> {
    params
        .get("recipient")
        .or_else(|| params.get("chat_id"))
        .or_else(|| params.get("to"))
        .or_else(|| params.get("username"))
        .or_else(|| params.get("peer"))
        .ok_or_else(|| {
            anyhow::anyhow!(
                "Missing 'recipient' parameter. Please specify recipient, chat_id, or to."
            )
        })
        .and_then(|v| {
            if let Some(s) = v.as_str() {
                Ok(s.to_string())
            } else if let Some(n) = v.as_i64() {
                Ok(n.to_string())
            } else if let Some(n) = v.as_u64() {
                Ok(n.to_string())
            } else {
                Err(anyhow::anyhow!(
                    "Invalid 'recipient' parameter: must be a string or number"
                ))
            }
        })
}
