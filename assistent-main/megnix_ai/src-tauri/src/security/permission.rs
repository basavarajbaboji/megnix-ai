// src-tauri/src/permission.rs
// Hardened Interactive Permission Layer
// ===================================================================

use crate::actions::Action;
use once_cell::sync::Lazy;
use std::collections::HashMap;
use std::sync::Arc;
use tauri::{AppHandle, Emitter};
use tokio::sync::{oneshot, Mutex};
use tokio::time::{timeout, Duration};

#[derive(Debug, Clone, serde::Serialize)]
pub enum PermissionSource {
    User,
    AI,
    System,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PermissionResult {
    Allowed,
    Rejected,
    TimedOut,
    AllowAllForTask,
}

pub struct PendingRequest {
    pub sender: oneshot::Sender<PermissionResult>,
    pub source: PermissionSource,
}

static REGISTRY: Lazy<Arc<Mutex<HashMap<String, PendingRequest>>>> =
    Lazy::new(|| Arc::new(Mutex::new(HashMap::new())));

static BYPASSED_TASK_SESSIONS: Lazy<Arc<Mutex<std::collections::HashSet<String>>>> =
    Lazy::new(|| Arc::new(Mutex::new(std::collections::HashSet::new())));

pub async fn register_bypassed_task(qid: String) {
    let mut bypassed = BYPASSED_TASK_SESSIONS.lock().await;
    bypassed.insert(qid);
    println!(
        "[PERMISSION] Registered bypassed task query session: {}",
        bypassed.len()
    );
}

pub async fn is_task_bypassed(qid: &str) -> bool {
    let bypassed = BYPASSED_TASK_SESSIONS.lock().await;
    bypassed.contains(qid)
}

pub async fn clear_bypassed_task(qid: &str) {
    let mut bypassed = BYPASSED_TASK_SESSIONS.lock().await;
    bypassed.remove(qid);
}

/// Evaluates if an action needs interactive user confirmation.
/// Blocks the current thread until the user responds or it times out (60s).
pub async fn request_interactive(
    app: &AppHandle,
    id: String,
    action: &Action,
    prompt: String,
    source: PermissionSource,
    risk_level: String,
    warning: Option<String>,
) -> Result<PermissionResult, String> {
    let (tx, rx) = oneshot::channel();

    {
        let mut registry = REGISTRY.lock().await;
        registry.insert(
            id.clone(),
            PendingRequest {
                sender: tx,
                source: source.clone(),
            },
        );
    }

    println!(
        "[PERMISSION] Requesting authorization (Source: {:?}, Risk: {}): {}",
        source, risk_level, id
    );

    // Extract active query session ID
    let query_session_id = {
        use tauri::Manager;
        if let Some(state) = app.try_state::<tokio::sync::Mutex<crate::AppState>>() {
            let state_guard = state.lock().await;
            let session_id = state_guard.active_session_id.clone();
            state_guard.active_query_sessions.get(&session_id).cloned()
        } else {
            None
        }
    };

    let permission_payload = serde_json::json!({
        "id": id,
        "prompt": prompt,
        "action": action,
        "source": source,
        "risk_level": risk_level,
        "warning": warning,
    });

    let _ = app.emit("permission-request", permission_payload);

    // Wait for response with a 300-second timeout
    match timeout(Duration::from_secs(300), rx).await {
        Ok(Ok(result)) => {
            // Success: result contains Allowed or Rejected
            Ok(result)
        }
        Ok(Err(_)) => {
            // Channel closed without response
            cleanup_id(&id).await;
            Err("Permission channel closed unexpectedly".to_string())
        }
        Err(_) => {
            // Timeout reached
            println!("[PERMISSION] Request {} timed out after 300s", id);
            cleanup_id(&id).await;
            Ok(PermissionResult::TimedOut)
        }
    }
}

/// Resolves a pending permission request.
pub async fn respond(id: String, allow: bool, allow_all_for_task: bool) {
    let mut registry = REGISTRY.lock().await;
    if let Some(pending) = registry.remove(&id) {
        let result = if allow {
            if allow_all_for_task {
                PermissionResult::AllowAllForTask
            } else {
                PermissionResult::Allowed
            }
        } else {
            PermissionResult::Rejected
        };
        let _ = pending.sender.send(result);
    } else {
        println!(
            "[PERMISSION] Late response for {}: already timed out or resolved.",
            id
        );
    }
}

async fn cleanup_id(id: &str) {
    let mut registry = REGISTRY.lock().await;
    registry.remove(id);
}
