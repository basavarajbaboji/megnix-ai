use crate::security::hwid::get_hardware_fingerprint;
use crate::security::token::{verify_token, TokenState};
use parking_lot::RwLock;
use reqwest;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use tauri::Manager;
use tokio::time::{sleep, Duration};

#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub enum LicenseState {
    Active,
    Quarantined,
    Missing,
    Expired,
    Suspended,
    Tampered,
    HardBanned,
}

pub struct LicenseManager {
    trust_score: Arc<RwLock<i32>>,
    banned_by_server: Arc<RwLock<bool>>,
    soft_ban_unlocks_at: Arc<RwLock<Option<u64>>>,
    quarantined: Arc<RwLock<bool>>,
    reason: Arc<RwLock<String>>,
    current_hwid: String,
    token_path: PathBuf,
}

lazy_static::lazy_static! {
    pub static ref LICENSE_MANAGER: Arc<LicenseManager> = Arc::new(LicenseManager::new());
}

impl LicenseManager {
    pub fn new() -> Self {
        let mut path = dirs::data_local_dir().unwrap_or_else(|| std::env::temp_dir());
        path.push("MegnixAI");
        let _ = fs::create_dir_all(&path);
        path.push("license.jwt");

        Self {
            trust_score: Arc::new(RwLock::new(100)), // start optimistic, evaluated immediately
            banned_by_server: Arc::new(RwLock::new(false)),
            soft_ban_unlocks_at: Arc::new(RwLock::new(None)),
            quarantined: Arc::new(RwLock::new(false)),
            reason: Arc::new(RwLock::new(String::new())),
            current_hwid: get_hardware_fingerprint(),
            token_path: path,
        }
    }

    fn get_saved_token(&self) -> Result<String, String> {
        fs::read_to_string(&self.token_path).map_err(|e| e.to_string())
    }

    pub fn get_state(&self) -> LicenseState {
        let is_banned = *self.banned_by_server.read();
        let score = *self.trust_score.read();
        let is_quarantined = *self.quarantined.read();

        // If we don't even have a token stored
        if self.get_saved_token().is_err() {
            return LicenseState::Missing;
        }

        if is_banned {
            if score == 0 {
                return LicenseState::HardBanned;
            }
            return LicenseState::Suspended;
        }

        if is_quarantined {
            return LicenseState::Quarantined;
        }

        // Extremely low score implies tampering or hardware clone
        if score <= 20 {
            return LicenseState::Tampered;
        } else if score <= 80 {
            // Suspended or expired (we'll assume suspended/expired tarpit logic here)
            return LicenseState::Expired;
        }

        LicenseState::Active
    }

    pub fn get_soft_ban_unlock_time(&self) -> Option<u64> {
        *self.soft_ban_unlocks_at.read()
    }

    pub fn get_license_reason(&self) -> String {
        self.reason.read().clone()
    }

    pub fn adjust_score(&self, delta: i32) {
        let mut score = self.trust_score.write();
        *score = (*score + delta).clamp(0, 100);
    }

