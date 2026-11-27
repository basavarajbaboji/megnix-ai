// src-tauri/src/microsoft/auth.rs
use crate::microsoft::errors::{MicrosoftError, Result};
use crate::microsoft::state::{MicrosoftServices, MicrosoftStatus, SharedMicrosoftState};
use crate::security::credentials::{MicrosoftTokens, WindowsSecretStore};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD as BASE64, Engine as _};
use rand::{thread_rng, Rng};
use reqwest::header::{ACCEPT, AUTHORIZATION};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;
use url::Url;

const MICROSOFT_AUTH_URL: &str = "https://login.microsoftonline.com/common/oauth2/v2.0/authorize";
const MICROSOFT_TOKEN_URL: &str = "https://login.microsoftonline.com/common/oauth2/v2.0/token";
const MICROSOFT_USERINFO_URL: &str = "https://graph.microsoft.com/v1.0/me";
const BASE_SCOPES: [&str; 4] = ["openid", "email", "profile", "User.Read"];
const OAUTH_WAIT_TIMEOUT: Duration = Duration::from_secs(180);

pub struct Pkce {
    pub verifier: String,
    pub challenge: String,
}

#[derive(Debug, Deserialize)]
struct TokenResponse {
    access_token: Option<String>,
    expires_in: Option<u64>,
    refresh_token: Option<String>,
    scope: Option<String>,
    error: Option<String>,
    error_description: Option<String>,
}

// UserInfoResponse struct removed, using serde_json::Value for flexibility

impl Pkce {
    pub fn new() -> Self {
        let mut rng = thread_rng();
        let verifier_bytes: Vec<u8> = (0..32).map(|_| rng.gen::<u8>()).collect();
        let verifier = BASE64.encode(&verifier_bytes);

        let mut hasher = Sha256::new();
        hasher.update(verifier.as_bytes());
        let challenge = BASE64.encode(hasher.finalize());

        Self {
            verifier,
            challenge,
        }
    }
}

pub fn is_microsoft_oauth_configured() -> bool {
    microsoft_client_id().is_ok()
}

