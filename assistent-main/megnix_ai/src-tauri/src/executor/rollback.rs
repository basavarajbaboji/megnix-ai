use super::expand_env;
use crate::actions::ActionResult;
// src-tauri/src/rollback.rs
// Rollback Engine — Checkpoint & Undo for Destructive Operations
//
// ARCHITECTURE:
// - Before destructive ops, snapshot the affected state
// - After execution, commit the checkpoint
// - On failure or user request, rollback from checkpoint
// - Auto-expire checkpoints after 1hr, max 50MB cache
//
// SUPPORTED OPERATIONS:
// - FileDelete: copy file to undo cache before deletion
// - FileMove: record source/dest for reverse
// - FileWrite: snapshot original content before overwrite
// - ProcessSpawn: record PID for kill-on-rollback

use crate::actions::{Action, FileOp, ProcessOpType};
use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};

// ============================================================================
// CHECKPOINT TYPES
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum CheckpointKind {
    /// File was about to be deleted — snapshot stored in undo cache
    FileDelete {
        original_path: String,
        cache_path: String, // where we stored the backup
    },
    /// File was about to be overwritten — original content saved
    FileOverwrite {
        path: String,
        cache_path: String, // where we stored the original
    },
    /// File was moved from source to destination
    FileMove { source: String, destination: String },
    /// Folder was about to be deleted — snapshot stored in undo cache
    FolderDelete {
        original_path: String,
        cache_path: String,
    },
    /// Process was spawned — PID recorded for kill
    ProcessSpawn { pid: u32, command: String },
}

#[derive(Debug, Clone)]
pub struct Checkpoint {
    pub id: String,
    pub kind: CheckpointKind,
    pub created_at: Instant,
    pub committed: bool,
    pub rolled_back: bool,
}

