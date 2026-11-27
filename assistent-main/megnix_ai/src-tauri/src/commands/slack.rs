// src-tauri/src/commands/slack.rs
//
// Tauri commands for Slack workspace connection management.

use crate::AppState;
use tokio::sync::Mutex;

#[tauri::command]
pub async fn connect_slack_account(
    state: tauri::State<'_, Mutex<AppState>>,
    token: String,
    app_token: Option<String>,
) -> Result<serde_json::Value, String> {
    let manager = {
        let state_lock = state.lock().await;
        state_lock.slack_manager.clone()
    };
    manager.connect(token, app_token).await
}

#[tauri::command]
pub async fn disconnect_slack_account(
    state: tauri::State<'_, Mutex<AppState>>,
) -> Result<(), String> {
    let manager = {
        let state_lock = state.lock().await;
        state_lock.slack_manager.clone()
    };
    manager.disconnect().await
}

#[tauri::command]
pub async fn get_slack_status(
    state: tauri::State<'_, Mutex<AppState>>,
) -> Result<serde_json::Value, String> {
    let manager = {
        let state_lock = state.lock().await;
        state_lock.slack_manager.clone()
    };
    let status = manager.get_status().await;
    Ok(serde_json::to_value(&status).unwrap_or_default())
}
