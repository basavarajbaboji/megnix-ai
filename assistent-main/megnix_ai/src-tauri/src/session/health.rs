// src-tauri/src/session/health.rs
use crate::session::provider::SessionProvider;
use anyhow::Result;
use std::sync::Arc;

pub struct HealthService;

impl HealthService {
    pub async fn check_provider_health(provider: Arc<dyn SessionProvider>) -> Result<bool> {
        provider.health_check().await
    }
}