// ============================================================================
// ROLLBACK ENGINE
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum TransactionStatus {
    Active,
    Committed,
    RolledBack,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Transaction {
    pub id: String,
    pub plan_id: String,
    pub checkpoints: Vec<String>, // checkpoint IDs
    pub status: TransactionStatus,
    pub created_at: u64,
}

struct RollbackEngine {
    checkpoints: VecDeque<Checkpoint>,
    transactions: VecDeque<Transaction>,
    cache_dir: PathBuf,
    max_cache_bytes: u64,
    max_age: Duration,
    current_cache_bytes: u64,
}

impl RollbackEngine {
    fn new() -> Self {
        let cache_dir = Self::resolve_cache_dir();
        let _ = std::fs::create_dir_all(&cache_dir);

        Self {
            checkpoints: VecDeque::new(),
            transactions: VecDeque::new(),
            cache_dir,
            max_cache_bytes: 50 * 1024 * 1024,  // 50 MB
            max_age: Duration::from_secs(3600), // 1 hour
            current_cache_bytes: 0,
        }
    }

    fn resolve_cache_dir() -> PathBuf {
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            PathBuf::from(local).join("megnix").join("undo_cache")
        } else {
            PathBuf::from(".").join(".undo_cache")
        }
    }

    /// Garbage collect expired or over-budget checkpoints
    fn gc(&mut self) {
        let now = Instant::now();
        while let Some(front) = self.checkpoints.front() {
            if now.duration_since(front.created_at) > self.max_age
                || self.current_cache_bytes > self.max_cache_bytes
            {
                if let Some(removed) = self.checkpoints.pop_front() {
                    // Clean up cache file
                    match &removed.kind {
                        CheckpointKind::FileDelete { cache_path, .. }
                        | CheckpointKind::FileOverwrite { cache_path, .. }
                        | CheckpointKind::FolderDelete { cache_path, .. } => {
                            if let Ok(meta) = std::fs::metadata(cache_path) {
                                self.current_cache_bytes =
                                    self.current_cache_bytes.saturating_sub(meta.len());
                            }
                            let _ = std::fs::remove_file(cache_path);
                            let _ = std::fs::remove_dir_all(cache_path); // for folder snapshots
                        }
                        _ => {}
                    }
                    eprintln!("[ROLLBACK] GC: expired checkpoint {}", removed.id);
                }
            } else {
                break;
            }
        }
    }

    /// Create a unique cache path for a snapshot
    fn cache_path_for(&self, original: &str) -> PathBuf {
        let ts = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis();
        let safe_name = Path::new(original)
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "unknown".to_string());
        self.cache_dir.join(format!("{}_{}", ts, safe_name))
    }

    /// Prepare a checkpoint for a destructive action.
    /// Returns Ok(checkpoint_id) or Err if snapshotting fails.
    fn prepare(&mut self, action: &Action) -> Result<Option<String>, String> {
        self.gc();

        let checkpoint = match action {
            Action::FileSystemOp {
                op,
                path,
                target_path,
                ..
            } => match op {
                FileOp::Delete => {
                    let src = Path::new(path);
                    if !src.exists() {
                        return Ok(None);
                    }
                    let cache_path = self.cache_path_for(path);
                    std::fs::copy(src, &cache_path)
                        .map_err(|e| format!("Rollback snapshot failed: {}", e))?;
                    if let Ok(meta) = std::fs::metadata(&cache_path) {
                        self.current_cache_bytes += meta.len();
                    }
                    Some(CheckpointKind::FileDelete {
                        original_path: path.clone(),
                        cache_path: cache_path.to_string_lossy().to_string(),
                    })
                }
                FileOp::Write | FileOp::Append | FileOp::Replace => {
                    let src = Path::new(path);
                    if !src.exists() {
                        return Ok(None);
                    }
                    let cache_path = self.cache_path_for(path);
                    std::fs::copy(src, &cache_path)
                        .map_err(|e| format!("Rollback snapshot failed: {}", e))?;
                    if let Ok(meta) = std::fs::metadata(&cache_path) {
                        self.current_cache_bytes += meta.len();
                    }
                    Some(CheckpointKind::FileOverwrite {
                        path: path.clone(),
                        cache_path: cache_path.to_string_lossy().to_string(),
                    })
                }
                FileOp::Move | FileOp::Rename => {
                    if let Some(dest) = target_path {
                        Some(CheckpointKind::FileMove {
                            source: path.clone(),
                            destination: dest.clone(),
                        })
                    } else {
                        None
                    }
                }
                _ => None,
            },
            Action::ProcessOp { op, pid, .. } => {
                if let (ProcessOpType::Launch, Some(p)) = (op, pid) {
                    Some(CheckpointKind::ProcessSpawn {
                        pid: *p,
                        command: "Launched via ProcessOp".into(),
                    })
                } else {
                    None
                }
            }
            _ => None,
        };

        if let Some(kind) = checkpoint {
            let id = uuid::Uuid::new_v4().to_string();
            let cp = Checkpoint {
                id: id.clone(),
                kind,
                created_at: Instant::now(),
                committed: false,
                rolled_back: false,
            };
            self.checkpoints.push_back(cp);
            eprintln!("[ROLLBACK] Checkpoint created: {}", id);

            if let Some(active_tx) = self
                .transactions
                .iter_mut()
                .find(|t| t.status == TransactionStatus::Active)
            {
                active_tx.checkpoints.push(id.clone());
                eprintln!(
                    "[ROLLBACK] Associated checkpoint {} with transaction {}",
                    id, active_tx.id
                );
            }

            Ok(Some(id))
        } else {
            Ok(None)
        }
    }

    /// Mark a checkpoint as committed (execution succeeded)
    fn commit(&mut self, checkpoint_id: &str) {
        if let Some(cp) = self.checkpoints.iter_mut().find(|c| c.id == checkpoint_id) {
            cp.committed = true;
            eprintln!("[ROLLBACK] Checkpoint committed: {}", checkpoint_id);
        }
    }

    fn undo_checkpoint_by_id(&mut self, cp_id: &str) -> Result<String, String> {
        let cp = self
            .checkpoints
            .iter_mut()
            .find(|c| c.id == cp_id && !c.rolled_back)
            .ok_or_else(|| format!("Checkpoint {} not found or already rolled back", cp_id))?;

        cp.rolled_back = true;
        let description = match &cp.kind {
            CheckpointKind::FileDelete {
                original_path,
                cache_path,
            } => {
                std::fs::copy(cache_path, original_path)
                    .map_err(|e| format!("Undo restore failed: {}", e))?;
                let _ = std::fs::remove_file(cache_path);
                format!("Restored deleted file: {}", original_path)
            }
            CheckpointKind::FileOverwrite { path, cache_path } => {
                std::fs::copy(cache_path, path)
                    .map_err(|e| format!("Undo restore failed: {}", e))?;
                let _ = std::fs::remove_file(cache_path);
                format!("Restored original content: {}", path)
            }
            CheckpointKind::FileMove {
                source,
                destination,
            } => {
                std::fs::rename(destination, source)
                    .map_err(|e| format!("Undo move failed: {}", e))?;
                format!("Moved back: {} → {}", destination, source)
            }
            CheckpointKind::FolderDelete {
                original_path,
                cache_path,
            } => {
                let src = Path::new(cache_path);
                let dst = Path::new(original_path);
                let _ = std::fs::create_dir_all(dst);
                copy_dir_recursive(src, dst)
                    .map_err(|e| format!("Undo folder restore failed: {}", e))?;
                let _ = std::fs::remove_dir_all(cache_path);
                format!("Restored deleted folder: {}", original_path)
            }
            CheckpointKind::ProcessSpawn { pid, command } => {
                // Best-effort kill
                let _ = std::process::Command::new("taskkill")
                    .args(["/PID", &pid.to_string(), "/F"])
                    .output();
                format!("Killed spawned process PID {} ({})", pid, command)
            }
        };

        eprintln!(
            "[ROLLBACK] Undo complete for checkpoint {}: {}",
            cp_id, description
        );
        Ok(description)
    }

    /// Rollback: undo the most recent committed checkpoint
    fn undo_last(&mut self) -> Result<String, String> {
        let cp_id = self
            .checkpoints
            .iter()
            .rev()
            .find(|c| c.committed && !c.rolled_back)
            .map(|c| c.id.clone())
            .ok_or("No checkpoint available to undo")?;

        self.undo_checkpoint_by_id(&cp_id)
    }

    fn begin_transaction(&mut self, plan_id: &str) -> String {
        let tx_id = uuid::Uuid::new_v4().to_string();
        let tx = Transaction {
            id: tx_id.clone(),
            plan_id: plan_id.to_string(),
            checkpoints: Vec::new(),
            status: TransactionStatus::Active,
            created_at: SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs(),
        };
        self.transactions.push_back(tx);
        eprintln!("[ROLLBACK] Transaction begun: {}", tx_id);
        tx_id
    }

    fn associate_checkpoint(&mut self, tx_id: &str, cp_id: &str) {
        if let Some(tx) = self.transactions.iter_mut().find(|t| t.id == tx_id) {
            tx.checkpoints.push(cp_id.to_string());
            eprintln!(
                "[ROLLBACK] Associated checkpoint {} with transaction {}",
                cp_id, tx_id
            );
        }
    }

    fn commit_transaction(&mut self, tx_id: &str) {
        if let Some(tx) = self.transactions.iter_mut().find(|t| t.id == tx_id) {
            tx.status = TransactionStatus::Committed;
            // Also commit all checkpoints within it
            for cp_id in &tx.checkpoints {
                if let Some(cp) = self.checkpoints.iter_mut().find(|c| c.id == *cp_id) {
                    cp.committed = true;
                }
            }
            eprintln!("[ROLLBACK] Transaction committed: {}", tx_id);
        }
    }

    fn rollback_transaction(&mut self, tx_id: &str) -> Result<Vec<String>, String> {
        let checkpoints = {
            let tx = self
                .transactions
                .iter()
                .find(|t| t.id == tx_id)
                .ok_or_else(|| format!("Transaction {} not found", tx_id))?;
            tx.checkpoints.clone()
        };

        let mut descriptions = Vec::new();
        // Rollback checkpoints in reverse order
        for cp_id in checkpoints.iter().rev() {
            match self.undo_checkpoint_by_id(cp_id) {
                Ok(desc) => descriptions.push(desc),
                Err(e) => eprintln!(
                    "[ROLLBACK] Failed to rollback checkpoint {} in transaction {}: {}",
                    cp_id, tx_id, e
                ),
            }
        }

        if let Some(tx) = self.transactions.iter_mut().find(|t| t.id == tx_id) {
            tx.status = TransactionStatus::RolledBack;
        }

        eprintln!("[ROLLBACK] Transaction {} rolled back successfully", tx_id);
        Ok(descriptions)
    }

    fn undo_last_transaction(&mut self) -> Result<Vec<String>, String> {
        let tx_id = self
            .transactions
            .iter()
            .rev()
            .find(|t| t.status == TransactionStatus::Committed)
            .map(|t| t.id.clone())
            .ok_or("No committed transactions available to undo")?;

        self.rollback_transaction(&tx_id)
    }
}

