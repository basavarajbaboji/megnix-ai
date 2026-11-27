/// Compile-time fallback copies baked into the binary.
/// These are only used when the on-disk files cannot be found at runtime,
/// ensuring the app always starts even if the resource directory is unavailable.
const SYSTEM_PROMPT_EMBEDDED: &str = include_str!("../system_prompt.md");
const WORKER_PROMPT_EMBEDDED: &str = include_str!("../worker_prompt.md");

/// Load a prompt file by checking several well-known runtime locations first,
/// then falling back to the compile-time embedded copy.
///
/// Loading order:
///   1. `<exe_dir>/<name>`   — production install (prompt next to the binary)
///   2. `./<name>`           — CWD (dev mode with `cargo tauri dev`)
///   3. `../<name>`          — CWD one level up (common dev workspace layout)
///   4. Compiled-in constant — last-resort so the app always starts
///
/// If any on-disk copy is found it will be used, meaning you can update the
/// prompt without recompiling.  The embedded copy is only a safety net, not
/// the primary source of truth.
pub fn load_prompt(primary_name: &str, fallback: &str) -> String {
    if primary_name == "system_prompt.md" {
        try_load_from_disk(primary_name).unwrap_or_else(|| {
            tracing::warn!(
                "[PromptLoader] '{}' not found on disk — using embedded compile-time copy. \
                 Update the file and restart to pick up changes.",
                primary_name
            );
            SYSTEM_PROMPT_EMBEDDED.to_string()
        })
    } else if primary_name == "worker_prompt.md" {
        try_load_from_disk(primary_name).unwrap_or_else(|| {
            tracing::warn!(
                "[PromptLoader] '{}' not found on disk — using embedded compile-time copy.",
                primary_name
            );
            WORKER_PROMPT_EMBEDDED.to_string()
        })
    } else {
        fallback.to_string()
    }
}

/// Try to read a prompt file from several candidate runtime locations.
/// Returns `Some(content)` on first success, `None` if all locations fail.
fn try_load_from_disk(name: &str) -> Option<String> {
    let mut candidates = Vec::new();

    // 1. CARGO_MANIFEST_DIR (Dev mode primary source of truth)
    candidates.push(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(name));

    // 2. Next to running executable (production installs)
    if let Ok(exe_path) = std::env::current_exe() {
        if let Some(exe_dir) = exe_path.parent() {
            candidates.push(exe_dir.join(name));
            candidates.push(exe_dir.join("src-tauri").join(name));
        }
    }

    // 3. Current working directory & parent paths
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join(name));
        candidates.push(cwd.join("src-tauri").join(name));
        if let Some(parent) = cwd.parent() {
            candidates.push(parent.join(name));
            candidates.push(parent.join("src-tauri").join(name));
        }
    }

    // 4. App data directory
    candidates.push(crate::app_paths::app_data_dir().join(name));

    for candidate in &candidates {
        if candidate.is_file() {
            if let Ok(content) = std::fs::read_to_string(candidate) {
                tracing::info!(
                    "[PromptLoader] Successfully loaded '{}' from: {}",
                    name,
                    candidate.display()
                );
                return Some(content);
            }
        }
    }

    None
}
