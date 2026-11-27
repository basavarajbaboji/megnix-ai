// src-tauri/src/commands/discord.rs
//
// Tauri commands for Discord Bot connection management.

use crate::AppState;
use tokio::sync::Mutex;

#[tauri::command]
pub async fn connect_discord_bot(
    state: tauri::State<'_, Mutex<AppState>>,
    token: String,
) -> Result<serde_json::Value, String> {
    let manager = {
        let state_lock = state.lock().await;
        state_lock.discord_manager.clone()
    };
    manager.connect(token).await
}

#[tauri::command]
pub async fn disconnect_discord_account(
    state: tauri::State<'_, Mutex<AppState>>,
) -> Result<(), String> {
    let manager = {
        let state_lock = state.lock().await;
        state_lock.discord_manager.clone()
    };
    manager.disconnect().await
}

#[tauri::command]
pub async fn get_discord_status(
    state: tauri::State<'_, Mutex<AppState>>,
) -> Result<serde_json::Value, String> {
    let manager = {
        let state_lock = state.lock().await;
        state_lock.discord_manager.clone()
    };
    let status = manager.get_status().await;
    Ok(serde_json::to_value(&status).unwrap_or_default())
}