pub async fn start_oauth_flow(
    state: SharedMicrosoftState,
    app: tauri::AppHandle,
    cancel_token: CancellationToken,
) -> Result<()> {
    let client_id = microsoft_client_id()?;
    let selected_services = {
        let mut m_state = state.lock().await;
        if !m_state.selected_services.any_enabled() {
            return Err(MicrosoftError::AuthError(
                "Select at least one Microsoft service before connecting.".into(),
            ));
        }

        m_state.update(MicrosoftStatus::Connecting);
        m_state.selected_services.clone()
    };

    let pkce = Pkce::new();
    let csrf_state = BASE64.encode(thread_rng().gen::<[u8; 16]>());
    let requested_scopes = build_scope_list(&selected_services);

    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .map_err(|e| MicrosoftError::AuthError(format!("Failed to bind port: {}", e)))?;
    let redirect_uri = format!("http://localhost:{}", listener.local_addr().unwrap().port());

    let mut auth_url = Url::parse(MICROSOFT_AUTH_URL).unwrap();
    {
        let mut query = auth_url.query_pairs_mut();
        query.append_pair("client_id", &client_id);
        query.append_pair("redirect_uri", &redirect_uri);
        query.append_pair("response_type", "code");
        query.append_pair("scope", &requested_scopes.join(" "));
        query.append_pair("code_challenge", &pkce.challenge);
        query.append_pair("code_challenge_method", "S256");
        query.append_pair("state", &csrf_state);
        // prompt=consent is useful to always show the consent screen
        query.append_pair("prompt", "consent");
    }

    let auth_url_str = auth_url.to_string();
    {
        let mut m_state = state.lock().await;
        m_state.update(MicrosoftStatus::AwaitingBrowser {
            url: auth_url_str.clone(),
        });
    }

    use tauri_plugin_opener::OpenerExt;
    app.opener()
        .open_url(auth_url_str, None::<&str>)
        .map_err(|e| MicrosoftError::AuthError(format!("Failed to open browser: {}", e)))?;

    let accept_result = tokio::select! {
        _ = cancel_token.cancelled() => {
            return Err(MicrosoftError::Cancelled);
        }
        _ = tokio::time::sleep(OAUTH_WAIT_TIMEOUT) => {
            return Err(MicrosoftError::AuthError("Microsoft sign-in timed out.".into()));
        }
        result = listener.accept() => result
            .map_err(|e| MicrosoftError::AuthError(format!("Accept failed: {}", e)))?,
    };
    let (mut socket, _) = accept_result;

    let mut buffer = [0; 4096];
    let n = socket
        .read(&mut buffer)
        .await
        .map_err(|e| MicrosoftError::AuthError(format!("Failed to read redirect: {}", e)))?;
    let request = String::from_utf8_lossy(&buffer[..n]);

    let (code, received_state) = match parse_redirect_params(&request) {
        Ok(result) => result,
        Err(err) => {
            let _ = socket
                .write_all(render_oauth_result_page(false, &err.to_string()).as_bytes())
                .await;
            return Err(err);
        }
    };
    if received_state != csrf_state {
        let _ = socket
            .write_all(
                render_oauth_result_page(
                    false,
                    "Microsoft sign-in failed because the security state did not match.",
                )
                .as_bytes(),
            )
            .await;
        return Err(MicrosoftError::AuthError("CSRF state mismatch".into()));
    }

    let exchange_result = exchange_code_for_tokens(
        code,
        pkce.verifier,
        redirect_uri,
        requested_scopes,
        client_id,
        state,
    )
    .await;

    match &exchange_result {
        Ok(_) => {
            let _ = socket
                .write_all(
                    render_oauth_result_page(
                        true,
                        "Microsoft connection completed. You can close this window and return to the desktop app.",
                    )
                    .as_bytes(),
                )
                .await;
        }
        Err(err) => {
            let _ = socket
                .write_all(render_oauth_result_page(false, &err.to_string()).as_bytes())
                .await;
        }
    }

    exchange_result
}

pub async fn sync_saved_session(state: SharedMicrosoftState) -> Result<()> {
    let store = WindowsSecretStore;
    let Some(mut tokens) = store
        .load_microsoft_tokens()
        .map_err(|e| MicrosoftError::StorageError(e.to_string()))?
    else {
        let mut m_state = state.lock().await;
        if matches!(
            m_state.status,
            MicrosoftStatus::Connected { .. } | MicrosoftStatus::Refreshing
        ) {
            m_state.clear_connection();
        }
        return Ok(());
    };

    // Auto-detect client ID change or deletion in .env:
    if let Ok(current_client_id) = microsoft_client_id() {
        if let Some(ref saved_client_id) = tokens.client_id {
            if !saved_client_id.is_empty() && saved_client_id != &current_client_id {
                tracing::warn!(
                    "[MICROSOFT] Microsoft Client ID changed in .env (stored: {}, current: {}). Automatically purging stale tokens.",
                    saved_client_id,
                    current_client_id
                );
                let _ = disconnect(state.clone()).await;
                return Ok(());
            }
        }
    } else {
        // MICROSOFT_CLIENT_ID was removed from .env
        tracing::warn!("[MICROSOFT] MICROSOFT_CLIENT_ID not found in .env — disconnecting stored session.");
        let _ = disconnect(state.clone()).await;
        return Ok(());
    }

    if tokens.should_refresh() {
        match refresh_tokens(tokens, state.clone()).await {
            Ok(refreshed) => {
                tokens = refreshed;
            }
            Err(err) => {
                tracing::warn!(
                    "[MICROSOFT] Failed to refresh saved session ({}) — clearing stale credentials.",
                    err
                );
                let _ = disconnect(state.clone()).await;
                return Ok(());
            }
        }
    }

    hydrate_state_from_tokens(state, tokens, true).await
}

