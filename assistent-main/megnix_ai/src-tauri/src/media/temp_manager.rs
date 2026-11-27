// src-tauri/src/media/temp_manager.rs

use once_cell::sync::Lazy;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

static ACTIVE_TEMP_FILES: Lazy<Mutex<HashSet<PathBuf>>> = Lazy::new(|| Mutex::new(HashSet::new()));

pub struct TempManager;

impl TempManager {
    /// Get the system temp path directory reserved for Megnix media parsing
    pub fn temp_dir() -> PathBuf {
        std::env::temp_dir().join("megnix_media_temp")
    }

    /// Create the temp directory if not exists
    pub fn init() -> anyhow::Result<()> {
        let path = Self::temp_dir();
        if !path.exists() {
            fs::create_dir_all(&path)?;
        }
        Ok(())
    }

    /// Clean up all files in the temp directory. Call this on startup.
    pub fn gc_temp_files() {
        let path = Self::temp_dir();
        if path.exists() {
            tracing::info!(
                "[TempManager] GC start: clearing directory {}",
                path.display()
            );
            if let Ok(entries) = fs::read_dir(&path) {
                for entry in entries.flatten() {
                    let entry_path = entry.path();
                    if entry_path.is_file() {
                        let _ = fs::remove_file(&entry_path);
                    } else if entry_path.is_dir() {
                        let _ = fs::remove_dir_all(&entry_path);
                    }
                }
            }
        }
    }

    /// Register a path to be tracked for automatic deletion when dropped or on exit
    pub fn register(path: PathBuf) {
        if let Ok(mut lock) = ACTIVE_TEMP_FILES.lock() {
            lock.insert(path);
        }
    }

    /// Deregister and delete a path explicitly
    pub fn cleanup(path: &Path) {
        let mut path_found = false;
        if let Ok(mut lock) = ACTIVE_TEMP_FILES.lock() {
            path_found = lock.remove(path);
        }
        if path_found || path.exists() {
            if path.is_file() {
                let _ = fs::remove_file(path);
            } else if path.is_dir() {
                let _ = fs::remove_dir_all(path);
            }
        }
    }

    /// Generate a unique temp file path with given extension
    pub fn new_temp_file(extension: &str) -> anyhow::Result<PathBuf> {
        Self::init()?;
        let file_name = format!("tmp_{}.{}", uuid::Uuid::new_v4(), extension);
        let path = Self::temp_dir().join(file_name);
        Self::register(path.clone());
        Ok(path)
    }

    /// Generate a unique temp directory
    pub fn new_temp_dir() -> anyhow::Result<PathBuf> {
        Self::init()?;
        let dir_name = format!("tmp_dir_{}", uuid::Uuid::new_v4());
        let path = Self::temp_dir().join(dir_name);
        fs::create_dir_all(&path)?;
        Self::register(path.clone());
        Ok(path)
    }
}

/// Automatically delete active tracked temp files on program termination
pub fn cleanup_all_active_temps() {
    if let Ok(mut lock) = ACTIVE_TEMP_FILES.lock() {
        for path in lock.drain() {
            if path.exists() {
                if path.is_file() {
                    let _ = fs::remove_file(&path);
                } else if path.is_dir() {
                    let _ = fs::remove_dir_all(&path);
                }
            }
        }
    }
}
