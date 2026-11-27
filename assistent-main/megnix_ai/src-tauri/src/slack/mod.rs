// src-tauri/src/slack/mod.rs
//
// Slack Web API connector for Megnix AI.
// Manages per-user OAuth2 authentication, live status state machine,
// and REST client calls for channels, history, messaging, & files.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::Mutex as TokioMutex;
use url::Url;

use crate::connectors::traits::{
    Connector, ConnectorMetadata, ConnectorState, ToolDefinition,
};
use anyhow::Result;
use async_trait::async_trait;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "status", content = "data")]
pub enum SlackStatus {
    Disconnected,
    Connecting,
    Connected {
        bot_username: String,
        team_name: String,
        team_id: String,
    },
    Error {
        message: String,
    },
}

impl Default for SlackStatus {
    fn default() -> Self {
        Self::Disconnected
    }
}

pub struct SlackManager {
    pub status: Arc<TokioMutex<SlackStatus>>,
    pub token: Arc<TokioMutex<Option<String>>>,
    pub app_token: Arc<TokioMutex<Option<String>>>,
}

#[async_trait]
impl Connector for SlackManager {
    fn id(&self) -> String {
        "slack-default".to_string()
    }

    fn provider(&self) -> String {
        "slack".to_string()
    }

    fn metadata(&self) -> ConnectorMetadata {
        let (account_name, state, display_name) = match self.status.try_lock() {
            Ok(status) => match &*status {
                SlackStatus::Connected { bot_username, team_name, .. } => {
                    let name = format!("@{} ({})", bot_username, team_name);
                    (name.clone(), ConnectorState::Connected, name)
                }
                SlackStatus::Connecting => (
                    "Connecting...".to_string(),
                    ConnectorState::Connecting,
                    "Slack".to_string(),
                ),
                SlackStatus::Error { message } => (
                    format!("Error: {}", message),
                    ConnectorState::Error,
                    "Slack".to_string(),
                ),
                SlackStatus::Disconnected => (
                    "Not connected".to_string(),
                    ConnectorState::Disconnected,
                    "Slack".to_string(),
                ),
            },
            Err(_) => (
                "Not connected".to_string(),
                ConnectorState::Disconnected,
                "Slack".to_string(),
            ),
        };

        let tools_summary = if state == ConnectorState::Connected {
            vec!["Slack Connected Apps: [slack]".to_string()]
        } else {
            vec![]
        };

        ConnectorMetadata {
            id: self.id(),
            provider: "slack".to_string(),
            account_name,
            display_name,
            icon: None,
            state,
            is_default: true,
            capabilities: self.capabilities(),
            tools_summary,
            missing_scopes: vec![],
            last_checked_at: chrono::Utc::now().timestamp(),
        }
    }

    fn capabilities(&self) -> Vec<String> {
        let Ok(status) = self.status.try_lock() else {
            return Vec::new();
        };

        if !matches!(&*status, SlackStatus::Connected { .. }) {
            return Vec::new();
        }

        vec![
            "messaging.read".to_string(),
            "messaging.write".to_string(),
        ]
    }

    fn get_available_apps(&self) -> Vec<ToolDefinition> {
        Vec::new()
    }

    async fn execute(&self, action: &str, params: serde_json::Value) -> Result<serde_json::Value> {
        let clean = action.split('.').last().unwrap_or(action);
        match clean {
            "post_message" | "slack_send_message" => {
                let channel_id = params.get("channel_id").and_then(|v| v.as_str()).unwrap_or_default();
                let text = params.get("text").and_then(|v| v.as_str()).unwrap_or_default();
                let thread_ts = params.get("thread_ts").and_then(|v| v.as_str());
                self.post_message(channel_id, text, thread_ts).await.map_err(|e| anyhow::anyhow!(e))
            }
            "read_messages" | "slack_read_messages" => {
                let channel_id = params.get("channel_id").and_then(|v| v.as_str()).unwrap_or_default();
                let limit = params.get("limit").and_then(|v| v.as_u64()).map(|v| v as u32);
                self.read_messages(channel_id, limit).await.map_err(|e| anyhow::anyhow!(e))
            }
            "list_channels" | "slack_list_channels" => {
                let types = params.get("types").and_then(|v| v.as_str());
                self.list_channels(types).await.map_err(|e| anyhow::anyhow!(e))
            }
            "upload_file" | "slack_upload_file" => {
                let channels = params.get("channels").and_then(|v| v.as_str()).unwrap_or_default();
                let file_path = params.get("file_path").and_then(|v| v.as_str()).unwrap_or_default();
                let title = params.get("title").and_then(|v| v.as_str());
                self.upload_file(channels, file_path, title).await.map_err(|e| anyhow::anyhow!(e))
            }
            _ => Err(anyhow::anyhow!("Unknown slack action: {}", action)),
        }
    }

