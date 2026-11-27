// src-tauri/src/google/state.rs
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tokio::sync::Mutex;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "status", content = "data")]
pub enum GoogleStatus {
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
pub struct GoogleServices {
    pub gmail: bool,
    pub calendar: bool,
    pub drive: bool,
    pub youtube: bool,
    pub keep: bool,
    pub maps: bool,
    pub contacts: bool,
    pub tasks: bool,
    pub docs: bool,
    pub sheets: bool,
    pub slides: bool,
}

impl Default for GoogleServices {
    fn default() -> Self {
        Self {
            gmail: true,
            calendar: true,
            drive: true,
            youtube: true,
            keep: true,
            maps: false,
            contacts: true,
            tasks: true,
            docs: true,
            sheets: true,
            slides: true,
        }
    }
}

impl GoogleServices {
    pub fn any_enabled(&self) -> bool {
        self.gmail
            || self.calendar
            || self.drive
            || self.youtube
            || self.keep
            || self.maps
            || self.contacts
            || self.tasks
            || self.docs
            || self.sheets
            || self.slides
    }

    pub fn from_scopes(scopes: &[String]) -> Self {
        let has_any = |targets: &[&str]| scopes.iter().any(|item| targets.contains(&item.as_str()));

        Self {
            gmail: has_any(&[
                "https://mail.google.com/",
                "https://www.googleapis.com/auth/gmail.modify",
                "https://www.googleapis.com/auth/gmail.readonly",
                "https://www.googleapis.com/auth/gmail.compose",
                "https://www.googleapis.com/auth/gmail.send",
            ]),
            calendar: has_any(&[
                "https://www.googleapis.com/auth/calendar",
                "https://www.googleapis.com/auth/calendar.readonly",
            ]),
            drive: has_any(&[
                "https://www.googleapis.com/auth/drive",
                "https://www.googleapis.com/auth/drive.readonly",
            ]),
            youtube: has_any(&[
                "https://www.googleapis.com/auth/youtube",
                "https://www.googleapis.com/auth/youtube.readonly",
            ]),
            keep: has_any(&["https://www.googleapis.com/auth/keep"]),
            maps: has_any(&["https://www.googleapis.com/auth/cloud-platform"]),
            contacts: has_any(&[
                "https://www.googleapis.com/auth/contacts",
                "https://www.googleapis.com/auth/contacts.readonly",
            ]),
            tasks: has_any(&[
                "https://www.googleapis.com/auth/tasks",
                "https://www.googleapis.com/auth/tasks.readonly",
            ]),
            docs: has_any(&[
                "https://www.googleapis.com/auth/documents",
                "https://www.googleapis.com/auth/documents.readonly",
            ]),
            sheets: has_any(&[
                "https://www.googleapis.com/auth/spreadsheets",
                "https://www.googleapis.com/auth/spreadsheets.readonly",
            ]),
            slides: has_any(&[
                "https://www.googleapis.com/auth/presentations",
                "https://www.googleapis.com/auth/presentations.readonly",
            ]),
        }
    }

    pub fn requested_scopes(&self) -> Vec<&'static str> {
        let mut scopes = Vec::new();

        if self.gmail {
            scopes.push("https://mail.google.com/");
        }
        if self.calendar {
            scopes.push("https://www.googleapis.com/auth/calendar");
        }
        if self.drive {
            scopes.push("https://www.googleapis.com/auth/drive");
        }
        if self.youtube {
            scopes.push("https://www.googleapis.com/auth/youtube");
        }
        if self.contacts {
            scopes.push("https://www.googleapis.com/auth/contacts");
        }
        if self.tasks {
            scopes.push("https://www.googleapis.com/auth/tasks");
        }
        if self.docs {
            scopes.push("https://www.googleapis.com/auth/documents");
        }
        if self.sheets {
            scopes.push("https://www.googleapis.com/auth/spreadsheets");
        }
        if self.slides {
            scopes.push("https://www.googleapis.com/auth/presentations");
        }

        /* Maps disabled for now (Paid API)
        if self.maps {
            scopes.push("https://www.googleapis.com/auth/cloud-platform");
        }
        */

        // Keep disabled for personal accounts
        /*
        if self.keep {
            scopes.push("https://www.googleapis.com/auth/keep");
        }
        */

        scopes
    }

    pub fn missing_from(&self, granted: &Self) -> bool {
        (self.gmail && !granted.gmail)
            || (self.calendar && !granted.calendar)
            || (self.drive && !granted.drive)
            || (self.youtube && !granted.youtube)
            || (self.contacts && !granted.contacts)
            || (self.tasks && !granted.tasks)
            || (self.docs && !granted.docs)
            || (self.sheets && !granted.sheets)
            || (self.slides && !granted.slides)
    }
}

pub struct GoogleConnectorState {
    pub status: GoogleStatus,
    pub selected_services: GoogleServices,
    pub granted_services: GoogleServices,
    pub granted_scopes: Vec<String>,
}

impl GoogleConnectorState {
    pub fn new() -> Self {
        Self {
            status: GoogleStatus::Disconnected,
            selected_services: GoogleServices::default(),
            granted_services: GoogleServices {
                gmail: false,
                calendar: false,
                drive: false,
                youtube: false,
                keep: false,
                maps: false,
                contacts: false,
                tasks: false,
                docs: false,
                sheets: false,
                slides: false,
            },
            granted_scopes: Vec::new(),
        }
    }

    pub fn update(&mut self, new_status: GoogleStatus) {
        self.status = new_status;
    }

    pub fn set_selected_service(&mut self, service: &str, enabled: bool) {
        match service {
            "gmail" => self.selected_services.gmail = enabled,
            "calendar" => self.selected_services.calendar = enabled,
            "drive" => self.selected_services.drive = enabled,
            "youtube" => self.selected_services.youtube = enabled,
            "keep" => self.selected_services.keep = enabled,
            "maps" => self.selected_services.maps = enabled,
            "contacts" => self.selected_services.contacts = enabled,
            "tasks" => self.selected_services.tasks = enabled,
            "docs" => self.selected_services.docs = enabled,
            "sheets" => self.selected_services.sheets = enabled,
            "slides" => self.selected_services.slides = enabled,
            _ => {}
        }
    }

    pub fn set_granted_scopes(&mut self, scopes: Vec<String>) {
        self.granted_services = GoogleServices::from_scopes(&scopes);
        self.granted_scopes = scopes;
    }

    pub fn clear_connection(&mut self) {
        self.status = GoogleStatus::Disconnected;
        self.granted_services = GoogleServices {
            gmail: false,
            calendar: false,
            drive: false,
            youtube: false,
            keep: false,
            maps: false,
            contacts: false,
            tasks: false,
            docs: false,
            sheets: false,
            slides: false,
        };
        self.granted_scopes.clear();
    }
}

pub type SharedGoogleState = Arc<Mutex<GoogleConnectorState>>;
