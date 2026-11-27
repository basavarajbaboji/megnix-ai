// src-tauri/src/commands/whatsapp.rs
//
// Tauri commands for the WhatsApp Multi-Device connection flow & direct operations.

use crate::AppState;
use tokio::sync::Mutex;

#[tauri::command]
pub async fn get_whatsapp_status(
    state: tauri::State<'_, Mutex<AppState>>,
) -> Result<serde_json::Value, String> {
    let whatsapp_manager = {
        let state_lock = state.lock().await;
        state_lock.whatsapp_manager.clone()
    };

    let status = whatsapp_manager.get_status().await;
    let (connected, name, phone, qr, code) = match &status {
        crate::whatsapp::WhatsAppStatus::Connected { name, phone, .. } => {
            (true, Some(name.clone()), Some(phone.clone()), None, None)
        }
        crate::whatsapp::WhatsAppStatus::AwaitingScan { qr_data_url } => {
            (false, None, None, Some(qr_data_url.clone()), None)
        }
        crate::whatsapp::WhatsAppStatus::AwaitingPairingCode { code, phone } => {
            (false, None, Some(phone.clone()), None, Some(code.clone()))
        }
        _ => (false, None, None, None, None),
    };

    Ok(serde_json::json!({
        "connected": connected,
        "status": status,
        "name": name,
        "phone": phone,
        "qr": qr,
        "pairing_code": code,
    }))
}

#[tauri::command]
pub async fn start_whatsapp_auth(
    state: tauri::State<'_, Mutex<AppState>>,
    app: tauri::AppHandle,
) -> Result<(), String> {
    let whatsapp_manager = {
        let state_lock = state.lock().await;
        state_lock.whatsapp_manager.clone()
    };

    whatsapp_manager
        .start_auth(Some(app))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn request_whatsapp_pairing_code(
    phone: String,
    state: tauri::State<'_, Mutex<AppState>>,
    app: tauri::AppHandle,
) -> Result<serde_json::Value, String> {
    let whatsapp_manager = {
        let state_lock = state.lock().await;
        state_lock.whatsapp_manager.clone()
    };

    whatsapp_manager
        .request_pairing_code(&phone, Some(app))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn disconnect_whatsapp_account(
    state: tauri::State<'_, Mutex<AppState>>,
) -> Result<(), String> {
    let whatsapp_manager = {
        let state_lock = state.lock().await;
        state_lock.whatsapp_manager.clone()
    };

    whatsapp_manager
        .disconnect()
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_whatsapp_chats(
    state: tauri::State<'_, Mutex<AppState>>,
    limit: Option<usize>,
) -> Result<serde_json::Value, String> {
    let whatsapp_manager = {
        let state_lock = state.lock().await;
        state_lock.whatsapp_manager.clone()
    };

    whatsapp_manager
        .get_chats(limit.unwrap_or(20))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn send_whatsapp_message(
    state: tauri::State<'_, Mutex<AppState>>,
    recipient: String,
    text: String,
) -> Result<serde_json::Value, String> {
    let whatsapp_manager = {
        let state_lock = state.lock().await;
        state_lock.whatsapp_manager.clone()
    };

    whatsapp_manager
        .send_message(&recipient, &text)
        .await
        .map_err(|e| e.to_string())
}