    async fn connect(&self, _app: tauri::AppHandle) -> Result<()> {
        let _ = self.connect("".to_string(), None).await;
        Ok(())
    }
}

fn render_html_page(success: bool, message: &str) -> String {
    let color = if success { "#E01E5A" } else { "#EF4444" };
    let title = if success { "Slack Authentication Successful" } else { "Slack Authentication Failed" };
    format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\n\r\n\
        <!DOCTYPE html><html><head><title>{}</title>\
        <style>body{{font-family:system-ui,-apple-system,sans-serif;background:#0f172a;color:#f8fafc;display:flex;align-items:center;justify-content:center;height:100vh;margin:0;}}\
        .card{{background:#1e293b;padding:32px;border-radius:16px;border:1px solid rgba(255,255,255,0.1);max-width:440px;text-align:center;box-shadow:0 20px 25px -5px rgba(0,0,0,0.5);}}\
        h2{{color:{};margin-top:0;}}p{{color:#94a3b8;line-height:1.6;}}</style></head>\
        <body><div class=\"card\"><h2>{}</h2><p>{}</p><p style=\"font-size:12px;\">You can close this tab and return to Megnix AI.</p></div></body></html>",
        title, color, title, message
    )
}

fn open_browser(url: &str) {
    #[cfg(target_os = "windows")]
    {
        let _ = std::process::Command::new("powershell")
            .args(["-NoProfile", "-Command", &format!("Start-Process '{}'", url)])
            .spawn();
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = std::process::Command::new("xdg-open")
            .arg(url)
            .spawn();
    }
}

impl SlackManager {
    pub fn new() -> Self {
        // Purge legacy bot token if present
        if let Ok(mut cs) = crate::credentials::CREDENTIAL_STORE.lock() {
            if let Some(cred) = cs.credentials.iter().find(|c| c.name.to_lowercase() == "slack_bot_token").cloned() {
                cs.delete(&cred.id);
                let _ = cs.save();
            }
        }

        let saved_token = crate::credentials::CREDENTIAL_STORE
            .lock()
            .ok()
            .and_then(|cs| cs.credentials.iter().find(|c| c.name.to_lowercase() == "slack_user_token").and_then(|c| c.password()));

        Self {
            status: Arc::new(TokioMutex::new(if saved_token.is_some() {
                SlackStatus::Connected {
                    bot_username: "Slack User".to_string(),
                    team_name: "Slack Workspace".to_string(),
                    team_id: "".to_string(),
                }
            } else {
                SlackStatus::Disconnected
            })),
            token: Arc::new(TokioMutex::new(saved_token)),
            app_token: Arc::new(TokioMutex::new(None)),
        }
    }

    pub async fn get_status(&self) -> SlackStatus {
        self.status.lock().await.clone()
    }

    pub async fn connect(&self, token: String, app_token: Option<String>) -> Result<serde_json::Value, String> {
        let input_token = token.trim().to_string();

        if !input_token.is_empty() {
            return self.connect_with_token(input_token, app_token).await;
        }

        // Always trigger fresh OAuth2 Browser Flow when user clicks Log In
        self.connect_oauth2(app_token).await
    }

    async fn connect_with_token(&self, token: String, app_token: Option<String>) -> Result<serde_json::Value, String> {
        {
            let mut st = self.status.lock().await;
            *st = SlackStatus::Connecting;
        }

        let client = reqwest::Client::new();
        let res = client
            .post("https://slack.com/api/auth.test")
            .header("Authorization", format!("Bearer {}", token))
            .send()
            .await
            .map_err(|e| format!("Failed to connect to Slack API: {}", e))?;

        let json: serde_json::Value = res
            .json()
            .await
            .map_err(|e| format!("Failed to parse auth response: {}", e))?;

        let ok = json.get("ok").and_then(|o| o.as_bool()).unwrap_or(false);
        if !ok {
            let err_msg = json
                .get("error")
                .and_then(|e| e.as_str())
                .unwrap_or("Authentication failed");
            let mut st = self.status.lock().await;
            *st = SlackStatus::Error {
                message: err_msg.to_string(),
            };
            return Err(format!("Slack auth error: {}", err_msg));
        }

        let bot_username = json
            .get("user")
            .and_then(|u| u.as_str())
            .unwrap_or("Slack User")
            .to_string();
        let team_name = json
            .get("team")
            .and_then(|t| t.as_str())
            .unwrap_or("Slack Workspace")
            .to_string();
        let team_id = json
            .get("team_id")
            .and_then(|t| t.as_str())
            .unwrap_or("")
            .to_string();

        *self.token.lock().await = Some(token.clone());
        *self.app_token.lock().await = app_token;

        if let Ok(mut cs) = crate::credentials::CREDENTIAL_STORE.lock() {
            cs.upsert("slack_user_token", "user", &token);
            let _ = cs.save();
        }

        let mut st = self.status.lock().await;
        *st = SlackStatus::Connected {
            bot_username: bot_username.clone(),
            team_name: team_name.clone(),
            team_id: team_id.clone(),
        };

        Ok(serde_json::json!({
            "status": "connected",
            "bot_username": bot_username,
            "team_name": team_name,
            "team_id": team_id,
        }))
    }

    async fn connect_oauth2(&self, app_token: Option<String>) -> Result<serde_json::Value, String> {
        let client_id = std::env::var("SLACK_CLIENT_ID").unwrap_or_default();
        let client_secret = std::env::var("SLACK_CLIENT_SECRET").unwrap_or_default();

        if client_id.trim().is_empty() || client_secret.trim().is_empty() {
            return Err("Slack Client ID & Secret not configured in .env for OAuth2 login.".to_string());
        }

        {
            let mut st = self.status.lock().await;
            *st = SlackStatus::Connecting;
        }

        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .map_err(|e| format!("Failed to bind local port for Slack OAuth: {}", e))?;

        let port = listener
            .local_addr()
            .map_err(|e| e.to_string())?
            .port();

        let redirect_uri = format!("http://127.0.0.1:{}", port);
        let auth_url = format!(
            "https://slack.com/oauth/v2/authorize?client_id={}&user_scope=channels:read,channels:history,chat:write,users:read&redirect_uri={}",
            client_id,
            urlencoding::encode(&redirect_uri)
        );

        open_browser(&auth_url);

        let accept_result = tokio::time::timeout(Duration::from_secs(120), listener.accept()).await;

        let (mut socket, _) = match accept_result {
            Ok(Ok(res)) => res,
            Ok(Err(e)) => {
                let mut st = self.status.lock().await;
                *st = SlackStatus::Error { message: e.to_string() };
                return Err(format!("OAuth connection error: {}", e));
            }
            Err(_) => {
                let mut st = self.status.lock().await;
                *st = SlackStatus::Error { message: "Slack sign-in timed out.".to_string() };
                return Err("Slack sign-in timed out.".to_string());
            }
        };

        let mut buffer = [0u8; 4096];
        let n = socket.read(&mut buffer).await.map_err(|e| e.to_string())?;
        let req_str = String::from_utf8_lossy(&buffer[..n]);

        let first_line = req_str.lines().next().unwrap_or_default();
        let path = first_line.split_whitespace().nth(1).unwrap_or("/");
        let parsed_url = Url::parse(&format!("http://127.0.0.1{}", path)).map_err(|e| e.to_string())?;
        let params: HashMap<_, _> = parsed_url.query_pairs().into_owned().collect();

        if let Some(err) = params.get("error") {
            let _ = socket.write_all(render_html_page(false, &format!("Authorization denied: {}", err)).as_bytes()).await;
            let mut st = self.status.lock().await;
            *st = SlackStatus::Error { message: err.clone() };
            return Err(format!("Slack OAuth error: {}", err));
        }

        let code = match params.get("code") {
            Some(c) => c.clone(),
            None => {
                let _ = socket.write_all(render_html_page(false, "No authorization code returned from Slack.").as_bytes()).await;
                return Err("No authorization code in redirect".to_string());
            }
        };

        let client = reqwest::Client::new();
        let token_res = client
            .post("https://slack.com/api/oauth.v2.access")
            .form(&[
                ("client_id", client_id.as_str()),
                ("client_secret", client_secret.as_str()),
                ("code", code.as_str()),
                ("redirect_uri", redirect_uri.as_str()),
            ])
            .send()
            .await
            .map_err(|e| format!("Token exchange request failed: {}", e))?;

        let token_data: serde_json::Value = token_res.json().await.map_err(|e| e.to_string())?;
        let ok = token_data.get("ok").and_then(|o| o.as_bool()).unwrap_or(false);

        if !ok {
            let err_msg = token_data.get("error").and_then(|e| e.as_str()).unwrap_or("Token exchange failed");
            let _ = socket.write_all(render_html_page(false, &format!("Token exchange failed: {}", err_msg)).as_bytes()).await;
            return Err(format!("Slack OAuth token exchange error: {}", err_msg));
        }

        let access_token = token_data
            .get("authed_user")
            .and_then(|u| u.get("access_token"))
            .and_then(|t| t.as_str())
            .or_else(|| token_data.get("access_token").and_then(|t| t.as_str()))
            .ok_or("No access token found in Slack response")?
            .to_string();

        let _ = socket.write_all(render_html_page(true, "Successfully connected to Slack workspace!").as_bytes()).await;

        self.connect_with_token(access_token, app_token).await
    }

    pub async fn disconnect(&self) -> Result<(), String> {
        *self.token.lock().await = None;
        *self.app_token.lock().await = None;
        if let Ok(mut cs) = crate::credentials::CREDENTIAL_STORE.lock() {
            if let Some(cred) = cs.credentials.iter().find(|c| c.name.to_lowercase() == "slack_user_token" || c.name.to_lowercase() == "slack_bot_token").cloned() {
                cs.delete(&cred.id);
                let _ = cs.save();
            }
        }
        let mut st = self.status.lock().await;
        *st = SlackStatus::Disconnected;
        Ok(())
    }

    pub async fn post_message(
        &self,
        channel_id: &str,
        text: &str,
        thread_ts: Option<&str>,
    ) -> Result<serde_json::Value, String> {
        let token = self.token.lock().await.clone().ok_or_else(|| "Slack token not configured".to_string())?;
        let client = reqwest::Client::new();
        let mut body = serde_json::json!({
            "channel": channel_id,
            "text": text
        });

        if let Some(ts) = thread_ts {
            body["thread_ts"] = serde_json::json!(ts);
        }

        let res = client
            .post("https://slack.com/api/chat.postMessage")
            .header("Authorization", format!("Bearer {}", token))
            .json(&body)
            .send()
            .await
            .map_err(|e| e.to_string())?;

        let status = res.status();
        let json: serde_json::Value = res.json().await.map_err(|e| e.to_string())?;

        if status.is_success() && json.get("ok").and_then(|o| o.as_bool()).unwrap_or(false) {
            Ok(json)
        } else {
            Err(format!("Slack API error: {}", json))
        }
    }

    pub async fn read_messages(
        &self,
        channel_id: &str,
        limit: Option<u32>,
    ) -> Result<serde_json::Value, String> {
        let token = self.token.lock().await.clone().ok_or_else(|| "Slack token not configured".to_string())?;
        let fetch_limit = limit.unwrap_or(20).min(100);
        let client = reqwest::Client::new();
        let res = client
            .get(format!(
                "https://slack.com/api/conversations.history?channel={}&limit={}",
                channel_id, fetch_limit
            ))
            .header("Authorization", format!("Bearer {}", token))
            .send()
            .await
            .map_err(|e| e.to_string())?;

        let status = res.status();
        let json: serde_json::Value = res.json().await.map_err(|e| e.to_string())?;

        if status.is_success() && json.get("ok").and_then(|o| o.as_bool()).unwrap_or(false) {
            Ok(json)
        } else {
            Err(format!("Slack API error: {}", json))
        }
    }

    pub async fn list_channels(&self, types: Option<&str>) -> Result<serde_json::Value, String> {
        let token = self.token.lock().await.clone().ok_or_else(|| "Slack token not configured".to_string())?;
        let types_param = types.unwrap_or("public_channel,private_channel");
        let client = reqwest::Client::new();
        let res = client
            .get(format!(
                "https://slack.com/api/conversations.list?types={}",
                types_param
            ))
            .header("Authorization", format!("Bearer {}", token))
            .send()
            .await
            .map_err(|e| e.to_string())?;

        let status = res.status();
        let json: serde_json::Value = res.json().await.map_err(|e| e.to_string())?;

        if status.is_success() && json.get("ok").and_then(|o| o.as_bool()).unwrap_or(false) {
            Ok(json)
        } else {
            Err(format!("Slack API error: {}", json))
        }
    }

    pub async fn upload_file(
        &self,
        channels: &str,
        file_path: &str,
        title: Option<&str>,
    ) -> Result<serde_json::Value, String> {
        let token = self.token.lock().await.clone().ok_or_else(|| "Slack token not configured".to_string())?;
        let content = std::fs::read_to_string(file_path)
            .map_err(|e| format!("Failed to read file for upload: {}", e))?;

        let client = reqwest::Client::new();
        let mut params = std::collections::HashMap::new();
        params.insert("channels", channels);
        params.insert("content", &content);
        let filename = std::path::Path::new(file_path)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("file.txt");
        params.insert("filename", filename);
        if let Some(t) = title {
            params.insert("title", t);
        }

        let res = client
            .post("https://slack.com/api/files.upload")
            .header("Authorization", format!("Bearer {}", token))
            .form(&params)
            .send()
            .await
            .map_err(|e| e.to_string())?;

        let status = res.status();
        let json: serde_json::Value = res.json().await.map_err(|e| e.to_string())?;

        if status.is_success() && json.get("ok").and_then(|o| o.as_bool()).unwrap_or(false) {
            Ok(json)
        } else {
            Err(format!("Slack API error: {}", json))
        }
    }
}
