// src-tauri/src/oauth/openai.rs
use crate::oauth::errors::{AuthError, Result};
use crate::oauth::pkce::Pkce;
use crate::oauth::profile::{ProfileService, UserProfile};
use crate::oauth::provider::OAuthProvider;
use crate::oauth::token_manager::OAuthCredential;
use crate::security::credentials::{OpenAiTokens, WindowsSecretStore};
use async_trait::async_trait;
use chrono::Utc;
use serde::Deserialize;
use std::collections::HashMap;

pub const OPENAI_AUTH_URL: &str = "https://auth.openai.com/api/accounts/authorize";
pub const OPENAI_TOKEN_URL: &str = "https://auth.openai.com/api/accounts/oauth/token";
pub const OPENAI_USERINFO_URL: &str = "https://auth.openai.com/userinfo";

#[derive(Debug, Deserialize)]
struct OpenAiTokenResponse {
    access_token: String,
    #[serde(default)]
    token_type: Option<String>,
    #[serde(default)]
    expires_in: Option<u64>,
    #[serde(default)]
    refresh_token: Option<String>,
    #[serde(default)]
    scope: Option<String>,
    #[serde(default)]
    id_token: Option<String>,
}

pub struct OpenAiOAuthProvider;

#[async_trait]
impl OAuthProvider for OpenAiOAuthProvider {
    fn provider_id(&self) -> &'static str {
        "openai"
    }

    fn auth_url(&self) -> &'static str {
        OPENAI_AUTH_URL
    }

    fn token_url(&self) -> &'static str {
        OPENAI_TOKEN_URL
    }

    fn default_scopes(&self) -> Vec<String> {
        vec![
            "openid".to_string(),
            "profile".to_string(),
            "email".to_string(),
            "offline_access".to_string(),
            "chatgpt.tokens.use.direct".to_string(),
        ]
    }

    fn supports_refresh(&self) -> bool {
        true
    }

    async fn exchange_code(
        &self,
        http_client: &reqwest::Client,
        client_id: &str,
        client_secret: Option<&str>,
        code: &str,
        redirect_uri: &str,
        pkce: &Pkce,
    ) -> Result<OAuthCredential> {
        let mut form = HashMap::new();
        form.insert("grant_type", "authorization_code");
        form.insert("client_id", client_id);
        form.insert("code", code);
        form.insert("redirect_uri", redirect_uri);
        form.insert("code_verifier", &pkce.verifier);

        if let Some(secret) = client_secret {
            if !secret.trim().is_empty() {
                form.insert("client_secret", secret.trim());
            }
        }

        let resp = http_client
            .post(self.token_url())
            .header("Accept", "application/json")
            .form(&form)
            .send()
            .await
            .map_err(|e| AuthError::NetworkUnavailable(format!("Token exchange request failed: {}", e)))?;

        if !resp.status().is_success() {
            let err_body = resp.text().await.unwrap_or_default();
            return Err(AuthError::AuthFailed(format!(
                "OpenAI token exchange rejected (HTTP error): {}",
                err_body
            )));
        }

        let token_data: OpenAiTokenResponse = resp
            .json()
            .await
            .map_err(|e| AuthError::AuthFailed(format!("Failed to parse token response: {}", e)))?;

        let expires_at = token_data.expires_in.map(|secs| {
            Utc::now() + chrono::Duration::seconds(secs as i64)
        });

        let scopes = token_data
            .scope
            .map(|s| s.split_whitespace().map(|x| x.to_string()).collect())
            .unwrap_or_else(|| self.default_scopes());

        Ok(OAuthCredential {
            provider: self.provider_id().to_string(),
            access_token: token_data.access_token,
            refresh_token: token_data.refresh_token,
            expires_at,
            token_type: token_data.token_type.unwrap_or_else(|| "Bearer".to_string()),
            scopes,
        })
    }

    async fn fetch_profile(
        &self,
        http_client: &reqwest::Client,
        cred: &OAuthCredential,
    ) -> Result<UserProfile> {
        // Attempt userinfo fetch from OpenAI
        let resp = http_client
            .get(OPENAI_USERINFO_URL)
            .bearer_auth(&cred.access_token)
            .send()
            .await;

        if let Ok(res) = resp {
            if res.status().is_success() {
                if let Ok(user_info) = res.json::<serde_json::Value>().await {
                    let sub = user_info
                        .get("sub")
                        .and_then(|v| v.as_str())
                        .unwrap_or("chatgpt_user")
                        .to_string();
                    let name = user_info
                        .get("name")
                        .and_then(|v| v.as_str())
                        .unwrap_or("ChatGPT Account")
                        .to_string();
                    let email = user_info
                        .get("email")
                        .and_then(|v| v.as_str())
                        .map(|v| v.to_string());
                    let avatar = user_info
                        .get("picture")
                        .and_then(|v| v.as_str())
                        .map(|v| v.to_string());

                    return Ok(UserProfile {
                        account_id: sub,
                        display_name: name,
                        email,
                        avatar,
                        raw_metadata: user_info,
                    });
                }
            }
        }

        Ok(ProfileService::new_profile(
            "chatgpt_subscriber",
            "ChatGPT Subscriber",
            None,
            None,
        ))
    }

    async fn refresh_token(
        &self,
        http_client: &reqwest::Client,
        client_id: &str,
        client_secret: Option<&str>,
        cred: &OAuthCredential,
    ) -> Result<OAuthCredential> {
        let refresh_token = cred.refresh_token.as_ref().ok_or_else(|| {
            AuthError::ConfigError("No refresh token available to renew ChatGPT session".into())
        })?;

        let mut form = HashMap::new();
        form.insert("grant_type", "refresh_token");
        form.insert("client_id", client_id);
        form.insert("refresh_token", refresh_token.as_str());

        if let Some(secret) = client_secret {
            if !secret.trim().is_empty() {
                form.insert("client_secret", secret.trim());
            }
        }

        let resp = http_client
            .post(self.token_url())
            .header("Accept", "application/json")
            .form(&form)
            .send()
            .await
            .map_err(|e| AuthError::NetworkUnavailable(format!("Token refresh request failed: {}", e)))?;

        if !resp.status().is_success() {
            let err_body = resp.text().await.unwrap_or_default();
            return Err(AuthError::TokenExpired(format!(
                "Failed to refresh ChatGPT token: {}",
                err_body
            )));
        }

        let token_data: OpenAiTokenResponse = resp
            .json()
            .await
            .map_err(|e| AuthError::AuthFailed(format!("Failed to parse refreshed token: {}", e)))?;

        let expires_at = token_data.expires_in.map(|secs| {
            Utc::now() + chrono::Duration::seconds(secs as i64)
        });

        let new_refresh = token_data.refresh_token.or_else(|| cred.refresh_token.clone());

        Ok(OAuthCredential {
            provider: self.provider_id().to_string(),
            access_token: token_data.access_token,
            refresh_token: new_refresh,
            expires_at,
            token_type: token_data.token_type.unwrap_or_else(|| "Bearer".to_string()),
            scopes: cred.scopes.clone(),
        })
    }
}