    /// Reads token from local encrypted storage and validates it, adjusting the trust score.
    pub fn load_and_verify(&self) {
        if let Ok(raw_token) = self.get_saved_token() {
            println!("[LICENSE] Verifying saved token...");
            match verify_token(&raw_token, &self.current_hwid) {
                Ok((state, payload)) => {
                    println!(
                        "[LICENSE] Verification result state: {:?}, payload: {:?}",
                        state, payload
                    );
                    match state {
                        TokenState::Valid => {
                            let is_q = *self.quarantined.read();
                            *self.trust_score.write() = if is_q { 85 } else { 100 };
                            println!(
                                "[LICENSE] Token is VALID. Trust score: {}",
                                *self.trust_score.read()
                            );
                        }
                        TokenState::Expired => {
                            let is_lifetime =
                                payload.license_id.to_uppercase().contains("LIFETIME");
                            if is_lifetime {
                                // LIFETIME licenses: token expiry just means the 90-day
                                // rotation window passed. Keep engine active and let the
                                // background refresh loop fetch a new token.
                                let current = *self.trust_score.read();
                                if current > 85 {
                                    // First expiry detection — nudge score down slightly
                                    // but stay well above the 80 lock threshold.
                                    *self.trust_score.write() = 90;
                                }
                                println!(
                                    "[LICENSE] LIFETIME token rotation window expired. \
                                     Engine stays ACTIVE (score: {}). Background refresh will renew.",
                                    *self.trust_score.read()
                                );
                            } else {
                                // Subscription licenses: expired means expired.
                                self.adjust_score(-20);
                                println!(
                                    "[LICENSE] Token is EXPIRED. Current score: {}",
                                    *self.trust_score.read()
                                );
                            }
                        }
                        TokenState::InvalidSignature => {
                            self.adjust_score(-80);
                            println!(
                                "[LICENSE] Token has INVALID SIGNATURE. Current score: {}",
                                *self.trust_score.read()
                            );
                        }
                        TokenState::HardwareMismatch => {
                            self.adjust_score(-100);
                            println!(
                                "[LICENSE] Token has HARDWARE MISMATCH. Current score: {}",
                                *self.trust_score.read()
                            );
                        }
                    }
                }
                Err(e) => {
                    self.adjust_score(-40);
                    println!(
                        "[LICENSE] Token verification error: {}. Current score: {}",
                        e,
                        *self.trust_score.read()
                    );
                }
            }
        } else {
            // No token found (first run or unactivated)
            self.adjust_score(-100);
            println!(
                "[LICENSE] No saved token found. Score: {}",
                *self.trust_score.read()
            );
        }
    }

    pub fn reset_activation_state(&self) {
        *self.banned_by_server.write() = false;
        *self.soft_ban_unlocks_at.write() = None;
        *self.quarantined.write() = false;
        *self.trust_score.write() = 100;
        println!("[LICENSE] Activation state reset to default (unlocked, score 100).");
    }

    pub fn save_token(&self, raw_token: &str) -> Result<(), String> {
        fs::write(&self.token_path, raw_token).map_err(|e| e.to_string())
    }

