// src-tauri/src/oauth/dispatcher.rs
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", content = "payload")]
pub enum ConnectorEvent {
    Connected {
        provider: String,
        account_id: String,
        display_name: String,
    },
    Disconnected {
        provider: String,
    },
    Refreshing {
        provider: String,
    },
    Expired {
        provider: String,
    },
    ProfileUpdated {
        provider: String,
        display_name: String,
        avatar: Option<String>,
    },
    Error {
        provider: String,
        message: String,
    },
}

pub struct EventDispatcher;

impl EventDispatcher {
    pub fn emit<R: tauri::Runtime>(app: &tauri::AppHandle<R>, event: ConnectorEvent) {
        use tauri::Emitter;
        let _ = app.emit("connector_event", &event);
        let _ = app.emit("connector_state_changed", &event);
    }
}