pub async fn get_valid_tokens(state: SharedMicrosoftState) -> Result<MicrosoftTokens> {
    let store = WindowsSecretStore;
    let tokens = store
        .load_microsoft_tokens()
        .map_err(|e| MicrosoftError::StorageError(e.to_string()))?
        .ok_or_else(|| MicrosoftError::TokenError("Microsoft account is not connected.".into()))?;

    // Auto-detect client ID change or deletion in .env:
    if let Ok(current_client_id) = microsoft_client_id() {
        if let Some(ref saved_client_id) = tokens.client_id {
            if !saved_client_id.is_empty() && saved_client_id != &current_client_id {
                tracing::warn!(
                    "[MICROSOFT] Microsoft Client ID changed in .env. Purging stale tokens."
                );
                let _ = disconnect(state.clone()).await;
                return Err(MicrosoftError::TokenError(
                    "Microsoft Client ID changed in .env. Please reconnect your account.".into(),
                ));
            }
        }
    }

    if tokens.should_refresh() {
        refresh_tokens(tokens, state).await
    } else {
        Ok(tokens)
    }
}

pub async fn disconnect(state: SharedMicrosoftState) -> Result<()> {
    let store = WindowsSecretStore;
    if let Err(err) = store.clear_microsoft_tokens() {
        let message = err.to_string();
        if !message.contains("No matching entry found") {
            return Err(MicrosoftError::StorageError(message));
        }
    }

    let mut m_state = state.lock().await;
    m_state.clear_connection();
    Ok(())
}

fn microsoft_client_id() -> Result<String> {
    std::env::var("MICROSOFT_CLIENT_ID").map_err(|_| {
        MicrosoftError::AuthError(
            "Missing MICROSOFT_CLIENT_ID in src-tauri/.env for Microsoft OAuth.".into(),
        )
    })
}

fn build_scope_list(selected_services: &MicrosoftServices) -> Vec<String> {
    // For Microsoft, we need offline_access to get a refresh token
    let mut scopes = BASE_SCOPES
        .iter()
        .map(|scope| scope.to_string())
        .collect::<Vec<_>>();
    scopes.push("offline_access".to_string());
    scopes.extend(
        selected_services
            .requested_scopes()
            .into_iter()
            .map(str::to_string),
    );
    scopes
}

fn parse_redirect_params(request: &str) -> Result<(String, String)> {
    let first_line = request
        .lines()
        .next()
        .ok_or_else(|| MicrosoftError::AuthError("Empty request".into()))?;
    let path = first_line
        .split_whitespace()
        .nth(1)
        .ok_or_else(|| MicrosoftError::AuthError("Invalid request line".into()))?;
    let url = Url::parse(&format!("http://localhost{}", path))
        .map_err(|_| MicrosoftError::AuthError("Failed to parse redirect URL".into()))?;

    let params: HashMap<_, _> = url.query_pairs().into_owned().collect();
    if let Some(error) = params.get("error") {
        return Err(MicrosoftError::AuthError(format!(
            "Microsoft authorization failed: {}",
            error
        )));
    }

    let code = params
        .get("code")
        .cloned()
        .ok_or_else(|| MicrosoftError::AuthError("No code in redirect".into()))?;
    let state = params
        .get("state")
        .cloned()
        .ok_or_else(|| MicrosoftError::AuthError("No state in redirect".into()))?;

    Ok((code, state))
}

async fn exchange_code_for_tokens(
    code: String,
    verifier: String,
    redirect_uri: String,
    requested_scopes: Vec<String>,
    client_id: String,
    state: SharedMicrosoftState,
) -> Result<()> {
    let client = reqwest::Client::new();
    let mut params = vec![
        ("client_id", client_id.as_str().to_string()),
        ("code", code.as_str().to_string()),
        ("code_verifier", verifier.as_str().to_string()),
        ("redirect_uri", redirect_uri.as_str().to_string()),
        ("grant_type", "authorization_code".to_string()),
    ];

    if let Ok(secret) = std::env::var("MICROSOFT_CLIENT_SECRET") {
        if !secret.trim().is_empty() {
            params.push(("client_secret", secret));
        }
    }

    let res = client
        .post(MICROSOFT_TOKEN_URL)
        .form(&params)
        .send()
        .await?
        .json::<TokenResponse>()
        .await?;

    let access_token = parse_access_token(res.access_token, res.error, res.error_description)?;
    let scopes = parse_scope_list(res.scope, &requested_scopes);
    let email = fetch_user_email(&access_token).await?;
    let now = now_ts();

    let tokens = MicrosoftTokens {
        access_token,
        refresh_token: res.refresh_token,
        expiry: now + res.expires_in.unwrap_or(3600),
        scopes,
        email: Some(email),
        client_id: Some(client_id),
    };

    persist_tokens(&tokens)?;
    hydrate_state_from_tokens(state, tokens, false).await
}

