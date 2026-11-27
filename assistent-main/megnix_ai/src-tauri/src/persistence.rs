use crate::backend::Message;
use anyhow::Result;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use uuid::Uuid;

#[derive(Serialize, Deserialize, Clone)]
pub struct ChatSession {
    pub id: String,
    pub title: String,
    pub created_at: DateTime<Utc>,
    pub messages: Vec<Message>,
    pub current_model: String,
}

impl Default for ChatSession {
    fn default() -> Self {
        Self {
            id: Uuid::new_v4().to_string(),
            title: "New Chat".to_string(),
            created_at: Utc::now(),
            messages: Vec::new(),
            current_model: String::new(),
        }
    }
}

#[derive(Serialize, Deserialize, Default, Clone)]
pub struct AppData {
    pub sessions: Vec<ChatSession>,
    pub active_session_id: String,
}

// Keep for backwards compatibility
#[derive(Serialize, Deserialize, Default, Clone)]
pub struct SessionState {
    pub current_model: String,
    pub messages: Vec<Message>,
}

fn get_data_path() -> PathBuf {
    PathBuf::from("../chat_data.json")
}

fn get_session_path() -> PathBuf {
    PathBuf::from("../session.json")
}

pub fn load_app_data() -> AppData {
    let path = get_data_path();
    if path.exists() {
        if let Ok(content) = fs::read_to_string(&path) {
            if let Ok(data) = serde_json::from_str(&content) {
                return data;
            }
        }
    }

    // Migrate from old session.json if exists
    let old_path = get_session_path();
    if old_path.exists() {
        if let Ok(content) = fs::read_to_string(&old_path) {
            if let Ok(old_session) = serde_json::from_str::<SessionState>(&content) {
                let mut session = ChatSession::default();
                session.messages = old_session.messages;
                session.current_model = old_session.current_model;
                session.title = generate_title(&session.messages);

                return AppData {
                    active_session_id: session.id.clone(),
                    sessions: vec![session],
                };
            }
        }
    }

    // Create new default session
    let session = ChatSession::default();
    AppData {
        active_session_id: session.id.clone(),
        sessions: vec![session],
    }
}

pub fn save_app_data(data: &AppData) -> Result<()> {
    let path = get_data_path();
    let content = serde_json::to_string_pretty(data)?;
    fs::write(path, content)?;
    Ok(())
}

pub fn generate_title(messages: &[Message]) -> String {
    if let Some(first_user_msg) = messages.iter().find(|m| m.role == "user") {
        let title: String = first_user_msg.content.chars().take(30).collect();
        if first_user_msg.content.len() > 30 {
            format!("{}...", title)
        } else {
            title
        }
    } else {
        "New Chat".to_string()
    }
}

// Legacy functions for compatibility
pub fn load_session() -> SessionState {
    let data = load_app_data();
    if let Some(session) = data
        .sessions
        .iter()
        .find(|s| s.id == data.active_session_id)
    {
        SessionState {
            current_model: session.current_model.clone(),
            messages: session.messages.clone(),
        }
    } else {
        SessionState::default()
    }
}

pub fn save_session(state: &SessionState) -> Result<()> {
    let mut data = load_app_data();
    if let Some(session) = data
        .sessions
        .iter_mut()
        .find(|s| s.id == data.active_session_id)
    {
        session.messages = state.messages.clone();
        session.current_model = state.current_model.clone();
        session.title = generate_title(&session.messages);
    }
    save_app_data(&data)
}
