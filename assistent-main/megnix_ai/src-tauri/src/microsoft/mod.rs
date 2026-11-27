// src-tauri/src/microsoft/mod.rs
pub mod auth;
pub mod errors;
pub mod office;
pub mod onedrive;
pub mod onenote;
pub mod outlook;
pub mod state;
pub mod teams;

use crate::connectors::traits::ConnectorState;
use crate::connectors::{Connector, ConnectorMetadata, SafetyLevel, ToolDefinition};
use anyhow::Result;
use async_trait::async_trait;
use state::{MicrosoftConnectorState, MicrosoftServices, MicrosoftStatus, SharedMicrosoftState};
use std::sync::Arc;
use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;

pub struct MicrosoftManager {
    pub state: SharedMicrosoftState,
    oauth_cancel: Arc<Mutex<Option<CancellationToken>>>,
}

#[async_trait]
impl Connector for MicrosoftManager {
    fn id(&self) -> String {
        "microsoft-default".to_string()
    }

    fn provider(&self) -> String {
        "microsoft".to_string()
    }

    fn metadata(&self) -> ConnectorMetadata {
        let (account_name, state, missing_scopes) = match self.state.try_lock() {
            Ok(state) => match &state.status {
                MicrosoftStatus::Connected { email, .. } => {
                    let mut missing = Vec::new();
                    if !state.granted_services.onedrive {
                        missing.push("files.read".to_string());
                    }

                    if !missing.is_empty() {
                        (email.clone(), ConnectorState::PermissionLimited, missing)
                    } else {
                        (email.clone(), ConnectorState::Connected, Vec::new())
                    }
                }
                MicrosoftStatus::AwaitingBrowser { .. }
                | MicrosoftStatus::Connecting
                | MicrosoftStatus::Refreshing => (
                    "Waiting...".to_string(),
                    ConnectorState::Connecting,
                    Vec::new(),
                ),
                MicrosoftStatus::Error { .. } => {
                    ("Auth Failed".to_string(), ConnectorState::Error, Vec::new())
                }
                MicrosoftStatus::Disconnected => (
                    "Not connected".to_string(),
                    ConnectorState::Disconnected,
                    Vec::new(),
                ),
            },
            Err(_) => (
                "Not connected".to_string(),
                ConnectorState::Disconnected,
                Vec::new(),
            ),
        };

        let mut tools_summary = Vec::new();
        if let Ok(state) = self.state.try_lock() {
            if matches!(state.status, MicrosoftStatus::Connected { .. }) {
                if state.granted_services.outlook {
                    tools_summary.push("outlook: outlook.search_emails, outlook.send_email, outlook.create_draft, outlook.get_email_details".to_string());
                }
                if state.granted_services.onedrive {
                    tools_summary.push("onedrive: onedrive.search_files, onedrive.upload_file, onedrive.download_file, onedrive.list_recent".to_string());
                }
                if state.granted_services.teams {
                    tools_summary.push("teams: teams.send_message, teams.list_chats, teams.list_channels".to_string());
                }
                if state.granted_services.onenote {
                    tools_summary.push("onenote: onenote.list_notebooks, onenote.create_page".to_string());
                }
            }
        }

        ConnectorMetadata {
            id: self.id(),
            provider: self.provider(),
            account_name,
            display_name: "Microsoft Account".to_string(),
            icon: Some("microsoft".to_string()),
            state,
            is_default: self.id() == "microsoft-default",
            capabilities: self.capabilities(),
            tools_summary,
            missing_scopes,
            last_checked_at: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs() as i64,
        }
    }

    fn capabilities(&self) -> Vec<String> {
        let Ok(state) = self.state.try_lock() else {
            return Vec::new();
        };

        if !matches!(state.status, MicrosoftStatus::Connected { .. }) {
            return Vec::new();
        }

        let mut capabilities = Vec::new();
        if state.granted_services.onedrive {
            capabilities.push("core.onedrive.read.v1".to_string());
        }
        if state.granted_services.outlook {
            capabilities.push("core.outlook.read.v1".to_string());
        }
        if state.granted_services.teams {
            capabilities.push("core.teams.manage.v1".to_string());
        }
        if state.granted_services.onenote {
            capabilities.push("core.onenote.manage.v1".to_string());
        }

        capabilities
    }

    fn get_available_apps(&self) -> Vec<ToolDefinition> {
        let Ok(state) = self.state.try_lock() else {
            return Vec::new();
        };

        if !matches!(state.status, MicrosoftStatus::Connected { .. }) {
            return Vec::new();
        }

        // Zero-Overhead Architecture: Returns 0 outside tool schemas in main system prompt context.
        // All 7 app tool specifications & payload schemas are enclosed inside docs/microsoft/*.md and loaded dynamically on demand.
        Vec::new()
    }

