// src-tauri/src/path/normalize.rs
use normpath::PathExt;
use std::path::{Path, PathBuf};

pub fn normalize_and_clean(path: &Path) -> PathBuf {
    // 1. Try disk-aware normpath normalization if file exists
    if let Ok(normalized) = path.normalize() {
        return dunce::canonicalize(normalized.as_path())
            .unwrap_or_else(|_| dunce::simplified(normalized.as_path()).to_path_buf());
    }

    // 2. Fallback to dunce simplification for non-existent paths
    dunce::simplified(path).to_path_buf()
}
