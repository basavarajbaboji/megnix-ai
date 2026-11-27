// src-tauri/src/security/trust_manager.rs
use crate::workspace::Workspace;
use std::path::Path;

pub struct TrustManager;

impl TrustManager {
    pub fn is_authorized(workspace: &Workspace, path: &Path) -> bool {
        // Relative paths are always anchored securely relative to the active workspace/scratch root
        if !path.is_absolute() {
            return true;
        }
        // Safe if the path lies within the active project_root or the session scratch_root
        if let Some(ref project_root) = workspace.project_root {
            if path.starts_with(project_root) {
                return true;
            }
        }
        if path.starts_with(&workspace.scratch_root) {
            return true;
        }
        false
    }
}