const IGNORED_SNAPSHOT_DIRS: &[&str] = &[
    "node_modules",
    "target",
    ".git",
    "dist",
    "build",
    "__pycache__",
    ".venv",
    ".next",
    ".cache",
];

/// Recursively copy a directory, filtering out heavy build and dependency artifacts.
fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), std::io::Error> {
    if !dst.exists() {
        std::fs::create_dir_all(dst)?;
    }
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let src_path = entry.path();
        let file_name = entry.file_name();
        let name_str = file_name.to_string_lossy();

        if src_path.is_dir() {
            if IGNORED_SNAPSHOT_DIRS.iter().any(|&d| name_str.eq_ignore_ascii_case(d)) {
                continue;
            }
            let dst_path = dst.join(&file_name);
            copy_dir_recursive(&src_path, &dst_path)?;
        } else {
            let dst_path = dst.join(&file_name);
            std::fs::copy(&src_path, &dst_path)?;
        }
    }
    Ok(())
}

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x08000000;

fn run_git_command(cwd: &Path, args: &[&str], extra_env: &[(&str, &str)]) -> Result<String, String> {
    let mut cmd = std::process::Command::new("git");
    cmd.current_dir(cwd);
    cmd.args(args);
    for (k, v) in extra_env {
        cmd.env(k, v);
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let output = cmd.output().map_err(|e| format!("Failed to spawn git: {}", e))?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_string())
    }
}

