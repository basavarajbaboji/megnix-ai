// src-tauri/src/oauth/profile.rs
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserProfile {
    pub account_id: String,
    pub display_name: String,
    pub email: Option<String>,
    pub avatar: Option<String>,
    pub raw_metadata: serde_json::Value,
}

pub struct ProfileService;

impl ProfileService {
    pub fn new_profile(
        account_id: &str,
        display_name: &str,
        email: Option<&str>,
        avatar: Option<&str>,
    ) -> UserProfile {
        UserProfile {
            account_id: account_id.to_string(),
            display_name: display_name.to_string(),
            email: email.map(|s| s.to_string()),
            avatar: avatar.map(|s| s.to_string()),
            raw_metadata: serde_json::Value::Null,
        }
    }
}
