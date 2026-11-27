// src-tauri/src/project_context.rs
use crate::workspace::Workspace;

pub struct ProjectContext {
    pub workspace: Workspace,
}

impl ProjectContext {
    pub fn new(workspace: Workspace) -> Self {
        Self { workspace }
    }
}
