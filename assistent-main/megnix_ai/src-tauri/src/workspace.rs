// src-tauri/src/workspace.rs
use once_cell::sync::Lazy;
use parking_lot::RwLock;
use std::collections::{HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub static CURRENT_WORKSPACE: Lazy<RwLock<Option<Workspace>>> = Lazy::new(|| RwLock::new(None));

pub fn set_current_workspace(ws: Workspace) {
    let mut guard = CURRENT_WORKSPACE.write();
    *guard = Some(ws);
}

pub fn get_current_workspace() -> Option<Workspace> {
    let lock = CURRENT_WORKSPACE.read();
    lock.as_ref().cloned()
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Workspace {
    pub id: String,
    pub project_root: Option<PathBuf>,
    pub scratch_root: PathBuf,
    pub git_root: Option<PathBuf>,
    pub opened_files: HashSet<PathBuf>,
}

impl Workspace {
    pub fn new(id: String, mut project_root: Option<PathBuf>, scratch_root: PathBuf) -> Self {
        if let Some(ref root) = project_root {
            if root.ends_with("src-tauri") {
                project_root = root.parent().map(|p| p.to_path_buf());
            }
        }
        let git_root = project_root.as_ref().and_then(|p| find_git_root(p));
        Self {
            id,
            project_root,
            scratch_root,
            git_root,
            opened_files: HashSet::new(),
        }
    }

    pub fn resolve_path(&self, scope: &crate::actions::FileScope) -> PathBuf {
        let global_fallback =
            || std::env::current_dir().unwrap_or_else(|_| self.scratch_root.clone());

        match scope {
            crate::actions::FileScope::Workspace => {
                if let Some(ref root) = self.project_root {
                    root.clone()
                } else {
                    global_fallback()
                }
            }
            crate::actions::FileScope::Scratch => self.scratch_root.clone(),
            crate::actions::FileScope::Documents => dirs::document_dir()
                .unwrap_or_else(|| PathBuf::from("C:\\Users\\Public\\Documents")),
            crate::actions::FileScope::Downloads => dirs::download_dir()
                .unwrap_or_else(|| PathBuf::from("C:\\Users\\Public\\Downloads")),
            crate::actions::FileScope::Home => {
                dirs::home_dir().unwrap_or_else(|| PathBuf::from("C:\\Users\\Public"))
            }
            crate::actions::FileScope::Desktop => {
                dirs::desktop_dir().unwrap_or_else(|| PathBuf::from("C:\\Users\\Public\\Desktop"))
            }
            crate::actions::FileScope::Unknown => {
                if let Some(ref root) = self.project_root {
                    root.clone()
                } else {
                    global_fallback()
                }
            }
        }
    }
}

fn find_git_root(path: &Path) -> Option<PathBuf> {
    let mut current = path;
    loop {
        if current.join(".git").exists() {
            return Some(current.to_path_buf());
        }
        match current.parent() {
            Some(parent) => current = parent,
            None => break,
        }
    }
    None
}

pub fn get_session_scratch_dir(session_id: &str) -> PathBuf {
    crate::app_paths::session_workspace_dir(session_id)
}

#[derive(Debug, Clone, Copy, Default, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
pub struct CacheStats {
    pub entries: usize,
    pub hits: u64,
    pub misses: u64,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct CachedFile {
    pub path: PathBuf,
    pub content: String,
    pub modified: SystemTime,
    pub len: u64,
    pub cache_hit: bool,
}

#[derive(Debug, Clone)]
struct FileCacheEntry {
    content: String,
    modified: SystemTime,
    len: u64,
}

/// Summary of a tool output for context snapshots (avoids exposing full ActionResult).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ToolOutputSummary {
    pub step_id: String,
    pub success: bool,
    pub message: String,
}

/// A compact snapshot of the context registry state, suitable for LLM injection
/// or diagnostic reporting.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ContextSnapshot {
    pub tool_results: Vec<ToolOutputSummary>,
    pub cached_files: Vec<String>,
    pub cache_stats: CacheStats,
    pub final_answer: Option<String>,
}

#[derive(Debug, Default, Clone)]
pub struct ContextRegistry {
    file_cache: HashMap<PathBuf, FileCacheEntry>,
    tool_outputs: HashMap<String, crate::actions::ActionResult>,
    stats: CacheStats,
    final_answer: Option<String>,
}

impl ContextRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn read_file(&mut self, path: impl AsRef<Path>) -> io::Result<CachedFile> {
        let path = path.as_ref();
        let canonical_path = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        let metadata = std::fs::metadata(&canonical_path)?;
        let modified = metadata.modified().unwrap_or(SystemTime::UNIX_EPOCH);
        let len = metadata.len();

        if let Some(entry) = self.file_cache.get(&canonical_path) {
            if entry.modified == modified && entry.len == len {
                self.stats.hits += 1;
                return Ok(CachedFile {
                    path: canonical_path,
                    content: entry.content.clone(),
                    modified,
                    len,
                    cache_hit: true,
                });
            }
        }

        let content = std::fs::read_to_string(&canonical_path)?;
        self.file_cache.insert(
            canonical_path.clone(),
            FileCacheEntry {
                content: content.clone(),
                modified,
                len,
            },
        );
        self.stats.misses += 1;

        Ok(CachedFile {
            path: canonical_path,
            content,
            modified,
            len,
            cache_hit: false,
        })
    }

    pub fn invalidate_file(&mut self, path: impl AsRef<Path>) {
        let path = path.as_ref();
        self.file_cache.remove(path);
        if let Ok(canonical_path) = std::fs::canonicalize(path) {
            self.file_cache.remove(&canonical_path);
        }
    }

    pub fn invalidate_files<I, P>(&mut self, paths: I)
    where
        I: IntoIterator<Item = P>,
        P: AsRef<Path>,
    {
        for path in paths {
            self.invalidate_file(path);
        }
    }

    pub fn clear_file_cache(&mut self) {
        self.file_cache.clear();
    }

    pub fn update_tool_output(
        &mut self,
        step_id: impl Into<String>,
        result: crate::actions::ActionResult,
    ) {
        self.tool_outputs.insert(step_id.into(), result);
    }

    pub fn tool_output(&self, step_id: &str) -> Option<&crate::actions::ActionResult> {
        self.tool_outputs.get(step_id)
    }

    pub fn has_executed(&self, step_id: &str) -> bool {
        self.tool_outputs.contains_key(step_id)
    }

    pub fn cache_stats(&self) -> CacheStats {
        CacheStats {
            entries: self.file_cache.len(),
            ..self.stats
        }
    }

    /// Build a compact context snapshot suitable for LLM injection.
    /// Returns a human-readable summary of recent tool outputs and cached files
    /// without including raw file contents (which the LLM can request individually).
    pub fn get_context(&self) -> ContextSnapshot {
        let recent_tool_results: Vec<ToolOutputSummary> = self
            .tool_outputs
            .iter()
            .map(|(id, result)| ToolOutputSummary {
                step_id: id.clone(),
                success: result.success,
                message: result.message.clone(),
            })
            .collect();

        let cached_file_paths: Vec<String> = self
            .file_cache
            .keys()
            .map(|p| p.to_string_lossy().to_string())
            .collect();

        ContextSnapshot {
            tool_results: recent_tool_results,
            cached_files: cached_file_paths,
            cache_stats: self.cache_stats(),
            final_answer: self.final_answer.clone(),
        }
    }

    /// Set the final answer, signaling that the session is done.
    pub fn set_final_answer(&mut self, answer: &str) {
        self.final_answer = Some(answer.to_string());
    }

    /// Get the final answer, if one has been set.
    pub fn final_answer(&self) -> Option<&str> {
        self.final_answer.as_deref()
    }

    /// Clear all tool outputs (useful for session reset).
    pub fn clear_tool_outputs(&mut self) {
        self.tool_outputs.clear();
    }

    /// Get the list of cached file paths (for snapshot/debug).
    pub fn file_paths(&self) -> Vec<PathBuf> {
        self.file_cache.keys().cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn context_registry_reuses_unchanged_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("note.txt");
        std::fs::write(&path, "first").unwrap();

        let mut registry = ContextRegistry::new();
        let first = registry.read_file(&path).unwrap();
        let second = registry.read_file(&path).unwrap();

        assert_eq!(first.content, "first");
        assert!(!first.cache_hit);
        assert!(second.cache_hit);
        assert_eq!(registry.cache_stats().entries, 1);
        assert_eq!(registry.cache_stats().hits, 1);
        assert_eq!(registry.cache_stats().misses, 1);
    }

    #[test]
    fn context_registry_invalidates_file_after_write() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("note.txt");
        std::fs::write(&path, "first").unwrap();

        let mut registry = ContextRegistry::new();
        registry.read_file(&path).unwrap();
        std::fs::write(&path, "second").unwrap();
        registry.invalidate_file(&path);

        let fresh = registry.read_file(&path).unwrap();
        assert_eq!(fresh.content, "second");
        assert!(!fresh.cache_hit);
        assert_eq!(registry.cache_stats().hits, 0);
        assert_eq!(registry.cache_stats().misses, 2);
    }

    #[test]
    fn context_registry_tracks_tool_outputs_by_step() {
        let mut registry = ContextRegistry::new();
        let result =
            crate::actions::ActionResult::success("step-1".to_string(), "done".to_string(), None);

        registry.update_tool_output("step-1", result);

        assert!(registry.has_executed("step-1"));
        assert_eq!(registry.tool_output("step-1").unwrap().message, "done");
    }

    #[test]
    fn test_workspace_root_stripping_and_fallback() {
        let scratch_dir = PathBuf::from("C:\\temp\\scratch");
        let tauri_path = PathBuf::from("C:\\project\\app\\src-tauri");

        let ws = Workspace::new("test-ws".to_string(), Some(tauri_path), scratch_dir.clone());

        // 1. Verify src-tauri is stripped to parent project root
        assert_eq!(ws.project_root, Some(PathBuf::from("C:\\project\\app")));

        // 2. Verify FileScope::Workspace resolves to parent project root
        let resolved = ws.resolve_path(&crate::actions::FileScope::Workspace);
        assert_eq!(resolved, PathBuf::from("C:\\project\\app"));

        // 3. Verify None project_root falls back to scratch_dir, NEVER C:\
        let ws_none = Workspace::new("test-ws-none".to_string(), None, scratch_dir.clone());
        let fallback_resolved = ws_none.resolve_path(&crate::actions::FileScope::Workspace);
        assert_eq!(fallback_resolved, scratch_dir);
        assert_ne!(fallback_resolved, PathBuf::from("C:\\"));
    }
}
