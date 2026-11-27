// src-tauri/src/google/mod.rs
pub mod auth;
pub mod calendar;
pub mod contacts;
pub mod docs;
pub mod drive;
pub mod errors;
pub mod gmail;
pub mod keep;
pub mod maps;
pub mod sheets;
pub mod slides;
pub mod state;
pub mod tasks;

pub mod youtube;

use crate::connectors::traits::ConnectorState;
use crate::connectors::{Connector, ConnectorMetadata, SafetyLevel, ToolDefinition};
use anyhow::Result;
use async_trait::async_trait;
use state::{GoogleConnectorState, GoogleServices, GoogleStatus, SharedGoogleState};
use std::sync::Arc;
use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;

pub struct GoogleManager {
    pub state: SharedGoogleState,
    oauth_cancel: Arc<Mutex<Option<CancellationToken>>>,
}

#[async_trait]
impl Connector for GoogleManager {
    fn id(&self) -> String {
        "google-default".to_string()
    }

    fn provider(&self) -> String {
        "google".to_string()
    }

    fn metadata(&self) -> ConnectorMetadata {
        let (account_name, state, missing_scopes) = match self.state.try_lock() {
            Ok(state) => match &state.status {
                GoogleStatus::Connected { email, .. } => {
                    let mut missing = Vec::new();
                    if !state.granted_services.gmail {
                        missing.push("email.read".to_string());
                    }
                    if !state.granted_services.calendar {
                        missing.push("calendar.read".to_string());
                    }
                    if !state.granted_services.drive {
                        missing.push("drive.read".to_string());
                    }

                    if !missing.is_empty() {
                        (email.clone(), ConnectorState::PermissionLimited, missing)
                    } else {
                        (email.clone(), ConnectorState::Connected, Vec::new())
                    }
                }
                GoogleStatus::AwaitingBrowser { .. }
                | GoogleStatus::Connecting
                | GoogleStatus::Refreshing => (
                    "Waiting...".to_string(),
                    ConnectorState::Connecting,
                    Vec::new(),
                ),
                GoogleStatus::Error { .. } => {
                    ("Auth Failed".to_string(), ConnectorState::Error, Vec::new())
                }
                GoogleStatus::Disconnected => (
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
            if matches!(state.status, GoogleStatus::Connected { .. }) {
                if state.granted_services.gmail {
                    tools_summary.push("gmail: search_emails, get_email_details, send_email, create_draft, trash_email, archive_email".to_string());
                }
                if state.granted_services.calendar {
                    tools_summary.push("calendar: list_upcoming_events, create_event, update_event, delete_calendar_event, search_events".to_string());
                }
                if state.granted_services.drive {
                    tools_summary.push("drive: search_drive_files, upload_file, download_drive_file, delete_drive_file".to_string());
                }
                if state.granted_services.youtube {
                    tools_summary.push("youtube: youtube_search, youtube_get_video_details, youtube_post_comment".to_string());
                }
                if state.granted_services.tasks {
                    tools_summary.push("tasks: list_tasks, create_task, update_task, delete_task".to_string());
                }
                if state.granted_services.sheets {
                    tools_summary.push("sheets: get_spreadsheet, get_sheet_values, update_sheet, append_sheet_rows".to_string());
                }
                if state.granted_services.docs {
                    tools_summary.push("docs: get_doc, create_doc, append_doc_text, replace_doc_text".to_string());
                }
                if state.granted_services.contacts {
                    tools_summary.push("contacts: list_contacts, search_contacts, create_contact".to_string());
                }
                if state.granted_services.keep {
                    tools_summary.push("keep: keep_list_notes, keep_create_note".to_string());
                }
            }
        }

        ConnectorMetadata {
            id: self.id(),
            provider: self.provider(),
            account_name,
            display_name: "Google Account".to_string(),
            icon: Some("google".to_string()),
            state,
            is_default: self.id() == "google-default",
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

        let mut capabilities = Vec::new();
        if state.granted_services.gmail {
            capabilities.push("core.email.read.v1".to_string());
        }
        if state.granted_services.calendar {
            capabilities.push("core.calendar.read.v1".to_string());
        }
        if state.granted_services.drive {
            capabilities.push("core.drive.read.v1".to_string());
        }
        if state.granted_services.youtube {
            capabilities.push("core.youtube.read.v1".to_string());
        }
        if state.granted_services.contacts {
            capabilities.push("core.contacts.read.v1".to_string());
        }
        if state.granted_services.tasks {
            capabilities.push("core.tasks.manage.v1".to_string());
        }
        if state.granted_services.docs {
            capabilities.push("core.docs.manage.v1".to_string());
        }
        if state.granted_services.sheets {
            capabilities.push("core.sheets.manage.v1".to_string());
        }
        if state.granted_services.slides {
            capabilities.push("core.slides.read.v1".to_string());
        }
        if state.granted_services.maps {
            capabilities.push("core.maps.read.v1".to_string());
        }

        capabilities
    }

    fn get_available_apps(&self) -> Vec<ToolDefinition> {
        let Ok(state) = self.state.try_lock() else {
            return Vec::new();
        };

        if !matches!(state.status, GoogleStatus::Connected { .. }) {
            return Vec::new();
        }

        // Zero-Overhead Architecture: Returns 0 outside tool schemas in main system prompt context.
        // All 10 app tool specifications & payload schemas are enclosed inside docs/google/*.md and loaded dynamically on demand.
        Vec::new()
    }

    /*
    #[allow(dead_code)]
    fn get_legacy_tools(&self) -> Vec<ToolDefinition> {
        let Ok(state) = self.state.try_lock() else { return Vec::new(); };
        let mut tools = Vec::new();
        if state.granted_services.gmail {
            tools.push(ToolDefinition {
                name: "google.get_email_details".to_string(),
                label: "Get Email Details".to_string(),
                description: "Get full details of a specific email message including snippet, body, and headers".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "message_id": { "type": "string", "description": "The ID of the message to retrieve" }
                    },
                    "required": ["message_id"]
                }),
                safety_level: SafetyLevel::Read,
                requires_confirmation: false,
            });
            tools.push(ToolDefinition {
                name: "google.send_email".to_string(),
                label: "Send Email".to_string(),
                description: "Send a new email, reply to a thread, reply all, or forward an email via Gmail".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "to": { "description": "Recipient email address or array of addresses" },
                        "cc": { "description": "Optional CC address or array of addresses" },
                        "bcc": { "description": "Optional BCC address or array of addresses" },
                        "subject": { "type": "string", "description": "Email subject" },
                        "body": { "type": "string", "description": "Plain text email body" },
                        "html_body": { "type": "string", "description": "Optional sanitized HTML body" },
                        "message_id": { "type": "string", "description": "Optional target message ID when replying or forwarding" },
                        "action": { "type": "string", "enum": ["send", "reply", "reply_all", "forward"], "description": "Optional send action mode (defaults to 'send' or auto-inferred)" }
                    },
                    "required": ["to", "body"]
                }),
                safety_level: SafetyLevel::Write,
                requires_confirmation: true,
            });
            tools.push(ToolDefinition {
                name: "google.create_draft".to_string(),
                label: "Create Email Draft".to_string(),
                description: "Create or stage a draft email, reply draft, or forward draft without sending it".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "to": { "description": "Recipient email address or array of addresses" },
                        "cc": { "description": "Optional CC address or array of addresses" },
                        "bcc": { "description": "Optional BCC address or array of addresses" },
                        "subject": { "type": "string", "description": "Email subject" },
                        "body": { "type": "string", "description": "Plain text email body" },
                        "html_body": { "type": "string", "description": "Optional sanitized HTML body" },
                        "thread_id": { "type": "string", "description": "Optional thread ID to reply to" },
                        "message_id": { "type": "string", "description": "Optional target message ID for draft reply/forward" }
                    },
                    "required": ["to", "body"]
                }),
                safety_level: SafetyLevel::Write,
                requires_confirmation: false,
            });
            tools.push(ToolDefinition {
                name: "google.trash_email".to_string(),
                label: "Trash Email".to_string(),
                description: "Move an email message, multiple messages, or an entire conversation thread to trash".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "message_id": { "type": "string", "description": "The ID of the single message to trash" },
                        "message_ids": { "type": "array", "items": { "type": "string" }, "description": "Optional list of message IDs to trash" },
                        "thread_id": { "type": "string", "description": "Optional thread ID to trash" },
                        "permanent": { "type": "boolean", "description": "Set true to permanently delete instead of trash" }
                    }
                }),
                safety_level: SafetyLevel::Write,
                requires_confirmation: true,
            });
            tools.push(ToolDefinition {
                name: "google.archive_email".to_string(),
                label: "Archive Email".to_string(),
                description: "Archive email message(s) by removing them from the inbox".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "message_id": { "type": "string", "description": "The ID of the message to archive" },
                        "message_ids": { "type": "array", "items": { "type": "string" }, "description": "Optional list of message IDs to archive" }
                    }
                }),
                safety_level: SafetyLevel::Write,
                requires_confirmation: false,
            });
            tools.push(ToolDefinition {
                name: "google.modify_email_labels".to_string(),
                label: "Modify Email Labels & Category".to_string(),
                description: "Add/remove labels, mark read/unread, star/unstar, or move an email to a Gmail category".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "message_id": { "type": "string", "description": "The ID of the message" },
                        "add_labels": { "type": "array", "items": { "type": "string" }, "description": "List of label IDs to add (e.g. STARRED, UNREAD, INBOX, or custom IDs)" },
                        "remove_labels": { "type": "array", "items": { "type": "string" }, "description": "List of label IDs to remove" },
                        "mark_read": { "type": "boolean", "description": "Set true to mark as read, false to mark as unread" },
                        "star": { "type": "boolean", "description": "Set true to star, false to unstar" },
                        "category": { "type": "string", "enum": ["SOCIAL", "PROMOTIONS", "UPDATES", "FORUMS"], "description": "Move email to category" }
                    },
                    "required": ["message_id"]
                }),
                safety_level: SafetyLevel::Write,
                requires_confirmation: false,
            });
            tools.push(ToolDefinition {
                name: "google.manage_email_filters".to_string(),
                label: "Manage Gmail Filters & Rules".to_string(),
                description: "List or create Gmail automation rules, filters, or forwarding configurations".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "action": { "type": "string", "enum": ["list", "create"], "description": "Action type: 'list' or 'create'" },
                        "criteria": { "type": "object", "description": "Filter criteria (e.g. from, subject, query)" },
                        "filter_action": { "type": "object", "description": "Filter action (e.g. addLabelIds, removeLabelIds, forward)" }
                    }
                }),
                safety_level: SafetyLevel::Admin,
                requires_confirmation: true,
            });
            tools.push(ToolDefinition {
                name: "google.star_email".to_string(),
                label: "Star Email".to_string(),
                description: "Star or unstar a Gmail message".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "message_id": { "type": "string", "description": "The ID of the message to star" },
                        "unstar": { "type": "boolean", "description": "Set true to unstar instead of star" }
                    },
                    "required": ["message_id"]
                }),
                safety_level: SafetyLevel::Write,
                requires_confirmation: false,
            });
            tools.push(ToolDefinition {
                name: "google.get_thread".to_string(),
                label: "Get Email Thread".to_string(),
                description: "Get full conversation thread of emails by thread ID".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "thread_id": { "type": "string", "description": "The ID of the thread" }
                    },
                    "required": ["thread_id"]
                }),
                safety_level: SafetyLevel::Read,
                requires_confirmation: false,
            });
        }
        if state.granted_services.calendar {
            tools.push(ToolDefinition {
                name: "google.list_upcoming_events".to_string(),
                label: "Upcoming Calendar Events".to_string(),
                description: "List upcoming events from the primary Google Calendar".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "max_results": { "type": "integer", "minimum": 1, "maximum": 25 }
                    }
                }),
                safety_level: SafetyLevel::Read,
                requires_confirmation: false,
            });
            tools.push(ToolDefinition {
                name: "google.create_event".to_string(),
                label: "Create Calendar Event".to_string(),
                description: "Create a new event on the primary Google Calendar".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "summary": { "type": "string", "description": "Event title" },
                        "start": { "type": "string", "description": "Start time in RFC3339 (e.g. 2024-05-01T10:00:00Z)" },
                        "end": { "type": "string", "description": "End time in RFC3339 (e.g. 2024-05-01T11:00:00Z)" },
                        "description": { "type": "string", "description": "Event description" },
                        "attendees": { "type": "array", "items": { "type": "string" }, "description": "Optional list of attendee email addresses" },
                        "recurrence": { "type": "array", "items": { "type": "string" }, "description": "Optional list of RRULE strings (e.g., ['RRULE:FREQ=WEEKLY;BYDAY=MO'])" }
                    },
                    "required": ["summary", "start", "end"]
                }),
                safety_level: SafetyLevel::Write,
                requires_confirmation: true,
            });
            tools.push(ToolDefinition {
                name: "google.update_event".to_string(),
                label: "Update Calendar Event".to_string(),
                description: "Update or reschedule an existing event on the primary Google Calendar".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "event_id": { "type": "string", "description": "The ID of the event to update" },
                        "summary": { "type": "string", "description": "New event title" },
                        "start": { "type": "string", "description": "New start time in RFC3339" },
                        "end": { "type": "string", "description": "New end time in RFC3339" },
                        "description": { "type": "string", "description": "New event description" },
                        "attendees": { "type": "array", "items": { "type": "string" }, "description": "Optional list of attendee email addresses" },
                        "recurrence": { "type": "array", "items": { "type": "string" }, "description": "Optional list of RRULE strings" }
                    },
                    "required": ["event_id"]
                }),
                safety_level: SafetyLevel::Write,
                requires_confirmation: true,
            });
            tools.push(ToolDefinition {
                name: "google.delete_calendar_event".to_string(),
                label: "Delete Calendar Event".to_string(),
                description: "Delete an event from Google Calendar".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "event_id": { "type": "string", "description": "The ID of the event to delete" },
                        "calendar_id": { "type": "string", "description": "Optional calendar ID. Defaults to 'primary'." }
                    },
                    "required": ["event_id"]
                }),
                safety_level: SafetyLevel::Write,
                requires_confirmation: true,
            });
            tools.push(ToolDefinition {
                name: "google.get_calendar_event".to_string(),
                label: "Get Calendar Event".to_string(),
                description: "Retrieve full details of a specific Google Calendar event by ID".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "event_id": { "type": "string", "description": "The ID of the event to retrieve" },
                        "calendar_id": { "type": "string", "description": "Optional calendar ID. Defaults to 'primary'." }
                    },
                    "required": ["event_id"]
                }),
                safety_level: SafetyLevel::Read,
                requires_confirmation: false,
            });
            tools.push(ToolDefinition {
                name: "google.list_calendars".to_string(),
                label: "List Calendars".to_string(),
                description: "List all calendars in the user's Google account".to_string(),
                parameters: serde_json::json!({ "type": "object", "properties": {} }),
                safety_level: SafetyLevel::Read,
                requires_confirmation: false,
            });
            tools.push(ToolDefinition {
                name: "google.search_events".to_string(),
                label: "Search Calendar Events".to_string(),
                description: "Search Google Calendar events by query text".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "query": { "type": "string", "description": "Search query string" }
                    },
                    "required": ["query"]
                }),
                safety_level: SafetyLevel::Read,
                requires_confirmation: false,
            });
            tools.push(ToolDefinition {
                name: "google.respond_to_event".to_string(),
                label: "Respond to Event (RSVP)".to_string(),
                description: "Respond (accept/decline/tentative) to a Google Calendar meeting invitation".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "event_id": { "type": "string", "description": "Event ID" },
                        "response": { "type": "string", "enum": ["accepted", "declined", "tentative"] }
                    },
                    "required": ["event_id", "response"]
                }),
                safety_level: SafetyLevel::Write,
                requires_confirmation: true,
            });
            tools.push(ToolDefinition {
                name: "google.create_calendar".to_string(),
                label: "Create Secondary Calendar".to_string(),
                description: "Create a new secondary calendar deck".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "summary": { "type": "string", "description": "Calendar title" }
                    },
                    "required": ["summary"]
                }),
                safety_level: SafetyLevel::Write,
                requires_confirmation: true,
            });
            tools.push(ToolDefinition {
                name: "google.clear_primary_calendar".to_string(),
                label: "Clear Primary Calendar".to_string(),
                description: "Clear all events from primary calendar".to_string(),
                parameters: serde_json::json!({ "type": "object" }),
                safety_level: SafetyLevel::Admin,
                requires_confirmation: true,
            });
        }
        if state.granted_services.drive {
            tools.push(ToolDefinition {
                name: "google.search_drive_files".to_string(),
                label: "Search Drive Files".to_string(),
                description: "Search Google Drive files by name".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "query": { "type": "string" },
                        "max_results": { "type": "integer", "minimum": 1, "maximum": 25 }
                    }
                }),
                safety_level: SafetyLevel::Read,
                requires_confirmation: false,
            });
            tools.push(ToolDefinition {
                name: "google.upload_file".to_string(),
                label: "Upload to Drive".to_string(),
                description: "Upload a text file to Google Drive".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "name": { "type": "string", "description": "File name" },
                        "content": { "type": "string", "description": "File content" },
                        "mime_type": { "type": "string", "description": "MIME type (default: text/plain)" }
                    },
                    "required": ["name", "content"]
                }),
                safety_level: SafetyLevel::Write,
                requires_confirmation: true,
            });
            tools.push(ToolDefinition {
                name: "google.download_drive_file".to_string(),
                label: "Download Drive File".to_string(),
                description: "Download/read content of a file from Google Drive".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "file_id": { "type": "string", "description": "The ID of the file to download" }
                    },
                    "required": ["file_id"]
                }),
                safety_level: SafetyLevel::Read,
                requires_confirmation: false,
            });
            tools.push(ToolDefinition {
                name: "google.delete_drive_file".to_string(),
                label: "Delete Drive File".to_string(),
                description: "Trash or permanently delete a file from Google Drive".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "file_id": { "type": "string", "description": "The ID of the file to trash or delete" },
                        "permanent": { "type": "boolean", "description": "Optional. Set to true to permanently delete. Defaults to false (trash)." }
                    },
                    "required": ["file_id"]
                }),
                safety_level: SafetyLevel::Write,
                requires_confirmation: true,
            });
            tools.push(ToolDefinition {
                name: "google.create_drive_folder".to_string(),
                label: "Create Drive Folder".to_string(),
                description: "Create a new folder on Google Drive".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "name": { "type": "string", "description": "Folder name" }
                    },
                    "required": ["name"]
                }),
                safety_level: SafetyLevel::Write,
                requires_confirmation: true,
            });
            tools.push(ToolDefinition {
                name: "google.share_drive_file".to_string(),
                label: "Share Drive File".to_string(),
                description: "Share a Google Drive file or folder with someone".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "file_id": { "type": "string", "description": "The ID of the file to share" },
                        "email": { "type": "string", "description": "The email address of the person to share with" },
                        "role": { "type": "string", "enum": ["reader", "commenter", "writer"], "description": "Optional. Permission role. Defaults to reader." }
                    },
                    "required": ["file_id", "email"]
                }),
                safety_level: SafetyLevel::Write,
                requires_confirmation: true,
            });
            tools.push(ToolDefinition {
                name: "google.copy_drive_file".to_string(),
                label: "Copy Drive File".to_string(),
                description: "Make a duplicate copy of a Google Drive file".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "file_id": { "type": "string", "description": "File ID to copy" },
                        "name": { "type": "string", "description": "Optional copy file name" }
                    },
                    "required": ["file_id"]
                }),
                safety_level: SafetyLevel::Write,
                requires_confirmation: true,
            });
            tools.push(ToolDefinition {
                name: "google.move_drive_file".to_string(),
                label: "Move Drive File".to_string(),
                description: "Move a file to a different folder in Google Drive".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "file_id": { "type": "string", "description": "File ID" },
                        "folder_id": { "type": "string", "description": "Target folder ID" }
                    },
                    "required": ["file_id", "folder_id"]
                }),
                safety_level: SafetyLevel::Write,
                requires_confirmation: true,
            });
            tools.push(ToolDefinition {
                name: "google.list_folder_contents".to_string(),
                label: "List Folder Contents".to_string(),
                description: "List all files inside a specific Google Drive folder".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "folder_id": { "type": "string", "description": "Folder ID" }
                    },
                    "required": ["folder_id"]
                }),
                safety_level: SafetyLevel::Read,
                requires_confirmation: false,
            });
            tools.push(ToolDefinition {
                name: "google.get_file_metadata".to_string(),
                label: "Get File Metadata".to_string(),
                description: "Fetch size, permissions, and MIME type metadata of a Drive file".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "file_id": { "type": "string", "description": "File ID" }
                    },
                    "required": ["file_id"]
                }),
                safety_level: SafetyLevel::Read,
                requires_confirmation: false,
            });
        }
        if state.granted_services.youtube {
            tools.push(ToolDefinition {
                name: "google.youtube_search".to_string(),
                label: "YouTube Search".to_string(),
                description: "Search for videos on YouTube".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "query": { "type": "string" },
                        "max_results": { "type": "integer", "minimum": 1, "maximum": 25 }
                    },
                    "required": ["query"]
                }),
                safety_level: SafetyLevel::Read,
                requires_confirmation: false,
            });
            tools.push(ToolDefinition {
                name: "google.youtube_get_channel_stats".to_string(),
                label: "YouTube Channel Stats".to_string(),
                description: "Get statistics for your own YouTube channel".to_string(),
                parameters: serde_json::json!({ "type": "object" }),
                safety_level: SafetyLevel::Read,
                requires_confirmation: false,
            });
            tools.push(ToolDefinition {
                name: "google.youtube_list_comments".to_string(),
                label: "YouTube Video Comments".to_string(),
                description: "List recent comments for a specific YouTube video".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "video_id": { "type": "string" }
                    },
                    "required": ["video_id"]
                }),
                safety_level: SafetyLevel::Read,
                requires_confirmation: false,
            });
            tools.push(ToolDefinition {
                name: "google.youtube_post_comment".to_string(),
                label: "YouTube Post Comment".to_string(),
                description: "Post a comment or reply to an existing comment on a YouTube video".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "video_id": { "type": "string", "description": "The ID of the video to comment on (required if parent_id is not provided)" },
                        "comment_text": { "type": "string", "description": "The text content of the comment" },
                        "parent_id": { "type": "string", "description": "Optional. The ID of the parent comment thread to reply to" }
                    },
                    "required": ["comment_text"]
                }),
                safety_level: SafetyLevel::Write,
                requires_confirmation: true,
            });
            tools.push(ToolDefinition {
                name: "google.youtube_rate_video".to_string(),
                label: "YouTube Rate Video".to_string(),
                description: "Like, dislike, or remove rating from a YouTube video".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "video_id": { "type": "string" },
                        "rating": { "type": "string", "enum": ["like", "dislike", "none"] }
                    },
                    "required": ["video_id", "rating"]
                }),
                safety_level: SafetyLevel::Write,
                requires_confirmation: true,
            });
            tools.push(ToolDefinition {
                name: "google.youtube_subscribe_to_channel".to_string(),
                label: "YouTube Subscribe Channel".to_string(),
                description: "Subscribe to a YouTube channel".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "channel_id": { "type": "string" }
                    },
                    "required": ["channel_id"]
                }),
                safety_level: SafetyLevel::Write,
                requires_confirmation: true,
            });
            tools.push(ToolDefinition {
                name: "google.youtube_create_playlist".to_string(),
                label: "YouTube Create Playlist".to_string(),
                description: "Create a new YouTube playlist".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "title": { "type": "string" },
                        "description": { "type": "string" },
                        "privacy_status": { "type": "string", "enum": ["public", "private", "unlisted"] }
                    },
                    "required": ["title"]
                }),
                safety_level: SafetyLevel::Write,
                requires_confirmation: true,
            });
            tools.push(ToolDefinition {
                name: "google.youtube_add_to_playlist".to_string(),
                label: "YouTube Add Playlist Item".to_string(),
                description: "Add a video to a YouTube playlist".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "playlist_id": { "type": "string" },
                        "video_id": { "type": "string" }
                    },
                    "required": ["playlist_id", "video_id"]
                }),
                safety_level: SafetyLevel::Write,
                requires_confirmation: true,
            });
            tools.push(ToolDefinition {
                name: "google.youtube_get_video_details".to_string(),
                label: "YouTube Video Details".to_string(),
                description: "Fetch view count, duration, and metadata for a YouTube video".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "video_id": { "type": "string" }
                    },
                    "required": ["video_id"]
                }),
                safety_level: SafetyLevel::Read,
                requires_confirmation: false,
            });
            tools.push(ToolDefinition {
                name: "google.youtube_delete_comment".to_string(),
                label: "YouTube Delete Comment".to_string(),
                description: "Delete a posted comment from a YouTube video".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "comment_id": { "type": "string" }
                    },
                    "required": ["comment_id"]
                }),
                safety_level: SafetyLevel::Write,
                requires_confirmation: true,
            });
        }
        if state.granted_services.keep {
            tools.push(ToolDefinition {
                name: "google.keep_list_notes".to_string(),
                label: "List Keep Notes".to_string(),
                description: "List notes from your Google Keep account (Enterprise only)"
                    .to_string(),
                parameters: serde_json::json!({ "type": "object" }),
                safety_level: SafetyLevel::Read,
                requires_confirmation: false,
            });
            tools.push(ToolDefinition {
                name: "google.keep_create_note".to_string(),
                label: "Create Keep Note".to_string(),
                description: "Create a new note in Google Keep".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "title": { "type": "string" },
                        "body": { "type": "string" }
                    },
                    "required": ["body"]
                }),
                safety_level: SafetyLevel::Write,
                requires_confirmation: false,
            });
            tools.push(ToolDefinition {
                name: "google.keep_get_note".to_string(),
                label: "Get Keep Note".to_string(),
                description: "Get full details and checklist items of a Keep note".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "note_id": { "type": "string" }
                    },
                    "required": ["note_id"]
                }),
                safety_level: SafetyLevel::Read,
                requires_confirmation: false,
            });
            tools.push(ToolDefinition {
                name: "google.keep_update_note".to_string(),
                label: "Update Keep Note".to_string(),
                description: "Edit title or text content of a Keep note".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "note_id": { "type": "string" },
                        "title": { "type": "string" },
                        "body": { "type": "string" }
                    },
                    "required": ["note_id"]
                }),
                safety_level: SafetyLevel::Write,
                requires_confirmation: false,
            });
            tools.push(ToolDefinition {
                name: "google.keep_delete_note".to_string(),
                label: "Delete Keep Note".to_string(),
                description: "Delete or trash a Keep note".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "note_id": { "type": "string" }
                    },
                    "required": ["note_id"]
                }),
                safety_level: SafetyLevel::Write,
                requires_confirmation: true,
            });
            tools.push(ToolDefinition {
                name: "google.keep_search_notes".to_string(),
                label: "Search Keep Notes".to_string(),
                description: "Search Keep notes by text query".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "query": { "type": "string" }
                    },
                    "required": ["query"]
                }),
                safety_level: SafetyLevel::Read,
                requires_confirmation: false,
            });
            tools.push(ToolDefinition {
                name: "google.keep_archive_note".to_string(),
                label: "Archive Keep Note".to_string(),
                description: "Archive a Keep note".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "note_id": { "type": "string" }
                    },
                    "required": ["note_id"]
                }),
                safety_level: SafetyLevel::Write,
                requires_confirmation: false,
            });
            tools.push(ToolDefinition {
                name: "google.keep_unarchive_note".to_string(),
                label: "Unarchive Keep Note".to_string(),
                description: "Restore an archived Keep note".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "note_id": { "type": "string" }
                    },
                    "required": ["note_id"]
                }),
                safety_level: SafetyLevel::Write,
                requires_confirmation: false,
            });
            tools.push(ToolDefinition {
                name: "google.keep_pin_note".to_string(),
                label: "Pin Keep Note".to_string(),
                description: "Pin a note to the top of Keep".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "note_id": { "type": "string" }
                    },
                    "required": ["note_id"]
                }),
                safety_level: SafetyLevel::Write,
                requires_confirmation: false,
            });
            tools.push(ToolDefinition {
                name: "google.keep_add_label".to_string(),
                label: "Add Keep Label".to_string(),
                description: "Add a label tag to a Keep note".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "note_id": { "type": "string" },
                        "label": { "type": "string" }
                    },
                    "required": ["note_id", "label"]
                }),
                safety_level: SafetyLevel::Write,
                requires_confirmation: false,
            });
        }
        if state.granted_services.contacts {
            tools.push(ToolDefinition {
                name: "google.search_contacts".to_string(),
                label: "Search Contacts".to_string(),
                description: "Search for people in your Google Contacts by name, phone number, email address, or company".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "query": { "type": "string", "description": "Name, phone number, email, or company to search for" }
                    },
                    "required": ["query"]
                }),
                safety_level: SafetyLevel::Read,
                requires_confirmation: false,
            });
            tools.push(ToolDefinition {
                name: "google.list_contacts".to_string(),
                label: "List Contacts".to_string(),
                description: "List recent connections in Google Contacts".to_string(),
                parameters: serde_json::json!({ "type": "object" }),
                safety_level: SafetyLevel::Read,
                requires_confirmation: false,
            });
            tools.push(ToolDefinition {
                name: "google.get_contact_details".to_string(),
                label: "Get Contact Details".to_string(),
                description: "Fetch full contact profile information".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "resource_name": { "type": "string", "description": "Contact resource name (e.g. people/c123)" }
                    },
                    "required": ["resource_name"]
                }),
                safety_level: SafetyLevel::Read,
                requires_confirmation: false,
            });
            tools.push(ToolDefinition {
                name: "google.create_contact".to_string(),
                label: "Create Contact".to_string(),
                description: "Add a new contact to Google Contacts with name, email, and phone".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "name": { "type": "string", "description": "Full name" },
                        "email": { "type": "string", "description": "Email address" },
                        "phone": { "type": "string", "description": "Phone number" }
                    },
                    "required": ["name", "email"]
                }),
                safety_level: SafetyLevel::Write,
                requires_confirmation: true,
            });
            tools.push(ToolDefinition {
                name: "google.update_contact".to_string(),
                label: "Update Contact".to_string(),
                description: "Edit existing Google Contact details".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "resource_name": { "type": "string", "description": "Contact resource name" },
                        "name": { "type": "string" },
                        "email": { "type": "string" },
                        "phone": { "type": "string" }
                    },
                    "required": ["resource_name"]
                }),
                safety_level: SafetyLevel::Write,
                requires_confirmation: true,
            });
            tools.push(ToolDefinition {
                name: "google.delete_contact".to_string(),
                label: "Delete Contact".to_string(),
                description: "Remove contact entry from Google Contacts".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "resource_name": { "type": "string", "description": "Contact resource name" }
                    },
                    "required": ["resource_name"]
                }),
                safety_level: SafetyLevel::Write,
                requires_confirmation: true,
            });
            tools.push(ToolDefinition {
                name: "google.group_contacts".to_string(),
                label: "Group Contact".to_string(),
                description: "Add contact to a contact group or label".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "resource_name": { "type": "string" },
                        "group_name": { "type": "string" }
                    },
                    "required": ["resource_name", "group_name"]
                }),
                safety_level: SafetyLevel::Write,
                requires_confirmation: false,
            });
            tools.push(ToolDefinition {
                name: "google.star_contact".to_string(),
                label: "Star Contact".to_string(),
                description: "Favorite/star a contact entry".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "resource_name": { "type": "string" }
                    },
                    "required": ["resource_name"]
                }),
                safety_level: SafetyLevel::Write,
                requires_confirmation: false,
            });
            tools.push(ToolDefinition {
                name: "google.unstar_contact".to_string(),
                label: "Unstar Contact".to_string(),
                description: "Unstar a contact entry".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "resource_name": { "type": "string" }
                    },
                    "required": ["resource_name"]
                }),
                safety_level: SafetyLevel::Write,
                requires_confirmation: false,
            });
            tools.push(ToolDefinition {
                name: "google.batch_get_contacts".to_string(),
                label: "Batch Get Contacts".to_string(),
                description: "Retrieve multiple contact profiles at once".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "resource_names": { "type": "array", "items": { "type": "string" } }
                    },
                    "required": ["resource_names"]
                }),
                safety_level: SafetyLevel::Read,
                requires_confirmation: false,
            });
        }

        if state.granted_services.tasks {
            tools.push(ToolDefinition {
                name: "google.list_task_lists".to_string(),
                label: "List Task Lists".to_string(),
                description: "List all your Google Task lists".to_string(),
                parameters: serde_json::json!({"type": "object", "properties": {}}),
                safety_level: SafetyLevel::Read,
                requires_confirmation: false,
            });
            tools.push(ToolDefinition {
                name: "google.list_tasks".to_string(),
                label: "List Tasks".to_string(),
                description: "List tasks from a specific Google Task list".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "list_id": { "type": "string", "description": "The ID of the task list" }
                    },
                    "required": ["list_id"]
                }),
                safety_level: SafetyLevel::Read,
                requires_confirmation: false,
            });
            tools.push(ToolDefinition {
                name: "google.create_task".to_string(),
                label: "Create Task".to_string(),
                description: "Create a new task in a specific Google Task list".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "list_id": { "type": "string", "description": "The ID of the task list" },
                        "title": { "type": "string", "description": "Task title" },
                        "notes": { "type": "string", "description": "Optional task notes" }
                    },
                    "required": ["list_id", "title"]
                }),
                safety_level: SafetyLevel::Write,
                requires_confirmation: true,
            });
            tools.push(ToolDefinition {
                name: "google.update_task".to_string(),
                label: "Update Task".to_string(),
                description: "Update title or status (completed/needsAction) of a Google Task".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "task_id": { "type": "string", "description": "The ID of the task" },
                        "list_id": { "type": "string", "description": "Optional task list ID (defaults to @default)" },
                        "title": { "type": "string", "description": "Updated title" },
                        "status": { "type": "string", "enum": ["completed", "needsAction"], "description": "Status" }
                    },
                    "required": ["task_id"]
                }),
                safety_level: SafetyLevel::Write,
                requires_confirmation: false,
            });
            tools.push(ToolDefinition {
                name: "google.delete_task".to_string(),
                label: "Delete Task".to_string(),
                description: "Delete a task from a Google Task list".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "task_id": { "type": "string", "description": "The ID of the task to delete" },
                        "list_id": { "type": "string", "description": "Optional task list ID" }
                    },
                    "required": ["task_id"]
                }),
                safety_level: SafetyLevel::Write,
                requires_confirmation: true,
            });
            tools.push(ToolDefinition {
                name: "google.get_task_details".to_string(),
                label: "Get Task Details".to_string(),
                description: "Fetch full details of a specific task".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "task_id": { "type": "string" },
                        "list_id": { "type": "string" }
                    },
                    "required": ["task_id"]
                }),
                safety_level: SafetyLevel::Read,
                requires_confirmation: false,
            });
            tools.push(ToolDefinition {
                name: "google.create_task_list".to_string(),
                label: "Create Task List".to_string(),
                description: "Create a new Task List".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "title": { "type": "string" }
                    },
                    "required": ["title"]
                }),
                safety_level: SafetyLevel::Write,
                requires_confirmation: true,
            });
            tools.push(ToolDefinition {
                name: "google.delete_task_list".to_string(),
                label: "Delete Task List".to_string(),
                description: "Delete a Task List".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "list_id": { "type": "string" }
                    },
                    "required": ["list_id"]
                }),
                safety_level: SafetyLevel::Write,
                requires_confirmation: true,
            });
            tools.push(ToolDefinition {
                name: "google.clear_completed_tasks".to_string(),
                label: "Clear Completed Tasks".to_string(),
                description: "Clear all completed tasks in a task list".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "list_id": { "type": "string" }
                    },
                    "required": ["list_id"]
                }),
                safety_level: SafetyLevel::Write,
                requires_confirmation: true,
            });
            tools.push(ToolDefinition {
                name: "google.move_task".to_string(),
                label: "Move Task".to_string(),
                description: "Move position or list of a task".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "task_id": { "type": "string" },
                        "list_id": { "type": "string" },
                        "parent": { "type": "string" },
                        "previous": { "type": "string" }
                    },
                    "required": ["task_id"]
                }),
                safety_level: SafetyLevel::Write,
                requires_confirmation: false,
            });
        }

        if state.granted_services.docs {
            tools.push(ToolDefinition {
                name: "google.create_doc".to_string(),
                label: "Create Document".to_string(),
                description: "Create a new Google Document with a title".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "title": { "type": "string", "description": "Title of the document" }
                    },
                    "required": ["title"]
                }),
                safety_level: SafetyLevel::Write,
                requires_confirmation: true,
            });
            tools.push(ToolDefinition {
                name: "google.get_doc".to_string(),
                label: "Get Document Content".to_string(),
                description: "Read full text content of a Google Document by ID".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "document_id": { "type": "string", "description": "The ID of the document" }
                    },
                    "required": ["document_id"]
                }),
                safety_level: SafetyLevel::Read,
                requires_confirmation: false,
            });
            tools.push(ToolDefinition {
                name: "google.append_doc_text".to_string(),
                label: "Append Document Text".to_string(),
                description: "Append or insert text into a Google Document".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "document_id": { "type": "string", "description": "The ID of the document" },
                        "text": { "type": "string", "description": "Text content to insert into the document" }
                    },
                    "required": ["document_id", "text"]
                }),
                safety_level: SafetyLevel::Write,
                requires_confirmation: true,
            });
            tools.push(ToolDefinition {
                name: "google.replace_doc_text".to_string(),
                label: "Replace Document Text".to_string(),
                description: "Find and replace target text across a Google Document".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "document_id": { "type": "string", "description": "The ID of the document" },
                        "target_text": { "type": "string", "description": "Text to search for" },
                        "replacement_text": { "type": "string", "description": "Replacement text" }
                    },
                    "required": ["document_id", "target_text", "replacement_text"]
                }),
                safety_level: SafetyLevel::Write,
                requires_confirmation: true,
            });
            tools.push(ToolDefinition {
                name: "google.delete_doc".to_string(),
                label: "Delete Document".to_string(),
                description: "Delete or trash a Google Document".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "document_id": { "type": "string", "description": "The ID of the document to delete" }
                    },
                    "required": ["document_id"]
                }),
                safety_level: SafetyLevel::Write,
                requires_confirmation: true,
            });
            tools.push(ToolDefinition {
                name: "google.insert_doc_header".to_string(),
                label: "Insert Document Header".to_string(),
                description: "Add a title or header text to a document".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "document_id": { "type": "string" },
                        "header_text": { "type": "string" }
                    },
                    "required": ["document_id", "header_text"]
                }),
                safety_level: SafetyLevel::Write,
                requires_confirmation: true,
            });
            tools.push(ToolDefinition {
                name: "google.get_doc_metadata".to_string(),
                label: "Get Document Metadata".to_string(),
                description: "Fetch document title, revision ID, and document elements info".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "document_id": { "type": "string" }
                    },
                    "required": ["document_id"]
                }),
                safety_level: SafetyLevel::Read,
                requires_confirmation: false,
            });
            tools.push(ToolDefinition {
                name: "google.clear_doc_body".to_string(),
                label: "Clear Document Body".to_string(),
                description: "Clear all text content from a Google Document body".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "document_id": { "type": "string" }
                    },
                    "required": ["document_id"]
                }),
                safety_level: SafetyLevel::Write,
                requires_confirmation: true,
            });
            tools.push(ToolDefinition {
                name: "google.insert_doc_bullet_list".to_string(),
                label: "Insert Bullet List".to_string(),
                description: "Insert bullet list items into a document".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "document_id": { "type": "string" },
                        "items": { "type": "array", "items": { "type": "string" } }
                    },
                    "required": ["document_id", "items"]
                }),
                safety_level: SafetyLevel::Write,
                requires_confirmation: true,
            });
            tools.push(ToolDefinition {
                name: "google.insert_doc_table".to_string(),
                label: "Insert Table".to_string(),
                description: "Insert a table with specified rows and columns into a document".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "document_id": { "type": "string" },
                        "rows": { "type": "integer" },
                        "columns": { "type": "integer" }
                    },
                    "required": ["document_id", "rows", "columns"]
                }),
                safety_level: SafetyLevel::Write,
                requires_confirmation: true,
            });
        }

        if state.granted_services.sheets {
            tools.push(ToolDefinition {
                name: "google.update_sheet".to_string(),
                label: "Update Spreadsheet".to_string(),
                description: "Update values in a Google Spreadsheet range".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "spreadsheet_id": { "type": "string", "description": "The ID of the spreadsheet" },
                        "range": { "type": "string", "description": "A1 notation range (e.g., 'Sheet1!A1:B2')" },
                        "values": { 
                            "type": "array", 
                            "description": "2D array of strings",
                            "items": { "type": "array", "items": { "type": "string" } } 
                        }
                    },
                    "required": ["spreadsheet_id", "range", "values"]
                }),
                safety_level: SafetyLevel::Write,
                requires_confirmation: true,
            });
            tools.push(ToolDefinition {
                name: "google.get_spreadsheet".to_string(),
                label: "Get Spreadsheet Metadata".to_string(),
                description: "Get metadata for a Google Spreadsheet".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "spreadsheet_id": { "type": "string", "description": "The ID of the spreadsheet" }
                    },
                    "required": ["spreadsheet_id"]
                }),
                safety_level: SafetyLevel::Read,
                requires_confirmation: false,
            });
            tools.push(ToolDefinition {
                name: "google.get_sheet_values".to_string(),
                label: "Read Spreadsheet Values".to_string(),
                description: "Read cell values from a Google Spreadsheet range".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "spreadsheet_id": { "type": "string", "description": "The ID of the spreadsheet" },
                        "range": { "type": "string", "description": "A1 notation range (e.g., 'Sheet1!A1:B10')" }
                    },
                    "required": ["spreadsheet_id", "range"]
                }),
                safety_level: SafetyLevel::Read,
                requires_confirmation: false,
            });
            tools.push(ToolDefinition {
                name: "google.create_spreadsheet".to_string(),
                label: "Create Spreadsheet".to_string(),
                description: "Create a new Google Spreadsheet workbook".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "title": { "type": "string", "description": "Title of the new spreadsheet" }
                    },
                    "required": ["title"]
                }),
                safety_level: SafetyLevel::Write,
                requires_confirmation: true,
            });
            tools.push(ToolDefinition {
                name: "google.add_sheet_tab".to_string(),
                label: "Add Sheet Tab".to_string(),
                description: "Add a new worksheet tab inside a Google Spreadsheet".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "spreadsheet_id": { "type": "string", "description": "The ID of the spreadsheet" },
                        "tab_title": { "type": "string", "description": "Title of the new tab" }
                    },
                    "required": ["spreadsheet_id", "tab_title"]
                }),
                safety_level: SafetyLevel::Write,
                requires_confirmation: true,
            });
            tools.push(ToolDefinition {
                name: "google.clear_sheet_values".to_string(),
                label: "Clear Sheet Values".to_string(),
                description: "Clear data values from a specified range in a Google Spreadsheet".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "spreadsheet_id": { "type": "string", "description": "The ID of the spreadsheet" },
                        "range": { "type": "string", "description": "A1 notation range to clear" }
                    },
                    "required": ["spreadsheet_id", "range"]
                }),
                safety_level: SafetyLevel::Write,
                requires_confirmation: true,
            });
            tools.push(ToolDefinition {
                name: "google.append_sheet_rows".to_string(),
                label: "Append Sheet Rows".to_string(),
                description: "Append rows of data to the end of a Google Spreadsheet".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "spreadsheet_id": { "type": "string", "description": "The ID of the spreadsheet" },
                        "range": { "type": "string", "description": "Target sheet range (e.g. 'Sheet1!A1')" },
                        "values": { "type": "array", "description": "2D array of row values" }
                    },
                    "required": ["spreadsheet_id", "range", "values"]
                }),
                safety_level: SafetyLevel::Write,
                requires_confirmation: true,
            });
            tools.push(ToolDefinition {
                name: "google.delete_sheet_tab".to_string(),
                label: "Delete Sheet Tab".to_string(),
                description: "Delete a worksheet tab by sheet ID".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "spreadsheet_id": { "type": "string" },
                        "sheet_id": { "type": "integer" }
                    },
                    "required": ["spreadsheet_id", "sheet_id"]
                }),
                safety_level: SafetyLevel::Write,
                requires_confirmation: true,
            });
            tools.push(ToolDefinition {
                name: "google.get_sheet_tab_names".to_string(),
                label: "Get Tab Names".to_string(),
                description: "Get list of worksheet tab names inside a Google Spreadsheet".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "spreadsheet_id": { "type": "string" }
                    },
                    "required": ["spreadsheet_id"]
                }),
                safety_level: SafetyLevel::Read,
                requires_confirmation: false,
            });
            tools.push(ToolDefinition {
                name: "google.format_sheet_range".to_string(),
                label: "Format Sheet Range".to_string(),
                description: "Apply cell formatting (bold, alignment, background color) to range".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "spreadsheet_id": { "type": "string" },
                        "range": { "type": "string" },
                        "bold": { "type": "boolean" },
                        "background_color": { "type": "string" }
                    },
                    "required": ["spreadsheet_id", "range"]
                }),
                safety_level: SafetyLevel::Write,
                requires_confirmation: true,
            });
        }

        if state.granted_services.slides {
            tools.push(ToolDefinition {
                name: "google.get_presentation".to_string(),
                label: "Get Presentation".to_string(),
                description: "Read slides and elements of a Google Slides presentation".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "presentation_id": { "type": "string" }
                    },
                    "required": ["presentation_id"]
                }),
                safety_level: SafetyLevel::Read,
                requires_confirmation: false,
            });
            tools.push(ToolDefinition {
                name: "google.create_presentation".to_string(),
                label: "Create Presentation".to_string(),
                description: "Create a new Google Slides presentation deck".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "title": { "type": "string" }
                    },
                    "required": ["title"]
                }),
                safety_level: SafetyLevel::Write,
                requires_confirmation: true,
            });
            tools.push(ToolDefinition {
                name: "google.add_slide".to_string(),
                label: "Add Slide".to_string(),
                description: "Insert a new slide into a presentation".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "presentation_id": { "type": "string" },
                        "insertion_index": { "type": "integer" }
                    },
                    "required": ["presentation_id"]
                }),
                safety_level: SafetyLevel::Write,
                requires_confirmation: true,
            });
            tools.push(ToolDefinition {
                name: "google.delete_slide".to_string(),
                label: "Delete Slide".to_string(),
                description: "Delete a slide from a presentation by slide object ID".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "presentation_id": { "type": "string" },
                        "slide_id": { "type": "string" }
                    },
                    "required": ["presentation_id", "slide_id"]
                }),
                safety_level: SafetyLevel::Write,
                requires_confirmation: true,
            });
            tools.push(ToolDefinition {
                name: "google.update_slide_text".to_string(),
                label: "Update Slide Text".to_string(),
                description: "Update title or text inside a slide text box/shape".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "presentation_id": { "type": "string" },
                        "object_id": { "type": "string" },
                        "text": { "type": "string" }
                    },
                    "required": ["presentation_id", "object_id", "text"]
                }),
                safety_level: SafetyLevel::Write,
                requires_confirmation: true,
            });
            tools.push(ToolDefinition {
                name: "google.get_slide_details".to_string(),
                label: "Get Slide Details".to_string(),
                description: "Fetch details of a specific slide".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "presentation_id": { "type": "string" },
                        "slide_id": { "type": "string" }
                    },
                    "required": ["presentation_id", "slide_id"]
                }),
                safety_level: SafetyLevel::Read,
                requires_confirmation: false,
            });
            tools.push(ToolDefinition {
                name: "google.duplicate_slide".to_string(),
                label: "Duplicate Slide".to_string(),
                description: "Duplicate an existing slide".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "presentation_id": { "type": "string" },
                        "slide_id": { "type": "string" }
                    },
                    "required": ["presentation_id", "slide_id"]
                }),
                safety_level: SafetyLevel::Write,
                requires_confirmation: true,
            });
            tools.push(ToolDefinition {
                name: "google.insert_slide_shape".to_string(),
                label: "Insert Slide Shape".to_string(),
                description: "Insert a shape or text box container into a slide".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "presentation_id": { "type": "string" },
                        "slide_id": { "type": "string" },
                        "shape_type": { "type": "string" }
                    },
                    "required": ["presentation_id", "slide_id"]
                }),
                safety_level: SafetyLevel::Write,
                requires_confirmation: true,
            });
            tools.push(ToolDefinition {
                name: "google.reorder_slides".to_string(),
                label: "Reorder Slides".to_string(),
                description: "Reorder slides in a presentation deck".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "presentation_id": { "type": "string" },
                        "slide_ids": { "type": "array", "items": { "type": "string" } }
                    },
                    "required": ["presentation_id", "slide_ids"]
                }),
                safety_level: SafetyLevel::Write,
                requires_confirmation: true,
            });
            tools.push(ToolDefinition {
                name: "google.format_slide_background".to_string(),
                label: "Format Slide Background".to_string(),
                description: "Set slide background color or image".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "presentation_id": { "type": "string" },
                        "slide_id": { "type": "string" },
                        "color": { "type": "string" }
                    },
                    "required": ["presentation_id", "slide_id"]
                }),
                safety_level: SafetyLevel::Write,
                requires_confirmation: true,
            });
        }

        /* Maps disabled for now (Paid API)
        if state.granted_services.maps {
            tools.push(ToolDefinition {
                name: "google.maps_search_place".to_string(),
                label: "Search Google Maps".to_string(),
                description: "Search for a place on Google Maps and get a viewable link".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "query": { "type": "string" }
                    },
                    "required": ["query"]
                }),
                safety_level: SafetyLevel::Read,
                requires_confirmation: false,
            });
            tools.push(ToolDefinition {
                name: "google.maps_get_directions".to_string(),
                label: "Get Maps Directions".to_string(),
                description: "Generate a Google Maps directions link between two points".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "origin": { "type": "string" },
                        "destination": { "type": "string" },
                        "travel_mode": { "type": "string", "enum": ["driving", "walking", "bicycling", "transit"] }
                    },
                    "required": ["destination"]
                }),
                safety_level: SafetyLevel::Read,
                requires_confirmation: false,
            });
        }
        */

        tools.push(ToolDefinition {
            name: "google.execute_operation".to_string(),
            label: "Execute Google Operation".to_string(),
            description: "Universal operation dispatcher for any Google API operation (Sheets, Docs, Slides, Keep, Contacts, Tasks, Drive, Calendar, YouTube, Gmail). Accepts service name, operation ID, and parameters.".to_string(),
            parameters: serde_json::json!({
                "type": "object",
                "properties": {
                    "service": { "type": "string", "description": "Google service name (e.g. 'docs', 'sheets', 'slides', 'drive', 'gmail', 'calendar', 'contacts', 'keep', 'tasks')" },
                    "operation": { "type": "string", "description": "Operation ID (e.g. 'documents.batchUpdate', 'files.copy', 'spreadsheets.create')" },
                    "params": { "type": "object", "description": "Operation parameters payload" }
                },
                "required": ["service", "operation"]
            }),
            safety_level: SafetyLevel::Write,
            requires_confirmation: false,
        });

        tools.push(ToolDefinition {
            name: "google.search_operations".to_string(),
            label: "Search Google Operations".to_string(),
            description: "Capability discovery tool: Search registered operations for a Google service by query".to_string(),
            parameters: serde_json::json!({
                "type": "object",
                "properties": {
                    "service": { "type": "string", "description": "Optional service filter (e.g. 'sheets', 'docs', 'drive')" },
                    "query": { "type": "string", "description": "Search query string (e.g. 'duplicate', 'clear', 'copy')" }
                }
            }),
            safety_level: SafetyLevel::Read,
            requires_confirmation: false,
        });

        tools
    }
    */

    async fn execute(&self, action: &str, params: serde_json::Value) -> Result<serde_json::Value> {
        let sub_action = params.get("action")
            .or_else(|| params.get("op"))
            .or_else(|| params.get("operation"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());

        let mut raw_action = action.trim().to_string();
        if let Some(ref sub) = sub_action {
            let sub_trimmed = sub.trim();
            if !sub_trimmed.is_empty() && (raw_action == "gmail" || raw_action == "calendar" || raw_action == "drive" || raw_action == "email" || raw_action == "mail" || raw_action == "google" || raw_action.is_empty()) {
                raw_action = sub_trimmed.to_string();
            }
        }

        // Normalize prefixes
        let mut clean_action = raw_action.as_str();
        for prefix in &[
            "google.", "google/", "gmail.", "gmail/", "calendar.", "calendar/",
            "drive.", "drive/", "youtube.", "youtube/", "tasks.", "tasks/",
            "docs.", "docs/", "sheets.", "sheets/", "slides.", "slides/",
            "contacts.", "contacts/", "keep.", "keep/", "maps.", "maps/"
        ] {
            clean_action = clean_action.strip_prefix(prefix).unwrap_or(clean_action);
        }

        // Fallback for generic actions:
        let clean_action = if clean_action == "gmail" || clean_action == "email" || clean_action == "mail" || clean_action == "inbox" {
            "search_emails"
        } else if clean_action == "calendar" || clean_action == "events" {
            "list_upcoming_events"
        } else if clean_action == "drive" || clean_action == "files" {
            "search_drive_files"
        } else {
            clean_action
        };

        // Scope Validation Layer
        {
            let state = self.state.lock().await;
            let has_scope = |s: &str| state.granted_scopes.iter().any(|item| item == s);

            let is_write_op = matches!(
                clean_action,
                "send_email"
                    | "send_mail"
                    | "reply_email"
                    | "reply_all_email"
                    | "forward_email"
                    | "send_draft"
                    | "create_draft"
                    | "create_reply_draft"
                    | "create_reply_all_draft"
                    | "create_forward_draft"
                    | "update_draft"
                    | "refine_draft"
                    | "schedule_email"
                    | "create_filter"
                    | "create_forwarding_address"
                    | "update_auto_forwarding"
                    | "update_signature"
                    | "create_event"
                    | "update_event"
                    | "upload_file"
                    | "modify_email_labels"
                    | "trash_email"
                    | "delete_email"
                    | "permanent_delete_email"
                    | "archive_email"
                    | "mark_email_read"
                    | "mark_email_unread"
                    | "star_email"
                    | "unstar_email"
                    | "move_email_to_category"
                    | "trash_thread"
                    | "batch_trash_emails"
                    | "batch_archive_emails"
                    | "bulk_trash_by_query"
                    | "bulk_archive_by_query"
                    | "bulk_label_by_query"
                    | "bulk_delete_by_query"
                    | "youtube_post_comment"
                    | "youtube_rate_video"
                    | "youtube_subscribe_to_channel"
                    | "youtube_create_playlist"
                    | "youtube_add_to_playlist"
                    | "delete_calendar_event"
                    | "delete_drive_file"
                    | "create_drive_folder"
                    | "share_drive_file"
            );

            if is_write_op {
                let has_full = has_scope("https://mail.google.com/");
                let has_modify = has_scope("https://www.googleapis.com/auth/gmail.modify");
                let has_compose = has_scope("https://www.googleapis.com/auth/gmail.compose");
                let has_send = has_scope("https://www.googleapis.com/auth/gmail.send");

                let allowed = match clean_action {
                    "send_email" | "send_mail" | "reply_email" | "reply_all_email" | "forward_email"
                    | "send_draft" | "schedule_email" => {
                        has_full || has_send || has_compose || has_modify
                    }
                    "create_draft"
                    | "create_reply_draft"
                    | "create_reply_all_draft"
                    | "create_forward_draft"
                    | "update_draft"
                    | "refine_draft" => has_full || has_compose || has_modify,
                    "trash_email"
                    | "delete_email"
                    | "archive_email"
                    | "modify_email_labels"
                    | "mark_email_read"
                    | "mark_email_unread"
                    | "star_email"
                    | "unstar_email"
                    | "move_email_to_category"
                    | "trash_thread"
                    | "batch_trash_emails"
                    | "batch_archive_emails"
                    | "permanent_delete_email"
                    | "bulk_trash_by_query"
                    | "bulk_archive_by_query"
                    | "bulk_label_by_query"
                    | "bulk_delete_by_query"
                    | "create_filter"
                    | "create_forwarding_address"
                    | "update_auto_forwarding"
                    | "update_signature" => has_full || has_modify,
                    "create_event" | "update_event" | "delete_calendar_event" => {
                        has_scope("https://www.googleapis.com/auth/calendar")
                    }
                    "upload_file"
                    | "delete_drive_file"
                    | "create_drive_folder"
                    | "share_drive_file" => {
                        has_scope("https://www.googleapis.com/auth/drive")
                            || has_scope("https://www.googleapis.com/auth/drive.file")
                    }
                    "youtube_post_comment"
                    | "youtube_rate_video"
                    | "youtube_subscribe_to_channel"
                    | "youtube_create_playlist"
                    | "youtube_add_to_playlist" => {
                        has_scope("https://www.googleapis.com/auth/youtube")
                            || has_scope("https://www.googleapis.com/auth/youtube.force-ssl")
                    }
                    _ => false,
                };

                if !allowed {
                    let required = match clean_action {
                        "send_email" | "create_draft" => "gmail.compose or gmail.modify",
                        "trash_email"
                        | "delete_email"
                        | "archive_email"
                        | "modify_email_labels" => "gmail.modify",
                        "youtube_post_comment"
                        | "youtube_rate_video"
                        | "youtube_subscribe_to_channel"
                        | "youtube_create_playlist"
                        | "youtube_add_to_playlist" => "youtube (write)",
                        "delete_calendar_event" => "calendar (write)",
                        "upload_file"
                        | "delete_drive_file"
                        | "create_drive_folder"
                        | "share_drive_file" => "drive (write)",
                        _ => "gmail.modify",
                    };
                    return Err(anyhow::anyhow!("Permission denied: This operation requires the '{}' scope. Please reconnect your Google account with the necessary permissions.", required));
                }
            }
        }

        match clean_action {
            "search_emails" | "list_emails" | "list_recent_emails" | "read_emails" | "get_emails"
            | "check_emails" | "search_email" | "list_messages" | "get_inbox" | "inbox" | "messages.list"
            | "messages.search" => gmail::search_emails(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "send_email" | "send_mail" | "send_message" | "messages.send" => gmail::send_email(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "create_draft" | "draft_email" | "drafts.create" => gmail::create_draft(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "get_email_details" | "get_email" | "read_email" | "get_message" | "messages.get" => gmail::get_email_details(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "modify_email_labels" => gmail::modify_email_labels(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "trash_email" | "delete_email" => gmail::trash_email(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "archive_email" => {
                let mut p = params.clone();
                p["remove_labels"] = serde_json::json!(["INBOX"]);
                gmail::modify_email_labels(self.state.clone(), p)
                    .await
                    .map_err(|e| anyhow::anyhow!(e.to_string()))
            }
            "trash_thread" => gmail::trash_thread(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "batch_trash_emails" => gmail::batch_trash_emails(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "batch_archive_emails" => {
                let mut p = params.clone();
                p["remove_labels"] = serde_json::json!(["INBOX"]);
                gmail::batch_modify_emails(self.state.clone(), p)
                    .await
                    .map_err(|e| anyhow::anyhow!(e.to_string()))
            }
            "mark_email_read" => {
                let mut p = params.clone();
                p["remove_labels"] = serde_json::json!(["UNREAD"]);
                gmail::modify_email_labels(self.state.clone(), p)
                    .await
                    .map_err(|e| anyhow::anyhow!(e.to_string()))
            }
            "mark_email_unread" => {
                let mut p = params.clone();
                p["add_labels"] = serde_json::json!(["UNREAD"]);
                gmail::modify_email_labels(self.state.clone(), p)
                    .await
                    .map_err(|e| anyhow::anyhow!(e.to_string()))
            }
            "star_email" => {
                let mut p = params.clone();
                let is_unstar = params.get("starred").and_then(|v| v.as_bool()).map(|s| !s).unwrap_or(false);
                if is_unstar {
                    p["remove_labels"] = serde_json::json!(["STARRED"]);
                } else {
                    p["add_labels"] = serde_json::json!(["STARRED"]);
                }
                gmail::modify_email_labels(self.state.clone(), p)
                    .await
                    .map_err(|e| anyhow::anyhow!(e.to_string()))
            }
            "unstar_email" => {
                let mut p = params.clone();
                p["remove_labels"] = serde_json::json!(["STARRED"]);
                gmail::modify_email_labels(self.state.clone(), p)
                    .await
                    .map_err(|e| anyhow::anyhow!(e.to_string()))
            }
            "move_email_to_category" => {
                let mut p = params.clone();
                let category = params["category"].as_str().unwrap_or("");
                let label_id = format!("CATEGORY_{}", category);
                p["add_labels"] = serde_json::json!([label_id]);
                gmail::modify_email_labels(self.state.clone(), p)
                    .await
                    .map_err(|e| anyhow::anyhow!(e.to_string()))
            }
            "reply_email" => gmail::reply_email(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "reply_all_email" => gmail::reply_all_email(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "create_reply_draft" => gmail::create_reply_draft(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "create_reply_all_draft" => gmail::create_reply_all_draft(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "forward_email" => gmail::forward_email(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "create_forward_draft" => gmail::create_forward_draft(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "list_filters" => gmail::list_filters(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "create_filter" => gmail::create_filter(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "send_draft" => gmail::send_draft(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "update_draft" => gmail::update_draft(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "refine_draft" => gmail::refine_draft(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "schedule_email" => gmail::schedule_email(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "resolve_recipients" => gmail::resolve_recipients(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "suggest_attachments" => gmail::suggest_attachments(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "permanent_delete_email" => gmail::permanent_delete_email(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "bulk_trash_by_query" => gmail::bulk_trash_by_query(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "bulk_archive_by_query" => gmail::bulk_archive_by_query(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "bulk_label_by_query" => gmail::bulk_label_by_query(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "bulk_delete_by_query" => gmail::bulk_delete_by_query(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "list_upcoming_events" | "calendar.list_upcoming_events" | "calendar.events.list" => calendar::list_upcoming_events(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "create_event" | "calendar.create_event" | "calendar.events.insert" | "events.insert" => calendar::create_event(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "update_event" | "calendar.update_event" => calendar::update_event(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "delete_calendar_event" | "calendar.delete_event" | "calendar.events.delete" => calendar::delete_event(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "get_calendar_event" | "calendar.get_event" => calendar::get_event(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "list_calendars" | "calendar.list_calendars" => calendar::list_calendars(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "search_events" | "calendar.search_events" => calendar::search_events(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "respond_to_event" | "calendar.respond_to_event" => calendar::respond_to_event(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "create_calendar" | "calendar.create_calendar" => calendar::create_calendar(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "clear_primary_calendar" | "calendar.clear_primary_calendar" => calendar::clear_primary_calendar(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),

            // Drive
            "search_drive_files" | "drive.search_files" | "drive.files.list" => drive::search_files(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "get_file_metadata" | "drive.get_file_metadata" => drive::get_file_metadata(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "upload_file" | "drive.upload_file" | "drive.files.create" => drive::upload_file(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "download_drive_file" | "drive.download_file" => drive::download_file(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "list_folder_contents" | "drive.list_folder_contents" => drive::list_folder_contents(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "delete_drive_file" | "drive.delete_file" => drive::delete_file(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "create_drive_folder" | "drive.create_folder" => drive::create_folder(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "share_drive_file" | "drive.share_file" => drive::share_file(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "copy_drive_file" | "copy_file" | "drive.copy_file" => drive::copy_file(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "move_drive_file" | "move_file" | "drive.move_file" => drive::move_file(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),

            // YouTube
            "youtube_search" => youtube::search_videos(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "youtube_get_video_details" => youtube::get_video_details(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "youtube_get_channel_stats" => youtube::get_channel_stats(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "youtube_list_comments" => youtube::list_comments(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "youtube_post_comment" => youtube::post_comment(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "youtube_delete_comment" => youtube::delete_comment(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "youtube_rate_video" => youtube::rate_video(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "youtube_subscribe_to_channel" => {
                youtube::subscribe_to_channel(self.state.clone(), params)
                    .await
                    .map_err(|e| anyhow::anyhow!(e.to_string()))
            }
            "youtube_create_playlist" => youtube::create_playlist(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "youtube_add_to_playlist" => youtube::add_to_playlist(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),

            // Keep
            "keep_list_notes" => keep::list_notes(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "keep_create_note" => keep::create_note(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),

            // Contacts (People API)
            "search_contacts" | "contacts.search_contacts" | "people.search" => contacts::search_contacts(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "list_contacts" | "contacts.list_contacts" | "people.connections.list" => contacts::list_contacts(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "get_contact_details" | "get_contact" | "contacts.get_contact_details" | "people.get" => contacts::get_contact_details(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "create_contact" | "contacts.create_contact" | "people.createContact" => contacts::create_contact(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "update_contact" | "contacts.update_contact" | "people.updateContact" => contacts::update_contact(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "delete_contact" | "contacts.delete_contact" | "people.deleteContact" => contacts::delete_contact(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),

            // Tasks
            "list_task_lists" | "tasks.list_task_lists" => tasks::list_task_lists(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "list_tasks" | "tasks.list_tasks" => tasks::list_tasks(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "get_task_details" | "tasks.get_task_details" => tasks::get_task_details(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "create_task" | "tasks.create_task" => tasks::create_task(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "update_task" | "tasks.update_task" => tasks::update_task(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "delete_task" | "tasks.delete_task" => tasks::delete_task(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "create_task_list" | "tasks.create_task_list" => tasks::create_task_list(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "delete_task_list" | "tasks.delete_task_list" => tasks::delete_task_list(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "clear_completed_tasks" | "tasks.clear_completed_tasks" => tasks::clear_completed_tasks(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),

            // Docs
            "get_doc" | "get_document" | "get_doc_metadata" | "docs.get_document" => docs::get_document(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "create_doc" | "create_document" | "docs.create_document" => docs::create_document(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "append_doc_text" | "docs.append_doc_text" => docs::append_doc_text(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "replace_doc_text" | "docs.replace_doc_text" => docs::replace_doc_text(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "insert_doc_header" | "docs.insert_doc_header" => docs::insert_doc_header(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),

            // Sheets
            "get_spreadsheet" | "get_sheet_tab_names" | "sheets.get_spreadsheet" => sheets::get_spreadsheet(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "get_sheet_values" | "sheets.get_values" => sheets::get_values(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "update_sheet" | "sheets.update_values" => sheets::update_values(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "append_sheet_rows" | "sheets.append_rows" => sheets::append_rows(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "clear_sheet_values" | "sheets.clear_values" => sheets::clear_values(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "create_spreadsheet" | "sheets.create_spreadsheet" => sheets::create_spreadsheet(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),

            // Slides
            "get_presentation" | "slides.get_presentation" => slides::get_presentation(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),

            // Universal Executor & Discovery Tools
            "execute_operation" | "raw_api_request" => {
                let service = params.get("service").and_then(|v| v.as_str()).unwrap_or("");
                let op = params.get("operation").or_else(|| params.get("op")).and_then(|v| v.as_str()).unwrap_or("");
                let op_params = params.get("params").cloned().unwrap_or(params.clone());
                crate::connectors::UniversalExecutor::execute(self.state.clone(), "google", service, op, op_params).await
            }
            "search_operations" | "list_operations" => {
                let service = params.get("service").and_then(|v| v.as_str()).unwrap_or("");
                let query = params.get("query").and_then(|v| v.as_str()).unwrap_or("");
                let ops = crate::connectors::OperationRegistry::search_operations("google", service, query);
                Ok(serde_json::to_value(ops)?)
            }

            // Maps
            "maps_search_place" => maps::search_place(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            "maps_get_directions" => maps::get_directions(self.state.clone(), params)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string())),
            
            _ => {
                // Universal Fallback: attempt to resolve clean_action via UniversalExecutor before failing
                let service = params.get("service").and_then(|v| v.as_str()).unwrap_or("");
                crate::connectors::UniversalExecutor::execute(self.state.clone(), "google", service, clean_action, params.clone()).await
                    .map_err(|_| anyhow::anyhow!("Unknown action or unsupported operation: {}", action))
            }
        }
    }

    async fn connect(&self, app: tauri::AppHandle) -> Result<()> {
        self.connect_internal(app)
            .await
            .map_err(|e| anyhow::anyhow!(e))
    }
}

impl GoogleManager {
    pub fn new() -> Self {
        Self {
            state: Arc::new(Mutex::new(GoogleConnectorState::new())),
            oauth_cancel: Arc::new(Mutex::new(None)),
        }
    }

    pub async fn connect_internal(&self, app: tauri::AppHandle) -> errors::Result<()> {
        let cancel_token = {
            let mut slot = self.oauth_cancel.lock().await;
            if slot
                .as_ref()
                .map(|token| !token.is_cancelled())
                .unwrap_or(false)
            {
                return Err(errors::GoogleError::AuthError(
                    "Google sign-in is already in progress.".into(),
                ));
            }

            let token = CancellationToken::new();
            *slot = Some(token.clone());
            token
        };

        let result = auth::start_oauth_flow(self.state.clone(), app, cancel_token).await;

        {
            let mut slot = self.oauth_cancel.lock().await;
            *slot = None;
        }

        if let Err(err) = &result {
            let mut state = self.state.lock().await;
            state.update(GoogleStatus::Error {
                message: match err {
                    errors::GoogleError::Cancelled => "Google sign-in cancelled.".into(),
                    _ => err.to_string(),
                },
            });
        }

        result
    }

    pub async fn get_status(
        &self,
    ) -> errors::Result<(GoogleStatus, GoogleServices, GoogleServices, Vec<String>)> {
        // Try to sync the session, but don't let a failure here block the status check.
        // This prevents old/invalid tokens from breaking the entire settings UI.
        if let Err(err) = auth::sync_saved_session(self.state.clone()).await {
            eprintln!(
                "[GOOGLE] Session sync failed (ignoring for status check): {}",
                err
            );
        }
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

    pub async fn disconnect(&self) -> errors::Result<()> {
        if let Some(token) = self.oauth_cancel.lock().await.take() {
            token.cancel();
        }
        auth::disconnect(self.state.clone()).await
    }

    pub async fn cancel_connect(&self) {
        if let Some(token) = self.oauth_cancel.lock().await.take() {
            token.cancel();
        }

        let mut state = self.state.lock().await;
        state.update(GoogleStatus::Error {
            message: "Google sign-in cancelled.".into(),
        });
    }
}
