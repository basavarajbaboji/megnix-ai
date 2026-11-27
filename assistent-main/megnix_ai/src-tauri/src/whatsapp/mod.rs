// src-tauri/src/whatsapp/mod.rs
//
// WhatsApp Multi-Device integration for Megnix AI via lightweight Baileys IPC daemon.
// Manages QR code pairing, session persistence in AppData, live connection state,
// and async JSON-RPC communication for 12 personal & enterprise tools.

pub mod connector;

use anyhow::{anyhow, Context, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::{Command as StdCommand, Stdio};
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
pub enum WhatsAppStatus {
    Disconnected,
    GeneratingQR,
    AwaitingScan {
        qr_data_url: String,
    },
    AwaitingPairingCode {
        code: String,
        phone: String,
    },
    Connecting,
    Connected {
        name: String,
        phone: String,
        id: String,
    },
    Error {
        message: String,
    },
}

impl Default for WhatsAppStatus {
    fn default() -> Self {
        Self::Disconnected
    }
}

// ---------------------------------------------------------------------------
// WhatsApp Manager
// ---------------------------------------------------------------------------

pub struct WhatsAppManager {
    pub status: Arc<TokioMutex<WhatsAppStatus>>,
    process_stdin: Arc<TokioMutex<Option<ChildStdin>>>,
    pending_requests: Arc<TokioMutex<std::collections::HashMap<String, oneshot::Sender<Result<serde_json::Value>>>>>,
    child_handle: Arc<TokioMutex<Option<Child>>>,
    app_handle: Arc<TokioMutex<Option<AppHandle>>>,
}

impl WhatsAppManager {
    pub fn new() -> Self {
        Self {
            status: Arc::new(TokioMutex::new(WhatsAppStatus::Disconnected)),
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

    pub async fn get_status(&self) -> WhatsAppStatus {
        self.status.lock().await.clone()
    }

    /// Resolve the linked-device session directory in the current user's AppData.
    fn get_auth_dir() -> PathBuf {
        crate::app_paths::app_data_dir().join("whatsapp_session")
    }

    /// Apply best-effort, current-user-only protection to linked-device credentials.
    ///
    /// Baileys requires normal filesystem access while it is running, so Windows EFS is
    /// used when it is available: it is transparent to the child process but encrypts the
    /// files at rest for the current Windows user. ACL hardening is retained even where EFS
    /// is unavailable (for example, on Windows Home editions).
    fn protect_auth_dir(auth_dir: &Path) {
        #[cfg(windows)]
        {
            let path = auth_dir.to_string_lossy().to_string();
            let user = std::env::var("USERNAME").unwrap_or_else(|_| "CURRENT_USER".to_string());

            match StdCommand::new("icacls")
                .arg(&path)
                .arg("/inheritance:r")
                .arg("/grant:r")
                .arg(format!("{}:(OI)(CI)F", user))
                .arg("SYSTEM:(OI)(CI)F")
                .output()
            {
                Ok(result) if result.status.success() => {}
                Ok(_) => tracing::warn!("[WhatsApp] Could not harden session directory ACL; continuing with existing ACL."),
                Err(error) => tracing::warn!("[WhatsApp] Could not run icacls for session protection: {}", error),
            }

            match StdCommand::new("cipher")
                .arg("/E")
                .arg("/A")
                .arg("/I")
                .arg(&path)
                .output()
            {
                Ok(result) if result.status.success() => {}
                Ok(_) => tracing::warn!("[WhatsApp] Windows EFS is unavailable; credentials remain protected by the session ACL only."),
                Err(error) => tracing::warn!("[WhatsApp] Could not enable Windows EFS for the session directory: {}", error),
            }
        }
    }

    /// Strip Windows \\?\ UNC prefix to prevent Node.js EISDIR crash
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

    /// Resolve path to scripts/wa-bridge.mjs
    fn find_bridge_script() -> Result<PathBuf> {
        let mut candidates = Vec::new();

        // 1. CARGO_MANIFEST_DIR/../scripts/wa-bridge.mjs
        let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
        candidates.push(manifest_dir.join("..").join("scripts").join("wa-bridge.mjs"));
        candidates.push(manifest_dir.join("scripts").join("wa-bridge.mjs"));

        // 2. Packaged runtime resources.
        if let Ok(exe_path) = std::env::current_exe() {
            if let Some(exe_dir) = exe_path.parent() {
                candidates.push(exe_dir.join("resources").join("whatsapp-runtime").join("wa-bridge.mjs"));
                candidates.push(exe_dir.join("..").join("resources").join("whatsapp-runtime").join("wa-bridge.mjs"));
                candidates.push(exe_dir.join("scripts").join("wa-bridge.mjs"));
                candidates.push(exe_dir.join("resources").join("scripts").join("wa-bridge.mjs"));
                candidates.push(exe_dir.join("..").join("scripts").join("wa-bridge.mjs"));
            }
        }

        // 3. Current working directory
        if let Ok(cwd) = std::env::current_dir() {
            candidates.push(cwd.join("scripts").join("wa-bridge.mjs"));
            candidates.push(cwd.join("..").join("scripts").join("wa-bridge.mjs"));
        }

        for candidate in candidates {
            if candidate.is_file() {
                let canonical = candidate.canonicalize().unwrap_or(candidate);
                return Ok(Self::clean_windows_path(canonical));
            }
        }

        Err(anyhow!("Could not locate 'scripts/wa-bridge.mjs' on disk"))
    }

    /// Ensure the background Node.js Baileys IPC daemon is running
    async fn ensure_daemon_running(&self) -> Result<()> {
        let mut stdin_guard = self.process_stdin.lock().await;
        if stdin_guard.is_some() {
            return Ok(());
        }

        let script_path = Self::find_bridge_script()?;
        let auth_dir = Self::get_auth_dir();
        std::fs::create_dir_all(&auth_dir)?;
        Self::protect_auth_dir(&auth_dir);

        // In a packaged build the bridge and node_modules live together in
        // whatsapp-runtime. In development, node_modules is one level above scripts.
        let script_dir = script_path.parent().unwrap_or(Path::new("."));
        let project_dir = if script_dir.join("node_modules").is_dir() {
            script_dir.to_path_buf()
        } else {
            script_dir.parent().unwrap_or(Path::new(".")).to_path_buf()
        };
        let project_dir = Self::clean_windows_path(project_dir);

        let node_bin = Self::find_node_executable();
        tracing::info!(
            "[WhatsApp] Spawning WhatsApp IPC daemon '{}' with bridge '{}' in '{}'",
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
                    tracing::warn!("[WhatsApp Node Stderr] {}", trimmed);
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
                                "connecting" => {
                                    if !matches!(&*st, WhatsAppStatus::AwaitingPairingCode { .. }) {
                                        *st = WhatsAppStatus::Connecting;
                                    }
                                }
                                "awaiting_qr" => {
                                    let qr = value.get("qr_data_url").and_then(|q| q.as_str()).unwrap_or("").to_string();
                                    *st = WhatsAppStatus::AwaitingScan { qr_data_url: qr.clone() };
                                    if let Some(app) = app_handle_clone.lock().await.as_ref() {
                                        let _ = app.emit("whatsapp://qr_received", serde_json::json!({ "qr": qr }));
                                    }
                                }
                                "awaiting_code" => {
                                    let code = value.get("code").and_then(|c| c.as_str()).unwrap_or("").to_string();
                                    let phone = value.get("phone").and_then(|p| p.as_str()).unwrap_or("").to_string();
                                    if !code.is_empty() {
                                        *st = WhatsAppStatus::AwaitingPairingCode { code, phone };
                                    }
                                }
                                "connected" => {
                                    let user = value.get("user");
                                    let name = user.and_then(|u| u.get("name")).and_then(|n| n.as_str()).unwrap_or("WhatsApp User").to_string();
                                    let phone = user.and_then(|u| u.get("phone")).and_then(|p| p.as_str()).unwrap_or("").to_string();
                                    let id = user.and_then(|u| u.get("id")).and_then(|i| i.as_str()).unwrap_or("").to_string();
                                    *st = WhatsAppStatus::Connected { name, phone, id };
                                }
                                "disconnected" => {
                                    let reason = value.get("reason").and_then(|r| r.as_str()).unwrap_or("");
                                    if reason == "pairing_code_expired" || !matches!(&*st, WhatsAppStatus::AwaitingPairingCode { .. }) {
                                        *st = WhatsAppStatus::Disconnected;
                                    }
                                }
                                _ => {}
                            }
                            if let Some(app) = app_handle_clone.lock().await.as_ref() {
                                let _ = app.emit("whatsapp://status_changed", serde_json::to_value(&*st).unwrap_or_default());
                            }
                        }
                        "qr" => {
                            let qr = value.get("qr_data_url").and_then(|q| q.as_str()).unwrap_or("").to_string();
                            let mut st = status_clone.lock().await;
                            *st = WhatsAppStatus::AwaitingScan { qr_data_url: qr.clone() };
                            if let Some(app) = app_handle_clone.lock().await.as_ref() {
                                let _ = app.emit("whatsapp://qr_received", serde_json::json!({ "qr": qr }));
                                let _ = app.emit("whatsapp://status_changed", serde_json::to_value(&*st).unwrap_or_default());
                            }
                        }
                        "pairing_code" => {
                            let code = value.get("code").and_then(|c| c.as_str()).unwrap_or("").to_string();
                            let phone = value.get("phone").and_then(|p| p.as_str()).unwrap_or("").to_string();
                            let mut st = status_clone.lock().await;
                            *st = WhatsAppStatus::AwaitingPairingCode { code: code.clone(), phone: phone.clone() };
                            if let Some(app) = app_handle_clone.lock().await.as_ref() {
                                let _ = app.emit("whatsapp://pairing_code_received", serde_json::json!({ "code": code, "phone": phone }));
                                let _ = app.emit("whatsapp://status_changed", serde_json::to_value(&*st).unwrap_or_default());
                            }
                        }
                        "logged_out" => {
                            let mut st = status_clone.lock().await;
                            *st = WhatsAppStatus::Disconnected;
                            if let Some(app) = app_handle_clone.lock().await.as_ref() {
                                let _ = app.emit("whatsapp://status_changed", serde_json::to_value(&*st).unwrap_or_default());
                            }
                        }
                        "error" => {
                            let msg = value.get("message").and_then(|m| m.as_str()).unwrap_or("Unknown error").to_string();
                            let mut st = status_clone.lock().await;
                            *st = WhatsAppStatus::Error { message: msg };
                            if let Some(app) = app_handle_clone.lock().await.as_ref() {
                                let _ = app.emit("whatsapp://status_changed", serde_json::to_value(&*st).unwrap_or_default());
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

            tracing::warn!("[WhatsApp] Daemon stdout stream closed.");
            let mut st = status_clone.lock().await;
            *st = WhatsAppStatus::Disconnected;
            *process_stdin_clone.lock().await = None;

            // Reject all pending requests immediately so they never hang on unexpected daemon termination
            let mut map = pending_clone.lock().await;
            for (_, tx) in map.drain() {
                let _ = tx.send(Err(anyhow!("WhatsApp background daemon terminated unexpectedly")));
            }
        });

        *stdin_guard = Some(stdin);
        *self.child_handle.lock().await = Some(child);

        Ok(())
    }

    /// Dispatch a JSON-RPC request to the Node.js daemon and await response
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
            return Err(anyhow!("WhatsApp daemon stdin is not open"));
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

    pub async fn start_auth(&self, app: Option<AppHandle>) -> Result<()> {
        if let Some(a) = app {
            *self.app_handle.lock().await = Some(a);
        }
        {
            let mut st = self.status.lock().await;
            *st = WhatsAppStatus::GeneratingQR;
        }

        let auth_dir = Self::get_auth_dir().to_string_lossy().to_string();
        let _ = self.call_daemon("start_auth", serde_json::json!({ "auth_dir": auth_dir })).await?;
        Ok(())
    }

    pub async fn request_pairing_code(&self, phone: &str, app: Option<AppHandle>) -> Result<serde_json::Value> {
        if let Some(a) = app {
            *self.app_handle.lock().await = Some(a);
        }
        {
            let mut st = self.status.lock().await;
            *st = WhatsAppStatus::Connecting;
        }

        let auth_dir = Self::get_auth_dir().to_string_lossy().to_string();
        let res = self.call_daemon("request_pairing_code", serde_json::json!({ "phone": phone, "auth_dir": auth_dir })).await?;
        if let Some(code) = res.get("code").and_then(|c| c.as_str()) {
            let mut st = self.status.lock().await;
            *st = WhatsAppStatus::AwaitingPairingCode { code: code.to_string(), phone: phone.to_string() };
        }
        Ok(res)
    }

    pub async fn disconnect(&self) -> Result<()> {
        let res = self.call_daemon("disconnect", serde_json::json!({})).await;
        let mut st = self.status.lock().await;
        *st = WhatsAppStatus::Disconnected;
        res.map(|_| ())
    }

    pub async fn get_chats(&self, limit: usize) -> Result<serde_json::Value> {
        self.call_daemon("get_chats", serde_json::json!({ "limit": limit })).await
    }

    pub async fn get_messages(&self, recipient: &str, limit: usize) -> Result<serde_json::Value> {
        self.call_daemon("get_messages", serde_json::json!({ "recipient": recipient, "limit": limit })).await
    }

    pub async fn get_unread_messages(&self, limit_per_chat: usize) -> Result<serde_json::Value> {
        self.call_daemon("get_unread_messages", serde_json::json!({ "limit_per_chat": limit_per_chat })).await
    }

    pub async fn search_contacts(&self, query: &str) -> Result<serde_json::Value> {
        self.call_daemon("search_contacts", serde_json::json!({ "query": query })).await
    }

    pub async fn check_number_registered(&self, phones: Vec<String>) -> Result<serde_json::Value> {
        self.call_daemon("check_number_registered", serde_json::json!({ "phones": phones })).await
    }

    pub async fn send_message(&self, recipient: &str, text: &str) -> Result<serde_json::Value> {
        self.call_daemon("send_message", serde_json::json!({ "recipient": recipient, "text": text })).await
    }

    pub async fn send_media(
        &self,
        recipient: &str,
        path: &str,
        caption: Option<&str>,
        file_name: Option<&str>,
    ) -> Result<serde_json::Value> {
        self.call_daemon("send_media", serde_json::json!({
            "recipient": recipient,
            "path": path,
            "caption": caption,
            "file_name": file_name,
        })).await
    }

    pub async fn send_bulk_messages(
        &self,
        messages: Vec<serde_json::Value>,
        delay_ms: Option<u64>,
    ) -> Result<serde_json::Value> {
        self.call_daemon("send_bulk_messages", serde_json::json!({
            "messages": messages,
            "delay_ms": delay_ms,
        })).await
    }

    pub async fn get_group_info(&self, group: &str) -> Result<serde_json::Value> {
        self.call_daemon("get_group_info", serde_json::json!({ "group": group })).await
    }

    pub async fn send_group_message(&self, group: &str, text: &str) -> Result<serde_json::Value> {
        self.call_daemon("send_group_message", serde_json::json!({ "group": group, "text": text })).await
    }

    pub async fn archive_chat(&self, recipient: &str, archive: bool) -> Result<serde_json::Value> {
        self.call_daemon("archive_chat", serde_json::json!({ "recipient": recipient, "archive": archive })).await
    }

    pub async fn pin_chat(&self, recipient: &str, pin: bool) -> Result<serde_json::Value> {
        self.call_daemon("pin_chat", serde_json::json!({ "recipient": recipient, "pin": pin })).await
    }
}