/// Retrieve configured OpenAI OAuth Client ID
pub fn get_openai_oauth_client_id() -> std::result::Result<String, String> {
    std::env::var("OPENAI_OAUTH_CLIENT_ID")
        .or_else(|_| std::env::var("OPENAI_CLIENT_ID"))
        .map(|v| v.trim().to_string())
        .map_err(|_| {
            "OpenAI OAuth Client ID not configured. Set OPENAI_OAUTH_CLIENT_ID in your src-tauri/.env file."
                .to_string()
        })
}

/// Silent auto-refresh helper: Returns a valid access token, refreshing if expiring soon.
pub async fn get_valid_openai_token(http_client: &reqwest::Client) -> Option<String> {
    let store = WindowsSecretStore;
    let mut tokens = match store.load_openai_tokens() {
        Ok(Some(t)) => t,
        _ => return None,
    };

    if !tokens.should_refresh() {
        return Some(tokens.access_token);
    }

    // Refresh needed
    let client_id = match tokens
        .client_id
        .clone()
        .or_else(|| std::env::var("OPENAI_OAUTH_CLIENT_ID").ok())
    {
        Some(id) if !id.trim().is_empty() => id.trim().to_string(),
        _ => return Some(tokens.access_token), // Fallback to current token if client_id missing
    };

    let client_secret = std::env::var("OPENAI_OAUTH_CLIENT_SECRET")
        .ok()
        .filter(|s| !s.trim().is_empty());

    let cred = OAuthCredential {
        provider: "openai".to_string(),
        access_token: tokens.access_token.clone(),
        refresh_token: tokens.refresh_token.clone(),
        expires_at: Some(chrono::DateTime::from_timestamp(tokens.expiry as i64, 0).unwrap_or_else(Utc::now)),
        token_type: "Bearer".to_string(),
        scopes: tokens.scopes.clone(),
    };

    let provider = OpenAiOAuthProvider;
    match provider.refresh_token(http_client, &client_id, client_secret.as_deref(), &cred).await {
        Ok(new_cred) => {
            let expiry = new_cred
                .expires_at
                .map(|t| t.timestamp() as u64)
                .unwrap_or_else(|| {
                    let now = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_secs();
                    now + 3600
                });

            tokens.access_token = new_cred.access_token.clone();
            tokens.refresh_token = new_cred.refresh_token.or(tokens.refresh_token);
            tokens.expiry = expiry;

            let _ = store.save_openai_tokens(&tokens);
            tracing::info!("[OPENAI_OAUTH] Refreshed ChatGPT OAuth token successfully");
            Some(new_cred.access_token)
        }
        Err(e) => {
            tracing::warn!("[OPENAI_OAUTH] Failed to silently refresh token: {}", e);
            Some(tokens.access_token)
        }
    }
}