static ENGINE: Lazy<Mutex<RollbackEngine>> = Lazy::new(|| Mutex::new(RollbackEngine::new()));

// ============================================================================
// PUBLIC API
// ============================================================================

/// Prepare a rollback checkpoint before a destructive action.
/// Returns Ok(Some(checkpoint_id)) for destructive actions, Ok(None) for safe ones.
pub fn prepare(action: &Action) -> Result<Option<String>, String> {
    let mut engine = ENGINE.lock().unwrap();
    engine.prepare(action)
}

/// Commit a checkpoint after successful execution.
pub fn commit(checkpoint_id: &str) {
    let mut engine = ENGINE.lock().unwrap();
    engine.commit(checkpoint_id);
}

/// Undo the most recent committed destructive action.
pub fn undo_last() -> Result<String, String> {
    let mut engine = ENGINE.lock().unwrap();
    engine.undo_last()
}

pub fn begin_transaction(plan_id: &str) -> String {
    let mut engine = ENGINE.lock().unwrap();
    engine.begin_transaction(plan_id)
}

pub fn associate_checkpoint(tx_id: &str, checkpoint_id: &str) {
    let mut engine = ENGINE.lock().unwrap();
    engine.associate_checkpoint(tx_id, checkpoint_id);
}

pub fn commit_transaction(tx_id: &str) {
    let mut engine = ENGINE.lock().unwrap();
    engine.commit_transaction(tx_id);
}

pub fn rollback_transaction(tx_id: &str) -> Result<Vec<String>, String> {
    let mut engine = ENGINE.lock().unwrap();
    engine.rollback_transaction(tx_id)
}

pub fn rollback_transaction_by_id(tx_id: &str) -> Result<Vec<String>, String> {
    let mut engine = ENGINE.lock().unwrap();
    engine.rollback_transaction(tx_id)
}

pub fn undo_last_transaction() -> Result<Vec<String>, String> {
    let mut engine = ENGINE.lock().unwrap();
    engine.undo_last_transaction()
}

