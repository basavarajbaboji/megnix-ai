// src-tauri/src/oauth/provider.rs
use crate::oauth::errors::Result;
use crate::oauth::pkce::Pkce;
use crate::oauth::profile::UserProfile;
use crate::oauth::token_manager::OAuthCredential;
use async_trait::async_trait;

#[async_trait]
pub trait OAuthProvider: Send + Sync {
    /// Provider identifier (e.g. "github", "discord", "slack", "notion")
    fn provider_id(&self) -> &'static str;

    /// Authorization base URL
    fn auth_url(&self) -> &'static str;

    /// Token endpoint URL
    fn token_url(&self) -> &'static str;

    /// Default scopes required
    fn default_scopes(&self) -> Vec<String>;

    /// Whether this provider supports token refresh
    fn supports_refresh(&self) -> bool {
        true
    }

    /// Exchange authorization code for OAuthCredential
    async fn exchange_code(
        &self,
        http_client: &reqwest::Client,
        client_id: &str,
        client_secret: Option<&str>,
        code: &str,
        redirect_uri: &str,
        pkce: &Pkce,
    ) -> Result<OAuthCredential>;

    /// Fetch user profile details using the valid OAuthCredential
    async fn fetch_profile(
        &self,
        http_client: &reqwest::Client,
        cred: &OAuthCredential,
    ) -> Result<UserProfile>;

    /// Optional token refresh implementation
    async fn refresh_token(
        &self,
        _http_client: &reqwest::Client,
        _client_id: &str,
        _client_secret: Option<&str>,
        _cred: &OAuthCredential,
    ) -> Result<OAuthCredential> {
        Err(crate::oauth::errors::AuthError::ConfigError(
            "Refresh token not supported for this provider".into(),
        ))
    }
}
