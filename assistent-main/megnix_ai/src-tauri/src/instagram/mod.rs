// src-tauri/src/instagram/mod.rs
//
// Instagram Embedded Session integration for Megnix AI via lightweight IPC daemon.
// Manages credential login, 2FA/checkpoint challenges, session persistence in AppData,
// live connection state, and async JSON-RPC communication for AI tools.

pub mod connector;

use anyhow::{anyhow, Context, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use tauri::{AppHandle, Emitter};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, Command};
use tokio::sync::{oneshot, Mutex as TokioMutex};

// ---------------------------------------------------------------------------
// Status State Machine
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "status", content = "data")]
pub enum InstagramStatus {
    Disconnected,
    Authenticating,
    Awaiting2FA {
        two_factor_identifier: String,
        phone_mask: String,
    },
    AwaitingCheckpoint {
        message: String,
    },
    Connected {
        username: String,
        full_name: String,
        pk: String,
        profile_pic_url: Option<String>,
    },
    Error {
        message: String,
    },
}

impl Default for InstagramStatus {
    fn default() -> Self {
        Self::Disconnected
    }
}

// ---------------------------------------------------------------------------
// Instagram Manager
// ---------------------------------------------------------------------------

pub struct InstagramManager {
    pub status: Arc<TokioMutex<InstagramStatus>>,
    process_stdin: Arc<TokioMutex<Option<ChildStdin>>>,
    pending_requests: Arc<TokioMutex<std::collections::HashMap<String, oneshot::Sender<Result<serde_json::Value>>>>>,
    child_handle: Arc<TokioMutex<Option<Child>>>,
    app_handle: Arc<TokioMutex<Option<AppHandle>>>,
}

impl InstagramManager {
    pub fn new() -> Self {
        Self {
            status: Arc::new(TokioMutex::new(InstagramStatus::Disconnected)),
            process_stdin: Arc::new(TokioMutex::new(None)),
            pending_requests: Arc::new(TokioMutex::new(std::collections::HashMap::new())),
            child_handle: Arc::new(TokioMutex::new(None)),
            app_handle: Arc::new(TokioMutex::new(None)),
        }
    }

    pub fn set_app_handle(&self, app: AppHandle) {
        let handle_store = self.app_handle.clone();
        tauri::async_runtime::spawn(async move {
            *handle_store.lock().await = Some(app);
        });
    }

    pub async fn get_status(&self) -> InstagramStatus {
        self.status.lock().await.clone()
    }

    fn get_session_dir() -> PathBuf {
        crate::app_paths::app_data_dir().join("instagram_session")
    }

    fn clean_windows_path(path: PathBuf) -> PathBuf {
        let s = path.to_string_lossy().to_string();
        if let Some(stripped) = s.strip_prefix(r"\\?\") {
            PathBuf::from(stripped)
        } else {
            path
        }
    }

    /// Locate node binary on the host system or bundled in resources/bin/current/node.exe
    fn find_node_executable() -> String {
        let mut candidates = Vec::new();

        // 1. Development CARGO_MANIFEST_DIR/bin/current/node.exe
        let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
        candidates.push(manifest_dir.join("bin").join("current").join("node.exe"));
        candidates.push(manifest_dir.join("bin").join("node.exe"));

        // 2. Production resource next to app executable
        if let Ok(exe_path) = std::env::current_exe() {
            if let Some(exe_dir) = exe_path.parent() {
                candidates.push(exe_dir.join("bin").join("current").join("node.exe"));
                candidates.push(exe_dir.join("resources").join("bin").join("current").join("node.exe"));
                candidates.push(exe_dir.join("..").join("resources").join("bin").join("current").join("node.exe"));
            }
        }

        // 3. Current Working Directory
        if let Ok(cwd) = std::env::current_dir() {
            candidates.push(cwd.join("bin").join("current").join("node.exe"));
            candidates.push(cwd.join("src-tauri").join("bin").join("current").join("node.exe"));
        }

        for candidate in &candidates {
            if candidate.is_file() {
                return candidate.to_string_lossy().to_string();
            }
        }

        // Fallback to system PATH or default NodeJS installation
        let sys_candidates = [
            "node",
            "node.exe",
            r"C:\Program Files\nodejs\node.exe",
            r"C:\Program Files (x86)\nodejs\node.exe",
        ];
        for candidate in sys_candidates {
            if let Ok(path) = which::which(candidate) {
                return path.to_string_lossy().to_string();
            }
            if Path::new(candidate).is_file() {
                return candidate.to_string();
            }
        }

        "node".to_string()
    }

