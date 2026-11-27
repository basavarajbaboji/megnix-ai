// Model Registry - Cached model list with provider association
// Frontend sees only display names, backend routes by provider + model_id

use crate::providers::{get_provider, AuthStyle, ProviderId, PROVIDERS};
use crate::secrets;
use parking_lot::RwLock;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use tauri::Emitter;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Capability {
    // Existing capabilities
    #[serde(rename = "web_search")]
    WebSearch,
    #[serde(rename = "reasoning")]
    Reasoning,
    #[serde(rename = "coding")]
    Coding,
    #[serde(rename = "fast")]
    Fast,
    #[serde(rename = "file_io")]
    FileIo,
    #[serde(rename = "images")]
    Images,
    #[serde(rename = "audio")]
    Audio,
    #[serde(rename = "video")]
    Video,
    #[serde(rename = "documents")]
    Documents,
    #[serde(rename = "thinking")]
    Thinking,
    #[serde(rename = "function_calling")]
    FunctionCalling,
    #[serde(rename = "json_schema")]
    JsonSchema,
    #[serde(rename = "system_instructions")]
    SystemInstructions,

    // New granular capabilities
    #[serde(rename = "chat")]
    Chat,
    #[serde(rename = "image_input")]
    ImageInput,
    #[serde(rename = "image_generation")]
    ImageGeneration,
    #[serde(rename = "image_editing")]
    ImageEditing,
    #[serde(rename = "video_input")]
    VideoInput,
    #[serde(rename = "video_generation")]
    VideoGeneration,
    #[serde(rename = "video_editing")]
    VideoEditing,
    #[serde(rename = "audio_input")]
    AudioInput,
    #[serde(rename = "music_generation")]
    MusicGeneration,
    #[serde(rename = "speech_synthesis")]
    SpeechSynthesis, // TTS
    #[serde(rename = "speech_recognition")]
    SpeechRecognition, // STT
    #[serde(rename = "embeddings")]
    Embeddings,
    #[serde(rename = "tool_calling")]
    ToolCalling,
    #[serde(rename = "json_mode")]
    JsonMode,
    #[serde(rename = "streaming")]
    Streaming,
    #[serde(rename = "code_execution")]
    CodeExecution,
    #[serde(rename = "computer_use")]
    ComputerUse,
    #[serde(rename = "document_input")]
    DocumentInput,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ProviderFeature {
    Streaming,
    Vision,
    Audio,
    Images,
    Video,
    JsonMode,
    ToolCalling,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ProviderStatus {
    Disconnected,
    Connecting,
    Connected,
    Unauthorized,
    QuotaExceeded,
    RateLimited,
    Offline,
}

impl ProviderStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Disconnected => "Disconnected",
            Self::Connecting => "Connecting",
            Self::Connected => "Connected",
            Self::Unauthorized => "Unauthorized",
            Self::QuotaExceeded => "QuotaExceeded",
            Self::RateLimited => "RateLimited",
            Self::Offline => "Offline",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ModelRef {
    pub provider: ProviderId,
    pub id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderMetadata {
    pub raw: serde_json::Value,
    pub fetched_at: std::time::SystemTime,
    pub api_version: Option<String>,
    pub provider_features: HashSet<ProviderFeature>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelInfo {
    /// Original provider model identifier used for API routing.
    pub id: String,
    /// Provider this model belongs to
    pub provider: ProviderId,
    /// Structured model reference
    pub reference: ModelRef,
    /// Display name (can be same as id, or cleaned up)
    pub display_name: String,
    /// Core Swarm capabilities for Weighted Routing
    #[serde(default)]
    pub capabilities: Vec<Capability>,
    /// Auditing map tracking how each capability was resolved with evidence
    #[serde(default)]
    pub capability_evidence: HashMap<Capability, CapabilityEvidence>,
    /// Speed score mapping (0-10)
    #[serde(default)]
    pub latency_score: u8,
    /// Cost score mapping (0-10, lower is better for cost)
    #[serde(default)]
    pub cost_score: u8,
    /// Native architectural context limit discovered from GGUF/model metadata
    #[serde(default)]
    pub native_context: u32,
    /// Model-specific input token ceiling
    #[serde(default)]
    pub input_token_limit: u32,
    /// Model-specific output token generation ceiling
    #[serde(default)]
    pub output_token_limit: u32,
    /// User/provider configured output token target
    #[serde(default)]
    pub output_target: Option<usize>,
    /// Effective context after resolving native, provider, hardware, and user overrides
    #[serde(default)]
    pub effective_context: u32,
    /// Tokens max window (alias for effective_context for compatibility)
    #[serde(default)]
    pub context: u32,
    /// Hard concurrency bounds
    #[serde(default)]
    pub max_parallel: u8,
    /// Provider-specific metadata
    pub metadata: ProviderMetadata,
}

#[derive(Clone)]
pub struct ProviderCache {
    pub provider: ProviderId,
    pub fetched_at: std::time::Instant,
    pub models: Vec<ModelInfo>,
    pub status: ProviderStatus,
    pub config_signature: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct StoredProviderCapabilityCache {
    provider: ProviderId,
    fetched_at_unix: u64,
    models: Vec<ModelInfo>,
    status: ProviderStatus,
    config_signature: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct StoredCapabilityCache {
    providers: Vec<StoredProviderCapabilityCache>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CapabilitySource {
    #[serde(rename = "provider_discovery")]
    ProviderDiscovery,
    #[serde(rename = "registry")]
    Registry,
    #[serde(rename = "metadata")]
    Metadata,
    #[serde(rename = "heuristic")]
    Heuristic,
    #[serde(rename = "default")]
    Default,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CapabilityEvidence {
    pub source: CapabilitySource,
    pub evidence: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelLimits {
    pub max_images: usize,
    pub max_video_size_mb: u64,
    pub max_audio_size_mb: u64,
    pub max_document_size_mb: u64,
    pub max_tokens: usize,
    pub max_image_resolution: Option<(u32, u32)>,
    pub max_video_duration_secs: Option<u64>,
    pub max_audio_duration_secs: Option<u64>,
}

impl Default for ModelLimits {
    fn default() -> Self {
        Self {
            max_images: 10,
            max_video_size_mb: 100,
            max_audio_size_mb: 50,
            max_document_size_mb: 25,
            max_tokens: 100_000,
            max_image_resolution: None,
            max_video_duration_secs: None,
            max_audio_duration_secs: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegistryEntry {
    pub capabilities: Vec<Capability>,
    pub limits: ModelLimits,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UnifiedRegistry {
    #[serde(default)]
    pub providers: HashMap<ProviderId, RegistryEntry>,
    #[serde(default)]
    pub models: HashMap<String, RegistryEntry>,
    #[serde(default)]
    pub families: HashMap<String, Vec<Capability>>,
}

use once_cell::sync::Lazy;

static LOCAL_REGISTRY: Lazy<std::sync::Mutex<UnifiedRegistry>> = Lazy::new(|| {
    std::sync::Mutex::new(UnifiedRegistry {
        providers: HashMap::new(),
        models: HashMap::new(),
        families: HashMap::new(),
    })
});

impl ModelInfo {
    pub fn new(id: String, display_name: String, provider: ProviderId) -> Self {
        let (caps, latency, cost, context, max_p) = match provider {
            ProviderId::Ollama => (
                vec![Capability::Fast, Capability::FileIo, Capability::Reasoning],
                8,
                1,
                8192,
                1,
            ),
            ProviderId::Gemini => (
                vec![
                    Capability::WebSearch,
                    Capability::Fast,
                    Capability::Reasoning,
                ],
                9,
                3,
                1_048_576,
                4,
            ),
            ProviderId::HuggingFace | ProviderId::Replicate => {
                (vec![Capability::Fast], 7, 3, 8192, 4)
            }
            ProviderId::Custom => (
                vec![Capability::Reasoning, Capability::FileIo],
                6,
                4,
                32_768,
                2,
            ),
            _ => (
                vec![Capability::Reasoning, Capability::Coding],
                6,
                5,
                128_000,
                2,
            ),
        };

        let mut capability_evidence = HashMap::new();
        for cap in &caps {
            capability_evidence.insert(
                *cap,
                CapabilityEvidence {
                    source: CapabilitySource::Default,
                    evidence: "built-in provider default capability".to_string(),
                },
            );
        }

        let model_ref = ModelRef {
            provider,
            id: id.clone(),
        };

        Self {
            id,
            provider,
            reference: model_ref,
            display_name,
            capabilities: caps,
            capability_evidence,
            latency_score: latency,
            cost_score: cost,
            native_context: context,
            input_token_limit: context,
            output_token_limit: 8192,
            output_target: Some(8192),
            effective_context: context,
            context,
            max_parallel: max_p,
            metadata: ProviderMetadata {
                raw: serde_json::json!({}),
                fetched_at: std::time::SystemTime::now(),
                api_version: None,
                provider_features: HashSet::new(),
            },
        }
    }

    pub fn detected(id: String, provider: ProviderId) -> Self {
        let display_name = if provider == ProviderId::Ollama {
            id.clone()
        } else {
            format!("{} cloud", id)
        };
        Self::new(id, display_name, provider)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegistrySnapshot {
    pub version: u64,
    pub updated_at_secs: u64,
    pub health: crate::provider_trait::RegistryHealth,
    pub providers: HashMap<ProviderId, crate::provider_trait::ProviderInfo>,
    pub models: HashMap<String, ModelInfo>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolvedContextBudget {
    pub native_context: usize,
    pub provider_limit: usize,
    pub hardware_safe_limit: usize,
    pub effective_context: usize,
    pub output_reserve: usize,
    pub effective_input_budget: usize,
}

/// Session-cached model registry
pub struct ModelRegistry {
    models: RwLock<Vec<ModelInfo>>,
    last_refresh: RwLock<Option<std::time::Instant>>,
    client: Client,
    refresh_lock: tokio::sync::Mutex<()>, // Prevent parallel refreshes

    // Per-provider caching and voice caching
    pub caches: RwLock<HashMap<ProviderId, ProviderCache>>,
    pub cached_voices: RwLock<HashMap<String, Vec<String>>>, // Keyed by "provider/model_id"
    pub app_handle: RwLock<Option<tauri::AppHandle>>,
}

impl ModelRegistry {
    pub fn new() -> Self {
        let registry = Self {
            models: RwLock::new(Vec::new()),
            last_refresh: RwLock::new(None),
            client: crate::multi_send::HTTP_CLIENT.clone(),
            refresh_lock: tokio::sync::Mutex::new(()),
            caches: RwLock::new(HashMap::new()),
            cached_voices: RwLock::new(HashMap::new()),
            app_handle: RwLock::new(None),
        };
        registry.load_persisted_capability_cache();
        registry
    }

    pub fn set_app_handle(&self, handle: tauri::AppHandle) {
        *self.app_handle.write() = Some(handle);
    }

    /// Read-Only Registry Queries

    pub fn get_models_by_capability(&self, capability: Capability) -> Vec<ModelInfo> {
        let configured = secrets::get_configured_providers();
        self.models
            .read()
            .iter()
            .filter(|m| {
                (m.provider == ProviderId::Ollama || configured.contains(&m.provider))
                    && m.capabilities.contains(&capability)
            })
            .cloned()
            .collect()
    }

    pub fn chat_models(&self) -> Vec<ModelInfo> {
        self.get_models_by_capability(Capability::Chat)
    }

    pub fn tts_models(&self) -> Vec<ModelInfo> {
        self.get_models_by_capability(Capability::SpeechSynthesis)
    }

    pub fn stt_models(&self) -> Vec<ModelInfo> {
        self.get_models_by_capability(Capability::SpeechRecognition)
    }

    /// Monotonic Versioning & Health
    pub fn get_version(&self) -> u64 {
        GLOBAL_VERSION.load(std::sync::atomic::Ordering::SeqCst)
    }

    pub fn get_health(&self) -> crate::provider_trait::RegistryHealth {
        if self.models.read().is_empty() {
            crate::provider_trait::RegistryHealth::Offline
        } else {
            crate::provider_trait::RegistryHealth::Healthy
        }
    }

    /// Transactional Atomic Commit for Provider Sync Stage 4
    pub fn commit_transaction(
        &self,
        provider_id: ProviderId,
        _provider_info: crate::provider_trait::ProviderInfo,
        new_models: Vec<ModelInfo>,
    ) -> u64 {
        {
            let mut caches = self.caches.write();
            caches.insert(
                provider_id,
                ProviderCache {
                    provider: provider_id,
                    fetched_at: std::time::Instant::now(),
                    models: new_models,
                    status: ProviderStatus::Connected,
                    config_signature: Self::get_provider_config_signature(provider_id),
                },
            );
        }
        self.rebuild_merged_models();
        self.persist_capability_cache();
        let version = GLOBAL_VERSION.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
        if let Some(ref handle) = *self.app_handle.read() {
            let _ = handle.emit("RegistryUpdated", serde_json::json!({ "version": version }));
        }
        version
    }

    pub fn commit_removal(&self, provider_id: ProviderId) -> u64 {
        self.remove_provider_cache(provider_id);
        let version = GLOBAL_VERSION.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
        if let Some(ref handle) = *self.app_handle.read() {
            let _ = handle.emit("RegistryUpdated", serde_json::json!({ "version": version }));
        }
        version
    }

    /// Get cached models (returns empty if never refreshed)
    pub fn get_models(&self) -> Vec<ModelInfo> {
        let configured = secrets::get_configured_providers();
        self.models
            .read()
            .iter()
            .filter(|m| m.provider == ProviderId::Ollama || configured.contains(&m.provider))
            .cloned()
            .collect()
    }

    /// Get model by ID (for routing)
    pub fn get_model(&self, id: &str) -> Option<ModelInfo> {
        self.models.read().iter().find(|m| m.id == id).cloned()
    }

    pub fn get_model_for_provider(&self, id: &str, provider: ProviderId) -> Option<ModelInfo> {
        self.models
            .read()
            .iter()
            .find(|m| m.id == id && m.provider == provider)
            .cloned()
    }

    pub fn register_model(&self, model: ModelInfo) {
        let provider = model.provider;
        {
            let mut caches = self.caches.write();
            let entry = caches.entry(provider).or_insert_with(|| ProviderCache {
                provider,
                fetched_at: std::time::Instant::now(),
                models: Vec::new(),
                status: ProviderStatus::Connected,
                config_signature: Self::get_provider_config_signature(provider),
            });
            if let Some(pos) = entry.models.iter().position(|m| m.id == model.id) {
                entry.models[pos] = model;
            } else {
                entry.models.push(model);
            }
        }
        self.rebuild_merged_models();
    }



    /// Calculate hardware-safe limit based on system RAM/VRAM capacity
    pub fn get_hardware_safe_limit(&self, provider: Option<ProviderId>) -> usize {
        let is_local = matches!(provider, Some(ProviderId::Ollama) | Some(ProviderId::Custom));
        if is_local {
            // Local inference: allocate safe context based on available RAM/VRAM
            let mut sys = sysinfo::System::new_all();
            sys.refresh_memory();
            let total_ram_mb = sys.total_memory() / (1024 * 1024);
            if total_ram_mb >= 32_000 {
                65_536
            } else if total_ram_mb >= 16_000 {
                32_768
            } else if total_ram_mb >= 8_000 {
                16_384
            } else {
                8_192
            }
        } else {
            // Cloud providers manage their own distributed KV cache
            2_097_152
        }
    }

    /// Single Source of Truth resolver for effective context and token budgeting
    pub fn resolve_context_budget(
        &self,
        id: &str,
        provider: Option<ProviderId>,
    ) -> ResolvedContextBudget {
        let clean_id = id.trim();
        let lower_id = clean_id.to_lowercase();

        let model_match = self.models.read().iter().find(|m| {
            m.id == clean_id
                || m.id.to_lowercase() == lower_id
                || m.display_name.to_lowercase() == lower_id
        }).cloned();

        let (native_ctx, input_limit, output_limit, target_out) = if let Some(ref m) = model_match {
            let nat = if m.native_context > 0 { m.native_context as usize } else if m.context > 0 { m.context as usize } else { 8192 };
            let inp = if m.input_token_limit > 0 { m.input_token_limit as usize } else { nat };
            let out = if m.output_token_limit > 0 { m.output_token_limit as usize } else { 8192 };
            (nat, inp, out, m.output_target)
        } else {
            let default_nat = if let Some(prov) = provider {
                match prov {
                    ProviderId::Ollama => 8192,
                    ProviderId::Gemini => 1_048_576,
                    ProviderId::Anthropic => 200_000,
                    ProviderId::Custom => 32_768,
                    _ => 128_000,
                }
            } else if lower_id.contains("ollama") || lower_id.contains("llama") || lower_id.contains("qwen") {
                8192
            } else {
                128_000
            };
            (default_nat, default_nat, 8192, Some(8192))
        };

        let provider_limit = input_limit;
        let hardware_safe_limit = self.get_hardware_safe_limit(provider);

        // Effective context = min(native, provider, hardware)
        let effective_context = native_ctx.min(provider_limit).min(hardware_safe_limit).max(512);

        let target = target_out.unwrap_or(8192);
        // Dynamic output reserve: min(output_limit, target, 20% of effective_context) with a safe floor of 256 tokens
        let output_reserve = output_limit.min(target).min((effective_context as f64 * 0.20) as usize).max(256);
        let effective_input_budget = effective_context.saturating_sub(output_reserve);

        ResolvedContextBudget {
            native_context: native_ctx,
            provider_limit,
            hardware_safe_limit,
            effective_context,
            output_reserve,
            effective_input_budget,
        }
    }

    /// Resolve effective model context limit safely with normalized matching and provider fallback defaults.
    pub fn resolve_context_limit(&self, id: &str, provider: Option<ProviderId>) -> usize {
        self.resolve_context_budget(id, provider).effective_context
    }

    pub fn get_provider_status(&self, provider: ProviderId) -> ProviderStatus {
        self.caches
            .read()
            .get(&provider)
            .map(|cache| cache.status)
            .unwrap_or(ProviderStatus::Disconnected)
    }

    /// Voice caching helpers
    pub fn get_cached_voices(&self, cache_key: &str) -> Option<Vec<String>> {
        self.cached_voices.read().get(cache_key).cloned()
    }

    pub fn cache_voices(&self, cache_key: &str, voices: Vec<String>) {
        self.cached_voices
            .write()
            .insert(cache_key.to_string(), voices);
    }

    /// Helper to resolve model capabilities with their audit sources
    pub fn resolve_capabilities_with_sources(
        &self,
        id: &str,
        provider: ProviderId,
    ) -> (
        std::collections::HashSet<Capability>,
        std::collections::HashMap<Capability, CapabilityEvidence>,
    ) {
        let mut caps = std::collections::HashSet::new();
        let mut evidence_map = std::collections::HashMap::new();

        if let Some(model) = self.get_model_for_provider(id, provider) {
            for cap in &model.capabilities {
                caps.insert(*cap);
                let ev = model
                    .capability_evidence
                    .get(cap)
                    .cloned()
                    .unwrap_or_else(|| CapabilityEvidence {
                        source: CapabilitySource::ProviderDiscovery,
                        evidence: "provider native discovery".to_string(),
                    });
                evidence_map.insert(*cap, ev);
            }
        }

        (caps, evidence_map)
    }

    /// Dynamically resolve model capabilities using a 4-layered priority system
    pub fn resolve_model_capabilities(
        &self,
        id: &str,
        provider: ProviderId,
    ) -> std::collections::HashSet<Capability> {
        let (caps, _) = self.resolve_capabilities_with_sources(id, provider);
        caps
    }

    /// Get capability evidence mapping for auditing/debugging
    pub fn resolve_model_capability_evidence(
        &self,
        id: &str,
        provider: ProviderId,
    ) -> std::collections::HashMap<Capability, CapabilityEvidence> {
        let (_, evidence) = self.resolve_capabilities_with_sources(id, provider);
        evidence
    }

    fn capability_cache_path() -> PathBuf {
        crate::app_paths::app_data_dir().join("model_capability_cache.json")
    }

    fn unix_now() -> u64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs()
    }

    fn load_persisted_capability_cache(&self) {
        let path = Self::capability_cache_path();
        let Ok(content) = std::fs::read_to_string(&path) else {
            return;
        };
        let Ok(stored) = serde_json::from_str::<StoredCapabilityCache>(&content) else {
            tracing::warn!(
                "[MODEL_REGISTRY] Ignoring unreadable capability cache at {:?}",
                path
            );
            return;
        };

        {
            let mut caches = self.caches.write();
            for provider_cache in stored.providers {
                caches.insert(
                    provider_cache.provider,
                    ProviderCache {
                        provider: provider_cache.provider,
                        fetched_at: std::time::Instant::now(),
                        models: provider_cache.models,
                        status: provider_cache.status,
                        config_signature: provider_cache.config_signature,
                    },
                );
            }
        }
        self.rebuild_merged_models();
    }

    fn persist_capability_cache(&self) {
        let path = Self::capability_cache_path();
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }

        let providers = self
            .caches
            .read()
            .values()
            .map(|cache| StoredProviderCapabilityCache {
                provider: cache.provider,
                fetched_at_unix: Self::unix_now(),
                models: cache.models.clone(),
                status: cache.status,
                config_signature: cache.config_signature.clone(),
            })
            .collect();

        let stored = StoredCapabilityCache { providers };
        if let Ok(json) = serde_json::to_string_pretty(&stored) {
            let _ = std::fs::write(path, json);
        }
    }

    pub fn remove_provider_cache(&self, provider_id: ProviderId) {
        self.caches.write().remove(&provider_id);
        self.rebuild_merged_models();
        self.persist_capability_cache();
    }

    fn add_capability(
        model: &mut ModelInfo,
        capability: Capability,
        source: CapabilitySource,
        evidence: impl Into<String>,
    ) {
        if !model.capabilities.contains(&capability) {
            model.capabilities.push(capability);
        }
        model.capability_evidence.insert(
            capability,
            CapabilityEvidence {
                source,
                evidence: evidence.into(),
            },
        );

        match capability {
            Capability::ImageInput | Capability::Images => {
                model
                    .metadata
                    .provider_features
                    .insert(ProviderFeature::Vision);
            }
            Capability::AudioInput | Capability::Audio => {
                model
                    .metadata
                    .provider_features
                    .insert(ProviderFeature::Audio);
            }
            Capability::VideoInput | Capability::Video => {
                model
                    .metadata
                    .provider_features
                    .insert(ProviderFeature::Video);
            }
            Capability::Streaming => {
                model
                    .metadata
                    .provider_features
                    .insert(ProviderFeature::Streaming);
            }
            Capability::ToolCalling | Capability::FunctionCalling => {
                model
                    .metadata
                    .provider_features
                    .insert(ProviderFeature::ToolCalling);
            }
            Capability::JsonMode | Capability::JsonSchema => {
                model
                    .metadata
                    .provider_features
                    .insert(ProviderFeature::JsonMode);
            }
            _ => {}
        }
    }

    async fn apply_runtime_capability_detection(
        &self,
        models: Vec<ModelInfo>,
        adapter: Arc<dyn crate::provider_adapters::CloudProvider>,
        api_key: &str,
        base_url: Option<&str>,
    ) -> Vec<ModelInfo> {
        let probe_service = adapter.as_capability_probe();
        let speech_service = adapter.as_speech();
        let tiny_wav: Vec<u8> = vec![
            0x52, 0x49, 0x46, 0x46, 0x24, 0x00, 0x00, 0x00, 0x57, 0x41, 0x56, 0x45, 0x66, 0x6d,
            0x74, 0x20, 0x10, 0x00, 0x00, 0x00, 0x01, 0x00, 0x01, 0x00, 0x80, 0x3e, 0x00, 0x00,
            0x00, 0x7d, 0x00, 0x00, 0x02, 0x00, 0x10, 0x00, 0x64, 0x61, 0x74, 0x61, 0x00, 0x00,
            0x00, 0x00,
        ];

        let mut resolved_models = Vec::new();
        for mut model in models {
            let discovered_caps = model.capabilities.clone();
            for capability in discovered_caps {
                model
                    .capability_evidence
                    .entry(capability)
                    .or_insert_with(|| CapabilityEvidence {
                        source: CapabilitySource::ProviderDiscovery,
                        evidence: "provider metadata or validation declared capability".to_string(),
                    });
                Self::add_capability(
                    &mut model,
                    capability,
                    CapabilitySource::ProviderDiscovery,
                    "provider metadata or validation declared capability",
                );
            }

            if let Some(prober) = probe_service {
                for capability in prober.attachment_probe_capabilities() {
                    if model.capabilities.contains(&capability) {
                        continue;
                    }
                    match prober
                        .probe_attachment_capability(capability, &model.id, api_key, base_url)
                        .await
                    {
                        Ok(true) => Self::add_capability(
                            &mut model,
                            capability,
                            CapabilitySource::ProviderDiscovery,
                            "runtime attachment probe accepted a minimal request",
                        ),
                        Ok(false) => {}
                        Err(err) => tracing::debug!(
                            "[MODEL_REGISTRY] Runtime attachment probe failed for {:?}/{} {:?}: {}",
                            model.provider,
                            model.id,
                            capability,
                            err
                        ),
                    }
                }
            }

            if let Some(speech) = speech_service {
                // Probe speech independently of chat: some multimodal/TTS models
                // (e.g. gpt-4o-mini-tts) support both.
                if !model.capabilities.contains(&Capability::SpeechSynthesis) {
                    if speech
                        .synthesize(&model.id, api_key, base_url, ".", "alloy")
                        .await
                        .is_ok()
                    {
                        Self::add_capability(
                            &mut model,
                            Capability::SpeechSynthesis,
                            CapabilitySource::ProviderDiscovery,
                            "runtime speech synthesis probe accepted a minimal request",
                        );
                    }
                }
                if !model.capabilities.contains(&Capability::SpeechRecognition) {
                    if speech
                        .transcribe(&model.id, api_key, base_url, tiny_wav.clone())
                        .await
                        .is_ok()
                    {
                        Self::add_capability(
                            &mut model,
                            Capability::SpeechRecognition,
                            CapabilitySource::ProviderDiscovery,
                            "runtime speech recognition probe accepted a minimal request",
                        );
                    }
                }
            }

            model.capabilities.sort_by_key(|cap| format!("{:?}", cap));
            model.capabilities.dedup();
            if !model.capabilities.is_empty() {
                resolved_models.push(model);
            }
        }

        resolved_models
    }

    /// Retrieve model limits based on capabilities config
    pub fn get_model_limits(&self, id: &str, provider: ProviderId) -> ModelLimits {
        if let Ok(lock) = LOCAL_REGISTRY.lock() {
            if let Some(entry) = lock.models.get(id) {
                return entry.limits.clone();
            }
            if let Some(entry) = lock.providers.get(&provider) {
                return entry.limits.clone();
            }
        }

        // Provider fallback limits
        match provider {
            ProviderId::Gemini => ModelLimits {
                max_images: 100,
                max_video_size_mb: 1000,
                max_audio_size_mb: 200,
                max_document_size_mb: 100,
                max_tokens: 1_048_576,
                max_image_resolution: None,
                max_video_duration_secs: None,
                max_audio_duration_secs: None,
            },
            ProviderId::OpenAI => ModelLimits {
                max_images: 20,
                max_video_size_mb: 512,
                max_audio_size_mb: 100,
                max_document_size_mb: 50,
                max_tokens: 128_000,
                max_image_resolution: None,
                max_video_duration_secs: None,
                max_audio_duration_secs: None,
            },
            _ => ModelLimits::default(),
        }
    }

    /// Helper to generate a signature for a provider's configuration
    fn get_provider_config_signature(provider_id: ProviderId) -> String {
        let mut sig = String::new();
        sig.push_str(provider_id.as_str());
        if let Some(key) = secrets::get_api_key(provider_id) {
            sig.push_str(&key);
        }
        if let Some(endpoint) = secrets::get_provider_endpoint(provider_id) {
            sig.push_str(&endpoint);
        }
        format!("{:x}", Sha256::digest(sig.as_bytes()))
    }

    /// Refresh a single provider's models and cache
    pub async fn refresh_provider(
        &self,
        provider_id: ProviderId,
    ) -> Result<Vec<ModelInfo>, String> {
        self.refresh_provider_internal(provider_id, false).await
    }

    pub async fn refresh_provider_force(
        &self,
        provider_id: ProviderId,
    ) -> Result<Vec<ModelInfo>, String> {
        self.refresh_provider_internal(provider_id, true).await
    }

    async fn refresh_provider_internal(
        &self,
        provider_id: ProviderId,
        force: bool,
    ) -> Result<Vec<ModelInfo>, String> {
        let _lock = self.refresh_lock.lock().await;

        let api_key = if provider_id == ProviderId::Ollama {
            secrets::get_api_key(provider_id).unwrap_or_default()
        } else {
            match secrets::get_api_key(provider_id) {
                Some(key) => key,
                None => {
                    // Remove from cache if no longer configured
                    self.remove_provider_cache(provider_id);
                    return Ok(Vec::new());
                }
            }
        };

        let current_sig = Self::get_provider_config_signature(provider_id);

        // Check cache
        {
            let caches_read = self.caches.read();
            if let Some(cache) = caches_read.get(&provider_id) {
                if !force && cache.config_signature == current_sig {
                    return Ok(cache.models.clone());
                }
            }
        }

        println!("[MODEL_REGISTRY] Refreshing provider: {:?}", provider_id);

        let adapter = match crate::provider_adapters::PROVIDER_MANAGER.get(provider_id) {
            Some(a) => a,
            None => {
                return Err(format!(
                    "No adapter registered for provider {:?}",
                    provider_id
                ))
            }
        };

        let discovery = match adapter.as_discovery() {
            Some(d) => d,
            None => {
                return Err(format!(
                    "Provider {:?} does not support ModelDiscoveryService",
                    provider_id
                ))
            }
        };

        let base_url = secrets::get_provider_endpoint(provider_id);


        let mut models = Vec::new();
        let status = match discovery.fetch_models(&api_key, base_url.as_deref()).await {
            Ok(fetched_models) => {
                let transient_status = fetched_models
                    .iter()
                    .filter_map(|model| {
                        model
                            .metadata
                            .raw
                            .get("access_check_status")
                            .and_then(serde_json::Value::as_u64)
                    })
                    .find_map(|status| match status {
                        429 => Some(ProviderStatus::RateLimited),
                        500..=599 => Some(ProviderStatus::Offline),
                        _ => None,
                    });
                models = fetched_models;
                transient_status.unwrap_or(ProviderStatus::Connected)
            }
            Err(e) => {
                println!(
                    "[MODEL_REGISTRY] Failed to fetch models for {:?}: {}",
                    provider_id, e
                );
                let error_lower = e.to_ascii_lowercase();
                if e.contains("401")
                    || e.contains("Unauthorized")
                    || error_lower.contains("invalid api key")
                {
                    ProviderStatus::Unauthorized
                } else if e.contains("429") || e.contains("Rate") {
                    ProviderStatus::RateLimited
                } else if error_lower.contains("quota")
                    || error_lower.contains("billing")
                    || error_lower.contains("insufficient credits")
                {
                    ProviderStatus::QuotaExceeded
                } else {
                    ProviderStatus::Offline
                }
            }
        };

        if status != ProviderStatus::Connected {
            let cached_models = self
                .caches
                .read()
                .get(&provider_id)
                .filter(|cache| cache.config_signature == current_sig)
                .map(|cache| cache.models.clone());
            if let Some(cached_models) = cached_models {
                if let Some(cache) = self.caches.write().get_mut(&provider_id) {
                    cache.status = status;
                }
                self.rebuild_merged_models();
                return Ok(cached_models);
            }
            // A successful list followed by temporary per-model checks still
            // yields usable models; only a top-level discovery failure has no models.
            if models.is_empty() {
                return Ok(Vec::new());
            }
        }

        models = self
            .apply_runtime_capability_detection(
                models,
                adapter.clone(),
                &api_key,
                base_url.as_deref(),
            )
            .await;

        let cache = ProviderCache {
            provider: provider_id,
            fetched_at: std::time::Instant::now(),
            models: models.clone(),
            status,
            config_signature: current_sig,
        };

        self.caches.write().insert(provider_id, cache);
        self.rebuild_merged_models();
        self.persist_capability_cache();

        // Emit update event to the frontend
        if let Some(ref handle) = *self.app_handle.read() {
            let changed_refs: Vec<ModelRef> = models.iter().map(|m| m.reference.clone()).collect();
            let _ = handle.emit("ModelRegistryUpdated", serde_json::json!({
                "provider": provider_id.as_str(),
                "status": status.as_str(),
                "changed_models": changed_refs,
                "timestamp": std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs()
            }));
        }

        Ok(models)
    }

    /// Rebuild the flat list of all models from all cached providers
    fn rebuild_merged_models(&self) {
        let mut all_models = Vec::new();
        let caches = self.caches.read();
        for cache in caches.values() {
            if !matches!(
                cache.status,
                ProviderStatus::Unauthorized | ProviderStatus::Disconnected
            ) {
                all_models.extend(cache.models.clone());
            }
        }

        // Deduplicate
        let mut seen = HashMap::new();
        all_models.retain(|m| {
            let key = format!("{}:{}", m.provider.as_str(), m.id);
            if seen.contains_key(&key) {
                false
            } else {
                seen.insert(key, true);
                true
            }
        });

        // Sort local first, then cloud
        all_models.sort_by(|a, b| {
            let a_group = if a.provider == ProviderId::Ollama {
                0
            } else {
                1
            };
            let b_group = if b.provider == ProviderId::Ollama {
                0
            } else {
                1
            };
            a_group
                .cmp(&b_group)
                .then_with(|| a.display_name.cmp(&b.display_name))
        });

        *self.models.write() = all_models;
    }

    /// Refresh all configured providers
    pub async fn refresh_all(&self) -> Vec<ModelInfo> {
        for provider_id in ProviderId::all() {
            // Ollama is always active, others need configuration/keys
            if *provider_id == ProviderId::Ollama || secrets::get_api_key(*provider_id).is_some() {
                let _ = self.refresh_provider(*provider_id).await;
            }
        }
        self.get_models()
    }

    pub async fn refresh_all_force(&self) -> Vec<ModelInfo> {
        for provider_id in ProviderId::all() {
            if *provider_id == ProviderId::Ollama || secrets::get_api_key(*provider_id).is_some() {
                let _ = self.refresh_provider_force(*provider_id).await;
            } else {
                self.remove_provider_cache(*provider_id);
            }
        }
        self.get_models()
    }

    /// Backwards-compatible refresh method
    pub async fn refresh(&self) -> Vec<ModelInfo> {
        self.refresh_all().await
    }

    pub async fn refresh_model(&self, model_ref: ModelRef) -> Result<ModelInfo, String> {
        // Refreshing the provider of the model is sufficient
        let models = self.refresh_provider_force(model_ref.provider).await?;
        models
            .into_iter()
            .find(|m| m.id == model_ref.id)
            .ok_or_else(|| format!("Model {} not found after refresh", model_ref.id))
    }
}

pub type SharedModelRegistry = Arc<ModelRegistry>;

pub static GLOBAL_VERSION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

lazy_static::lazy_static! {
    pub static ref MODEL_REGISTRY: SharedModelRegistry = Arc::new(ModelRegistry::new());
}

pub fn create_model_registry() -> SharedModelRegistry {
    MODEL_REGISTRY.clone()
}

// ============================================================================
// AUTONOMOUS MODEL WATCHER
// Polls providers every 30s. If the model list changes (add/remove),
// emits a `models_changed` event so the frontend auto-syncs.
// ============================================================================

pub fn start_model_watcher(registry: SharedModelRegistry, app_handle: tauri::AppHandle) {
    use std::collections::HashSet;
    registry.set_app_handle(app_handle.clone());

    tauri::async_runtime::spawn(async move {
        let mut known_ids: HashSet<String> = registry
            .get_models()
            .into_iter()
            .map(|m| format!("{}:{}", m.provider.as_str(), m.id))
            .collect();

        loop {
            tokio::time::sleep(std::time::Duration::from_secs(30)).await;

            let current_models = registry.get_models();
            let current_ids: HashSet<String> = current_models
                .into_iter()
                .map(|m| format!("{}:{}", m.provider.as_str(), m.id))
                .collect();

            if current_ids != known_ids {
                tracing::info!(
                    "[MODEL_WATCHER] Model list changed (old: {}, new: {}). Emitting `models_changed`.",
                    known_ids.len(),
                    current_ids.len()
                );
                known_ids = current_ids;
                let _ = app_handle.emit("models_changed", serde_json::json!({}));
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_context_budget_authority_local_2k() {
        let registry = ModelRegistry::new();
        let mut model = ModelInfo::new(
            "qwen:0.5b".to_string(),
            "qwen:0.5b".to_string(),
            ProviderId::Ollama,
        );
        model.native_context = 2048;
        model.input_token_limit = 2048;
        model.output_token_limit = 2048;
        model.output_target = Some(8192);
        model.effective_context = 2048;
        registry.register_model(model.clone());

        let budget = registry.resolve_context_budget("qwen:0.5b", Some(ProviderId::Ollama));
        assert_eq!(budget.native_context, 2048);
        assert_eq!(budget.effective_context, 2048); // No artificial 4K minimum!
        // output_reserve is min(2048, 8192, 2048 * 0.20 = 409) = 409
        assert_eq!(budget.output_reserve, 409);
        assert_eq!(budget.effective_input_budget, 2048 - 409);
    }

    #[test]
    fn test_context_budget_authority_gemini_1m() {
        let registry = ModelRegistry::new();
        let mut model = ModelInfo::new(
            "gemini-1.5-pro".to_string(),
            "gemini-1.5-pro".to_string(),
            ProviderId::Gemini,
        );
        model.native_context = 1_048_576;
        model.input_token_limit = 1_048_576;
        model.output_token_limit = 8192;
        model.output_target = Some(8192);
        model.effective_context = 1_048_576;
        registry.register_model(model.clone());

        let budget = registry.resolve_context_budget("gemini-1.5-pro", Some(ProviderId::Gemini));
        assert_eq!(budget.native_context, 1_048_576);
        assert_eq!(budget.effective_context, 1_048_576);
        // output_reserve is min(8192, 8192, 1048576 * 0.20 = 209715) = 8192
        assert_eq!(budget.output_reserve, 8192);
        // effective_input_budget is 1048576 - 8192 = 1040384
        assert_eq!(budget.effective_input_budget, 1_040_384);
    }
}