pub(crate) async fn execute_workspace_op(
    id: &str,
    action: &str,
    path_str: &str,
    snapshot_id: Option<&str>,
) -> ActionResult {
    let expanded_path = expand_env(path_str);
    let source_path = std::path::Path::new(&expanded_path);
    if !source_path.exists() {
        return ActionResult::error(
            id.to_string(),
            format!("Path does not exist: {}", expanded_path),
            None,
        );
    }

    // We will use a dedicated fallback directory for snapshots
    let mut temp_dir = std::env::temp_dir();
    temp_dir.push("antigravity_workspace_snapshots");
    if !temp_dir.exists() {
        let _ = std::fs::create_dir_all(&temp_dir);
    }

    if action == "workspace.snapshot" {
        let sid = snapshot_id.unwrap_or_else(|| "").to_string();
        let actual_sid = if sid.is_empty() {
            uuid::Uuid::new_v4().to_string()
        } else {
            sid
        };

        // Try fast Git shadow snapshot first if source_path is inside a git work tree
        let is_git_repo = run_git_command(source_path, &["rev-parse", "--is-inside-work-tree"], &[])
            .map(|out| out == "true")
            .unwrap_or(false);

        if is_git_repo {
            let temp_index = temp_dir.join(format!("{}.gitidx", actual_sid));
            let temp_index_str = temp_index.to_string_lossy().to_string();
            let git_env = [("GIT_INDEX_FILE", temp_index_str.as_str())];

            if run_git_command(source_path, &["add", "-A"], &git_env).is_ok() {
                if let Ok(tree_sha) = run_git_command(source_path, &["write-tree"], &git_env) {
                    let commit_msg = format!("megnix-snapshot:{}", actual_sid);
                    if let Ok(commit_sha) = run_git_command(
                        source_path,
                        &["commit-tree", &tree_sha, "-m", &commit_msg],
                        &git_env,
                    ) {
                        let meta_file = temp_dir.join(format!("{}.gitcommit", actual_sid));
                        let _ = std::fs::write(&meta_file, &commit_sha);
                        let _ = std::fs::remove_file(&temp_index);
                        return ActionResult::success(
                            id.to_string(),
                            format!(
                                "Git shadow snapshot '{}' created successfully (commit {})",
                                actual_sid, commit_sha
                            ),
                            Some(serde_json::json!({
                                "snapshot_id": actual_sid,
                                "engine": "git",
                                "commit_sha": commit_sha
                            })),
                        );
                    }
                }
            }
            let _ = std::fs::remove_file(&temp_index);
        }

        // Filtered copy fallback (ignores node_modules, target, .git, etc.)
        let dest_path = temp_dir.join(&actual_sid);
        let copy_result = copy_dir_recursive(source_path, &dest_path);

        match copy_result {
            Ok(_) => ActionResult::success(
                id.to_string(),
                format!(
                    "Snapshot '{}' created successfully at {:?}",
                    actual_sid, dest_path
                ),
                Some(serde_json::json!({ "snapshot_id": actual_sid, "location": dest_path })),
            ),
            Err(e) => ActionResult::error(
                id.to_string(),
                format!("Failed to create snapshot: {}", e),
                None,
            ),
        }
    } else if action == "workspace.rollback" {
        if let Some(sid) = snapshot_id {
            // Check if git shadow commit was used
            let meta_file = temp_dir.join(format!("{}.gitcommit", sid));
            if meta_file.exists() {
                if let Ok(commit_sha) = std::fs::read_to_string(&meta_file) {
                    let commit_sha = commit_sha.trim();
                    let restore_res = run_git_command(
                        source_path,
                        &["checkout", commit_sha, "--", "."],
                        &[],
                    );
                    if restore_res.is_ok() {
                        return ActionResult::success(
                            id.to_string(),
                            format!(
                                "Rolled back '{}' to git snapshot '{}' ({}) successfully",
                                path_str, sid, commit_sha
                            ),
                            Some(serde_json::json!({
                                "snapshot_id": sid,
                                "engine": "git",
                                "commit_sha": commit_sha
                            })),
                        );
                    }
                }
            }

            let backup_path = temp_dir.join(sid);
            if !backup_path.exists() {
                return ActionResult::error(
                    id.to_string(),
                    format!("Snapshot ID '{}' not found", sid),
                    None,
                );
            }

            // Restore from filtered directory backup
            let copy_result = copy_dir_recursive(&backup_path, source_path);

            match copy_result {
                Ok(_) => ActionResult::success(
                    id.to_string(),
                    format!(
                        "Rolled back '{}' to snapshot '{}' successfully",
                        path_str, sid
                    ),
                    None,
                ),
                Err(e) => {
                    ActionResult::error(id.to_string(), format!("Failed to rollback: {}", e), None)
                }
            }
        } else {
            ActionResult::error(
                id.to_string(),
                "snapshot_id is required for rollback".to_string(),
                None,
            )
        }
    } else {
        ActionResult::error(
            id.to_string(),
            format!("Unknown workspace op: {}", action),
            None,
        )
    }
}