    fn find_bridge_script() -> Result<PathBuf> {
        let mut candidates = Vec::new();

        let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
        candidates.push(manifest_dir.join("..").join("scripts").join("ig-bridge.mjs"));
        candidates.push(manifest_dir.join("scripts").join("ig-bridge.mjs"));

        if let Ok(exe_path) = std::env::current_exe() {
            if let Some(exe_dir) = exe_path.parent() {
                candidates.push(exe_dir.join("scripts").join("ig-bridge.mjs"));
                candidates.push(exe_dir.join("resources").join("scripts").join("ig-bridge.mjs"));
                candidates.push(exe_dir.join("..").join("scripts").join("ig-bridge.mjs"));
            }
        }

        if let Ok(cwd) = std::env::current_dir() {
            candidates.push(cwd.join("scripts").join("ig-bridge.mjs"));
            candidates.push(cwd.join("..").join("scripts").join("ig-bridge.mjs"));
        }

        for candidate in candidates {
            if candidate.is_file() {
                let canonical = candidate.canonicalize().unwrap_or(candidate);
                return Ok(Self::clean_windows_path(canonical));
            }
        }

        Err(anyhow!("Could not locate 'scripts/ig-bridge.mjs' on disk"))
    }

    async fn ensure_daemon_running(&self) -> Result<()> {
        let mut stdin_guard = self.process_stdin.lock().await;
        if stdin_guard.is_some() {
            return Ok(());
        }

        let script_path = Self::find_bridge_script()?;
        let session_dir = Self::get_session_dir();
        std::fs::create_dir_all(&session_dir)?;

        let project_dir = Self::clean_windows_path(
            script_path
                .parent()
                .and_then(|p| p.parent())
                .unwrap_or(Path::new("."))
                .to_path_buf(),
        );

        let node_bin = Self::find_node_executable();
        tracing::info!(
            "[Instagram] Spawning IPC daemon '{} {}' in '{}'",
            node_bin,
            script_path.display(),
            project_dir.display()
        );

        let mut child = Command::new(&node_bin)
            .arg(&script_path)
            .current_dir(&project_dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .context(format!("Failed to spawn {} {} daemon", node_bin, script_path.display()))?;

        let stdin = child.stdin.take().ok_or_else(|| anyhow!("Failed to open child stdin"))?;
        let stdout = child.stdout.take().ok_or_else(|| anyhow!("Failed to open child stdout"))?;
        let stderr = child.stderr.take().ok_or_else(|| anyhow!("Failed to open child stderr"))?;

        // Pipe stderr to tracing logs
        tokio::spawn(async move {
            let mut reader = BufReader::new(stderr).lines();
            while let Ok(Some(line)) = reader.next_line().await {
                let trimmed = line.trim();
                if !trimmed.is_empty() {
                    tracing::warn!("[Instagram Node Stderr] {}", trimmed);
                }
            }
        });

        // Spawn stdout listener loop
        let status_clone = self.status.clone();
        let pending_clone = self.pending_requests.clone();
        let app_handle_clone = self.app_handle.clone();
        let process_stdin_clone = self.process_stdin.clone();

        tokio::spawn(async move {
            let mut reader = BufReader::new(stdout).lines();
            while let Ok(Some(line)) = reader.next_line().await {
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }

                let value: serde_json::Value = match serde_json::from_str(trimmed) {
                    Ok(v) => v,
                    Err(_) => continue,
                };

                let msg_type = value.get("type").and_then(|t| t.as_str()).unwrap_or("");

                if msg_type == "event" {
                    let event_name = value.get("event").and_then(|e| e.as_str()).unwrap_or("");
                    match event_name {
                        "status" => {
                            let status_str = value.get("status").and_then(|s| s.as_str()).unwrap_or("");
                            let mut st = status_clone.lock().await;
                            match status_str {
                                "authenticating" => *st = InstagramStatus::Authenticating,
                                "awaiting_2fa" => {
                                    let tfi = value.get("two_factor_identifier").and_then(|v| v.as_str()).unwrap_or("").to_string();
                                    let phone_mask = value.get("phone_mask").and_then(|v| v.as_str()).unwrap_or("").to_string();
                                    *st = InstagramStatus::Awaiting2FA { two_factor_identifier: tfi, phone_mask };
                                }
                                "awaiting_checkpoint" => {
                                    let message = value.get("message").and_then(|v| v.as_str()).unwrap_or("Verification required").to_string();
                                    *st = InstagramStatus::AwaitingCheckpoint { message };
                                }
                                "connected" => {
                                    let user = value.get("user");
                                    let username = user.and_then(|u| u.get("username")).and_then(|n| n.as_str()).unwrap_or("").to_string();
                                    let full_name = user.and_then(|u| u.get("full_name")).and_then(|n| n.as_str()).unwrap_or("").to_string();
                                    let pk = user.and_then(|u| u.get("pk")).and_then(|n| n.as_str()).unwrap_or("").to_string();
                                    let profile_pic_url = user.and_then(|u| u.get("profile_pic_url")).and_then(|n| n.as_str()).map(|s| s.to_string());
                                    *st = InstagramStatus::Connected { username, full_name, pk, profile_pic_url };
                                }
                                "disconnected" => {
                                    *st = InstagramStatus::Disconnected;
                                }
                                "error" => {
                                    let msg = value.get("message").and_then(|m| m.as_str()).unwrap_or("Unknown error").to_string();
                                    *st = InstagramStatus::Error { message: msg };
                                }
                                _ => {}
                            }
                            if let Some(app) = app_handle_clone.lock().await.as_ref() {
                                let _ = app.emit("instagram://status_changed", serde_json::to_value(&*st).unwrap_or_default());
                            }
                        }
                        _ => {}
                    }
                } else if msg_type == "response" {
                    if let Some(req_id) = value.get("id").and_then(|id| id.as_str()) {
                        let mut map = pending_clone.lock().await;
                        if let Some(tx) = map.remove(req_id) {
                            let success = value.get("success").and_then(|s| s.as_bool()).unwrap_or(false);
                            if success {
                                let data = value.get("data").cloned().unwrap_or(serde_json::Value::Null);
                                let _ = tx.send(Ok(data));
                            } else {
                                let err_msg = value.get("error").and_then(|e| e.as_str()).unwrap_or("Unknown daemon error");
                                let _ = tx.send(Err(anyhow!("{}", err_msg)));
                            }
                        }
                    }
                }
            }

            tracing::warn!("[Instagram] Daemon stdout stream closed.");
            let mut st = status_clone.lock().await;
            *st = InstagramStatus::Disconnected;
            *process_stdin_clone.lock().await = None;

            let mut map = pending_clone.lock().await;
            for (_, tx) in map.drain() {
                let _ = tx.send(Err(anyhow!("Instagram background daemon terminated unexpectedly")));
            }
        });

        *stdin_guard = Some(stdin);
        *self.child_handle.lock().await = Some(child);

        Ok(())
    }

