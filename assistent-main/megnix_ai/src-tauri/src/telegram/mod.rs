// src-tauri/src/telegram/mod.rs
//
// Native Telegram MTProto integration using grammers-client.
// Provides a TelegramManager that handles authentication, session persistence,
// background update reception, and tool execution for AI-driven interactions.

pub mod connector;

use anyhow::{anyhow, Context, Result};
use base64::{prelude::BASE64_STANDARD, Engine};
use grammers_client::client::{LoginToken, PasswordToken};
use grammers_client::{Client, SenderPool, SignInError};
use grammers_session::{
    types::{ChannelState, DcOption, PeerId, PeerInfo, UpdateState, UpdatesState},
    BoxFuture, Session, SessionData,
};
use parking_lot::Mutex as ParkingMutex;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tauri::Emitter;
use tokio::sync::Mutex as TokioMutex;
use tokio_util::sync::CancellationToken;

use crate::security::credentials::{SecretStore, WindowsSecretStore};

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

const TELEGRAM_APP_ID: &str = "desktop-assistant/telegram";
const TELEGRAM_SESSION_KEY: &str = "telegram_session";

// ---------------------------------------------------------------------------
// Status State Machine
// ---------------------------------------------------------------------------

/// Represents the current Telegram connection state.
/// Transitions: Disconnected → Connecting → AwaitingCode → (AwaitingPassword) → Connected
///                                                                              ↕ Error
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "status", content = "data")]
pub enum TelegramStatus {
    Disconnected,
    Connecting,
    AwaitingCode {
        phone: String,
    },
    AwaitingPassword {
        hint: Option<String>,
    },
    Connected {
        first_name: String,
        username: Option<String>,
        phone: String,
        user_id: i64,
    },
    Error {
        message: String,
    },
}

impl Default for TelegramStatus {
    fn default() -> Self {
        Self::Disconnected
    }
}

// ---------------------------------------------------------------------------
// Custom Thread-Safe Session Wrapper
// ---------------------------------------------------------------------------

#[derive(Clone)]
pub struct MySession {
    pub data: Arc<ParkingMutex<SessionData>>,
}

impl MySession {
    pub fn new(data: SessionData) -> Self {
        Self {
            data: Arc::new(ParkingMutex::new(data)),
        }
    }
}

impl Session for MySession {
    type Error = std::convert::Infallible;

    fn home_dc_id(&self) -> Result<i32, Self::Error> {
        Ok(self.data.lock().home_dc)
    }

    fn set_home_dc_id(&self, dc_id: i32) -> BoxFuture<'_, Result<(), Self::Error>> {
        let this = self.clone();
        Box::pin(async move {
            this.data.lock().home_dc = dc_id;
            Ok(())
        })
    }

    fn dc_option(&self, dc_id: i32) -> Result<Option<DcOption>, Self::Error> {
        Ok(self.data.lock().dc_options.get(&dc_id).cloned())
    }

    fn set_dc_option(&self, dc_option: &DcOption) -> BoxFuture<'_, Result<(), Self::Error>> {
        let this = self.clone();
        let dc_option = dc_option.clone();
        Box::pin(async move {
            this.data.lock().dc_options.insert(dc_option.id, dc_option);
            Ok(())
        })
    }

    fn peer(&self, peer: PeerId) -> BoxFuture<'_, Result<Option<PeerInfo>, Self::Error>> {
        let this = self.clone();
        Box::pin(async move { Ok(this.data.lock().peer_infos.get(&peer).cloned()) })
    }

    fn cache_peer(&self, peer: &PeerInfo) -> BoxFuture<'_, Result<(), Self::Error>> {
        let this = self.clone();
        let peer = peer.clone();
        Box::pin(async move {
            let mut data = this.data.lock();
            data.peer_infos
                .entry(peer.id())
                .or_insert_with(|| peer.clone())
                .extend_info(&peer);
            Ok(())
        })
    }

    fn updates_state(&self) -> BoxFuture<'_, Result<UpdatesState, Self::Error>> {
        let this = self.clone();
        Box::pin(async move { Ok(this.data.lock().updates_state.clone()) })
    }

    fn set_update_state(&self, update: UpdateState) -> BoxFuture<'_, Result<(), Self::Error>> {
        let this = self.clone();
        Box::pin(async move {
            let mut data = this.data.lock();
            match update {
                UpdateState::All(updates_state) => {
                    data.updates_state = updates_state;
                }
                UpdateState::Primary { pts, date, seq } => {
                    data.updates_state.pts = pts;
                    data.updates_state.date = date;
                    data.updates_state.seq = seq;
                }
                UpdateState::Secondary { qts } => {
                    data.updates_state.qts = qts;
                }
                UpdateState::Channel { id, pts } => {
                    data.updates_state.channels.retain(|c| c.id != id);
                    data.updates_state.channels.push(ChannelState { id, pts });
                }
            }
            Ok(())
        })
    }
}

