// src-tauri/src/path/terminal.rs
use crate::path::aliases::panic_safe_home;
use crate::path::context::PathContext;
use camino::{Utf8Path, Utf8PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ExecutionIntentKind {
    Build,
    FileTargeted,
    GeneralShell,
}

pub fn resolve_terminal_cwd(
    intent: ExecutionIntentKind,
    target_path: Option<&Utf8Path>,
    context: &PathContext,
) -> Utf8PathBuf {
    match intent {
        ExecutionIntentKind::Build => {
            if let Some(ws) = context.workspace {
                if let Some(ref root) = ws.project_root {
                    if let Ok(utf8_root) = Utf8PathBuf::from_path_buf(root.clone()) {
                        return utf8_root;
                    }
                }
            }
            get_utf8_home()
        }
        ExecutionIntentKind::FileTargeted => {
            if let Some(path) = target_path {
                if path.is_file() {
                    if let Some(parent) = path.parent() {
                        return parent.to_path_buf();
                    }
                } else if path.is_dir() {
                    return path.to_path_buf();
                }
            }
            get_utf8_home()
        }
        ExecutionIntentKind::GeneralShell => get_utf8_home(),
    }
}

fn get_utf8_home() -> Utf8PathBuf {
    panic_safe_home()
        .and_then(|h| Utf8PathBuf::from_path_buf(h).ok())
        .unwrap_or_else(|| Utf8PathBuf::from("."))
}
