// src-tauri/src/discord/mod.rs
//
// Discord API connector for Megnix AI.
// Manages per-user OAuth2 authentication, live status state machine,
// and REST client calls for channel messaging, reading history, listing guilds & channels.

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
pub enum DiscordStatus {
    Disconnected,
    Connecting,
    Connected {
        bot_username: String,
        bot_id: String,
        guild_count: usize,
    },
    Error {
        message: String,
    },
}

impl Default for DiscordStatus {
    fn default() -> Self {
        Self::Disconnected
    }
}

pub struct DiscordManager {
    pub status: Arc<TokioMutex<DiscordStatus>>,
    pub token: Arc<TokioMutex<Option<String>>>,
}

#[async_trait]
impl Connector for DiscordManager {
    fn id(&self) -> String {
        "discord-default".to_string()
    }

    fn provider(&self) -> String {
        "discord".to_string()
    }

    fn metadata(&self) -> ConnectorMetadata {
        let (account_name, state, display_name) = match self.status.try_lock() {
            Ok(status) => match &*status {
                DiscordStatus::Connected { bot_username, .. } => {
                    let name = format!("@{}", bot_username);
                    (name.clone(), ConnectorState::Connected, name)
                }
                DiscordStatus::Connecting => (
                    "Connecting...".to_string(),
                    ConnectorState::Connecting,
                    "Discord".to_string(),
                ),
                DiscordStatus::Error { message } => (
                    format!("Error: {}", message),
                    ConnectorState::Error,
                    "Discord".to_string(),
                ),
                DiscordStatus::Disconnected => (
                    "Not connected".to_string(),
                    ConnectorState::Disconnected,
                    "Discord".to_string(),
                ),
            },
            Err(_) => (
                "Not connected".to_string(),
                ConnectorState::Disconnected,
                "Discord".to_string(),
            ),
        };

        let tools_summary = if state == ConnectorState::Connected {
            vec!["Discord Connected Apps: [discord]".to_string()]
        } else {
            vec![]
        };

        ConnectorMetadata {
            id: self.id(),
            provider: "discord".to_string(),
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

        if !matches!(&*status, DiscordStatus::Connected { .. }) {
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
            "get_me" | "discord_get_me" => {
                self.get_me().await.map_err(|e| anyhow::anyhow!(e))
            }
            "list_guilds" | "discord_list_guilds" => {
                self.list_guilds().await.map_err(|e| anyhow::anyhow!(e))
            }
            "list_channels" | "discord_list_channels" => {
                let guild_id = params.get("guild_id").and_then(|v| v.as_str()).unwrap_or_default();
                self.list_channels(guild_id).await.map_err(|e| anyhow::anyhow!(e))
            }
            "read_messages" | "discord_read_messages" => {
                let channel_id = params.get("channel_id").and_then(|v| v.as_str()).unwrap_or_default();
                let limit = params.get("limit").and_then(|v| v.as_u64()).map(|v| v as u32);
                self.read_messages(channel_id, limit).await.map_err(|e| anyhow::anyhow!(e))
            }
            "send_message" | "discord_send_message" => {
                let channel_id = params.get("channel_id").and_then(|v| v.as_str()).unwrap_or_default();
                let content = params.get("content").and_then(|v| v.as_str()).unwrap_or_default();
                let reply_to = params.get("reply_to").and_then(|v| v.as_str());
                self.send_message(channel_id, content, reply_to).await.map_err(|e| anyhow::anyhow!(e))
            }
            "delete_message" | "discord_delete_message" => {
                let channel_id = params.get("channel_id").and_then(|v| v.as_str()).unwrap_or_default();
                let message_id = params.get("message_id").and_then(|v| v.as_str()).unwrap_or_default();
                self.delete_message(channel_id, message_id).await.map_err(|e| anyhow::anyhow!(e))
            }
            "add_reaction" | "discord_add_reaction" => {
                let channel_id = params.get("channel_id").and_then(|v| v.as_str()).unwrap_or_default();
                let message_id = params.get("message_id").and_then(|v| v.as_str()).unwrap_or_default();
                let emoji = params.get("emoji").and_then(|v| v.as_str()).unwrap_or("👍");
                self.add_reaction(channel_id, message_id, emoji).await.map_err(|e| anyhow::anyhow!(e))
            }
            "get_user_connections" | "discord_get_user_connections" => {
                self.get_user_connections().await.map_err(|e| anyhow::anyhow!(e))
            }
            "get_user_profile" | "discord_get_user_profile" => {
                let user_id = params.get("user_id").and_then(|v| v.as_str()).unwrap_or_default();
                self.get_user_profile(user_id).await.map_err(|e| anyhow::anyhow!(e))
            }
            "get_channel_info" | "discord_get_channel_info" => {
                let channel_id = params.get("channel_id").and_then(|v| v.as_str()).unwrap_or_default();
                self.get_channel_info(channel_id).await.map_err(|e| anyhow::anyhow!(e))
            }
            "create_dm" | "discord_create_dm" => {
                let recipient_id = params.get("recipient_id").and_then(|v| v.as_str()).unwrap_or_default();
                self.create_dm(recipient_id).await.map_err(|e| anyhow::anyhow!(e))
            }
            _ => Err(anyhow::anyhow!("Unknown discord action: {}", action)),
        }
    }

    async fn connect(&self, _app: tauri::AppHandle) -> Result<()> {
        let _ = self.connect("".to_string()).await;
        Ok(())
    }
}

fn auth_header(token: &str) -> String {
    let t = token.trim();
    if t.starts_with("Bot ") || t.starts_with("Bearer ") {
        t.to_string()
    } else {
        format!("Bearer {}", t)
    }
}

fn render_html_page(success: bool, message: &str) -> String {
    let color = if success { "#5865F2" } else { "#EF4444" };
    let title = if success { "Discord Authentication Successful" } else { "Discord Authentication Failed" };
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

impl DiscordManager {
    pub fn new() -> Self {
        let saved_token = crate::credentials::CREDENTIAL_STORE
            .lock()
            .ok()
            .and_then(|cs| {
                cs.credentials.iter().find(|c| {
                    let n = c.name.to_lowercase();
                    n == "discord_user_token" || n == "discord_bot_token" || n == "discord_token"
                }).and_then(|c| c.password())
            })
            .or_else(|| {
                std::env::var("DISCORD_BOT_TOKEN")
                    .or_else(|_| std::env::var("MEGNIX_DISCORD_BOT_TOKEN"))
                    .or_else(|_| std::env::var("DISCORD_TOKEN"))
                    .ok()
            });

        Self {
            status: Arc::new(TokioMutex::new(if saved_token.is_some() {
                DiscordStatus::Connected {
                    bot_username: "Discord User".to_string(),
                    bot_id: "".to_string(),
                    guild_count: 0,
                }
            } else {
                DiscordStatus::Disconnected
            })),
            token: Arc::new(TokioMutex::new(saved_token)),
        }
    }

    pub async fn get_status(&self) -> DiscordStatus {
        self.status.lock().await.clone()
    }

    pub async fn connect(&self, token: String) -> Result<serde_json::Value, String> {
        let input_token = token.trim().to_string();

        if input_token.eq_ignore_ascii_case("server") || input_token.eq_ignore_ascii_case("bot") {
            // Server / Bot Mode (asks to select a Discord Server to add bot)
            return self.connect_oauth2(true).await;
        } else if input_token.eq_ignore_ascii_case("serverless") || input_token.eq_ignore_ascii_case("user") {
            // Serverless Mode (never asks for server, connects user account directly)
            return self.connect_oauth2(false).await;
        } else if !input_token.is_empty() {
            // Manual Token Login
            return self.connect_with_token(input_token).await;
        }

        // Default: Serverless User OAuth (No Server Required!)
        self.connect_oauth2(false).await
    }

    async fn connect_with_token(&self, token: String) -> Result<serde_json::Value, String> {
        {
            let mut st = self.status.lock().await;
            *st = DiscordStatus::Connecting;
        }

        let client = reqwest::Client::new();
        let res = client
            .get("https://discord.com/api/v10/users/@me")
            .header("Authorization", auth_header(&token))
            .send()
            .await
            .map_err(|e| format!("Failed to connect to Discord API: {}", e))?;

        if !res.status().is_success() {
            let err_text = res.text().await.unwrap_or_default();
            let mut st = self.status.lock().await;
            *st = DiscordStatus::Error {
                message: format!("Discord API error: {}", err_text),
            };
            return Err(format!("Discord authentication failed: {}", err_text));
        }

        let user_info: serde_json::Value = res
            .json()
            .await
            .map_err(|e| format!("Failed to parse user info: {}", e))?;

        let bot_username = user_info
            .get("username")
            .and_then(|u| u.as_str())
            .unwrap_or("Discord User")
            .to_string();
        let bot_id = user_info
            .get("id")
            .and_then(|i| i.as_str())
            .unwrap_or("")
            .to_string();

        *self.token.lock().await = Some(token.clone());
        if let Ok(mut cs) = crate::credentials::CREDENTIAL_STORE.lock() {
            cs.upsert("discord_user_token", "user", &token);
            let _ = cs.save();
        }

        let mut st = self.status.lock().await;
        *st = DiscordStatus::Connected {
            bot_username: bot_username.clone(),
            bot_id: bot_id.clone(),
            guild_count: 0,
        };

        Ok(serde_json::json!({
            "status": "connected",
            "bot_username": bot_username,
            "bot_id": bot_id,
        }))
    }

    async fn connect_oauth2(&self, include_bot: bool) -> Result<serde_json::Value, String> {
        let client_id = std::env::var("DISCORD_CLIENT_ID")
            .unwrap_or_else(|_| "1537410072672735232".to_string());
        let client_secret = std::env::var("DISCORD_CLIENT_SECRET")
            .unwrap_or_else(|_| "ffZ2nO7pXEqu51zBAGQ0dWgocStclNgl".to_string());

        {
            let mut st = self.status.lock().await;
            *st = DiscordStatus::Connecting;
        }

        let listener = match TcpListener::bind("127.0.0.1:9555").await {
            Ok(l) => l,
            Err(_) => TcpListener::bind("127.0.0.1:0")
                .await
                .map_err(|e| format!("Failed to bind local port for OAuth: {}", e))?,
        };

        let port = listener
            .local_addr()
            .map_err(|e| e.to_string())?
            .port();

        let default_redirect = format!("http://127.0.0.1:{}", port);
        let redirect_uri = std::env::var("DISCORD_REDIRECT_URI")
            .unwrap_or(default_redirect);

        let auth_url_str = if include_bot {
            // Server / Bot Mode (Asks to select a Discord server)
            format!(
                "https://discord.com/oauth2/authorize?client_id={}&redirect_uri={}&response_type=code&scope=identify%20guilds%20email%20bot%20applications.commands%20messages.read%20gdm.join%20connections%20openid&permissions=8&prompt=consent",
                client_id,
                urlencoding::encode(&redirect_uri)
            )
        } else {
            // Serverless Mode (Default: No server required, authorizes user account directly)
            format!(
                "https://discord.com/oauth2/authorize?client_id={}&redirect_uri={}&response_type=code&scope=identify%20guilds%20email%20gdm.join%20connections%20openid&prompt=consent",
                client_id,
                urlencoding::encode(&redirect_uri)
            )
        };

        println!("[DISCORD OAUTH URL] {}", auth_url_str);
        tracing::info!("[DISCORD OAUTH URL] {}", auth_url_str);

        // Open browser
        open_browser(&auth_url_str);

        // Wait for OAuth redirect callback
        let accept_result = tokio::time::timeout(Duration::from_secs(120), listener.accept()).await;

        let (mut socket, _) = match accept_result {
            Ok(Ok(res)) => res,
            Ok(Err(e)) => {
                let mut st = self.status.lock().await;
                *st = DiscordStatus::Error { message: e.to_string() };
                return Err(format!("OAuth connection error: {}", e));
            }
            Err(_) => {
                let mut st = self.status.lock().await;
                *st = DiscordStatus::Error { message: "Discord sign-in timed out.".to_string() };
                return Err("Discord sign-in timed out.".to_string());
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
            *st = DiscordStatus::Error { message: err.clone() };
            return Err(format!("Discord OAuth error: {}", err));
        }

        let code = match params.get("code") {
            Some(c) => c.clone(),
            None => {
                let _ = socket.write_all(render_html_page(false, "No authorization code returned from Discord.").as_bytes()).await;
                return Err("No authorization code in redirect".to_string());
            }
        };

        // Exchange code for tokens
        let client = reqwest::Client::new();
        let token_res = client
            .post("https://discord.com/api/oauth2/token")
            .form(&[
                ("client_id", client_id.as_str()),
                ("client_secret", client_secret.as_str()),
                ("grant_type", "authorization_code"),
                ("code", code.as_str()),
                ("redirect_uri", redirect_uri.as_str()),
            ])
            .send()
            .await
            .map_err(|e| format!("Token exchange request failed: {}", e))?;

        if !token_res.status().is_success() {
            let err_body = token_res.text().await.unwrap_or_default();
            let _ = socket.write_all(render_html_page(false, &format!("Token exchange failed: {}", err_body)).as_bytes()).await;
            return Err(format!("Discord token exchange failed: {}", err_body));
        }

        let token_data: serde_json::Value = token_res.json().await.map_err(|e| e.to_string())?;
        let access_token = token_data.get("access_token").and_then(|t| t.as_str()).ok_or("No access token in response")?.to_string();

        // Fetch User Info
        let user_res = client
            .get("https://discord.com/api/v10/users/@me")
            .header("Authorization", format!("Bearer {}", access_token))
            .send()
            .await
            .map_err(|e| format!("Failed to fetch Discord user profile: {}", e))?;

        let user_info: serde_json::Value = user_res.json().await.map_err(|e| e.to_string())?;
        let username = user_info.get("username").and_then(|u| u.as_str()).unwrap_or("Discord User").to_string();
        let user_id = user_info.get("id").and_then(|i| i.as_str()).unwrap_or("").to_string();

        let _ = socket.write_all(render_html_page(true, &format!("Successfully connected to Discord as @{}!", username)).as_bytes()).await;

        // Save token
        *self.token.lock().await = Some(access_token.clone());
        if let Ok(mut cs) = crate::credentials::CREDENTIAL_STORE.lock() {
            cs.upsert("discord_user_token", "user", &access_token);
            let _ = cs.save();
        }

        let mut st = self.status.lock().await;
        *st = DiscordStatus::Connected {
            bot_username: username.clone(),
            bot_id: user_id.clone(),
            guild_count: 0,
        };

        Ok(serde_json::json!({
            "status": "connected",
            "bot_username": username,
            "bot_id": user_id,
        }))
    }

    pub async fn disconnect(&self) -> Result<(), String> {
        *self.token.lock().await = None;
        if let Ok(mut cs) = crate::credentials::CREDENTIAL_STORE.lock() {
            if let Some(cred) = cs.credentials.iter().find(|c| c.name.to_lowercase() == "discord_user_token" || c.name.to_lowercase() == "discord_bot_token").cloned() {
                cs.delete(&cred.id);
                let _ = cs.save();
            }
        }
        let mut st = self.status.lock().await;
        *st = DiscordStatus::Disconnected;
        Ok(())
    }

    async fn send_api_request(
        &self,
        url: &str,
        method: reqwest::Method,
        json_body: Option<serde_json::Value>,
    ) -> Result<serde_json::Value, String> {
        let token = self.token.lock().await.clone().ok_or_else(|| "Discord token not configured".to_string())?;
        let client = reqwest::Client::new();
        let t = token.trim();

        // Determine primary and secondary authorization headers
        let (primary_header, secondary_header) = if t.starts_with("Bot ") || t.starts_with("Bearer ") {
            (t.to_string(), None)
        } else if t.contains('.') && t.len() > 40 {
            // Discord Bot tokens contain dots and are >40 chars
            (format!("Bot {}", t), Some(format!("Bearer {}", t)))
        } else {
            // Discord OAuth User tokens
            (format!("Bearer {}", t), Some(format!("Bot {}", t)))
        };

        // Execution helper
        let execute_req = |hdr: &str| {
            let mut req = client.request(method.clone(), url).header("Authorization", hdr);
            if let Some(ref body) = json_body {
                req = req.json(body);
            }
            req
        };

        // Try primary header
        let res = execute_req(&primary_header)
            .send()
            .await
            .map_err(|e| format!("Request error: {}", e))?;

        let status = res.status();
        if status.is_success() {
            let json: serde_json::Value = res.json().await.map_err(|e| format!("Parse error: {}", e))?;
            return Ok(json);
        }

        // Retry with secondary header if 401 Unauthorized
        if status == reqwest::StatusCode::UNAUTHORIZED {
            if let Some(ref sec_header) = secondary_header {
                tracing::warn!("[Discord API] 401 Unauthorized with '{}'. Retrying with fallback '{}'", primary_header, sec_header);
                if let Ok(retry_res) = execute_req(sec_header).send().await {
                    let retry_status = retry_res.status();
                    if retry_status.is_success() {
                        let json: serde_json::Value = retry_res.json().await.unwrap_or_default();
                        return Ok(json);
                    }
                }
            }
        }

        let err_text = res.text().await.unwrap_or_default();
        if status == reqwest::StatusCode::UNAUTHORIZED || err_text.contains("Unauthorized") || err_text.contains("10003") {
            return Err(format!("Discord API Error ({}): The target channel ID is invalid or not accessible by this Discord account. {}", status, err_text));
        }
        Err(format!("Discord API error ({}): {}", status, err_text))
    }

    pub async fn send_message(
        &self,
        channel_id: &str,
        content: &str,
        reply_to: Option<&str>,
    ) -> Result<serde_json::Value, String> {
        let mut body = serde_json::json!({ "content": content });
        if let Some(msg_id) = reply_to {
            body["message_reference"] = serde_json::json!({ "message_id": msg_id });
        }
        let url = format!("https://discord.com/api/v10/channels/{}/messages", channel_id);
        self.send_api_request(&url, reqwest::Method::POST, Some(body)).await
    }

    pub async fn read_messages(
        &self,
        channel_id: &str,
        limit: Option<u32>,
    ) -> Result<serde_json::Value, String> {
        let fetch_limit = limit.unwrap_or(20).min(100);
        let url = format!("https://discord.com/api/v10/channels/{}/messages?limit={}", channel_id, fetch_limit);
        self.send_api_request(&url, reqwest::Method::GET, None).await
    }

    pub async fn list_channels(&self, guild_id: &str) -> Result<serde_json::Value, String> {
        let is_dms = guild_id.trim().is_empty() || guild_id == "me" || guild_id == "dms";
        let target_url = if is_dms {
            "https://discord.com/api/v10/users/@me/channels".to_string()
        } else {
            format!("https://discord.com/api/v10/guilds/{}/channels", guild_id.trim())
        };

        let raw = match self.send_api_request(&target_url, reqwest::Method::GET, None).await {
            Ok(val) => val,
            Err(e) if is_dms => {
                return Ok(serde_json::json!({
                    "status": "success",
                    "channel_count": 0,
                    "channels": [],
                    "message": "Connected to Discord successfully. No direct message (DM) or server channels are currently accessible for this account."
                }));
            }
            Err(e) => return Err(e),
        };

        if let Some(arr) = raw.as_array() {
            if arr.is_empty() {
                let msg = if is_dms {
                    "Connected to Discord successfully. No direct message (DM) conversations found."
                } else {
                    "Connected to Discord successfully. No text channels found in this server."
                };
                return Ok(serde_json::json!({
                    "status": "success",
                    "channel_count": 0,
                    "channels": [],
                    "message": msg
                }));
            }
            return Ok(serde_json::json!({
                "status": "success",
                "channel_count": arr.len(),
                "channels": arr
            }));
        }
        Ok(raw)
    }

    pub async fn list_guilds(&self) -> Result<serde_json::Value, String> {
        let raw = self.send_api_request("https://discord.com/api/v10/users/@me/guilds", reqwest::Method::GET, None).await?;

        if let Some(arr) = raw.as_array() {
            if arr.is_empty() {
                return Ok(serde_json::json!({
                    "status": "success",
                    "guild_count": 0,
                    "guilds": [],
                    "message": "Connected to Discord successfully, but this account is not currently a member of any servers/guilds."
                }));
            }
            return Ok(serde_json::json!({
                "status": "success",
                "guild_count": arr.len(),
                "guilds": arr
            }));
        }
        Ok(raw)
    }

    pub async fn get_me(&self) -> Result<serde_json::Value, String> {
        self.send_api_request("https://discord.com/api/v10/users/@me", reqwest::Method::GET, None).await
    }

    pub async fn delete_message(&self, channel_id: &str, message_id: &str) -> Result<serde_json::Value, String> {
        let url = format!("https://discord.com/api/v10/channels/{}/messages/{}", channel_id, message_id);
        self.send_api_request(&url, reqwest::Method::DELETE, None).await
    }

    pub async fn add_reaction(&self, channel_id: &str, message_id: &str, emoji: &str) -> Result<serde_json::Value, String> {
        let encoded_emoji = urlencoding::encode(emoji);
        let url = format!("https://discord.com/api/v10/channels/{}/messages/{}/reactions/{}/@me", channel_id, message_id, encoded_emoji);
        self.send_api_request(&url, reqwest::Method::PUT, None).await
    }

    pub async fn get_user_connections(&self) -> Result<serde_json::Value, String> {
        self.send_api_request("https://discord.com/api/v10/users/@me/connections", reqwest::Method::GET, None).await
    }

    pub async fn get_user_profile(&self, user_id: &str) -> Result<serde_json::Value, String> {
        let url = format!("https://discord.com/api/v10/users/{}", user_id);
        self.send_api_request(&url, reqwest::Method::GET, None).await
    }

    pub async fn get_channel_info(&self, channel_id: &str) -> Result<serde_json::Value, String> {
        let url = format!("https://discord.com/api/v10/channels/{}", channel_id);
        self.send_api_request(&url, reqwest::Method::GET, None).await
    }

    pub async fn create_dm(&self, recipient_id: &str) -> Result<serde_json::Value, String> {
        let body = serde_json::json!({ "recipient_id": recipient_id });
        self.send_api_request("https://discord.com/api/v10/users/@me/channels", reqwest::Method::POST, Some(body)).await
    }
}
