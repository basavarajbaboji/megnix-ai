// src-tauri/src/safety_rules.rs
// Compatibility safety helpers.

use crate::actions::FileOp;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum SafetyDecision {
    Pass,
    Block(String),
}

/// Restored for API compatibility with executor.rs
pub fn is_on_c_drive(path: &str) -> bool {
    path.to_uppercase().starts_with("C:")
}

/// Restored for API compatibility with file_manager.rs
pub fn check_file_op(_op: &FileOp, path: &str) -> Result<(), String> {
    if is_system_path(path) {
        return Err(format!("System path is protected: {}", path));
    }
    Ok(())
}

/// Restored for general safety checks in dispatcher/pipeline
pub fn check_safety(path: &str) -> SafetyDecision {
    if is_system_path(path) {
        return SafetyDecision::Block(format!("System path is protected: {}", path));
    }
    SafetyDecision::Pass
}

pub fn is_system_path(path: &str) -> bool {
    let normalized = path.to_lowercase().replace("/", "\\");
    normalized.starts_with("c:\\windows")
        || normalized.starts_with("c:\\program files")
        || normalized.starts_with("c:\\programdata")
}
