// src-tauri/src/path/context.rs
use crate::workspace::Workspace;
use std::path::Path;

#[derive(Clone)]
pub struct PathContext<'a> {
    pub workspace: Option<&'a Workspace>,
    pub cwd: Option<&'a Path>,
    pub active_file: Option<&'a Path>,
}

impl<'a> PathContext<'a> {
    pub fn empty() -> Self {
        Self {
            workspace: None,
            cwd: None,
            active_file: None,
        }
    }

    pub fn with_workspace(workspace: &'a Workspace) -> Self {
        Self {
            workspace: Some(workspace),
            cwd: None,
            active_file: None,
        }
    }

    pub fn workspace_id(&self) -> Option<String> {
        self.workspace.as_ref().map(|w| w.id.clone())
    }

    pub fn project_root(&self) -> Option<&Path> {
        self.workspace
            .as_ref()
            .and_then(|w| w.project_root.as_deref())
    }
}
