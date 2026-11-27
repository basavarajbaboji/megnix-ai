// src-tauri/src/commands/telegram.rs
//
// Tauri commands for the Telegram MTProto connection flow.
// These are the frontend-facing entry points for the multi-step auth process.

use crate::AppState;
use tokio::sync::Mutex;

#[tauri::command]
pub async fn get_telegram_status(
    state: tauri::State<'_, Mutex<AppState>>,
) -> Result<serde_json::Value, String> {
    let telegram_manager = {
        let state_lock = state.lock().await;
        state_lock.telegram_manager.clone()
    };

    let status = telegram_manager.get_status().await;
    let configured = crate::telegram::TelegramManager::is_configured();

    let (connected, first_name, username, phone) = match &status {
        crate::telegram::TelegramStatus::Connected {
            first_name,
            username,
            phone,
            ..
        } => (
            true,
            Some(first_name.clone()),
            username.clone(),
            Some(phone.clone()),
        ),
        _ => (false, None, None, None),
    };

    Ok(serde_json::json!({
        "connected": connected,
        "configured": configured,
        "status": status,
        "firstName": first_name,
        "username": username,
        "phone": phone,
    }))
}

#[tauri::command]
pub async fn request_telegram_code(
    state: tauri::State<'_, Mutex<AppState>>,
    phone: String,
) -> Result<(), String> {
    let telegram_manager = {
        let state_lock = state.lock().await;
        state_lock.telegram_manager.clone()
    };

    telegram_manager
        .request_code(&phone)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn submit_telegram_code(
    state: tauri::State<'_, Mutex<AppState>>,
    code: String,
    app: tauri::AppHandle,
) -> Result<(), String> {
    let telegram_manager = {
        let state_lock = state.lock().await;
        state_lock.telegram_manager.clone()
    };

    telegram_manager
        .submit_code(&code)
        .await
        .map_err(|e| e.to_string())?;

    // If now connected, start the background update loop
    let current_status = telegram_manager.get_status().await;
    if matches!(
        current_status,
        crate::telegram::TelegramStatus::Connected { .. }
    ) {
        telegram_manager.start_update_loop(app).await;
    }

    Ok(())
}

#[tauri::command]
pub async fn submit_telegram_password(
    state: tauri::State<'_, Mutex<AppState>>,
    password: String,
    app: tauri::AppHandle,
) -> Result<(), String> {
    let telegram_manager = {
        let state_lock = state.lock().await;
        state_lock.telegram_manager.clone()
    };

    telegram_manager
        .submit_password(&password)
        .await
        .map_err(|e| e.to_string())?;

    // Start the background update loop after successful auth
    telegram_manager.start_update_loop(app).await;

    Ok(())
}

#[tauri::command]
pub async fn disconnect_telegram_account(
    state: tauri::State<'_, Mutex<AppState>>,
) -> Result<(), String> {
    let telegram_manager = {
        let state_lock = state.lock().await;
        state_lock.telegram_manager.clone()
    };

    // Local disconnect only — does NOT revoke server-side auth
    telegram_manager
        .disconnect_local()
        .await
        .map_err(|e| e.to_string())
}
