// src-tauri/src/path/cache.rs
use crate::path::trust::TrustLevel;
use camino::Utf8PathBuf;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, RwLock};

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CacheKey {
    pub input: String,
    pub workspace_id: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ResolvedPath {
    pub original_input: String,
    pub expanded_input: String,
    pub utf8_path: Utf8PathBuf,
    pub canonical_path: Option<PathBuf>,
    pub trust_level: TrustLevel,
    pub exists: bool,
    pub is_directory: bool,
    pub is_symlink: bool,
    pub is_workspace_relative: bool,
}

#[derive(Clone)]
pub struct PathCache {
    store: Arc<RwLock<HashMap<CacheKey, ResolvedPath>>>,
}

impl PathCache {
    pub fn new() -> Self {
        Self {
            store: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    pub fn get(&self, key: &CacheKey) -> Option<ResolvedPath> {
        if let Ok(guard) = self.store.read() {
            guard.get(key).cloned()
        } else {
            None
        }
    }

    pub fn insert(&self, key: CacheKey, resolved: ResolvedPath) {
        if let Ok(mut guard) = self.store.write() {
            guard.insert(key, resolved);
        }
    }

    pub fn invalidate_workspace(&self, workspace_id: &str) {
        if let Ok(mut guard) = self.store.write() {
            guard.retain(|key, _| key.workspace_id.as_deref() != Some(workspace_id));
        }
    }

    pub fn invalidate_all(&self) {
        if let Ok(mut guard) = self.store.write() {
            guard.clear();
        }
    }
}
