use anyhow::{anyhow, Result};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager};

pub const DEFAULT_PIPER_VOICE: &str = "en_US-amy-medium";
pub const DEFAULT_PIPER_SAMPLE_RATE: u32 = 22_050;

#[derive(Debug, Clone)]
pub struct PiperVoiceInfo {
    pub name: String,
    pub model_path: PathBuf,
    pub config_path: PathBuf,
    pub sample_rate: u32,
    pub base_dir: PathBuf,
}

pub fn normalize_voice_name(voice: &str) -> String {
    voice.trim().trim_end_matches(".onnx").to_string()
}

pub fn resolve_piper_dir(app: Option<&AppHandle>) -> PathBuf {
    let mut candidates: Vec<PathBuf> = Vec::new();

    if let Ok(env_dir) = std::env::var("PIPER_HOME") {
        candidates.push(PathBuf::from(env_dir));
    }

    if let Some(app) = app {
        if let Ok(resource_dir) = app.path().resource_dir() {
            candidates.push(resource_dir.join("piper"));
        }
    }

    if let Ok(exe_path) = std::env::current_exe() {
        if let Some(parent) = exe_path.parent() {
            candidates.push(parent.join("piper"));
            if let Some(debug_dir) = parent.parent() {
                candidates.push(debug_dir.join("piper"));
                if let Some(target_dir) = debug_dir.parent() {
                    candidates.push(target_dir.join("debug").join("piper"));
                    candidates.push(target_dir.join("release").join("piper"));
                }
            }
        }
    }

    candidates.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("piper"));
    candidates.push(PathBuf::from("src-tauri").join("piper"));
    candidates.push(PathBuf::from("piper"));
    if let Some(local_dir) = dirs_next::data_local_dir() {
        candidates.push(local_dir.join("com.megnix.ai").join("piper"));
        candidates.push(local_dir.join("DesktopAssistant").join("piper"));
    }

    let mut seen = HashSet::new();
    for candidate in candidates {
        let candidate_str = candidate.to_string_lossy().replace("\\\\?\\", "");
        if !seen.insert(candidate_str.clone()) {
            continue;
        }

        let sanitized = PathBuf::from(candidate_str);
        let has_runtime = sanitized.join("piper.exe").exists();
        let mut discovered_models = Vec::new();
        collect_voice_paths(&sanitized, &mut discovered_models, 0);
        let has_voice = !discovered_models.is_empty();

        if has_runtime || has_voice {
            return std::fs::canonicalize(&sanitized).unwrap_or(sanitized);
        }
    }

    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("piper")
}

fn collect_voice_paths(root: &Path, out: &mut Vec<PathBuf>, depth: usize) {
    if depth > 3 {
        return;
    }

    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };

    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_voice_paths(&path, out, depth + 1);
            continue;
        }
        if path.extension().and_then(|e| e.to_str()) == Some("onnx") {
            out.push(path);
        }
    }
}

fn find_voice_model(base_dir: &Path, voice_name: &str) -> Option<PathBuf> {
    let mut models = Vec::new();
    collect_voice_paths(base_dir, &mut models, 0);
    models.into_iter().find(|path| {
        path.file_stem()
            .and_then(|stem| stem.to_str())
            .map(|stem| stem == voice_name)
            .unwrap_or(false)
    })
}

pub fn list_voice_names(app: Option<&AppHandle>) -> Vec<String> {
    let dir = resolve_piper_dir(app);
    let mut names = Vec::new();

    let mut models = Vec::new();
    collect_voice_paths(&dir, &mut models, 0);
    for path in models {
        if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
            names.push(stem.to_string());
        }
    }

    names.sort();
    names.dedup();
    names
}

pub fn read_voice_sample_rate(config_path: &Path) -> u32 {
    std::fs::read_to_string(config_path)
        .ok()
        .and_then(|json| serde_json::from_str::<serde_json::Value>(&json).ok())
        .and_then(|json| {
            json.get("audio")
                .and_then(|audio| audio.get("sample_rate"))
                .and_then(|rate| rate.as_u64())
        })
        .map(|rate| rate as u32)
        .unwrap_or(DEFAULT_PIPER_SAMPLE_RATE)
}

pub fn resolve_voice(app: Option<&AppHandle>, configured_voice: &str) -> Result<PiperVoiceInfo> {
    let base_dir = resolve_piper_dir(app);
    let available = list_voice_names(app);

    if available.is_empty() {
        return Err(anyhow!("No Piper voices found in {:?}", base_dir));
    }

    let requested = normalize_voice_name(configured_voice);
    let chosen = if !requested.is_empty() && available.iter().any(|name| name == &requested) {
        requested
    } else if available.iter().any(|name| name == DEFAULT_PIPER_VOICE) {
        DEFAULT_PIPER_VOICE.to_string()
    } else {
        available[0].clone()
    };

    let model_path = find_voice_model(&base_dir, &chosen).ok_or_else(|| {
        anyhow!(
            "Piper voice '{}' was not found under {:?}",
            chosen,
            base_dir
        )
    })?;
    let config_path = model_path.with_extension("onnx.json");
    let sample_rate = read_voice_sample_rate(&config_path);

    Ok(PiperVoiceInfo {
        name: chosen,
        model_path,
        config_path,
        sample_rate,
        base_dir,
    })
}
