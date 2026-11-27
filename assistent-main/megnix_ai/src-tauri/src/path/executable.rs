// src-tauri/src/path/executable.rs
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ExecutableKind {
    NativeExe,
    BatchScript,
    PowerShellScript,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ResolvedExecutable {
    pub path: PathBuf,
    pub kind: ExecutableKind,
}

pub fn resolve_program(program_name: &str) -> Option<ResolvedExecutable> {
    let trimmed = program_name.trim();
    if trimmed.is_empty() {
        return None;
    }

    // PowerShell 7 (pwsh) fallback pipeline
    let target_name =
        if trimmed.eq_ignore_ascii_case("pwsh") || trimmed.eq_ignore_ascii_case("powershell") {
            if which::which("pwsh").is_ok() {
                "pwsh"
            } else {
                "powershell"
            }
        } else {
            trimmed
        };

    // 1. Direct which PATH lookup
    let path = if let Ok(p) = which::which(target_name) {
        dunce::simplified(&p).to_path_buf()
    } else {
        // 2. Scan fallback directories (GUI desktop app thin PATH protection)
        scan_gui_fallback_dirs(target_name)?
    };

    let lower = path.to_string_lossy().to_lowercase();
    let kind = if lower.ends_with(".cmd") || lower.ends_with(".bat") {
        ExecutableKind::BatchScript
    } else if lower.ends_with(".ps1") {
        ExecutableKind::PowerShellScript
    } else {
        ExecutableKind::NativeExe
    };

    Some(ResolvedExecutable { path, kind })
}

fn scan_gui_fallback_dirs(target: &str) -> Option<PathBuf> {
    let mut search_dirs = Vec::new();

    if let Ok(app_data) = std::env::var("APPDATA") {
        search_dirs.push(PathBuf::from(app_data).join("npm"));
    }
    if let Ok(prog_files) = std::env::var("ProgramFiles") {
        search_dirs.push(PathBuf::from(prog_files).join("nodejs"));
    }
    if let Some(user_dirs) = directories::UserDirs::new() {
        search_dirs.push(user_dirs.home_dir().join(".cargo\\bin"));
        search_dirs.push(user_dirs.home_dir().join(".local\\bin"));
    }

    for dir in search_dirs {
        for ext in &["", ".exe", ".cmd", ".bat", ".ps1"] {
            let candidate = dir.join(format!("{}{}", target, ext));
            if candidate.exists() {
                return Some(dunce::simplified(&candidate).to_path_buf());
            }
        }
    }
    None
}