async fn refresh_tokens(
    tokens: MicrosoftTokens,
    state: SharedMicrosoftState,
) -> Result<MicrosoftTokens> {
    let refresh_token = tokens
        .refresh_token
        .clone()
        .ok_or_else(|| MicrosoftError::TokenError("Missing Microsoft refresh token.".into()))?;
    let client_id = microsoft_client_id()?;

    {
        let mut m_state = state.lock().await;
        m_state.update(MicrosoftStatus::Refreshing);
    }

    let client = reqwest::Client::new();
    let mut params = vec![
        ("client_id", client_id.as_str().to_string()),
        ("refresh_token", refresh_token.as_str().to_string()),
        ("grant_type", "refresh_token".to_string()),
    ];

    if let Ok(secret) = std::env::var("MICROSOFT_CLIENT_SECRET") {
        if !secret.trim().is_empty() {
            params.push(("client_secret", secret));
        }
    }

    let res = client
        .post(MICROSOFT_TOKEN_URL)
        .form(&params)
        .send()
        .await?
        .json::<TokenResponse>()
        .await?;

    let access_token = match parse_access_token(res.access_token, res.error, res.error_description) {
        Ok(token) => token,
        Err(err) => {
            tracing::warn!("[MICROSOFT] Refresh token invalid or client deleted — clearing stored credentials: {}", err);
            let _ = disconnect(state.clone()).await;
            return Err(err);
        }
    };
    let now = now_ts();
    let mut refreshed = MicrosoftTokens {
        access_token,
        // Sometimes MS doesn't return a new refresh token, keep the old one if so
        refresh_token: res.refresh_token.or(Some(refresh_token)),
        expiry: now + res.expires_in.unwrap_or(3600),
        scopes: parse_scope_list(res.scope, &tokens.scopes),
        email: tokens.email,
        client_id: tokens.client_id.or_else(|| Some(client_id)),
    };

    if refreshed.email.is_none() {
        refreshed.email = Some(fetch_user_email(&refreshed.access_token).await?);
    }

    persist_tokens(&refreshed)?;
    hydrate_state_from_tokens(state, refreshed.clone(), false).await?;
    Ok(refreshed)
}

async fn hydrate_state_from_tokens(
    state: SharedMicrosoftState,
    tokens: MicrosoftTokens,
    force_selected_from_granted: bool,
) -> Result<()> {
    let email = match tokens.email.clone() {
        Some(email) => email,
        None => fetch_user_email(&tokens.access_token).await?,
    };

    if tokens.email.as_deref() != Some(email.as_str()) {
        let mut updated_tokens = tokens.clone();
        updated_tokens.email = Some(email.clone());
        persist_tokens(&updated_tokens)?;
    }

    let now = now_ts();
    let mut m_state = state.lock().await;
    m_state.set_granted_scopes(tokens.scopes.clone());
    if force_selected_from_granted || !m_state.selected_services.any_enabled() {
        m_state.selected_services = m_state.granted_services.clone();
    }
    m_state.update(MicrosoftStatus::Connected {
        email,
        expiry: tokens.expiry,
        last_sync: now,
    });
    Ok(())
}

fn parse_access_token(
    access_token: Option<String>,
    error: Option<String>,
    error_description: Option<String>,
) -> Result<String> {
    match access_token {
        Some(token) if !token.is_empty() => Ok(token),
        _ => {
            let detail = error_description
                .or(error)
                .unwrap_or_else(|| "Missing access token".into());
            Err(MicrosoftError::AuthError(format!(
                "Microsoft token exchange failed: {}",
                detail
            )))
        }
    }
}