    async fn call_daemon(&self, action: &str, params: serde_json::Value) -> Result<serde_json::Value> {
        self.ensure_daemon_running().await?;

        let req_id = uuid::Uuid::new_v4().to_string();
        let (tx, rx) = oneshot::channel();

        {
            let mut map = self.pending_requests.lock().await;
            map.insert(req_id.clone(), tx);
        }

        let payload = serde_json::json!({
            "id": req_id,
            "action": action,
            "params": params,
        });

        let mut line = serde_json::to_string(&payload)?;
        line.push('\n');

        let mut stdin_guard = self.process_stdin.lock().await;
        if let Some(stdin) = stdin_guard.as_mut() {
            if let Err(e) = stdin.write_all(line.as_bytes()).await {
                *stdin_guard = None;
                *self.child_handle.lock().await = None;
                return Err(anyhow!("Failed to write to daemon stdin: {}", e));
            }
            if let Err(e) = stdin.flush().await {
                *stdin_guard = None;
                *self.child_handle.lock().await = None;
                return Err(anyhow!("Failed to flush daemon stdin: {}", e));
            }
        } else {
            return Err(anyhow!("Instagram daemon stdin is not open"));
        }
        drop(stdin_guard);

        match tokio::time::timeout(std::time::Duration::from_secs(45), rx).await {
            Ok(Ok(res)) => res,
            Ok(Err(_)) => Err(anyhow!("Daemon dropped response channel for action '{}'", action)),
            Err(_) => Err(anyhow!("Timed out waiting for response to action '{}'", action)),
        }
    }

    // -----------------------------------------------------------------------
    // Public Operations
    // -----------------------------------------------------------------------

    pub async fn login(&self, username: &str, password: &str, app: Option<AppHandle>) -> Result<serde_json::Value> {
        if let Some(a) = app {
            *self.app_handle.lock().await = Some(a);
        }
        {
            let mut st = self.status.lock().await;
            *st = InstagramStatus::Authenticating;
        }
        let session_dir = Self::get_session_dir().to_string_lossy().to_string();
        self.call_daemon("login", serde_json::json!({ "username": username, "password": password, "session_dir": session_dir })).await
    }

