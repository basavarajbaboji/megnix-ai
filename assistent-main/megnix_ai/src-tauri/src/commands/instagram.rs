// src-tauri/src/commands/instagram.rs
//
// Tauri commands for the Instagram connection flow & direct operations.

use crate::AppState;
use tokio::sync::Mutex;

#[tauri::command]
pub async fn get_instagram_status(
    state: tauri::State<'_, Mutex<AppState>>,
) -> Result<serde_json::Value, String> {
    let instagram_manager = {
        let state_lock = state.lock().await;
        state_lock.instagram_manager.clone()
    };

    let status = instagram_manager.get_status().await;
    let (connected, username, full_name, pk) = match &status {
        crate::instagram::InstagramStatus::Connected { username, full_name, pk, .. } => {
            (true, Some(username.clone()), Some(full_name.clone()), Some(pk.clone()))
        }
        _ => (false, None, None, None),
    };

    Ok(serde_json::json!({
        "connected": connected,
        "status": status,
        "username": username,
        "full_name": full_name,
        "pk": pk,
    }))
}

#[tauri::command]
pub async fn login_instagram(
    username: String,
    password: String,
    state: tauri::State<'_, Mutex<AppState>>,
    app: tauri::AppHandle,
) -> Result<serde_json::Value, String> {
    let instagram_manager = {
        let state_lock = state.lock().await;
        state_lock.instagram_manager.clone()
    };

    instagram_manager
        .login(&username, &password, Some(app))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn login_instagram_session(
    session_id: String,
    state: tauri::State<'_, Mutex<AppState>>,
    app: tauri::AppHandle,
) -> Result<serde_json::Value, String> {
    let instagram_manager = {
        let state_lock = state.lock().await;
        state_lock.instagram_manager.clone()
    };

    instagram_manager
        .login_with_session_id(&session_id, Some(app))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn submit_instagram_2fa(
    code: String,
    two_factor_identifier: String,
    state: tauri::State<'_, Mutex<AppState>>,
) -> Result<serde_json::Value, String> {
    let instagram_manager = {
        let state_lock = state.lock().await;
        state_lock.instagram_manager.clone()
    };

    instagram_manager
        .submit_2fa(&code, &two_factor_identifier)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn submit_instagram_checkpoint(
    code: String,
    state: tauri::State<'_, Mutex<AppState>>,
) -> Result<serde_json::Value, String> {
    let instagram_manager = {
        let state_lock = state.lock().await;
        state_lock.instagram_manager.clone()
    };

    instagram_manager
        .submit_checkpoint(&code)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn disconnect_instagram_account(
    state: tauri::State<'_, Mutex<AppState>>,
) -> Result<(), String> {
    let instagram_manager = {
        let state_lock = state.lock().await;
        state_lock.instagram_manager.clone()
    };

    instagram_manager
        .disconnect()
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_instagram_inbox(
    state: tauri::State<'_, Mutex<AppState>>,
    limit: Option<usize>,
) -> Result<serde_json::Value, String> {
    let instagram_manager = {
        let state_lock = state.lock().await;
        state_lock.instagram_manager.clone()
    };

    instagram_manager
        .get_direct_inbox(limit.unwrap_or(20))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn send_instagram_dm(
    state: tauri::State<'_, Mutex<AppState>>,
    recipient: String,
    text: String,
) -> Result<serde_json::Value, String> {
    let instagram_manager = {
        let state_lock = state.lock().await;
        state_lock.instagram_manager.clone()
    };

    instagram_manager
        .send_direct_message(&recipient, &text)
        .await
        .map_err(|e| e.to_string())
}