    async fn execute(&self, action: &str, params: serde_json::Value) -> Result<serde_json::Value> {
        let sub_action = params.get("action")
            .or_else(|| params.get("op"))
            .or_else(|| params.get("operation"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());

        let mut raw_action = action.trim().to_string();
        if let Some(ref sub) = sub_action {
            let sub_trimmed = sub.trim();
            if !sub_trimmed.is_empty() && (raw_action == "outlook" || raw_action == "onedrive" || raw_action == "teams" || raw_action == "email" || raw_action == "mail" || raw_action == "microsoft" || raw_action.is_empty()) {
                raw_action = sub_trimmed.to_string();
            }
        }

        let mut normalized = raw_action.as_str();
        for prefix in &["microsoft.", "microsoft/", "ms.", "office."] {
            normalized = normalized.strip_prefix(prefix).unwrap_or(normalized);
        }

        // Fallback generic actions:
        let normalized = if normalized == "outlook" || normalized == "email" || normalized == "mail" || normalized == "inbox" {
            "outlook.search_emails"
        } else if normalized == "onedrive" || normalized == "files" {
            "onedrive.search_files"
        } else {
            normalized
        };

        match normalized {
            "onedrive.search_files" | "onedrive_search" | "search_files" | "onedrive.list" => onedrive::search_files(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e)),
            "onedrive.list_recent" | "onedrive_recent" | "list_recent" => onedrive::list_recent(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e)),
            "onedrive.upload_file" | "onedrive_upload" => onedrive::upload_file(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e)),
            "onedrive.delete_file" | "onedrive_delete" => onedrive::delete_file(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e)),
            "onedrive.create_folder" | "onedrive_create_folder" => onedrive::create_folder(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e)),
            "onedrive.get_file_metadata" | "onedrive_get_file_metadata" => onedrive::get_file_metadata(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e)),
            "onedrive.download_file" | "onedrive_download_file" => onedrive::download_file(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e)),
            "onedrive.copy_file" | "onedrive_copy_file" => onedrive::copy_file(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e)),
            "onedrive.move_file" | "onedrive_move_file" => onedrive::move_file(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e)),
            "onedrive.share_file" | "onedrive_share_file" => onedrive::share_file(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e)),
            "outlook.search_emails" | "outlook_search_emails" | "search_emails" | "list_emails" | "list_recent_emails" | "read_emails" | "get_emails" | "check_emails" | "inbox" => outlook::search_emails(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e)),
            "outlook.send_email" | "outlook_send_email" | "send_email" | "send_mail" => outlook::send_email(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e)),
            "outlook.create_draft" | "outlook_create_draft" | "create_draft" => outlook::create_draft(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e)),
            "outlook.get_email_details" | "outlook_get_email_details" | "get_email_details" | "get_email" | "read_email" => {
                outlook::get_email_details(self.state.clone(), params)
                    .await
                    .map_err(|e| anyhow::anyhow!(e))
            }
            "outlook.delete_email" | "outlook_delete_email" | "delete_email" => outlook::delete_email(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e)),
            "outlook.get_thread" | "outlook_get_thread" | "get_thread" => outlook::get_thread(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e)),
            "outlook.archive_email" | "outlook_archive_email" | "archive_email" => outlook::archive_email(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e)),
            "outlook.mark_as_read" | "outlook_mark_as_read" | "mark_as_read" => outlook::mark_as_read(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e)),
            "outlook.flag_email" | "outlook_flag_email" | "flag_email" => outlook::flag_email(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e)),
            "outlook.list_categories" | "outlook_list_categories" | "list_categories" => outlook::list_categories(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e)),
            "microsoft.office.create_document" | "office_create_document" => {
                office::create_document(self.state.clone(), params)
                    .await
                    .map_err(|e| anyhow::anyhow!(e))
            }
            "microsoft.office.create_spreadsheet" | "office_create_spreadsheet" => {
                office::create_spreadsheet(self.state.clone(), params)
                    .await
                    .map_err(|e| anyhow::anyhow!(e))
            }
            "microsoft.office.create_presentation" | "office_create_presentation" => {
                office::create_presentation(self.state.clone(), params)
                    .await
                    .map_err(|e| anyhow::anyhow!(e))
            }
            "office_get_document" | "office_append_text" | "office_replace_text" | "office_insert_header" | "office_insert_table" | "office_insert_bullet_list" | "office_get_metadata" | "office_clear_body" | "office_delete_document" |
            "office_get_spreadsheet" | "office_get_spreadsheet_values" | "office_update_spreadsheet" | "office_append_spreadsheet_rows" | "office_clear_spreadsheet_values" | "office_add_spreadsheet_tab" | "office_delete_spreadsheet_tab" | "office_list_spreadsheet_tabs" | "office_format_spreadsheet_range" |
            "office_get_presentation" | "office_add_slide" | "office_delete_slide" | "office_update_slide_text" | "office_duplicate_slide" | "office_insert_slide_shape" | "office_reorder_slides" | "office_get_slide_details" | "office_format_slide_background" => {
                office::handle_office_op(self.state.clone(), normalized, params)
                    .await
                    .map_err(|e| anyhow::anyhow!(e))
            }
            "microsoft.teams.send_message" | "teams_send_message" => teams::send_message(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e)),
            "microsoft.teams.list_chats" | "teams_list_chats" => teams::list_chats(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e)),
            "microsoft.teams.get_chat_messages" | "teams_get_chat_messages" => teams::get_chat_messages(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e)),
            "microsoft.teams.reply_to_message" | "teams_reply_to_message" => teams::reply_to_message(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e)),
            "microsoft.teams.create_chat" | "teams_create_chat" => teams::create_chat(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e)),
            "microsoft.teams.delete_message" | "teams_delete_message" => teams::delete_message(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e)),
            "microsoft.teams.list_team_members" | "teams_list_team_members" => teams::list_team_members(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e)),
            "microsoft.teams.send_channel_file" | "teams_send_channel_file" => teams::send_channel_file(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e)),
            "microsoft.teams.pin_message" | "teams_pin_message" => teams::pin_message(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e)),
            "microsoft.teams.set_status" | "teams_set_status" => teams::set_status(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e)),
            "microsoft.onenote.create_page" | "onenote_create_page" => onenote::create_page(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e)),
            "microsoft.onenote.list_notebooks" | "onenote_list_notebooks" => onenote::list_notebooks(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e)),
            "microsoft.onenote.get_page" | "onenote_get_page" => onenote::get_page(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e)),
            "microsoft.onenote.search_pages" | "onenote_search_pages" => onenote::search_pages(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e)),
            "microsoft.onenote.delete_page" | "onenote_delete_page" => onenote::delete_page(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e)),
            "microsoft.onenote.list_sections" | "onenote_list_sections" => onenote::list_sections(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e)),
            "microsoft.onenote.create_section" | "onenote_create_section" => onenote::create_section(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e)),
            "microsoft.onenote.append_page_content" | "onenote_append_page_content" => onenote::append_page_content(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e)),
            "microsoft.onenote.copy_page" | "onenote_copy_page" => onenote::copy_page(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e)),
            "microsoft.onenote.move_page" | "onenote_move_page" => onenote::move_page(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e)),
            _ => Err(anyhow::anyhow!("Unknown Microsoft action: {}", action)),
        }
    }

    async fn connect(&self, app: tauri::AppHandle) -> Result<()> {
        let cancel_token = CancellationToken::new();
        {
            let mut lock = self.oauth_cancel.lock().await;
            if let Some(existing) = lock.take() {
                existing.cancel();
            }
            *lock = Some(cancel_token.clone());
        }

        auth::start_oauth_flow(self.state.clone(), app, cancel_token)
            .await
            .map_err(|e| anyhow::anyhow!(e))?;

        Ok(())
    }
}

