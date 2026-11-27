// src-tauri/src/oauth/manager.rs
use crate::oauth::dispatcher::{ConnectorEvent, EventDispatcher};
use crate::oauth::errors::{AuthError, Result};
use crate::oauth::flow::AuthorizationFlow;
use crate::oauth::pkce::Pkce;
use crate::oauth::profile::UserProfile;
use crate::oauth::provider::OAuthProvider;
use crate::oauth::token_manager::OAuthCredential;
use std::sync::Arc;

pub struct OAuthManager {
    http_client: reqwest::Client,
}

impl OAuthManager {
    pub fn new(http_client: reqwest::Client) -> Self {
        Self { http_client }
    }

    pub async fn execute_flow<R: tauri::Runtime>(
        &self,
        app: &tauri::AppHandle<R>,
        provider: Arc<dyn OAuthProvider>,
        client_id: &str,
        client_secret: Option<&str>,
    ) -> Result<(OAuthCredential, UserProfile)> {
        let provider_id = provider.provider_id();

        // 1. Emit Authorizing event
        EventDispatcher::emit(
            app,
            ConnectorEvent::Refreshing {
                provider: provider_id.to_string(),
            },
        );

        // 2. Generate PKCE
        let pkce = Pkce::new();

        // 3. Launch Authorization Flow (Loopback listener)
        let flow_result = AuthorizationFlow::run(
            provider.auth_url(),
            client_id,
            &provider.default_scopes(),
            &pkce,
        )
        .await?;

        // 4. Exchange code for credentials
        let cred = provider
            .exchange_code(
                &self.http_client,
                client_id,
                client_secret,
                &flow_result.code,
                &flow_result.redirect_uri,
                &pkce,
            )
            .await?;

        // 5. Fetch Profile
        let profile = provider
            .fetch_profile(&self.http_client, &cred)
            .await?;

        // 6. Emit Connected event
        EventDispatcher::emit(
            app,
            ConnectorEvent::Connected {
                provider: provider_id.to_string(),
                account_id: profile.account_id.clone(),
                display_name: profile.display_name.clone(),
            },
        );

        Ok((cred, profile))
    }
}