    /// Opportunistic silent validation in the background.
    pub async fn background_refresh_loop(self: Arc<Self>, app_handle: tauri::AppHandle) {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(10))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());

        println!("[LICENSE] Background refresh loop started.");
        let mut last_version_check: Option<std::time::Instant> = None;

        loop {
            let api_url = crate::MEGNIX_CONFIG.license_api_url();
            let has_token = self.get_saved_token().is_ok();
            let is_local_default =
                api_url.contains("127.0.0.1") || api_url.contains("localhost");

            // 1. Independent update check (once an hour; skip localhost noise when unactivated)
            let now_instant = std::time::Instant::now();
            let run_version_check = (!is_local_default || has_token)
                && match last_version_check {
                    None => true,
                    Some(last) => now_instant.duration_since(last) > Duration::from_secs(3600),
                };

            if run_version_check {
                last_version_check = Some(now_instant);
                println!(
                    "[UPDATE] Checking version at {}/api/version",
                    api_url
                );
                let version_url = format!("{}/api/version", api_url);
                match client
                    .get(&version_url)
                    .header("X-Megnix-Client", crate::MEGNIX_CONFIG.client_identifier)
                    .send()
                    .await
                {
                    Ok(resp) => {
                        if resp.status().is_success() {
                            #[derive(serde::Deserialize)]
                            struct VersionResponse {
                                latest: String,
                                minimum: String,
                                maintenance: bool,
                            }
                            if let Ok(v_resp) = resp.json::<VersionResponse>().await {
                                println!("[UPDATE] Version check successful: latest={}, minimum={}, maintenance={}", v_resp.latest, v_resp.minimum, v_resp.maintenance);
                                let current_version = env!("CARGO_PKG_VERSION");
                                if current_version != v_resp.latest {
                                    println!("[UPDATE] A new version is available: {}. Current version: {}", v_resp.latest, current_version);
                                }
                                if v_resp.maintenance {
                                    println!("[UPDATE] Server is under maintenance.");
                                }
                            }
                        }
                    }
                    Err(e) => {
                        println!("[UPDATE] Version check failed: {}", e);
                    }
                }
            }

            // 2. License refresh (checks every 30 seconds for remote status changes)
            if let Ok(raw_token) = self.get_saved_token() {
                println!("[LICENSE] Found saved token, attempting background verify...");
                if let Ok((_state, payload)) = verify_token(&raw_token, &self.current_hwid) {
                    let request_body = serde_json::json!({
                        "license_id": payload.license_id,
                        "device_id": payload.device_id,
                        "parent_activation_id": payload.parent_activation_id,
                        "nickname": crate::security::hwid::get_device_nickname(),
                        "app_version": env!("CARGO_PKG_VERSION")
                    });

                    let mut attempt = 1;
                    let response_result;

                    loop {
                        println!(
                            "[LICENSE] Pinging server at {}/api/license/refresh (attempt {})",
                            api_url,
                            attempt
                        );
                        let req_res = client
                            .post(&format!(
                                "{}/api/license/refresh",
                                api_url
                            ))
                            .header("X-Megnix-Client", crate::MEGNIX_CONFIG.client_identifier)
                            .json(&request_body)
                            .send()
                            .await;

                        match req_res {
                            Ok(res) => {
                                response_result = Some(Ok(res));
                                break;
                            }
                            Err(e) => {
                                if attempt < 2 {
                                    println!("[LICENSE] Network ping failed: {}. Retrying in 2 seconds...", e);
                                    attempt += 1;
                                    sleep(Duration::from_secs(2)).await;
                                } else {
                                    response_result = Some(Err(e));
                                    break;
                                }
                            }
                        }
                    }

                    match response_result {
                        Some(Ok(response)) => {
                            println!(
                                "[LICENSE] Server responded with status: {}",
                                response.status()
                            );
                            if response.status().is_success() {
                                // Server accepted this device — clear ALL ban/suspension flags
                                let was_banned = *self.banned_by_server.read();
                                *self.banned_by_server.write() = false;
                                *self.soft_ban_unlocks_at.write() = None;

                                // Check for quarantine status
                                if let Some(status_header) =
                                    response.headers().get("x-device-status")
                                {
                                    if let Ok(status_str) = status_header.to_str() {
                                        if status_str == "quarantined" {
                                            println!("[LICENSE] Device is quarantined! Keeping active, showing dashboard label.");
                                            *self.quarantined.write() = true;
                                            *self.trust_score.write() = 85;

                                            let q_reason = response
                                                .headers()
                                                .get("x-device-status-reason")
                                                .and_then(|h| h.to_str().ok())
                                                .unwrap_or(
                                                    "System has been quarantined by administrator.",
                                                );
                                            *self.reason.write() = q_reason.to_string();

                                            // Directly show the banner on the main window
                                            if let Some(main_win) =
                                                app_handle.get_webview_window("main")
                                            {
                                                let _ = main_win.eval("(function(){ var b = document.getElementById('quarantine-banner'); if(b) b.style.display = 'flex'; })();");
                                            }
                                        } else {
                                            *self.quarantined.write() = false;
                                            *self.trust_score.write() = 100;
                                            *self.reason.write() = String::new();
                                            // Directly hide the banner on the main window
                                            if let Some(main_win) =
                                                app_handle.get_webview_window("main")
                                            {
                                                let _ = main_win.eval("(function(){ var b = document.getElementById('quarantine-banner'); if(b) b.style.display = 'none'; })();");
                                            }
                                        }
                                    }
                                } else {
                                    // No special status header — device is fully active
                                    *self.quarantined.write() = false;
                                    *self.trust_score.write() = 100;
                                    *self.reason.write() = String::new();
                                }

                                if let Ok(new_token) = response.text().await {
                                    println!("[LICENSE] Received new token, saving.");
                                    let _ = self.save_token(&new_token);
                                    self.load_and_verify();
                                }

                                // If we were previously banned, redirect back to main dashboard
                                if was_banned {
                                    println!("[LICENSE] Ban lifted by server! Redirecting back to dashboard.");
                                    if let Some(main_win) = app_handle.get_webview_window("main") {
                                        let _ = main_win.eval("window.location.replace('/');");
                                    }
                                    if let Some(widget_win) =
                                        app_handle.get_webview_window("floating-bar")
                                    {
                                        let _ = widget_win.show();
                                    }
                                }
                            } else if response.status() == 403 {
                                // Server explicitly rejected - abuse/invalid/revoked license on server side
                                if let Ok(err_text) = response.text().await {
                                    println!("[LICENSE] 403 response: {}", err_text);

                                    let mut locked = false;
                                    // Parse JSON if possible
                                    if let Ok(json) =
                                        serde_json::from_str::<serde_json::Value>(&err_text)
                                    {
                                        if let Some(err_type) =
                                            json.get("error").and_then(|v| v.as_str())
                                        {
                                            let ban_reason = json
                                                .get("reason")
                                                .and_then(|v| v.as_str())
                                                .unwrap_or("Access revoked by administrator.");
                                            *self.reason.write() = ban_reason.to_string();

                                            if err_type == "hard_ban" {
                                                println!(
                                                    "[LICENSE] HARD BAN DETECTED! Updating state."
                                                );
                                                *self.banned_by_server.write() = true;
                                                *self.soft_ban_unlocks_at.write() = None;
                                                self.adjust_score(-100);
                                                locked = true;
                                            } else if err_type == "soft_ban" {
                                                println!(
                                                    "[LICENSE] SOFT BAN DETECTED! Updating state."
                                                );
                                                *self.banned_by_server.write() = true;
                                                if let Some(unlocks_at) =
                                                    json.get("unlocks_at").and_then(|v| v.as_u64())
                                                {
                                                    *self.soft_ban_unlocks_at.write() =
                                                        Some(unlocks_at);
                                                }
                                                // Adjust score to put it in Suspended range but not 0
                                                *self.trust_score.write() = 60;
                                                locked = true;
                                            } else {
                                                // Any other error (unrecognized device identity, invalid license, deleted license, etc.)
                                                println!("[LICENSE] SERVER REJECTION: {}. Locking license.", err_type);
                                                *self.banned_by_server.write() = true;
                                                *self.soft_ban_unlocks_at.write() = None;
                                                self.adjust_score(-100); // instant lock
                                                let _ = fs::remove_file(&self.token_path); // delete local token to force re-activation
                                                locked = true;
                                            }
                                        }
                                    }

                                    if !locked {
                                        // Fallback lock for non-JSON or other 403 rejections (e.g. cloudflare block or custom server rejection)
                                        println!(
                                            "[LICENSE] General 403 rejection. Locking license."
                                        );
                                        *self.banned_by_server.write() = true;
                                        *self.soft_ban_unlocks_at.write() = None;
                                        self.adjust_score(-100);
                                        let _ = fs::remove_file(&self.token_path);
                                        // delete local token
                                    }

                                    // Handle UI based on ban type
                                    let is_soft_ban = self.soft_ban_unlocks_at.read().is_some();

                                    if is_soft_ban {
                                        // Soft ban: Stay on main dashboard, show timer overlay
                                        println!("[LICENSE] Soft ban: showing timer overlay on main dashboard.");
                                        if let Some(main_win) =
                                            app_handle.get_webview_window("main")
                                        {
                                            if let Some(unlock_ts) =
                                                *self.soft_ban_unlocks_at.read()
                                            {
                                                let js = format!(
                                                    "(function(){{ \
                                                        var existing = document.getElementById('softban-overlay'); \
                                                        if(existing) return; \
                                                        var ov = document.createElement('div'); \
                                                        ov.id = 'softban-overlay'; \
                                                        ov.style.cssText = 'position:fixed;top:0;left:0;width:100%;height:100%;background:rgba(0,0,0,0.85);z-index:9999999;display:flex;flex-direction:column;align-items:center;justify-content:center;font-family:system-ui,sans-serif;color:#fff;'; \
                                                        ov.innerHTML = '<div style=\"font-size:1.5rem;font-weight:700;margin-bottom:12px;color:#ff9800;\">⏳ Temporarily Blocked</div><div style=\"font-size:0.95rem;color:#ccc;margin-bottom:24px;\">You are temporarily blocked from using the app.</div><div id=\"softban-timer\" style=\"font-size:2.5rem;font-weight:bold;font-variant-numeric:tabular-nums;color:#ff9800;\"></div>'; \
                                                        document.body.appendChild(ov); \
                                                        var unlockAt = {}; \
                                                        var tick = function(){{ \
                                                            var now = Math.floor(Date.now()/1000); \
                                                            var diff = unlockAt - now; \
                                                            if(diff <= 0){{ location.reload(); return; }} \
                                                            var h = Math.floor(diff/3600); var m = Math.floor((diff%3600)/60); var s = diff%60; \
                                                            document.getElementById('softban-timer').textContent = String(h).padStart(2,'0')+'h '+String(m).padStart(2,'0')+'m '+String(s).padStart(2,'0')+'s'; \
                                                        }}; \
                                                        tick(); setInterval(tick, 1000); \
                                                    }})();", unlock_ts
                                                );
                                                let _ = main_win.eval(&js);
                                            }
                                        }
                                        if let Some(widget_win) =
                                            app_handle.get_webview_window("floating-bar")
                                        {
                                            let _ = widget_win.hide();
                                        }
                                    } else {
                                        println!("[LICENSE] License revoked or banned. Opening subscription settings.");
                                        if let Some(main_win) =
                                            app_handle.get_webview_window("main")
                                        {
                                            let _ = main_win.show();
                                            let _ = main_win.unminimize();
                                            let _ = main_win.set_focus();
                                            let js = "if (window.openSubscriptionSettings) { window.openSubscriptionSettings(); }";
                                            let _ = main_win.eval(js);
                                        }
                                        if let Some(widget_win) =
                                            app_handle.get_webview_window("floating-bar")
                                        {
                                            let _ = widget_win.hide();
                                        }
                                    }
                                }
                            }
                        }
                        Some(Err(e)) => {
                            let reason = if e.is_timeout() {
                                "Timeout"
                            } else {
                                "Network error"
                            };
                            println!(
                                "\nLicense refresh failed\n\nReason:\n{}\n\nRetry:\nNo\n\nUsing cached license.\n",
                                reason
                            );
                        }
                        None => {}
                    }
                } else {
                    println!("[LICENSE] verify_token failed in background loop!");
                }
            } else {
                println!("[LICENSE] No saved token found in background loop.");
            }

            // Sleep for 12 hours between license refresh checks
            sleep(Duration::from_secs(12 * 3600)).await;
        }
    }
}

