// src-tauri/src/microsoft/state.rs
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tokio::sync::Mutex;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "status", content = "data")]
pub enum MicrosoftStatus {
    Disconnected,
    Connecting,
    AwaitingBrowser {
        url: String,
    },
    Connected {
        email: String,
        expiry: u64, // Unix timestamp
        last_sync: u64,
    },
    Refreshing,
    Error {
        message: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MicrosoftServices {
    pub onedrive: bool,
    pub outlook: bool,
    pub teams: bool,
    pub onenote: bool,
    pub excel: bool,
    pub word: bool,
    pub powerpoint: bool,
}

impl Default for MicrosoftServices {
    fn default() -> Self {
        Self {
            onedrive: true,
            outlook: false,
            teams: false,
            onenote: false,
            excel: false,
            word: false,
            powerpoint: false,
        }
    }
}

impl MicrosoftServices {
    pub fn any_enabled(&self) -> bool {
        self.onedrive
            || self.outlook
            || self.teams
            || self.onenote
            || self.excel
            || self.word
            || self.powerpoint
    }

    pub fn from_scopes(scopes: &[String]) -> Self {
        let has_any = |targets: &[&str]| {
            scopes
                .iter()
                .any(|item| targets.contains(&item.to_lowercase().as_str()))
        };

        Self {
            onedrive: has_any(&[
                "files.read",
                "files.readwrite",
                "files.read.all",
                "files.readwrite.all",
            ]),
            outlook: has_any(&["mail.read", "mail.readwrite", "mail.send"]),
            teams: has_any(&["channelmessage.read.all", "chatmessage.send", "chat.readwrite"]),
            onenote: has_any(&["notes.read", "notes.readwrite", "notes.create"]),
            excel: has_any(&["files.readwrite"]),
            word: has_any(&["files.readwrite"]),
            powerpoint: has_any(&["files.readwrite"]),
        }
    }

    pub fn requested_scopes(&self) -> Vec<&'static str> {
        let mut scopes = Vec::new();

        if self.onedrive {
            scopes.push("Files.ReadWrite");
        }
        if self.outlook {
            scopes.push("Mail.Read");
            scopes.push("Mail.ReadWrite");
            scopes.push("Mail.Send");
        }
        if self.teams {
            scopes.push("ChannelMessage.Read.All");
            scopes.push("ChatMessage.Send");
            scopes.push("Chat.ReadWrite");
        }
        if self.onenote {
            scopes.push("Notes.Read");
            scopes.push("Notes.ReadWrite");
            scopes.push("Notes.Create");
        }
        if self.excel || self.word || self.powerpoint {
            if !self.onedrive {
                scopes.push("Files.ReadWrite");
            }
        }

        scopes
    }

    pub fn missing_from(&self, granted: &Self) -> bool {
        (self.onedrive && !granted.onedrive)
            || (self.outlook && !granted.outlook)
            || (self.teams && !granted.teams)
            || (self.onenote && !granted.onenote)
            || (self.excel && !granted.excel)
            || (self.word && !granted.word)
            || (self.powerpoint && !granted.powerpoint)
    }
}

pub struct MicrosoftConnectorState {
    pub status: MicrosoftStatus,
    pub selected_services: MicrosoftServices,
    pub granted_services: MicrosoftServices,
    pub granted_scopes: Vec<String>,
}

impl MicrosoftConnectorState {
    pub fn new() -> Self {
        Self {
            status: MicrosoftStatus::Disconnected,
            selected_services: MicrosoftServices::default(),
            granted_services: MicrosoftServices {
                onedrive: false,
                outlook: false,
                teams: false,
                onenote: false,
                excel: false,
                word: false,
                powerpoint: false,
            },
            granted_scopes: Vec::new(),
        }
    }

    pub fn update(&mut self, new_status: MicrosoftStatus) {
        self.status = new_status;
    }

    pub fn set_selected_service(&mut self, service: &str, enabled: bool) {
        match service {
            "onedrive" => self.selected_services.onedrive = enabled,
            "outlook" => self.selected_services.outlook = enabled,
            "teams" => self.selected_services.teams = enabled,
            "onenote" => self.selected_services.onenote = enabled,
            "excel" => self.selected_services.excel = enabled,
            "word" => self.selected_services.word = enabled,
            "powerpoint" => self.selected_services.powerpoint = enabled,
            _ => {}
        }
    }

    pub fn set_granted_scopes(&mut self, scopes: Vec<String>) {
        self.granted_services = MicrosoftServices::from_scopes(&scopes);
        self.granted_scopes = scopes;
    }

    pub fn clear_connection(&mut self) {
        self.status = MicrosoftStatus::Disconnected;
        self.granted_services = MicrosoftServices {
            onedrive: false,
            outlook: false,
            teams: false,
            onenote: false,
            excel: false,
            word: false,
            powerpoint: false,
        };
        self.granted_scopes.clear();
    }
}

pub type SharedMicrosoftState = Arc<Mutex<MicrosoftConnectorState>>;
