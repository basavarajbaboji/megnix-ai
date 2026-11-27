use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use tauri::{AppHandle, Manager};

/// Matches `identifier` in tauri.conf.json — used only as a fallback folder name.
pub const APP_IDENTIFIER: &str = "com.megnix.ai";

static APP_DATA_DIR: OnceLock<PathBuf> = OnceLock::new();

/// Call once during Tauri setup so all paths resolve from the running app context.
pub fn configure(app: &AppHandle) {
    if let Ok(dir) = app.path().app_data_dir() {
        let _ = std::fs::create_dir_all(&dir);
        let _ = APP_DATA_DIR.set(dir);
    }
}

/// Per-user writable application data directory (OS-resolved, never hardcoded).
pub fn app_data_dir() -> PathBuf {
    APP_DATA_DIR
        .get()
        .cloned()
        .unwrap_or_else(fallback_app_data_dir)
}

fn fallback_app_data_dir() -> PathBuf {
    dirs_next::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(APP_IDENTIFIER)
}

/// Legacy folder name used by older builds — kept for one-time migration lookups.
pub fn legacy_app_data_dir() -> PathBuf {
    dirs_next::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("DesktopAssistant")
}

pub fn user_skills_dir() -> PathBuf {
    app_data_dir().join("skills")
}

pub fn config_file_path() -> PathBuf {
    let dir = app_data_dir();
    let _ = std::fs::create_dir_all(&dir);
    dir.join("config.toml")
}

pub fn credentials_file_path() -> PathBuf {
    let dir = app_data_dir();
    let _ = std::fs::create_dir_all(&dir);
    dir.join("credentials.json")
}

/// Bundled read-only skill directories (resource bundle in production, dev tree in development).
pub fn bundled_skills_dirs(app: Option<&AppHandle>) -> Vec<PathBuf> {
    let mut dirs = Vec::new();

    if let Some(app) = app {
        if let Ok(resource_dir) = app.path().resource_dir() {
            dirs.push(resource_dir.join("skills"));
        }
    }

    if let Ok(exe_path) = std::env::current_exe() {
        if let Some(parent) = exe_path.parent() {
            dirs.push(parent.join("skills"));
        }
    }

    dirs.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("skills"));
    dirs
}

/// Bundled read-only app tool documentation directories.
pub fn bundled_docs_dirs(app: Option<&AppHandle>) -> Vec<PathBuf> {
    let mut dirs = Vec::new();

    if let Some(app) = app {
        if let Ok(resource_dir) = app.path().resource_dir() {
            dirs.push(resource_dir.join("docs"));
        }
    }

    if let Ok(exe_path) = std::env::current_exe() {
        if let Some(parent) = exe_path.parent() {
            dirs.push(parent.join("docs"));
            if let Some(gp) = parent.parent() {
                dirs.push(gp.join("docs"));
                if let Some(ggp) = gp.parent() {
                    dirs.push(ggp.join("docs"));
                }
            }
        }
    }

    if let Ok(cwd) = std::env::current_dir() {
        dirs.push(cwd.join("docs"));
        dirs.push(cwd.join("megnix_ai").join("docs"));
        if let Some(parent) = cwd.parent() {
            dirs.push(parent.join("docs"));
            dirs.push(parent.join("megnix_ai").join("docs"));
        }
    }

    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    dirs.push(manifest_dir.join("docs"));
    if let Some(parent) = manifest_dir.parent() {
        dirs.push(parent.join("docs"));
    }

    dirs
}


/// Returns true when `path` is inside `root` (prevents path traversal).
pub fn is_path_within(path: &Path, root: &Path) -> bool {
    let Ok(path) = path.canonicalize() else {
        return false;
    };
    let Ok(root) = root.canonicalize() else {
        return false;
    };
    path.starts_with(root)
}

/// Fallback workspace directory for a work session if no custom path is connected.
pub fn session_workspace_dir(session_id: &str) -> PathBuf {
    let dir = app_data_dir().join("workspaces").join(session_id);
    let _ = std::fs::create_dir_all(&dir);
    dir
}