    pub async fn login_with_session_id(&self, session_id: &str, app: Option<AppHandle>) -> Result<serde_json::Value> {
        if let Some(a) = app {
            *self.app_handle.lock().await = Some(a);
        }
        {
            let mut st = self.status.lock().await;
            *st = InstagramStatus::Authenticating;
        }
        let session_dir = Self::get_session_dir().to_string_lossy().to_string();
        self.call_daemon("login_with_session_id", serde_json::json!({ "session_id": session_id, "session_dir": session_dir })).await
    }

    pub async fn submit_2fa(&self, code: &str, two_factor_identifier: &str) -> Result<serde_json::Value> {
        self.call_daemon("submit_2fa", serde_json::json!({ "code": code, "two_factor_identifier": two_factor_identifier })).await
    }

    pub async fn submit_checkpoint(&self, code: &str) -> Result<serde_json::Value> {
        self.call_daemon("submit_checkpoint", serde_json::json!({ "code": code })).await
    }

    pub async fn disconnect(&self) -> Result<()> {
        let res = self.call_daemon("disconnect", serde_json::json!({})).await;
        let mut st = self.status.lock().await;
        *st = InstagramStatus::Disconnected;
        res.map(|_| ())
    }

    pub async fn init_session(&self, app: Option<AppHandle>) -> Result<serde_json::Value> {
        if let Some(a) = app {
            *self.app_handle.lock().await = Some(a);
        }
        let session_dir = Self::get_session_dir().to_string_lossy().to_string();
        self.call_daemon("init", serde_json::json!({ "session_dir": session_dir })).await
    }

    pub async fn get_direct_inbox(&self, limit: usize) -> Result<serde_json::Value> {
        self.call_daemon("get_direct_inbox", serde_json::json!({ "limit": limit })).await
    }

    pub async fn get_thread_messages(&self, thread_id: &str, limit: usize) -> Result<serde_json::Value> {
        self.call_daemon("get_thread_messages", serde_json::json!({ "thread_id": thread_id, "limit": limit })).await
    }

    pub async fn get_unread_messages(&self, limit_per_thread: usize) -> Result<serde_json::Value> {
        self.call_daemon("get_unread_messages", serde_json::json!({ "limit_per_thread": limit_per_thread })).await
    }

    pub async fn send_direct_message(&self, recipient: &str, text: &str) -> Result<serde_json::Value> {
        self.call_daemon("send_direct_message", serde_json::json!({ "recipient": recipient, "text": text })).await
    }

    pub async fn send_direct_media(&self, recipient: &str, file_path: &str, caption: Option<&str>) -> Result<serde_json::Value> {
        self.call_daemon("send_direct_media", serde_json::json!({ "recipient": recipient, "file_path": file_path, "caption": caption })).await
    }

    pub async fn search_users(&self, query: &str) -> Result<serde_json::Value> {
        self.call_daemon("search_users", serde_json::json!({ "query": query })).await
    }

    pub async fn get_user_profile(&self, username: &str) -> Result<serde_json::Value> {
        self.call_daemon("get_user_profile", serde_json::json!({ "username": username })).await
    }

    pub async fn get_user_posts(&self, username: &str, limit: usize) -> Result<serde_json::Value> {
        self.call_daemon("get_user_posts", serde_json::json!({ "username": username, "limit": limit })).await
    }

    pub async fn get_feed_timeline(&self, limit: usize) -> Result<serde_json::Value> {
        self.call_daemon("get_feed_timeline", serde_json::json!({ "limit": limit })).await
    }

    pub async fn post_comment(&self, media_id: &str, text: &str) -> Result<serde_json::Value> {
        self.call_daemon("post_comment", serde_json::json!({ "media_id": media_id, "text": text })).await
    }

    pub async fn like_post(&self, media_id: &str, action: &str) -> Result<serde_json::Value> {
        self.call_daemon("like_post", serde_json::json!({ "media_id": media_id, "action": action })).await
    }

    pub async fn send_bulk_direct_messages(&self, recipients: Vec<String>, text: &str, delay_seconds: Option<u64>) -> Result<serde_json::Value> {
        self.call_daemon("send_bulk_direct_messages", serde_json::json!({
            "recipients": recipients,
            "text": text,
            "delay_seconds": delay_seconds,
        })).await
    }
}