// ---------------------------------------------------------------------------
// Serializable Session Data Representation
// ---------------------------------------------------------------------------

#[derive(Serialize, Deserialize)]
pub struct SerializableSessionData {
    pub home_dc: i32,
    pub dc_options: std::collections::HashMap<i32, DcOption>,
    pub peer_infos: std::collections::HashMap<PeerId, PeerInfo>,
    pub updates_state: UpdatesState,
}

impl From<&SessionData> for SerializableSessionData {
    fn from(s: &SessionData) -> Self {
        Self {
            home_dc: s.home_dc,
            dc_options: s.dc_options.iter().map(|(k, v)| (*k, v.clone())).collect(),
            peer_infos: s.peer_infos.iter().map(|(k, v)| (*k, v.clone())).collect(),
            updates_state: s.updates_state.clone(),
        }
    }
}

impl Into<SessionData> for SerializableSessionData {
    fn into(self) -> SessionData {
        SessionData {
            home_dc: self.home_dc,
            dc_options: self.dc_options.into_iter().collect(),
            peer_infos: self.peer_infos.into_iter().collect(),
            updates_state: self.updates_state,
        }
    }
}

// ---------------------------------------------------------------------------
// Secure Split Session Store
// ---------------------------------------------------------------------------

pub struct SecureSplitSessionStore {
    metadata_file_path: std::path::PathBuf,
}

impl SecureSplitSessionStore {
    pub fn new() -> Self {
        let metadata_file_path = crate::app_paths::app_data_dir().join("telegram_metadata.json");
        Self { metadata_file_path }
    }

    pub fn save_session(&self, data: &SessionData) -> Result<()> {
        // Convert to serializable format
        let serializable = SerializableSessionData::from(data);
        let mut val = serde_json::to_value(&serializable)?;

        // Attach current api_id to detect future credential changes
        if let Ok(api_id) = TelegramManager::api_id() {
            val["api_id"] = serde_json::json!(api_id);
        }

        // 1. Extract all auth keys from data.dc_options
        let mut auth_keys = std::collections::HashMap::new();
        if let Some(dc_options) = val.get_mut("dc_options").and_then(|d| d.as_object_mut()) {
            for (dc_id_str, dc_opt_val) in dc_options.iter_mut() {
                if let Some(dc_opt_obj) = dc_opt_val.as_object_mut() {
                    if let Some(auth_key_val) = dc_opt_obj.remove("auth_key") {
                        if !auth_key_val.is_null() {
                            auth_keys.insert(dc_id_str.clone(), auth_key_val);
                        }
                    }
                }
            }
        }

        // 2. Save auth keys securely in OS Keyring
        let store = WindowsSecretStore;
        let keys_json = serde_json::to_string(&auth_keys)?;
        store.save(TELEGRAM_APP_ID, TELEGRAM_SESSION_KEY, &keys_json)?;

        // 3. Save the remaining metadata (without auth keys) to the JSON file in app_data_dir
        let metadata_json = serde_json::to_string(&val)?;
        std::fs::write(&self.metadata_file_path, metadata_json)?;

        Ok(())
    }

    pub fn load_session(&self) -> Result<Option<SessionData>> {
        // 1. If metadata file doesn't exist, return None
        if !self.metadata_file_path.exists() {
            return Ok(None);
        }

        // 2. Read and deserialize metadata into serde_json::Value
        let metadata_json = std::fs::read_to_string(&self.metadata_file_path)?;
        let mut val: serde_json::Value = serde_json::from_str(&metadata_json)?;

        // Auto-detect Telegram API ID change or removal in .env:
        if let Ok(current_api_id) = TelegramManager::api_id() {
            if let Some(saved_api_id) = val.get("api_id").and_then(|v| v.as_i64()) {
                if saved_api_id != current_api_id as i64 {
                    tracing::warn!(
                        "[TELEGRAM] Telegram API ID changed in .env (stored: {}, current: {}). Automatically purging stale session.",
                        saved_api_id,
                        current_api_id
                    );
                    let _ = self.clear_session();
                    return Ok(None);
                }
            }
        } else {
            tracing::warn!("[TELEGRAM] Telegram API credentials not configured in .env — clearing stale local session.");
            let _ = self.clear_session();
            return Ok(None);
        }

        // 3. Load auth keys from OS Keyring and put them back in the JSON Value
        let store = WindowsSecretStore;
        if let Some(keys_json) = store.load(TELEGRAM_APP_ID, TELEGRAM_SESSION_KEY)? {
            let auth_keys: std::collections::HashMap<String, serde_json::Value> =
                serde_json::from_str(&keys_json)?;
            if let Some(dc_options) = val.get_mut("dc_options").and_then(|d| d.as_object_mut()) {
                for (dc_id_str, dc_opt_val) in dc_options.iter_mut() {
                    if let Some(auth_key_val) = auth_keys.get(dc_id_str) {
                        if let Some(dc_opt_obj) = dc_opt_val.as_object_mut() {
                            dc_opt_obj.insert("auth_key".to_string(), auth_key_val.clone());
                        }
                    }
                }
            }
        }

        // 4. Deserialize the final value into SessionData
        let serializable: SerializableSessionData = serde_json::from_value(val)?;
        let data: SessionData = serializable.into();
        Ok(Some(data))
    }