pub fn get_license_state() -> LicenseState {
    LICENSE_MANAGER.get_state()
}

pub fn get_soft_ban_unlock_time() -> Option<u64> {
    LICENSE_MANAGER.get_soft_ban_unlock_time()
}

/// Backend license guard — call at the top of any critical Tauri command.
/// Returns Ok(()) if the device is Active or Missing (Free Local-First Tier),
/// Err with a message if banned/locked/tampered.
pub fn require_active_license() -> Result<(), String> {
    let state = get_license_state();
    match state {
        LicenseState::Active | LicenseState::Quarantined | LicenseState::Missing => Ok(()),
        LicenseState::HardBanned
        | LicenseState::Suspended
        | LicenseState::Tampered
        | LicenseState::Expired => {
            println!(
                "[SECURITY] Backend license guard blocked operation. State: {:?}",
                state
            );
            Err(format!(
                "SYSTEM LOCKED: Operations blocked by licensing backend ({:?}).",
                state
            ))
        }
    }
}

pub fn init_licensing(app_handle: tauri::AppHandle) {
    LICENSE_MANAGER.load_and_verify();

    // Spawn background task
    let manager_clone = LICENSE_MANAGER.clone();
    tauri::async_runtime::spawn(async move {
        manager_clone.background_refresh_loop(app_handle).await;
    });
}
