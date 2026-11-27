// provider_trait.rs - Universal Trait & Metadata Foundations for Megnix Platform Core

use crate::providers::ProviderId;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;

/// Authentication Scheme for a provider
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum AuthScheme {
    BearerToken,
    XApiKey,
    CustomHeader(String),
    OAuth2,
    None,
}

/// Validation result status returned by ProviderValidator stage
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum ValidationStatus {
    Valid,
    InvalidCredentials(String),
    QuotaExceeded(String),
    RateLimited(String),
    NetworkError(String),
}

/// Detailed health state of the Model Registry & Providers
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum RegistryHealth {
    Healthy,
    Synchronizing,
    Degraded,
    Offline,
    PartiallyAvailable,
    ReadOnly,
}

/// Metrics tracked per provider for monitoring & background refresh
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ProviderMetrics {
    pub last_sync_unix: Option<u64>,
    pub last_success_unix: Option<u64>,
    pub latency_ms: u64,
    pub failure_count: u32,
    pub etag: Option<String>,
    pub model_hash: String,
    pub rate_limit_remaining: Option<u32>,
}

/// Provider-level capabilities and endpoint configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderInfo {
    pub id: ProviderId,
    pub name: String,
    pub base_url: String,
    pub supports_models_endpoint: bool,
    pub supports_tools: bool,
    pub supports_streaming: bool,
    pub supports_embeddings: bool,
    pub supports_images: bool,
    pub supports_audio: bool,
    pub authentication: AuthScheme,
}

/// Grouped granular capabilities per model
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct ModelCapabilities {
    pub chat: bool,
    pub vision: bool,
    pub audio_input: bool,  // STT
    pub audio_output: bool, // TTS
    pub tools: bool,
    pub reasoning: bool,
    pub streaming: bool,
    pub code_execution: bool,
}

/// Raw unparsed model payload returned from discovery
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RawDiscoveredModel {
    pub id: String,
    pub name: Option<String>,
    pub owner: Option<String>,
    pub native_context: Option<u32>,
    pub input_token_limit: Option<u32>,
    pub output_token_limit: Option<u32>,
    pub context_window: Option<u32>,
    pub raw_json: serde_json::Value,
}

/// Transactional session context passed down the 4-stage pipeline
#[derive(Clone)]
pub struct ProviderSession {
    pub provider_id: ProviderId,
    pub endpoint: Option<String>,
    pub credentials: String,
    pub adapter: Arc<dyn ProviderAdapter>,
    pub cache_etag: Option<String>,
    pub metrics: ProviderMetrics,
}

/// Universal Trait Interface for AI Model Providers
#[async_trait]
pub trait ProviderAdapter: Send + Sync {
    fn provider_info(&self) -> ProviderInfo;
    async fn validate(&self, session: &ProviderSession) -> Result<ValidationStatus, String>;
    async fn discover_models(
        &self,
        session: &ProviderSession,
    ) -> Result<Vec<RawDiscoveredModel>, String>;
    fn resolve_model(&self, raw: RawDiscoveredModel) -> crate::model_registry::ModelInfo;
}

/// Thread-safe Factory & Registry for Provider Adapters
#[derive(Default, Clone)]
pub struct ProviderFactory {
    adapters: Arc<parking_lot::RwLock<HashMap<ProviderId, Arc<dyn ProviderAdapter>>>>,
}

impl ProviderFactory {
    pub fn new() -> Self {
        Self {
            adapters: Arc::new(parking_lot::RwLock::new(HashMap::new())),
        }
    }

    pub fn register_adapter(&self, adapter: Arc<dyn ProviderAdapter>) {
        let info = adapter.provider_info();
        self.adapters.write().insert(info.id, adapter);
    }

    pub fn get_adapter(&self, provider_id: ProviderId) -> Option<Arc<dyn ProviderAdapter>> {
        self.adapters.read().get(&provider_id).cloned()
    }

    pub fn list_providers(&self) -> Vec<ProviderInfo> {
        self.adapters
            .read()
            .values()
            .map(|a| a.provider_info())
            .collect()
    }
}

lazy_static::lazy_static! {
    pub static ref GLOBAL_PROVIDER_FACTORY: ProviderFactory = ProviderFactory::new();
}
