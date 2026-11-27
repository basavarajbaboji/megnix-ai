// provider_sync.rs - 4-Stage Transactional Provider Synchronization Pipeline

use crate::model_registry::{Capability, ModelInfo, ModelRef, RegistrySnapshot, MODEL_REGISTRY};
use crate::provider_trait::{
    AuthScheme, ModelCapabilities, ProviderAdapter, ProviderInfo, ProviderMetrics, ProviderSession,
    RawDiscoveredModel, RegistryHealth, ValidationStatus, GLOBAL_PROVIDER_FACTORY,
};
use crate::providers::ProviderId;
use reqwest::Client;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;
use tokio::task::JoinSet;

// ── Stage 1: Provider Validator ──────────────────────────────────────────────
pub struct ProviderValidator;

impl ProviderValidator {
    pub async fn validate(session: &ProviderSession) -> Result<ValidationStatus, String> {
        session.adapter.validate(session).await
    }
}

// ── Stage 2: Provider Model Fetcher ───────────────────────────────────────────
pub struct ProviderModelFetcher;

impl ProviderModelFetcher {
    pub async fn fetch(session: &ProviderSession) -> Result<Vec<RawDiscoveredModel>, String> {
        session.adapter.discover_models(session).await
    }
}

// ── Stage 3: Capability Resolver ─────────────────────────────────────────────
pub struct CapabilityResolver;

impl CapabilityResolver {
    pub fn resolve(
        session: &ProviderSession,
        raw_models: Vec<RawDiscoveredModel>,
    ) -> Vec<ModelInfo> {
        raw_models
            .into_iter()
            .map(|raw| session.adapter.resolve_model(raw))
            .collect()
    }
}

// ── Stage 4: Transactional Registry Writer ────────────────────────────────────
pub struct TransactionalRegistryWriter;

impl TransactionalRegistryWriter {
    pub fn commit_provider_sync(
        provider_id: ProviderId,
        provider_info: ProviderInfo,
        models: Vec<ModelInfo>,
    ) -> u64 {
        // Atomic pointer swap transaction on MODEL_REGISTRY
        MODEL_REGISTRY.commit_transaction(provider_id, provider_info, models)
    }

    pub fn commit_provider_removal(provider_id: ProviderId) -> u64 {
        MODEL_REGISTRY.commit_removal(provider_id)
    }
}

// ── Provider Sync Service Orchestrator ────────────────────────────────────────
pub struct ProviderSyncService;

impl ProviderSyncService {
    /// Synchronize a single provider key/session through the 4-stage pipeline
    pub async fn sync_provider(
        provider_id: ProviderId,
        credentials: String,
        endpoint: Option<String>,
    ) -> Result<u64, String> {
        let adapter = GLOBAL_PROVIDER_FACTORY
            .get_adapter(provider_id)
            .ok_or_else(|| format!("No adapter registered for provider {:?}", provider_id))?;

        let session = ProviderSession {
            provider_id,
            endpoint,
            credentials,
            adapter: adapter.clone(),
            cache_etag: None,
            metrics: ProviderMetrics::default(),
        };

        // Stage 1: Validate
        let val_status = ProviderValidator::validate(&session).await?;
        match val_status {
            ValidationStatus::Valid => {}
            ValidationStatus::InvalidCredentials(err) => {
                return Err(format!(
                    "Authentication failed for {:?}: {}",
                    provider_id, err
                ));
            }
            ValidationStatus::QuotaExceeded(err) => {
                return Err(format!("Quota exceeded for {:?}: {}", provider_id, err));
            }
            ValidationStatus::RateLimited(err) => {
                return Err(format!("Rate limited for {:?}: {}", provider_id, err));
            }
            ValidationStatus::NetworkError(err) => {
                return Err(format!(
                    "Network error connecting to {:?}: {}",
                    provider_id, err
                ));
            }
        }

        // Stage 2: Discover Models
        let raw_models = ProviderModelFetcher::fetch(&session).await?;

        // Stage 3: Resolve Capabilities
        let model_infos = CapabilityResolver::resolve(&session, raw_models);

        // Stage 4: Transactional Commit
        let new_version = TransactionalRegistryWriter::commit_provider_sync(
            provider_id,
            adapter.provider_info(),
            model_infos,
        );

        println!(
            "[PROVIDER_SYNC] Successfully committed provider {:?} (Version: {})",
            provider_id, new_version
        );

        Ok(new_version)
    }

    /// Parallel multi-provider synchronization using tokio::JoinSet
    pub async fn sync_all_configured(
        configured_providers: Vec<(ProviderId, String, Option<String>)>,
    ) -> u64 {
        let mut join_set = JoinSet::new();

        for (provider_id, key, endpoint) in configured_providers {
            join_set.spawn(async move { Self::sync_provider(provider_id, key, endpoint).await });
        }

        let mut last_version = MODEL_REGISTRY.get_version();
        while let Some(res) = join_set.join_next().await {
            if let Ok(Ok(version)) = res {
                last_version = version;
            }
        }

        last_version
    }
}