    pub fn clear_session(&self) -> Result<()> {
        let store = WindowsSecretStore;
        let _ = store.delete(TELEGRAM_APP_ID, TELEGRAM_SESSION_KEY);
        if self.metadata_file_path.exists() {
            let _ = std::fs::remove_file(&self.metadata_file_path);
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// TelegramManager
// ---------------------------------------------------------------------------

pub struct TelegramManager {
    /// Current authentication/connection status.
    pub status: Arc<TokioMutex<TelegramStatus>>,
    /// The active grammers Client (None when disconnected).
    client: Arc<TokioMutex<Option<Client>>>,
    /// The active custom session instance.
    session_handle: Arc<TokioMutex<Option<MySession>>>,
    /// Cached login token from request_login_code (rate-limited, must not re-request).
    login_token: Arc<TokioMutex<Option<LoginToken>>>,
    /// Cached 2FA password token.
    password_token: Arc<TokioMutex<Option<PasswordToken>>>,
    /// Cancellation token for the background update loop.
    update_cancel: Arc<TokioMutex<Option<CancellationToken>>>,
    /// The updates receiver handle
    updates_rx: Arc<
        TokioMutex<
            Option<tokio::sync::mpsc::UnboundedReceiver<grammers_session::updates::UpdatesLike>>,
        >,
    >,
}

impl TelegramManager {
    pub fn new() -> Self {
        Self {
            status: Arc::new(TokioMutex::new(TelegramStatus::Disconnected)),
            client: Arc::new(TokioMutex::new(None)),
            session_handle: Arc::new(TokioMutex::new(None)),
            login_token: Arc::new(TokioMutex::new(None)),
            password_token: Arc::new(TokioMutex::new(None)),
            update_cancel: Arc::new(TokioMutex::new(None)),
            updates_rx: Arc::new(TokioMutex::new(None)),
        }
    }

    /// Read the current status (cheap clone).
    pub async fn get_status(&self) -> TelegramStatus {
        self.status.lock().await.clone()
    }

    // -------------------------------------------------------------------
    // Environment helpers
    // -------------------------------------------------------------------

    fn api_id() -> Result<i32> {
        std::env::var("MEGNIX_TELEGRAM_API_ID")
            .or_else(|_| std::env::var("TELEGRAM_API_ID"))
            .context("MEGNIX_TELEGRAM_API_ID not set in environment")?
            .parse::<i32>()
            .context("MEGNIX_TELEGRAM_API_ID must be a valid integer")
    }

    fn api_hash() -> Result<String> {
        let hash = std::env::var("MEGNIX_TELEGRAM_API_HASH")
            .or_else(|_| std::env::var("TELEGRAM_API_HASH"))
            .context("MEGNIX_TELEGRAM_API_HASH not set in environment")?;
        if hash.is_empty() || hash == "your_telegram_api_hash" {
            return Err(anyhow!("MEGNIX_TELEGRAM_API_HASH is not configured"));
        }
        Ok(hash)
    }

    /// Returns true if Telegram API credentials are configured in the environment.
    pub fn is_configured() -> bool {
        Self::api_id().is_ok() && Self::api_hash().is_ok()
    }

    // -------------------------------------------------------------------
    // Client construction
    // -------------------------------------------------------------------

    async fn build_client(&self, session_data: SessionData) -> Result<(Client, MySession)> {
        let api_id = Self::api_id()?;
        let api_hash = Self::api_hash()?;

        let session = MySession::new(session_data);
        let pool =
            SenderPool::with_configuration(Arc::new(session.clone()), api_id, Default::default());

        let runner = pool.runner;
        let handle = pool.handle;
        let rx = pool.updates;

        // Spawn runner task in the background
        tokio::spawn(async move {
            runner.run().await;
        });

        // Store updates receiver
        {
            let mut ur = self.updates_rx.lock().await;
            *ur = Some(rx);
        }

        // Grammers-client v0.10 configures itself through default or with_configuration
        let config = grammers_client::client::ClientConfiguration {
            retry_policy: Box::new(grammers_client::client::AutoSleep {
                threshold: std::time::Duration::from_secs(60),
                io_errors_as_flood_of: Some(std::time::Duration::from_secs(1)),
            }),
            auto_cache_peers: true,
        };

        let client = Client::with_configuration(handle, config);

        Ok((client, session))
    }

    // -------------------------------------------------------------------
    // Authentication flow
    // -------------------------------------------------------------------

    /// Step 1: Request a login code for the given phone number.
    /// Transitions: Disconnected → Connecting → AwaitingCode
    pub async fn request_code(&self, phone: &str) -> Result<()> {
        {
            let mut s = self.status.lock().await;
            *s = TelegramStatus::Connecting;
        }

        let session_data = SessionData::default();
        let (client, my_session) = match self.build_client(session_data).await {
            Ok(res) => res,
            Err(e) => {
                let mut s = self.status.lock().await;
                *s = TelegramStatus::Error {
                    message: format!("Connection failed: {}", e),
                };
                return Err(e);
            }
        };

        let api_hash = Self::api_hash()?;
        let token = match client.request_login_code(phone, &api_hash).await {
            Ok(t) => t,
            Err(e) => {
                let mut s = self.status.lock().await;
                *s = TelegramStatus::Error {
                    message: format!("Failed to request code: {}", e),
                };
                return Err(anyhow!("Failed to request login code: {}", e));
            }
        };

        // Store client, token and session for the next step
        {
            let mut c = self.client.lock().await;
            *c = Some(client);
        }
        {
            let mut sh = self.session_handle.lock().await;
            *sh = Some(my_session);
        }
        {
            let mut t = self.login_token.lock().await;
            *t = Some(token);
        }
        {
            let mut s = self.status.lock().await;
            *s = TelegramStatus::AwaitingCode {
                phone: phone.to_string(),
            };
        }

        println!("[TELEGRAM] Login code requested for phone");
        Ok(())
    }

    /// Step 2: Submit the verification code received via SMS/Telegram.
    /// Transitions: AwaitingCode → Connected OR AwaitingPassword
    pub async fn submit_code(&self, code: &str) -> Result<()> {
        let client_guard = self.client.lock().await;
        let client = client_guard
            .as_ref()
            .ok_or_else(|| anyhow!("No active client — call request_code first"))?;

        let token = {
            let mut t = self.login_token.lock().await;
            t.take()
                .ok_or_else(|| anyhow!("No login token — call request_code first"))?
        };

        match client.sign_in(&token, code).await {
            Ok(user) => {
                // Sign-in successful — save session and transition to Connected
                if let Some(my_session) = &*self.session_handle.lock().await {
                    let store = SecureSplitSessionStore::new();
                    let session_data = &*my_session.data.lock();
                    let _ = store.save_session(session_data);
                }

                let first_name = user.first_name().unwrap_or("User").to_string();
                let username = user.username().map(|u| u.to_string());
                let phone = user.phone().unwrap_or("").to_string();
                let user_id = user.id().bare_id_unchecked();

                {
                    let mut s = self.status.lock().await;
                    *s = TelegramStatus::Connected {
                        first_name,
                        username,
                        phone,
                        user_id,
                    };
                }

                println!("[TELEGRAM] Successfully signed in");
                Ok(())
            }
            Err(SignInError::PasswordRequired(pwd_token)) => {
                let hint = pwd_token.hint().map(|h| h.to_string());
                {
                    let mut pt = self.password_token.lock().await;
                    *pt = Some(pwd_token);
                }
                {
                    let mut s = self.status.lock().await;
                    *s = TelegramStatus::AwaitingPassword { hint };
                }

                println!("[TELEGRAM] 2FA password required");
                Ok(())
            }
            Err(SignInError::InvalidCode) => {
                // Restore login token in case user wants to retry
                {
                    let mut t = self.login_token.lock().await;
                    *t = Some(token);
                }
                Err(anyhow!(
                    "Invalid verification code. Please try again with the correct code."
                ))
            }
            Err(e) => {
                let mut s = self.status.lock().await;
                *s = TelegramStatus::Error {
                    message: format!("Sign-in failed: {}", e),
                };
                Err(anyhow!("Sign-in failed: {}", e))
            }
        }
    }

    /// Step 3 (optional): Submit the 2FA password.
    /// Transitions: AwaitingPassword → Connected
    pub async fn submit_password(&self, password: &str) -> Result<()> {
        let client_guard = self.client.lock().await;
        let client = client_guard
            .as_ref()
            .ok_or_else(|| anyhow!("No active client"))?;

        let pwd_token = {
            let mut pt = self.password_token.lock().await;
            pt.take()
                .ok_or_else(|| anyhow!("No password token — unexpected state"))?
        };

        match client.check_password(pwd_token, password.as_bytes()).await {
            Ok(user) => {
                if let Some(my_session) = &*self.session_handle.lock().await {
                    let store = SecureSplitSessionStore::new();
                    let session_data = &*my_session.data.lock();
                    let _ = store.save_session(session_data);
                }

                let first_name = user.first_name().unwrap_or("User").to_string();
                let username = user.username().map(|u| u.to_string());
                let phone = user.phone().unwrap_or("").to_string();
                let user_id = user.id().bare_id_unchecked();

                {
                    let mut s = self.status.lock().await;
                    *s = TelegramStatus::Connected {
                        first_name,
                        username,
                        phone,
                        user_id,
                    };
                }

                println!("[TELEGRAM] 2FA authentication successful");
                Ok(())
            }
            Err(e) => Err(anyhow!("2FA password incorrect: {}", e)),
        }
    }

    /// Disconnect locally: stop background tasks, remove local session, set Disconnected.
    /// Does NOT revoke the Telegram server-side authorization.
    pub async fn disconnect_local(&self) -> Result<()> {
        // 1. Cancel background update loop
        self.stop_update_loop().await;

        // 2. Drop the client & session handle
        {
            let mut c = self.client.lock().await;
            *c = None;
        }
        {
            let mut sh = self.session_handle.lock().await;
            *sh = None;
        }
        {
            let mut ur = self.updates_rx.lock().await;
            *ur = None;
        }

        // 3. Clear transient auth tokens
        {
            let mut t = self.login_token.lock().await;
            *t = None;
        }
        {
            let mut pt = self.password_token.lock().await;
            *pt = None;
        }

        // 4. Remove saved session from OS credential store & app data dir
        let store = SecureSplitSessionStore::new();
        store.clear_session()?;

        // 5. Set status
        {
            let mut s = self.status.lock().await;
            *s = TelegramStatus::Disconnected;
        }

        println!("[TELEGRAM] Disconnected locally");
        Ok(())
    }

    /// Logout and revoke: explicitly terminate the Telegram authorization server-side,
    /// then clean up locally.
    pub async fn logout_and_revoke(&self) -> Result<()> {
        // Attempt server-side logout first
        {
            let client_guard = self.client.lock().await;
            if let Some(client) = client_guard.as_ref() {
                if let Err(e) = client.sign_out().await {
                    eprintln!(
                        "[TELEGRAM] Server-side logout failed (proceeding with local cleanup): {}",
                        e
                    );
                } else {
                    println!("[TELEGRAM] Server-side authorization revoked");
                }
            }
        }

        // Then clean up locally
        self.disconnect_local().await
    }

    // -------------------------------------------------------------------
    // Session restoration (called at startup)
    // -------------------------------------------------------------------

    /// Attempt to restore a previously saved Telegram session.
    /// Returns Ok(true) if session was restored and is valid.
    /// Returns Ok(false) if no session exists.
    /// Returns Err if session exists but is invalid/revoked.
    pub async fn try_restore_session(&self) -> Result<bool> {
        if !Self::is_configured() {
            println!("[TELEGRAM] API credentials not configured, skipping session restore");
            return Ok(false);
        }

        let store = SecureSplitSessionStore::new();
        let session_data = match store.load_session()? {
            Some(s) => s,
            None => {
                println!("[TELEGRAM] No saved session found");
                return Ok(false);
            }
        };

        println!("[TELEGRAM] Found saved session, attempting restore...");

        {
            let mut s = self.status.lock().await;
            *s = TelegramStatus::Connecting;
        }

        let (client, my_session) = match self.build_client(session_data).await {
            Ok(res) => res,
            Err(e) => {
                eprintln!("[TELEGRAM] Session restore connection failed: {}", e);
                let _ = store.clear_session();
                let mut s = self.status.lock().await;
                *s = TelegramStatus::Disconnected;
                return Err(e);
            }
        };

        // Check if the session is still authorized
        match client.is_authorized().await {
            Ok(true) => {
                // Session is valid — get user info
                match client.get_me().await {
                    Ok(user) => {
                        let first_name = user.first_name().unwrap_or("User").to_string();
                        let username = user.username().map(|u| u.to_string());
                        let phone = user.phone().unwrap_or("").to_string();
                        let user_id = user.id().bare_id_unchecked();

                        {
                            let mut c = self.client.lock().await;
                            *c = Some(client);
                        }
                        {
                            let mut sh = self.session_handle.lock().await;
                            *sh = Some(my_session);
                        }
                        {
                            let mut s = self.status.lock().await;
                            *s = TelegramStatus::Connected {
                                first_name: first_name.clone(),
                                username: username.clone(),
                                phone,
                                user_id,
                            };
                        }

                        println!(
                            "[TELEGRAM] Session restored — logged in as {} (@{})",
                            first_name,
                            username.as_deref().unwrap_or("none")
                        );
                        Ok(true)
                    }
                    Err(e) => {
                        eprintln!("[TELEGRAM] Failed to get user info after restore: {}", e);
                        let _ = store.clear_session();
                        let mut s = self.status.lock().await;
                        *s = TelegramStatus::Disconnected;
                        Err(anyhow!("Session restore failed: {}", e))
                    }
                }
            }
            Ok(false) => {
                println!("[TELEGRAM] Saved session is no longer authorized (revoked)");
                let _ = store.clear_session();
                let mut s = self.status.lock().await;
                *s = TelegramStatus::Disconnected;
                Ok(false)
            }
            Err(e) => {
                eprintln!("[TELEGRAM] Authorization check failed: {}", e);
                let mut s = self.status.lock().await;
                *s = TelegramStatus::Error {
                    message: format!("Network error during session restore: {}", e),
                };
                Err(anyhow!("Authorization check failed: {}", e))
            }
        }
    }

    // -------------------------------------------------------------------
    // Background update loop
    // -------------------------------------------------------------------

    /// Start the background update reception loop.
    /// Must be called after successful authentication/session restore.
    pub async fn start_update_loop(&self, app: tauri::AppHandle) {
        self.stop_update_loop().await;

        let cancel = CancellationToken::new();
        {
            let mut uc = self.update_cancel.lock().await;
            *uc = Some(cancel.clone());
        }

        let client = {
            let c = self.client.lock().await;
            c.clone()
        };

        let updates_rx_opt = {
            let mut rx = self.updates_rx.lock().await;
            rx.take()
        };

        let (Some(client), Some(updates_rx)) = (client, updates_rx_opt) else {
            eprintln!("[TELEGRAM] Cannot start update loop — client or updates receiver missing");
            return;
        };

        let status = self.status.clone();
        let client_arc = self.client.clone();

        tokio::spawn(async move {
            println!("[TELEGRAM] Background update loop started");

            let stream_result = client
                .stream_updates(
                    updates_rx,
                    grammers_client::client::UpdatesConfiguration::default(),
                )
                .await;

            let mut stream = match stream_result {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("[TELEGRAM] Failed to initialize update stream: {}", e);
                    return;
                }
            };

            loop {
                tokio::select! {
                    _ = cancel.cancelled() => {
                        println!("[TELEGRAM] Update loop cancelled");
                        break;
                    }
                    update_res = stream.next() => {
                        match update_res {
                            Ok(update) => {
                                Self::handle_update(&update, &app);
                            }
                            Err(e) => {
                                let err_str = format!("{}", e);
                                eprintln!("[TELEGRAM] Update loop error: {}", err_str);

                                if err_str.contains("AUTH_KEY_UNREGISTERED")
                                    || err_str.contains("SESSION_REVOKED")
                                    || err_str.contains("USER_DEACTIVATED")
                                {
                                    eprintln!("[TELEGRAM] Session revoked/deactivated — disconnecting");
                                    let store = SecureSplitSessionStore::new();
                                    let _ = store.clear_session();
                                    let mut s = status.lock().await;
                                    *s = TelegramStatus::Error {
                                        message: "Telegram session was revoked. Please reconnect.".to_string(),
                                    };
                                    {
                                        let mut c = client_arc.lock().await;
                                        *c = None;
                                    }
                                    let _ = app.emit("telegram-status-changed", ());
                                    break;
                                }

                                if err_str.contains("FLOOD_WAIT") {
                                    let wait_secs = err_str
                                        .split("FLOOD_WAIT_")
                                        .nth(1)
                                        .and_then(|s| s.chars().take_while(|c| c.is_ascii_digit()).collect::<String>().parse::<u64>().ok())
                                        .unwrap_or(30);
                                    eprintln!("[TELEGRAM] FLOOD_WAIT: sleeping {}s", wait_secs);
                                    tokio::time::sleep(std::time::Duration::from_secs(wait_secs)).await;
                                    continue;
                                }

                                tokio::time::sleep(std::time::Duration::from_secs(5)).await;
                            }
                        }
                    }
                }
            }

            println!("[TELEGRAM] Background update loop ended");
        });
    }

    /// Stop the background update loop.
    async fn stop_update_loop(&self) {
        let mut uc = self.update_cancel.lock().await;
        if let Some(cancel) = uc.take() {
            cancel.cancel();
            println!("[TELEGRAM] Update loop cancellation requested");
        }
    }

    /// Process a single Telegram update.
    /// For v1: logging only. Normal messages are NOT routed to the AI pipeline.
    fn handle_update(update: &grammers_client::update::Update, _app: &tauri::AppHandle) {
        match update {
            grammers_client::update::Update::NewMessage(msg) if !msg.outgoing() => {
                println!("[TELEGRAM] Incoming message from chat (not routed to AI)");
            }
            _ => {}
        }
    }

    // -------------------------------------------------------------------
    // AI Tool execution methods
    // -------------------------------------------------------------------

    /// Get the active client or return a descriptive error.
    async fn require_client(&self) -> Result<Client> {
        let c = self.client.lock().await;
        c.clone()
            .ok_or_else(|| anyhow!("Telegram is not connected. Please connect your account first."))
    }

    /// List recent chats/dialogs.
    pub async fn get_chats(&self, limit: usize) -> Result<serde_json::Value> {
        let client = self.require_client().await?;
        let mut dialogs = client.iter_dialogs();
        let mut results = Vec::new();
        let mut count = 0;

        while let Some(dialog) = dialogs.next().await? {
            if count >= limit {
                break;
            }
            let chat = dialog.peer;
            results.push(serde_json::json!({
                "id": chat.id().bare_id_unchecked(),
                "name": chat.name().unwrap_or("Unnamed").to_string(),
                "type": match &chat {
                    grammers_client::peer::Peer::User(_) => "user",
                    grammers_client::peer::Peer::Group(_) => "group",
                    grammers_client::peer::Peer::Channel(_) => "channel",
                },
            }));
            count += 1;
        }

        Ok(serde_json::json!({ "chats": results, "count": count }))
    }

    /// Get messages from a specific chat by ID.
    pub async fn get_messages(&self, chat_id: i64, limit: usize) -> Result<serde_json::Value> {
        let client = self.require_client().await?;

        // Resolve the chat
        let chat = self.resolve_chat_by_id(&client, chat_id).await?;

        let chat_ref = chat
            .to_ref()
            .await
            .map_err(|e| anyhow!("Failed to get peer ref: {}", e))?
            .ok_or_else(|| anyhow!("Failed to resolve peer reference"))?;

        let mut messages = client.iter_messages(chat_ref);
        let mut results = Vec::new();
        let mut count = 0;

        while let Some(msg) = messages.next().await? {
            if count >= limit {
                break;
            }
            results.push(serde_json::json!({
                "id": msg.id(),
                "date": msg.date().to_string(),
                "text": msg.text().to_string(),
                "sender_id": msg.sender().map(|s| s.id().bare_id_unchecked()),
                "sender_name": msg.sender().and_then(|s| s.name().map(|n| n.to_string())),
                "outgoing": msg.outgoing(),
            }));
            count += 1;
        }

        Ok(serde_json::json!({ "messages": results, "count": count }))
    }

    /// Search chats by name (human-friendly resolution).
    pub async fn search_chats(&self, query: &str) -> Result<serde_json::Value> {
        let client = self.require_client().await?;
        let mut dialogs = client.iter_dialogs();
        let mut results = Vec::new();
        let query_lower = query.to_lowercase();

        while let Some(dialog) = dialogs.next().await? {
            let chat = dialog.peer;
            if let Some(chat_name) = chat.name() {
                let name_lower = chat_name.to_lowercase();
                if name_lower.contains(&query_lower) {
                    results.push(serde_json::json!({
                        "id": chat.id().bare_id_unchecked(),
                        "name": chat_name.to_string(),
                        "type": match &chat {
                            grammers_client::peer::Peer::User(_) => "user",
                            grammers_client::peer::Peer::Group(_) => "group",
                            grammers_client::peer::Peer::Channel(_) => "channel",
                        },
                    }));
                }
            }
        }

        Ok(serde_json::json!({ "matches": results, "count": results.len() }))
    }

    /// Send a text message. Supports human-friendly recipient names.
    pub async fn send_message(&self, recipient: &str, text: &str) -> Result<serde_json::Value> {
        let client = self.require_client().await?;
        let chat = self.resolve_recipient(&client, recipient).await?;

        let chat_ref = chat
            .to_ref()
            .await
            .map_err(|e| anyhow!("Failed to get peer ref: {}", e))?
            .ok_or_else(|| anyhow!("Failed to resolve peer reference"))?;

        client.send_message(chat_ref, text).await?;
        // Save session
        if let Some(my_session) = &*self.session_handle.lock().await {
            let store = SecureSplitSessionStore::new();
            let session_data = &*my_session.data.lock();
            let _ = store.save_session(session_data);
        }

        Ok(serde_json::json!({
            "success": true,
            "chat_name": chat.name().unwrap_or("Unnamed").to_string(),
            "chat_id": chat.id().bare_id_unchecked(),
        }))
    }

    /// Send a photo with optional caption.
    pub async fn send_photo(
        &self,
        recipient: &str,
        path: &str,
        caption: Option<&str>,
    ) -> Result<serde_json::Value> {
        let client = self.require_client().await?;
        let chat = self.resolve_recipient(&client, recipient).await?;

        let chat_ref = chat
            .to_ref()
            .await
            .map_err(|e| anyhow!("Failed to get peer ref: {}", e))?
            .ok_or_else(|| anyhow!("Failed to resolve peer reference"))?;

        let uploaded = client.upload_file(path).await?;
        let mut input_message = grammers_client::message::InputMessage::new().photo(uploaded);
        if let Some(cap) = caption {
            input_message = input_message.text(cap);
        }

        client.send_message(chat_ref, input_message).await?;
        // Save session
        if let Some(my_session) = &*self.session_handle.lock().await {
            let store = SecureSplitSessionStore::new();
            let session_data = &*my_session.data.lock();
            let _ = store.save_session(session_data);
        }

        Ok(serde_json::json!({
            "success": true,
            "chat_name": chat.name().unwrap_or("Unnamed").to_string(),
        }))
    }

    /// Send a file attachment.
    pub async fn send_file(&self, recipient: &str, path: &str) -> Result<serde_json::Value> {
        let client = self.require_client().await?;
        let chat = self.resolve_recipient(&client, recipient).await?;

        let chat_ref = chat
            .to_ref()
            .await
            .map_err(|e| anyhow!("Failed to get peer ref: {}", e))?
            .ok_or_else(|| anyhow!("Failed to resolve peer reference"))?;

        let uploaded = client.upload_file(path).await?;
        let input_message = grammers_client::message::InputMessage::new().document(uploaded);

        client.send_message(chat_ref, input_message).await?;
        // Save session
        if let Some(my_session) = &*self.session_handle.lock().await {
            let store = SecureSplitSessionStore::new();
            let session_data = &*my_session.data.lock();
            let _ = store.save_session(session_data);
        }

        Ok(serde_json::json!({
            "success": true,
            "chat_name": chat.name().unwrap_or("Unnamed").to_string(),
        }))
    }

    // -------------------------------------------------------------------
    // Recipient resolution helpers
    // -------------------------------------------------------------------

    /// Resolve a chat by numeric ID.
    async fn resolve_chat_by_id(
        &self,
        client: &Client,
        chat_id: i64,
    ) -> Result<grammers_client::peer::Peer> {
        let mut dialogs = client.iter_dialogs();
        while let Some(dialog) = dialogs.next().await? {
            if dialog.peer.id().bare_id_unchecked() == chat_id {
                return Ok(dialog.peer.clone());
            }
        }
        Err(anyhow!("Chat with ID {} not found", chat_id))
    }

    /// Resolve a recipient by name or numeric ID string.
    /// Supports human-friendly names like "Rahul" or "@username".
    async fn resolve_recipient(
        &self,
        client: &Client,
        recipient: &str,
    ) -> Result<grammers_client::peer::Peer> {
        // If it's a numeric ID, try direct resolution
        if let Ok(id) = recipient.parse::<i64>() {
            return self.resolve_chat_by_id(client, id).await;
        }

        // Strip @ prefix for username searches
        let search_term = recipient.trim_start_matches('@').to_lowercase();

        let mut dialogs = client.iter_dialogs();
        let mut matches = Vec::new();

        while let Some(dialog) = dialogs.next().await? {
            let chat = dialog.peer;
            if let Some(chat_name) = chat.name() {
                let name_lower = chat_name.to_lowercase();

                // Exact username match (highest priority)
                if let grammers_client::peer::Peer::User(user) = &chat {
                    if let Some(username) = user.username() {
                        if username.to_lowercase() == search_term {
                            return Ok(chat.clone());
                        }
                    }
                }

                // Name contains match
                if name_lower.contains(&search_term) || search_term.contains(&name_lower) {
                    matches.push(chat.clone());
                }
            }
        }

        match matches.len() {
            0 => Err(anyhow!(
                "No Telegram chat found matching '{}'. The user must be in your recent conversations.",
                recipient
            )),
            1 => Ok(matches.into_iter().next().unwrap()),
            _ => {
                let match_names: Vec<String> = matches
                    .iter()
                    .map(|c| format!("{} (ID: {})", c.name().unwrap_or("Unnamed"), c.id().bare_id_unchecked()))
                    .collect();
                Err(anyhow!(
                    "Multiple chats match '{}': {}. Please be more specific or use the chat ID.",
                    recipient,
                    match_names.join(", ")
                ))
            }
        }
    }
}