impl MicrosoftManager {
    pub fn new() -> Self {
        Self {
            state: Arc::new(Mutex::new(MicrosoftConnectorState::new())),
            oauth_cancel: Arc::new(Mutex::new(None)),
        }
    }

    pub async fn init(&self) {
        if let Err(e) = auth::sync_saved_session(self.state.clone()).await {
            eprintln!("[Microsoft] Failed to sync saved session: {}", e);
        }
    }

    pub async fn get_status(
        &self,
    ) -> Result<(
        MicrosoftStatus,
        MicrosoftServices,
        MicrosoftServices,
        Vec<String>,
    )> {
        let state = self.state.lock().await;
        Ok((
            state.status.clone(),
            state.selected_services.clone(),
            state.granted_services.clone(),
            state.granted_scopes.clone(),
        ))
    }

    pub async fn toggle_service(&self, service: &str, enabled: bool) {
        let mut state = self.state.lock().await;
        state.set_selected_service(service, enabled);
    }

    pub async fn disconnect(&self) -> Result<()> {
        self.cancel_connect().await;
        auth::disconnect(self.state.clone())
            .await
            .map_err(|e| anyhow::anyhow!(e))
    }

    pub async fn cancel_connect(&self) {
        let mut cancel_lock = self.oauth_cancel.lock().await;
        if let Some(token) = cancel_lock.take() {
            token.cancel();
        }

        let mut state = self.state.lock().await;
        if matches!(
            state.status,
            MicrosoftStatus::Connecting | MicrosoftStatus::AwaitingBrowser { .. }
        ) {
            state.update(MicrosoftStatus::Disconnected);
        }
    }
}