fn parse_scope_list(scope: Option<String>, fallback: &[String]) -> Vec<String> {
    let scopes = scope
        .unwrap_or_else(|| fallback.join(" "))
        .split_whitespace()
        .map(str::to_string)
        .collect::<Vec<_>>();

    if scopes.is_empty() {
        fallback.to_vec()
    } else {
        scopes
    }
}

async fn fetch_user_email(access_token: &str) -> Result<String> {
    let client = reqwest::Client::new();
    let response = client
        .get(MICROSOFT_USERINFO_URL)
        .header(AUTHORIZATION, format!("Bearer {}", access_token))
        .header(ACCEPT, "application/json")
        .send()
        .await?;

    let status = response.status();
    let text = response.text().await?;

    if !status.is_success() {
        return Err(MicrosoftError::ApiError(format!(
            "Failed to fetch Microsoft profile ({}): {}",
            status, text
        )));
    }

    let val: serde_json::Value = serde_json::from_str(&text).map_err(|e| {
        MicrosoftError::ApiError(format!("Failed to parse Microsoft profile JSON: {}", e))
    })?;

    // Try multiple possible fields for the email/identity
    let email = val
        .get("mail")
        .and_then(|v| v.as_str())
        .or_else(|| val.get("userPrincipalName").and_then(|v| v.as_str()))
        .or_else(|| val.get("preferred_username").and_then(|v| v.as_str()))
        .or_else(|| val.get("id").and_then(|v| v.as_str())) // Absolute fallback to ID
        .map(|s| s.to_string());

    match email {
        Some(e) => Ok(e),
        None => {
            println!(
                "[MICROSOFT ERROR] Profile response missing email. Raw: {}",
                text
            );
            Err(MicrosoftError::AuthError(
                "Microsoft profile response did not include an email or identity field.".into(),
            ))
        }
    }
}

fn persist_tokens(tokens: &MicrosoftTokens) -> Result<()> {
    let store = WindowsSecretStore;
    store
        .save_microsoft_tokens(tokens)
        .map_err(|e| MicrosoftError::StorageError(e.to_string()))
}

fn now_ts() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn render_oauth_result_page(success: bool, message: &str) -> String {
    let (title, accent) = if success {
        ("Microsoft Connected", "#00a4ef")
    } else {
        ("Microsoft Connection Failed", "#f87171")
    };

    format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\n\r\n<!doctype html><html><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>{title}</title></head><body style=\"margin:0;font-family:Segoe UI,Arial,sans-serif;background:#0f172a;color:#e2e8f0;display:flex;align-items:center;justify-content:center;min-height:100vh;padding:24px;\"><div style=\"max-width:640px;width:100%;background:#111827;border:1px solid rgba(148,163,184,.2);border-radius:20px;padding:32px;box-shadow:0 18px 60px rgba(0,0,0,.35);\"><div style=\"display:inline-flex;align-items:center;gap:10px;padding:8px 12px;border-radius:999px;background:rgba(15,23,42,.7);border:1px solid rgba(148,163,184,.18);font-size:13px;color:#cbd5e1;\"><span style=\"display:inline-block;width:10px;height:10px;border-radius:999px;background:{accent};\"></span>megnix AI</div><h1 style=\"margin:18px 0 12px;font-size:44px;line-height:1.05;\">{title}</h1><p style=\"margin:0 0 22px;font-size:18px;line-height:1.6;color:#cbd5e1;\">{message}</p><div style=\"display:flex;gap:12px;flex-wrap:wrap;\"><button onclick=\"window.close()\" style=\"padding:12px 18px;border-radius:12px;border:none;background:{accent};color:white;font-weight:700;cursor:pointer;\">Close Window</button><span style=\"display:flex;align-items:center;color:#94a3b8;font-size:14px;\">Return to the desktop app to see the latest connection status.</span></div></div></body></html>",
        title = title,
        accent = accent,
        message = html_escape(message),
    )
}

fn html_escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}
