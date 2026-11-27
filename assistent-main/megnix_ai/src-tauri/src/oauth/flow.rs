// src-tauri/src/oauth/flow.rs
use crate::oauth::errors::{AuthError, Result};
use crate::oauth::pkce::Pkce;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD as BASE64, Engine as _};
use rand::{thread_rng, Rng};
use std::collections::HashMap;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

const OAUTH_WAIT_TIMEOUT: Duration = Duration::from_secs(180);

pub struct AuthorizationFlowResult {
    pub code: String,
    pub state: String,
    pub redirect_uri: String,
}

pub struct AuthorizationFlow;

impl AuthorizationFlow {
    pub async fn run(
        auth_url_base: &str,
        client_id: &str,
        scopes: &[String],
        pkce: &Pkce,
    ) -> Result<AuthorizationFlowResult> {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .map_err(|e| AuthError::AuthFailed(format!("Failed to bind loopback port: {}", e)))?;

        let port = listener
            .local_addr()
            .map_err(|e| AuthError::AuthFailed(e.to_string()))?
            .port();

        let redirect_uri = format!("http://127.0.0.1:{}", port);
        let csrf_state = BASE64.encode(thread_rng().gen::<[u8; 16]>());

        let mut url = url::Url::parse(auth_url_base)
            .map_err(|e| AuthError::ConfigError(format!("Invalid Auth URL: {}", e)))?;

        {
            let mut query = url.query_pairs_mut();
            query.append_pair("client_id", client_id);
            query.append_pair("redirect_uri", &redirect_uri);
            query.append_pair("response_type", "code");
            query.append_pair("scope", &scopes.join(" "));
            query.append_pair("code_challenge", &pkce.challenge);
            query.append_pair("code_challenge_method", pkce.method);
            query.append_pair("state", &csrf_state);
        }

        // Spawn OS browser
        let url_str = url.to_string();
        #[cfg(target_os = "windows")]
        let _ = std::process::Command::new("cmd")
            .args(["/C", "start", "", &url_str])
            .spawn();

        #[cfg(not(target_os = "windows"))]
        let _ = open::that(&url_str);

        // Listen for callback with timeout
        let accept_result = tokio::time::timeout(OAUTH_WAIT_TIMEOUT, listener.accept()).await;
        let (mut stream, _) = match accept_result {
            Ok(Ok(pair)) => pair,
            Ok(Err(e)) => return Err(AuthError::AuthFailed(format!("TcpListener error: {}", e))),
            Err(_) => return Err(AuthError::UserCancelled),
        };

        let mut buffer = [0u8; 2048];
        let n = stream.read(&mut buffer).await.unwrap_or(0);
        let req_str = String::from_utf8_lossy(&buffer[..n]);

        let mut auth_code = None;
        let mut returned_state = None;

        if let Some(first_line) = req_str.lines().next() {
            let parts: Vec<&str> = first_line.split_whitespace().collect();
            if parts.len() >= 2 {
                if let Ok(req_url) = url::Url::parse(&format!("http://localhost{}", parts[1])) {
                    let params: HashMap<String, String> =
                        req_url.query_pairs().into_owned().collect();
                    auth_code = params.get("code").cloned();
                    returned_state = params.get("state").cloned();
                }
            }
        }

        let html_response = if auth_code.is_some() {
            "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nConnection: close\r\n\r\n\
             <!shell><html><head><title>Authorization Successful</title>\
             <style>body { font-family: system-ui, sans-serif; background: #0f172a; color: #f8fafc; display: flex; align-items: center; justify-content: center; height: 100vh; margin: 0; }\
             .card { background: #1e293b; padding: 2rem; border-radius: 1rem; border: 1px solid #334155; text-align: center; max-width: 400px; boxShadow: 0 10px 25px rgba(0,0,0,0.5); }\
             h2 { color: #10b981; margin-top: 0; } p { color: #94a3b8; }</style></head>\
             <body><div class=\"card\"><h2>✓ Authorization Successful</h2><p>You may close this tab and return to Megnix AI.</p></div></body></html>"
        } else {
            "HTTP/1.1 400 Bad Request\r\nContent-Type: text/html; charset=utf-8\r\nConnection: close\r\n\r\n\
             <html><body><h3>Authorization Failed</h3></body></html>"
        };

        let _ = stream.write_all(html_response.as_bytes()).await;
        let _ = stream.flush().await;

        let code = auth_code.ok_or_else(|| AuthError::AuthFailed("No code returned in callback".into()))?;
        let state = returned_state.ok_or_else(|| AuthError::InvalidState)?;

        if state != csrf_state {
            return Err(AuthError::InvalidState);
        }

        Ok(AuthorizationFlowResult {
            code,
            state,
            redirect_uri,
        })
    }
}
