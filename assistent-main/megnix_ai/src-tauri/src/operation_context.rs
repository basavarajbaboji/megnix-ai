// src-tauri/src/operation_context.rs
use crate::actions::FileScope;
use crate::workspace::Workspace;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct OperationContext {
    pub session_id: String,
    pub workspace: Workspace,
    pub active_scope: FileScope,
    pub user_trust: bool,
}
