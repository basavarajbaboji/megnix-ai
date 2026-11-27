// src-tauri/src/path/trust.rs
use std::path::Path;

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
pub enum TrustLevel {
    /// Highly restricted paths (System32, Program Files, /System, /sbin)
    Restricted = 0,
    /// System configuration roots (C:\Windows, /etc, /var, /usr)
    System = 1,
    /// External drives (D:\, E:\), external repos, non-user directories
    External = 2,
    /// Active workspace / project_root
    Workspace = 3,
    /// User profile directories (C:\Users\<user>, /Users/<user>, /home/<user>)
    User = 4,
}

impl TrustLevel {
    pub fn is_read_allowed(self) -> bool {
        self >= TrustLevel::System
    }

    pub fn is_write_allowed(self) -> bool {
        self >= TrustLevel::Workspace
    }

    pub fn is_delete_allowed(self) -> bool {
        self >= TrustLevel::Workspace
    }

    pub fn requires_confirmation(self) -> bool {
        self == TrustLevel::External
    }
}

pub fn classify_path_trust(path: &Path, project_root: Option<&Path>) -> TrustLevel {
    let lower_str = path.to_string_lossy().to_lowercase().replace("/", "\\");

    // 1. Restricted System Paths
    if lower_str.contains("\\system32")
        || lower_str.contains("c:\\program files")
        || lower_str.contains("c:\\program files (x86)")
        || lower_str.starts_with("/system")
        || lower_str.starts_with("/sbin")
    {
        return TrustLevel::Restricted;
    }

    // 2. System Configuration Roots
    if lower_str.starts_with("c:\\windows")
        || lower_str.starts_with("/etc")
        || lower_str.starts_with("/var")
        || lower_str.starts_with("/usr")
    {
        return TrustLevel::System;
    }

    // 3. Active Workspace
    if let Some(root) = project_root {
        if path.starts_with(root) {
            return TrustLevel::Workspace;
        }
    }

    // 4. User Profile Directory
    if let Some(user_dirs) = directories::UserDirs::new() {
        if path.starts_with(user_dirs.home_dir()) {
            return TrustLevel::User;
        }
    }

    // 5. Default External
    TrustLevel::External
}
