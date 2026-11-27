// src-tauri/src/file_index.rs
// Fast in-memory file index with parallel search (ripgrep-style)
// Uses `ignore` crate for fast directory walking

use ignore::WalkBuilder;
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

/// Metadata for an indexed file (no content - metadata only)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IndexedFile {
    pub path: String,
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    pub modified: Option<u64>, // Unix timestamp
    pub extension: Option<String>,
}

/// In-memory file index for a workspace
#[derive(Debug, Default)]
pub struct FileIndex {
    /// Root directories being indexed
    roots: Vec<PathBuf>,
    /// All indexed files (path -> metadata)
    files: HashMap<String, IndexedFile>,
    /// Index state
    is_ready: bool,
}

impl FileIndex {
    pub fn new() -> Self {
        Self::default()
    }

    /// Index a workspace directory using parallel walking
    pub fn index_directory(
        &mut self,
        root: &Path,
        max_depth: Option<usize>,
    ) -> Result<usize, String> {
        if !root.exists() || !root.is_dir() {
            return Err(format!("Invalid directory: {}", root.display()));
        }

        let mut builder = WalkBuilder::new(root);
        builder
            .hidden(false) // Include hidden files (user can filter later)
            .git_ignore(true) // Respect .gitignore
            .git_global(true) // Respect global gitignore
            .git_exclude(true) // Respect .git/info/exclude
            .follow_links(false) // Don't follow symlinks (security)
            .parents(true) // Check parent directories for ignore files
            .threads(4); // Parallel walking with 4 threads

        if let Some(depth) = max_depth {
            builder.max_depth(Some(depth));
        }

        let mut count = 0;

        for entry in builder.build().flatten() {
            let path = entry.path();

            // Get metadata
            if let Ok(metadata) = path.metadata() {
                let modified = metadata
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
                    .map(|d| d.as_secs());

                let extension = path
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|s| s.to_lowercase());

                let indexed = IndexedFile {
                    path: path.to_string_lossy().to_string(),
                    name: path
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_default(),
                    is_dir: metadata.is_dir(),
                    size: metadata.len(),
                    modified,
                    extension,
                };

                self.files.insert(indexed.path.clone(), indexed);
                count += 1;
            }
        }

        if !self.roots.contains(&root.to_path_buf()) {
            self.roots.push(root.to_path_buf());
        }
        self.is_ready = true;

        Ok(count)
    }

    /// Fast fuzzy search by name (case-insensitive substring match)
    pub fn search(&self, query: &str, max_results: usize) -> Vec<&IndexedFile> {
        let query_lower = query.to_lowercase();

        self.files
            .values()
            .filter(|f| f.name.to_lowercase().contains(&query_lower))
            .take(max_results)
            .collect()
    }

    /// Search by extension
    pub fn search_by_extension(&self, ext: &str, max_results: usize) -> Vec<&IndexedFile> {
        let ext_lower = ext.to_lowercase().trim_start_matches('.').to_string();

        self.files
            .values()
            .filter(|f| {
                f.extension
                    .as_ref()
                    .map(|e| e == &ext_lower)
                    .unwrap_or(false)
            })
            .take(max_results)
            .collect()
    }

    /// Get all files in a directory (non-recursive)
    pub fn list_dir(&self, dir: &str) -> Vec<&IndexedFile> {
        let dir_normalized = dir.replace('\\', "/");

        self.files
            .values()
            .filter(|f| {
                let parent = Path::new(&f.path)
                    .parent()
                    .map(|p| p.to_string_lossy().replace('\\', "/"))
                    .unwrap_or_default();
                parent == dir_normalized
            })
            .collect()
    }

    /// Check if a path is indexed
    pub fn contains(&self, path: &str) -> bool {
        self.files.contains_key(path)
    }

    /// Get file metadata by path
    pub fn get(&self, path: &str) -> Option<&IndexedFile> {
        self.files.get(path)
    }

    /// Get total indexed file count
    pub fn len(&self) -> usize {
        self.files.len()
    }

    /// Check if index is empty
    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    /// Check if index is ready
    pub fn is_ready(&self) -> bool {
        self.is_ready
    }

    /// Clear the index
    pub fn clear(&mut self) {
        self.files.clear();
        self.roots.clear();
        self.is_ready = false;
    }

    /// Invalidate a specific path (called when file is modified/deleted)
    pub fn invalidate(&mut self, path: &str) {
        self.files.remove(path);
    }
}

/// Thread-safe wrapper for FileIndex
pub type SharedFileIndex = Arc<RwLock<FileIndex>>;

/// Create a new shared file index
pub fn create_shared_index() -> SharedFileIndex {
    Arc::new(RwLock::new(FileIndex::new()))
}
