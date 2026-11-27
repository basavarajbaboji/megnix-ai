// src-tauri/src/whatsapp/connector.rs
//
// Implements the Connector trait for WhatsAppManager, making it a first-class
// connected application alongside Google, Microsoft, and Telegram.

use crate::connectors::traits::{
    Connector, ConnectorMetadata, ConnectorState, ToolDefinition,
};
use anyhow::{anyhow, Result};
use async_trait::async_trait;

use super::{WhatsAppManager, WhatsAppStatus};

#[async_trait]
impl Connector for WhatsAppManager {
    fn id(&self) -> String {
        "whatsapp-default".to_string()
    }

    fn provider(&self) -> String {
        "whatsapp".to_string()
    }

    fn metadata(&self) -> ConnectorMetadata {
        let (account_name, state, display_name) = match self.status.try_lock() {
            Ok(status) => match &*status {
                WhatsAppStatus::Connected { name, phone, .. } => {
                    let display = if !phone.is_empty() {
                        format!("{} (+{})", name, phone)
                    } else {
                        name.clone()
                    };
                    (display.clone(), ConnectorState::Connected, display)
                }
                WhatsAppStatus::Connecting => (
                    "Connecting...".to_string(),
                    ConnectorState::Connecting,
                    "WhatsApp".to_string(),
                ),
                WhatsAppStatus::GeneratingQR
                | WhatsAppStatus::AwaitingScan { .. }
                | WhatsAppStatus::AwaitingPairingCode { .. } => (
                    "Awaiting verification...".to_string(),
                    ConnectorState::NeedsUserAction,
                    "WhatsApp".to_string(),
                ),
                WhatsAppStatus::Error { message } => (
                    format!("Error: {}", message),
                    ConnectorState::Error,
                    "WhatsApp".to_string(),
                ),
                WhatsAppStatus::Disconnected => (
                    "Not connected".to_string(),
                    ConnectorState::Disconnected,
                    "WhatsApp".to_string(),
                ),
            },
            Err(_) => (
                "Not connected".to_string(),
                ConnectorState::Disconnected,
                "WhatsApp".to_string(),
            ),
        };

        let tools_summary = if state == ConnectorState::Connected {
            vec!["WhatsApp Connected Apps: [whatsapp]".to_string()]
        } else {
            vec![]
        };

        ConnectorMetadata {
            id: self.id(),
            provider: "whatsapp".to_string(),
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

        if !matches!(&*status, WhatsAppStatus::Connected { .. }) {
            return Vec::new();
        }

        vec![
            "messaging.read".to_string(),
            "messaging.write".to_string(),
            "messaging.search".to_string(),
            "media.send".to_string(),
            "groups.manage".to_string(),
            "enterprise.broadcast".to_string(),
        ]
    }

    fn get_available_apps(&self) -> Vec<ToolDefinition> {
        // Zero-Overhead Dynamic Injection: Specs are documented in docs/whatsapp/whatsapp.md
        // and mounted dynamically by CapabilityPreflight on prompt match.
        Vec::new()
    }

    async fn execute(&self, action: &str, params: serde_json::Value) -> Result<serde_json::Value> {
        tracing::info!(
            "[WhatsApp] execute action: '{}', params: {:?}",
            action, params
        );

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
            "get_messages" | "read_messages" => {
                let recipient = extract_recipient(&params)?;
                let limit = params
                    .get("limit")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(20) as usize;
                self.get_messages(&recipient, limit).await
            }
            "get_unread_messages" => {
                let limit_per_chat = params
                    .get("limit_per_chat")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(5) as usize;
                self.get_unread_messages(limit_per_chat).await
            }
            "search_contacts" => {
                let query = params
                    .get("query")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                self.search_contacts(query).await
            }
            "check_number_registered" => {
                let phones: Vec<String> = if let Some(arr) = params.get("phones").and_then(|v| v.as_array()) {
                    arr.iter().filter_map(|p| p.as_str().map(|s| s.to_string())).collect()
                } else if let Some(single) = params.get("phone").and_then(|v| v.as_str()) {
                    vec![single.to_string()]
                } else {
                    return Err(anyhow!("Missing 'phones' array parameter"));
                };
                self.check_number_registered(phones).await
            }
            "send_message" => {
                let recipient = extract_recipient(&params)?;
                let text = params
                    .get("text")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| anyhow!("Missing 'text' parameter"))?;
                self.send_message(&recipient, text).await
            }
            "send_media" => {
                let recipient = extract_recipient(&params)?;
                let path = params
                    .get("path")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| anyhow!("Missing 'path' parameter"))?;
                let caption = params.get("caption").and_then(|v| v.as_str());
                let file_name = params.get("file_name").and_then(|v| v.as_str());
                self.send_media(&recipient, path, caption, file_name).await
            }
            "send_bulk_messages" => {
                let messages = params
                    .get("messages")
                    .and_then(|v| v.as_array())
                    .cloned()
                    .ok_or_else(|| anyhow!("Missing 'messages' array parameter"))?;
                let delay_ms = params.get("delay_ms").and_then(|v| v.as_u64());
                self.send_bulk_messages(messages, delay_ms).await
            }
            "get_group_info" => {
                let group = params
                    .get("group")
                    .or_else(|| params.get("group_id"))
                    .or_else(|| params.get("group_name"))
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| anyhow!("Missing 'group' parameter"))?;
                self.get_group_info(group).await
            }
            "send_group_message" => {
                let group = params
                    .get("group")
                    .or_else(|| params.get("group_id"))
                    .or_else(|| params.get("group_name"))
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| anyhow!("Missing 'group' parameter"))?;
                let text = params
                    .get("text")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| anyhow!("Missing 'text' parameter"))?;
                self.send_group_message(group, text).await
            }
            "archive_chat" => {
                let recipient = extract_recipient(&params)?;
                let archive = params
                    .get("archive")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(true);
                self.archive_chat(&recipient, archive).await
            }
            "pin_chat" => {
                let recipient = extract_recipient(&params)?;
                let pin = params
                    .get("pin")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(true);
                self.pin_chat(&recipient, pin).await
            }
            _ => Err(anyhow!("Unknown WhatsApp operation '{}'", action)),
        }
    }

    async fn connect(&self, app: tauri::AppHandle) -> Result<()> {
        self.start_auth(Some(app)).await
    }
}

fn extract_recipient(params: &serde_json::Value) -> Result<String> {
    params
        .get("recipient")
        .or_else(|| params.get("to"))
        .or_else(|| params.get("phone"))
        .or_else(|| params.get("jid"))
        .or_else(|| params.get("chat_id"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .ok_or_else(|| anyhow!("Missing recipient identifier ('recipient', 'to', or 'phone')"))
}
