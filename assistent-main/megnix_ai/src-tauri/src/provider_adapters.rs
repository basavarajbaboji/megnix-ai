// Pluggable Provider Adapters Layer
// Isolates all provider-specific API logic, request/response formats, and capability detection.

use crate::backend::Message;
use crate::model_registry::{
    Capability, CapabilityEvidence, CapabilitySource, ModelInfo, ModelLimits, ModelRef,
    ProviderFeature, ProviderMetadata,
};
use crate::providers::{get_provider, AuthStyle, ProviderId};
use futures::Stream;
use futures::StreamExt;
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;
use tauri::Emitter;

pub(crate) const THINKING_STREAM_PREFIX: &str = "\u{1e}megnix-thinking:";

fn thinking_stream_chunk(text: &str) -> String {
    format!("{}{}", THINKING_STREAM_PREFIX, text)
}

fn json_text_field(value: &serde_json::Value) -> Option<String> {
    match value {
        serde_json::Value::String(text) => {
            (!text.is_empty()).then(|| text.clone())
        }
        serde_json::Value::Array(items) => {
            let text = items
                .iter()
                .filter_map(json_text_field)
                .collect::<Vec<_>>()
                .join("");
            (!text.is_empty()).then(|| text)
        }
        serde_json::Value::Object(map) => ["content", "text", "thinking", "reasoning", "summary"]
            .iter()
            .find_map(|key| map.get(*key).and_then(json_text_field)),
        _ => None,
    }
}

// ==========================================
// Service Traits
// ==========================================

#[async_trait::async_trait]
pub trait ModelDiscoveryService: Send + Sync {
    async fn fetch_models(
        &self,
        api_key: &str,
        base_url: Option<&str>,
    ) -> Result<Vec<ModelInfo>, String>;
    async fn fetch_voices(&self, model_id: &str, api_key: &str) -> Result<Vec<String>, String>;

    /// Providers own their model taxonomy.  The registry must not infer speech
    /// support from a generic model name because those conventions differ by API.
    fn classify_model(&self, _model_id: &str) -> Vec<Capability> {
        vec![Capability::Chat, Capability::Streaming]
    }
}

fn provider_capability_evidence(
    capabilities: &[Capability],
    evidence: impl Into<String>,
) -> HashMap<Capability, CapabilityEvidence> {
    let evidence = evidence.into();
    capabilities
        .iter()
        .copied()
        .map(|capability| {
            (
                capability,
                CapabilityEvidence {
                    source: CapabilitySource::ProviderDiscovery,
                    evidence: evidence.clone(),
                },
            )
        })
        .collect()
}

fn load_provider_voice_metadata(provider: &str, model_id: &str) -> Vec<String> {
    let manifest_path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("voice_metadata.json");
    let bundle_path = std::env::current_exe().ok().and_then(|executable| {
        executable
            .parent()
            .map(|directory| directory.join("resources").join("voice_metadata.json"))
    });
    let value = std::fs::read_to_string(&manifest_path)
        .or_else(|_| {
            bundle_path
                .ok_or_else(|| std::io::Error::from(std::io::ErrorKind::NotFound))
                .and_then(std::fs::read_to_string)
        })
        .ok()
        .and_then(|contents| serde_json::from_str::<serde_json::Value>(&contents).ok());
    let voices = value
        .as_ref()
        .and_then(|root| root.get(provider))
        .and_then(|provider_data| {
            provider_data
                .get(model_id)
                .or_else(|| provider_data.get("_default"))
        })
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(serde_json::Value::as_str)
        .map(str::to_owned)
        .collect::<Vec<_>>();
    voices
}

#[async_trait::async_trait]
pub trait ChatService: Send + Sync {
    fn generate(
        &self,
        client: reqwest::Client,
        model_id: &str,
        api_key: &str,
        base_url: Option<&str>,
        messages: Vec<Message>,
        app: Option<tauri::AppHandle>,
        query_session_id: Option<String>,
    ) -> Pin<Box<dyn Stream<Item = Result<String, anyhow::Error>> + Send>>;
}

#[async_trait::async_trait]
pub trait SpeechService: Send + Sync {
    async fn synthesize(
        &self,
        model_id: &str,
        api_key: &str,
        base_url: Option<&str>,
        text: &str,
        voice: &str,
    ) -> Result<Vec<u8>, String>;
    async fn transcribe(
        &self,
        model_id: &str,
        api_key: &str,
        base_url: Option<&str>,
        audio_bytes: Vec<u8>,
    ) -> Result<String, String>;
}

#[async_trait::async_trait]
pub trait CapabilityProbeService: Send + Sync {
    fn attachment_probe_capabilities(&self) -> Vec<Capability>;

    async fn probe_attachment_capability(
        &self,
        capability: Capability,
        model_id: &str,
        api_key: &str,
        base_url: Option<&str>,
    ) -> Result<bool, String>;
}

// Future Service Placeholders
pub trait EmbeddingService: Send + Sync {}
pub trait ImageService: Send + Sync {}
pub trait VideoService: Send + Sync {}
pub trait ReasoningService: Send + Sync {}

// ==========================================
// CloudProvider Facade
// ==========================================

pub trait CloudProvider: Send + Sync {
    fn id(&self) -> ProviderId;
    fn as_discovery(&self) -> Option<&dyn ModelDiscoveryService> {
        None
    }
    fn as_chat(&self) -> Option<&dyn ChatService> {
        None
    }
    fn as_speech(&self) -> Option<&dyn SpeechService> {
        None
    }
    fn as_capability_probe(&self) -> Option<&dyn CapabilityProbeService> {
        None
    }

    // Future capability query points
    fn as_embedding(&self) -> Option<&dyn EmbeddingService> {
        None
    }
    fn as_image(&self) -> Option<&dyn ImageService> {
        None
    }
    fn as_video(&self) -> Option<&dyn VideoService> {
        None
    }
    fn as_reasoning(&self) -> Option<&dyn ReasoningService> {
        None
    }
}

// ==========================================
// Provider Manager
// ==========================================

pub struct ProviderManager {
    providers: RwLock<HashMap<ProviderId, Arc<dyn CloudProvider>>>,
}

impl ProviderManager {
    pub fn new() -> Self {
        Self {
            providers: RwLock::new(HashMap::new()),
        }
    }

    pub fn register(&self, provider: Arc<dyn CloudProvider>) {
        self.providers.write().insert(provider.id(), provider);
    }

    pub fn get(&self, id: ProviderId) -> Option<Arc<dyn CloudProvider>> {
        self.providers.read().get(&id).cloned()
    }
}

pub static PROVIDER_MANAGER: once_cell::sync::Lazy<ProviderManager> =
    once_cell::sync::Lazy::new(|| {
        let manager = ProviderManager::new();
        manager.register(Arc::new(OllamaProvider));
        manager.register(Arc::new(OpenAIProvider));
        manager.register(Arc::new(GeminiProvider));
        manager.register(Arc::new(ElevenLabsProvider));
        manager.register(Arc::new(AnthropicProvider));
        manager.register(Arc::new(MistralProvider));
        manager.register(Arc::new(CustomProvider));
        manager
    });

pub fn init_provider_manager() {
    // Force static lazy initialization
    let _ = &*PROVIDER_MANAGER;
}


fn parse_base64_media(item: &str) -> (String, String) {
    if item.starts_with("data:") {
        if let Some(comma_idx) = item.find(',') {
            let header = &item[..comma_idx];
            let data = &item[comma_idx + 1..];
            let mime_type = header
                .strip_prefix("data:")
                .unwrap_or("")
                .split(';')
                .next()
                .unwrap_or("image/jpeg")
                .to_string();
            return (mime_type, data.to_string());
        }
    }
    ("image/jpeg".to_string(), item.to_string())
}

fn clean_base64(s: &str) -> &str {
    if s.starts_with("data:") {
        if let Some(comma_idx) = s.find(',') {
            return &s[comma_idx + 1..];
        }
    }
    s
}

fn tiny_png_b64() -> &'static str {
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+/p9sAAAAASUVORK5CYII="
}

fn tiny_wav_b64() -> String {
    let tiny_wav: [u8; 44] = [
        0x52, 0x49, 0x46, 0x46, 0x24, 0x00, 0x00, 0x00, 0x57, 0x41, 0x56, 0x45, 0x66, 0x6d, 0x74,
        0x20, 0x10, 0x00, 0x00, 0x00, 0x01, 0x00, 0x01, 0x00, 0x80, 0x3e, 0x00, 0x00, 0x00, 0x7d,
        0x00, 0x00, 0x02, 0x00, 0x10, 0x00, 0x64, 0x61, 0x74, 0x61, 0x00, 0x00, 0x00, 0x00,
    ];
    base64::Engine::encode(&base64::prelude::BASE64_STANDARD, tiny_wav)
}

fn tiny_pdf_b64() -> String {
    let pdf = b"%PDF-1.1\n1 0 obj<<>>endobj\ntrailer<<>>\n%%EOF\n";
    base64::Engine::encode(&base64::prelude::BASE64_STANDARD, pdf)
}

fn push_fourcc(buf: &mut Vec<u8>, fourcc: &[u8; 4]) {
    buf.extend_from_slice(fourcc);
}

fn push_u16(buf: &mut Vec<u8>, value: u16) {
    buf.extend_from_slice(&value.to_le_bytes());
}

fn push_u32(buf: &mut Vec<u8>, value: u32) {
    buf.extend_from_slice(&value.to_le_bytes());
}

fn push_i16(buf: &mut Vec<u8>, value: i16) {
    buf.extend_from_slice(&value.to_le_bytes());
}

fn push_i32(buf: &mut Vec<u8>, value: i32) {
    buf.extend_from_slice(&value.to_le_bytes());
}

fn avi_chunk(id: &[u8; 4], payload: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(8 + payload.len() + (payload.len() % 2));
    push_fourcc(&mut bytes, id);
    push_u32(&mut bytes, payload.len() as u32);
    bytes.extend_from_slice(payload);
    if payload.len() % 2 == 1 {
        bytes.push(0);
    }
    bytes
}

fn avi_list(kind: &[u8; 4], payload: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(12 + payload.len() + (payload.len() % 2));
    push_fourcc(&mut bytes, b"LIST");
    push_u32(&mut bytes, (4 + payload.len()) as u32);
    push_fourcc(&mut bytes, kind);
    bytes.extend_from_slice(payload);
    if payload.len() % 2 == 1 {
        bytes.push(0);
    }
    bytes
}

fn tiny_avi_b64() -> String {
    let mut avih_payload = Vec::new();
    for value in [1_000_000, 4, 0, 16, 1, 0, 1, 4, 1, 1, 0, 0, 0, 0] {
        push_u32(&mut avih_payload, value);
    }
    let avih = avi_chunk(b"avih", &avih_payload);

    let mut strh_payload = Vec::new();
    push_fourcc(&mut strh_payload, b"vids");
    push_fourcc(&mut strh_payload, b"DIB ");
    push_u32(&mut strh_payload, 0);
    push_u16(&mut strh_payload, 0);
    push_u16(&mut strh_payload, 0);
    for value in [0, 1, 1, 0, 1, 4, u32::MAX, 0] {
        push_u32(&mut strh_payload, value);
    }
    push_i16(&mut strh_payload, 0);
    push_i16(&mut strh_payload, 0);
    push_i16(&mut strh_payload, 1);
    push_i16(&mut strh_payload, 1);
    let strh = avi_chunk(b"strh", &strh_payload);

    let mut strf_payload = Vec::new();
    push_u32(&mut strf_payload, 40);
    push_i32(&mut strf_payload, 1);
    push_i32(&mut strf_payload, 1);
    push_u16(&mut strf_payload, 1);
    push_u16(&mut strf_payload, 24);
    push_u32(&mut strf_payload, 0);
    push_u32(&mut strf_payload, 4);
    push_i32(&mut strf_payload, 0);
    push_i32(&mut strf_payload, 0);
    push_u32(&mut strf_payload, 0);
    push_u32(&mut strf_payload, 0);
    let strf = avi_chunk(b"strf", &strf_payload);

    let strl = avi_list(b"strl", &[strh, strf].concat());
    let hdrl = avi_list(b"hdrl", &[avih, strl].concat());
    let movi = avi_list(b"movi", &avi_chunk(b"00db", &[0, 0, 0, 0]));

    let mut idx_payload = Vec::new();
    push_fourcc(&mut idx_payload, b"00db");
    push_u32(&mut idx_payload, 16);
    push_u32(&mut idx_payload, 4);
    push_u32(&mut idx_payload, 4);
    let idx = avi_chunk(b"idx1", &idx_payload);

    let payload = [hdrl, movi, idx].concat();
    let mut avi = Vec::with_capacity(12 + payload.len());
    push_fourcc(&mut avi, b"RIFF");
    push_u32(&mut avi, (4 + payload.len()) as u32);
    push_fourcc(&mut avi, b"AVI ");
    avi.extend_from_slice(&payload);
    base64::Engine::encode(&base64::prelude::BASE64_STANDARD, avi)
}

fn probe_payload_for_capability(capability: Capability) -> Option<(&'static str, String)> {
    match capability {
        Capability::ImageInput | Capability::Images => {
            Some(("image/png", tiny_png_b64().to_string()))
        }
        Capability::AudioInput | Capability::Audio => Some(("audio/wav", tiny_wav_b64())),
        Capability::VideoInput | Capability::Video => Some(("video/x-msvideo", tiny_avi_b64())),
        Capability::DocumentInput | Capability::Documents => {
            Some(("application/pdf", tiny_pdf_b64()))
        }
        _ => None,
    }
}

async fn probe_openai_compatible_image(
    endpoint: &str,
    api_key: &str,
    model_id: &str,
) -> Result<bool, String> {
    let url = if endpoint.contains("/chat/completions") {
        endpoint.to_string()
    } else {
        format!("{}/chat/completions", endpoint.trim_end_matches('/'))
    };
    let client = crate::multi_send::HTTP_CLIENT.clone();
    let body = serde_json::json!({
        "model": model_id,
        "messages": [{
            "role": "user",
            "content": [
                { "type": "text", "text": "." },
                {
                    "type": "image_url",
                    "image_url": {
                        "url": format!("data:image/png;base64,{}", tiny_png_b64())
                    }
                }
            ]
        }],
        "max_tokens": 1,
        "stream": false
    });

    let mut req = client.post(url).json(&body);
    if !api_key.is_empty() {
        req = req.header("Authorization", format!("Bearer {}", api_key));
    }

    let response = req.send().await.map_err(|e| e.to_string())?;
    let status = response.status();
    if status.is_success() {
        return Ok(true);
    }

    let body = response.text().await.unwrap_or_default();
    tracing::debug!(
        "[CapabilityProbe] OpenAI-compatible image probe failed for {}: {} {}",
        model_id,
        status,
        body
    );
    Ok(false)
}

async fn probe_gemini_attachment(
    capability: Capability,
    model_id: &str,
    api_key: &str,
) -> Result<bool, String> {
    let Some((mime_type, data)) = probe_payload_for_capability(capability) else {
        return Ok(false);
    };
    let url = format!(
        "https://generativelanguage.googleapis.com/v1beta/models/{}:generateContent?key={}",
        model_id, api_key
    );
    let body = serde_json::json!({
        "contents": [{
            "role": "user",
            "parts": [
                { "text": "." },
                {
                    "inlineData": {
                        "mimeType": mime_type,
                        "data": data
                    }
                }
            ]
        }],
        "generationConfig": { "maxOutputTokens": 1 }
    });

    let response = crate::multi_send::HTTP_CLIENT
        .post(url)
        .json(&body)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let status = response.status();
    if status.is_success() {
        return Ok(true);
    }

    let body = response.text().await.unwrap_or_default();
    tracing::debug!(
        "[CapabilityProbe] Gemini attachment probe failed for {} {:?}: {} {}",
        model_id,
        capability,
        status,
        body
    );
    Ok(false)
}

async fn probe_anthropic_attachment(
    capability: Capability,
    model_id: &str,
    api_key: &str,
) -> Result<bool, String> {
    let attachment = match capability {
        Capability::ImageInput | Capability::Images => serde_json::json!({
            "type": "image",
            "source": {
                "type": "base64",
                "media_type": "image/png",
                "data": tiny_png_b64()
            }
        }),
        Capability::DocumentInput | Capability::Documents => serde_json::json!({
            "type": "document",
            "source": {
                "type": "base64",
                "media_type": "application/pdf",
                "data": tiny_pdf_b64()
            }
        }),
        _ => return Ok(false),
    };

    let body = serde_json::json!({
        "model": model_id,
        "max_tokens": 1,
        "messages": [{
            "role": "user",
            "content": [
                { "type": "text", "text": "." },
                attachment
            ]
        }]
    });

    let response = crate::multi_send::HTTP_CLIENT
        .post("https://api.anthropic.com/v1/messages")
        .header("x-api-key", api_key)
        .header("anthropic-version", "2023-06-01")
        .header("content-type", "application/json")
        .json(&body)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let status = response.status();
    if status.is_success() {
        return Ok(true);
    }

    let body = response.text().await.unwrap_or_default();
    tracing::debug!(
        "[CapabilityProbe] Anthropic attachment probe failed for {} {:?}: {} {}",
        model_id,
        capability,
        status,
        body
    );
    Ok(false)
}

async fn probe_ollama_image(model_id: &str) -> Result<bool, String> {
    let base = crate::secrets::get_provider_endpoint(ProviderId::Ollama)
        .unwrap_or_else(|| "http://127.0.0.1:11434".to_string())
        .replace("localhost", "127.0.0.1");
    let url = format!("{}/api/chat", base.trim_end_matches('/'));

    let body = serde_json::json!({
        "model": model_id,
        "messages": [{
            "role": "user",
            "content": ".",
            "images": [tiny_png_b64()]
        }],
        "stream": false
    });

    let response = crate::multi_send::HTTP_CLIENT
        .post(url)
        .json(&body)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    Ok(response.status().is_success())
}

fn map_openai_message(m: Message) -> OpenAIMessage {
    let text_content = m.content;
    let mut parts = vec![serde_json::json!({
        "type": "text",
        "text": text_content.clone()
    })];

    if let Some(ref items) = m.images {
        for item in items {
            let (mime_type, raw_b64) = parse_base64_media(item);
            if mime_type.starts_with("image/") {
                let data_url = format!("data:{};base64,{}", mime_type, raw_b64);
                parts.push(serde_json::json!({
                    "type": "image_url",
                    "image_url": {
                        "url": data_url
                    }
                }));
            }
        }
    }

    let content = if parts.len() > 1 {
        parts[0] = serde_json::json!({
            "type": "text",
            "text": text_content
        });
        serde_json::Value::Array(parts)
    } else {
        serde_json::Value::String(text_content)
    };

    OpenAIMessage {
        role: m.role,
        content,
    }
}

// ==========================================
// OpenAI-Compatible Request Formats
// ==========================================

#[derive(Serialize)]
struct OpenAIRequest {
    model: String,
    messages: Vec<OpenAIMessage>,
    stream: bool,
}

#[derive(Serialize)]
struct OpenAIMessage {
    role: String,
    content: serde_json::Value,
}

// ==========================================
// 1. Ollama Provider (Local)
// ==========================================

pub struct OllamaProvider;

impl CloudProvider for OllamaProvider {
    fn id(&self) -> ProviderId {
        ProviderId::Ollama
    }
    fn as_discovery(&self) -> Option<&dyn ModelDiscoveryService> {
        Some(self)
    }
    fn as_chat(&self) -> Option<&dyn ChatService> {
        Some(self)
    }
    fn as_capability_probe(&self) -> Option<&dyn CapabilityProbeService> {
        Some(self)
    }
}

#[async_trait::async_trait]
impl CapabilityProbeService for OllamaProvider {
    fn attachment_probe_capabilities(&self) -> Vec<Capability> {
        vec![Capability::ImageInput]
    }

    async fn probe_attachment_capability(
        &self,
        capability: Capability,
        model_id: &str,
        _api_key: &str,
        _base_url: Option<&str>,
    ) -> Result<bool, String> {
        match capability {
            Capability::ImageInput | Capability::Images => probe_ollama_image(model_id).await,
            _ => Ok(false),
        }
    }
}

#[async_trait::async_trait]
impl ModelDiscoveryService for OllamaProvider {
    async fn fetch_models(
        &self,
        api_key: &str,
        base_url: Option<&str>,
    ) -> Result<Vec<ModelInfo>, String> {
        let client = crate::multi_send::HTTP_CLIENT.clone();
        let ollama_base = base_url
            .filter(|s| !s.trim().is_empty())
            .map(|s| s.to_string())
            .unwrap_or_else(|| {
                let manifest_path =
                    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("ollama_url.txt");
                let bundle_path = std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.join("resources").join("ollama_url.txt")));
                std::fs::read_to_string(&manifest_path)
                    .or_else(|_| bundle_path.ok_or_else(|| std::io::Error::from(std::io::ErrorKind::NotFound)).and_then(std::fs::read_to_string))
                    .unwrap_or_else(|_| "http://localhost:11434".to_string())
                    .trim()
                    .to_string()
            });

        let api_key_clean = api_key.trim();
        let has_key = !api_key_clean.is_empty() && api_key_clean != "ollama";

        let tags_url = format!("{}/api/tags", ollama_base.trim_end_matches('/'));
        let v1_models_url = format!("{}/v1/models", ollama_base.trim_end_matches('/'));

        let mut discovered_names: Vec<String> = Vec::new();
        let mut seen = HashSet::new();

        // 1. Fetch from /api/tags (Native Ollama endpoint)
        let mut req = client.get(&tags_url);
        if has_key {
            req = req
                .header("Authorization", format!("Bearer {}", api_key_clean))
                .header("x-api-key", api_key_clean);
        }

        if let Ok(response) = req.send().await {
            if response.status().is_success() {
                #[derive(Deserialize)]
                struct OllamaTagsResponse {
                    models: Vec<OllamaModelItem>,
                }
                #[derive(Deserialize)]
                struct OllamaModelItem {
                    name: String,
                }

                if let Ok(tags_resp) = response.json::<OllamaTagsResponse>().await {
                    for m in tags_resp.models {
                        if seen.insert(m.name.clone()) {
                            discovered_names.push(m.name);
                        }
                    }
                }
            }
        }

        // 2. Fetch from /v1/models (OpenAI-compatible endpoint for remote/cloud models)
        let mut v1_req = client.get(&v1_models_url);
        if has_key {
            v1_req = v1_req
                .header("Authorization", format!("Bearer {}", api_key_clean))
                .header("x-api-key", api_key_clean);
        }

        if let Ok(response) = v1_req.send().await {
            if response.status().is_success() {
                #[derive(Deserialize)]
                struct V1ModelsResponse {
                    data: Vec<V1ModelItem>,
                }
                #[derive(Deserialize)]
                struct V1ModelItem {
                    id: String,
                }

                if let Ok(v1_resp) = response.json::<V1ModelsResponse>().await {
                    for item in v1_resp.data {
                        if seen.insert(item.id.clone()) {
                            discovered_names.push(item.id);
                        }
                    }
                }
            }
        }

        let mut futures = Vec::new();
        for name in discovered_names {
            let client_clone = client.clone();
            let ollama_base_clone = ollama_base.clone();
            let api_key_clone = api_key_clean.to_string();
            futures.push(async move {
                let mut capabilities =
                    vec![Capability::Chat, Capability::Fast, Capability::Embeddings];

                let show_url = format!("{}/api/show", ollama_base_clone.trim_end_matches('/'));
                #[derive(Serialize)]
                struct ShowRequest<'a> {
                    name: &'a str,
                }
                let mut show_req = client_clone
                    .post(&show_url)
                    .json(&ShowRequest { name: &name });
                if !api_key_clone.is_empty() && api_key_clone != "ollama" {
                    show_req = show_req
                        .header("Authorization", format!("Bearer {}", api_key_clone))
                        .header("x-api-key", &api_key_clone);
                }

                if let Ok(show_res) = show_req.send().await {
                    if show_res.status().is_success() {
                        if let Ok(show_body) = show_res.text().await {
                            if show_body.contains("projector")
                                || show_body.contains("vision")
                                || show_body.contains("image")
                            {
                                capabilities.push(Capability::ImageInput);
                            }
                        }
                    }
                }

                let mut provider_features = HashSet::new();
                provider_features.insert(ProviderFeature::Streaming);
                if capabilities.contains(&Capability::ImageInput) {
                    provider_features.insert(ProviderFeature::Vision);
                }

                let model_ref = ModelRef {
                    provider: ProviderId::Ollama,
                    id: name.clone(),
                };

                ModelInfo {
                    id: name.clone(),
                    provider: ProviderId::Ollama,
                    reference: model_ref,
                    display_name: name.clone(),
                    capabilities,
                    capability_evidence: HashMap::new(),
                    metadata: ProviderMetadata {
                        raw: serde_json::json!({}),
                        fetched_at: std::time::SystemTime::now(),
                        api_version: None,
                        provider_features,
                    },
                    latency_score: 8,
                    cost_score: 1,
                    native_context: 8192,
                    input_token_limit: 8192,
                    output_token_limit: 8192,
                    output_target: Some(8192),
                    effective_context: 8192,
                    context: 8192,
                    max_parallel: 1,
                }
            });
        }

        let models = futures::future::join_all(futures).await;
        Ok(models)
    }

    async fn fetch_voices(&self, _model_id: &str, _api_key: &str) -> Result<Vec<String>, String> {
        Ok(Vec::new())
    }
}

#[async_trait::async_trait]
impl ChatService for OllamaProvider {
    fn generate(
        &self,
        client: reqwest::Client,
        model_id: &str,
        api_key: &str,
        base_url: Option<&str>,
        messages: Vec<Message>,
        app: Option<tauri::AppHandle>,
        query_session_id: Option<String>,
    ) -> Pin<Box<dyn Stream<Item = Result<String, anyhow::Error>> + Send>> {
        let ollama_base = base_url
            .filter(|s| !s.trim().is_empty())
            .map(|s| s.to_string())
            .unwrap_or_else(|| {
                let manifest_path =
                    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("ollama_url.txt");
                let bundle_path = std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.join("resources").join("ollama_url.txt")));
                std::fs::read_to_string(&manifest_path)
                    .or_else(|_| bundle_path.ok_or_else(|| std::io::Error::from(std::io::ErrorKind::NotFound)).and_then(std::fs::read_to_string))
                    .unwrap_or_else(|_| "http://127.0.0.1:11434".to_string())
                    .trim()
                    .to_string()
            });

        let ollama_base = ollama_base.replace("localhost", "127.0.0.1");
        let url = format!("{}/api/chat", ollama_base.trim_end_matches('/'));
        let api_key_str = api_key.to_string();

        #[derive(Serialize)]
        struct OllamaOptions {
            num_ctx: u32,
            #[serde(skip_serializing_if = "Option::is_none")]
            num_keep: Option<u32>,
        }

        #[derive(Serialize)]
        struct OllamaChatRequest {
            model: String,
            messages: Vec<OllamaMessage>,
            stream: bool,
            #[serde(skip_serializing_if = "Option::is_none")]
            options: Option<OllamaOptions>,
        }

        #[derive(Serialize)]
        struct OllamaMessage {
            role: String,
            content: String,
            #[serde(skip_serializing_if = "Option::is_none")]
            images: Option<Vec<String>>,
        }

        let ollama_messages: Vec<OllamaMessage> = messages
            .into_iter()
            .map(|m| {
                let text_content = m.content;
                let mut images = Vec::new();

                if let Some(ref items) = m.images {
                    for item in items {
                        let (mime_type, raw_b64) = parse_base64_media(item);
                        if mime_type.starts_with("image/") {
                            images.push(raw_b64);
                        }
                    }
                }

                OllamaMessage {
                    role: m.role,
                    content: text_content,
                    images: if images.is_empty() {
                        None
                    } else {
                        Some(images)
                    },
                }
            })
            .collect();

        let model_id_str = model_id.to_string();

        Box::pin(async_stream::try_stream! {
            // Dynamically query context window from Ollama show API
            let mut num_ctx = 8192;
            let show_url = format!("{}/api/show", ollama_base);
            #[derive(Serialize)]
            struct ShowRequest<'a> { name: &'a str }
            #[derive(Deserialize)]
            struct ShowResponse {
                model_info: Option<serde_json::Value>,
            }
            match tokio::time::timeout(
                Duration::from_secs(3),
                client.post(&show_url).json(&ShowRequest { name: &model_id_str }).send(),
            ).await {
                Ok(Ok(show_res)) if show_res.status().is_success() => {
                    if let Ok(show_resp) = show_res.json::<ShowResponse>().await {
                        if let Some(info) = show_resp.model_info {
                            if let Some(map) = info.as_object() {
                                for (k, v) in map {
                                    if k.ends_with(".context_length") {
                                        if let Some(ctx_val) = v.as_u64() {
                                            num_ctx = ctx_val as u32;
                                            break;
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                Ok(Err(error)) => tracing::debug!("[Ollama] /api/show failed, using default context: {}", error),
                Err(_) => tracing::warn!("[Ollama] /api/show timed out after 3s; continuing with the chat request"),
                _ => {}
            }

            let system_prompt_tokens = ollama_messages
                .first()
                .filter(|m| m.role == "system")
                .map(|m| (m.content.chars().count() / 3) as u32);

            let request = OllamaChatRequest {
                model: model_id_str,
                messages: ollama_messages,
                stream: true,
                options: Some(OllamaOptions {
                    num_ctx,
                    num_keep: system_prompt_tokens,
                }),
            };

            let mut req = client.post(&url).json(&request);
            let clean_key = api_key_str.trim();
            if !clean_key.is_empty() && clean_key != "ollama" {
                req = req
                    .header("Authorization", format!("Bearer {}", clean_key))
                    .header("x-api-key", clean_key);
            }
            let response = match req.send().await {
                Ok(resp) => resp,
                Err(e) => {
                    tracing::error!("[Ollama Connection Error] Failed to connect to Ollama: {:?}", e);
                    yield format!("\n[Network Error: Failed to connect to Ollama: {}]", e);
                    return;
                }
            };

            if !response.status().is_success() {
                let status = response.status();
                let error_text = response.text().await.unwrap_or_default();
                tracing::error!("[Ollama API Error] Ollama returned status {}: {}", status, error_text);
                let clean_msg = if error_text.contains("decoding") || error_text.contains("Subscription") {
                    "Local Ollama stream disconnected or ran out of VRAM/memory.".to_string()
                } else {
                    error_text
                };
                yield format!("\n[Local Engine Error (Ollama status {}): {}]", status, clean_msg);
                return;
            }

            let mut stream = response.bytes_stream();
            let mut buffer = String::new();
            while let Some(item) = stream.next().await {
                let bytes = match item {
                    Ok(b) => b,
                    Err(e) => {
                        let err_str = e.to_string();
                        tracing::error!("[Ollama Stream Error] Error reading Ollama stream: {:?}", e);
                        if err_str.contains("decoding") || err_str.contains("end of file") || err_str.contains("EOF") || err_str.contains("closed") {
                            yield "\n[Local Engine Error: Ollama model stream disconnected mid-generation (VRAM or local process crash).]".to_string();
                            break;
                        }
                        yield format!("\n[Local Engine Connection Error: {}]", e);
                        return;
                    }
                };
                buffer.push_str(&String::from_utf8_lossy(&bytes));

                while let Some(idx) = buffer.find('\n') {
                    let line = buffer[..idx].trim().to_string();
                    buffer = buffer[idx + 1..].to_string();

                    if line.is_empty() { continue; }

                    #[derive(Deserialize)]
                    struct OllamaChatChunk {
                        message: Option<OllamaMessageChunk>,
                        thinking: Option<serde_json::Value>,
                        response: Option<String>,
                        done: Option<bool>,
                        done_reason: Option<String>,
                    }
                    #[derive(Deserialize)]
                    struct OllamaMessageChunk {
                        content: Option<String>,
                        thinking: Option<serde_json::Value>,
                        reasoning: Option<serde_json::Value>,
                        reasoning_content: Option<serde_json::Value>,
                        thought: Option<serde_json::Value>,
                    }

                    if let Ok(parsed) = serde_json::from_str::<OllamaChatChunk>(&line) {
                        if let Some(msg) = &parsed.message {
                            let thinking = msg.thinking
                                .as_ref()
                                .and_then(json_text_field)
                                .or_else(|| msg.reasoning_content.as_ref().and_then(json_text_field))
                                .or_else(|| msg.reasoning.as_ref().and_then(json_text_field))
                                .or_else(|| msg.thought.as_ref().and_then(json_text_field))
                                .or_else(|| parsed.thinking.as_ref().and_then(json_text_field));
                            if let Some(thinking) = thinking {
                                yield thinking_stream_chunk(&thinking);
                            }
                            if let Some(content) = &msg.content {
                                if !content.is_empty() {
                                    yield content.clone();
                                }
                            }
                        } else {
                            if let Some(thinking) = parsed.thinking.as_ref().and_then(json_text_field) {
                                yield thinking_stream_chunk(&thinking);
                            }
                            if let Some(content) = &parsed.response {
                                if !content.is_empty() {
                                    yield content.clone();
                                }
                            }
                        }
                        if parsed.done.unwrap_or(false) {
                            if let Some(reason) = parsed.done_reason {
                                if reason.to_lowercase() == "length" {
                                    yield "\n[Error: Context Overflow]".to_string();
                                }
                            }
                        }
                    }
                }
            }
        })
    }
}

// ==========================================
// 2. OpenAI Provider
// ==========================================

pub struct OpenAIProvider;

impl CloudProvider for OpenAIProvider {
    fn id(&self) -> ProviderId {
        ProviderId::OpenAI
    }
    fn as_discovery(&self) -> Option<&dyn ModelDiscoveryService> {
        Some(self)
    }
    fn as_chat(&self) -> Option<&dyn ChatService> {
        Some(self)
    }
    fn as_speech(&self) -> Option<&dyn SpeechService> {
        Some(self)
    }
    fn as_capability_probe(&self) -> Option<&dyn CapabilityProbeService> {
        Some(self)
    }
}

#[async_trait::async_trait]
impl CapabilityProbeService for OpenAIProvider {
    fn attachment_probe_capabilities(&self) -> Vec<Capability> {
        vec![Capability::ImageInput]
    }

    async fn probe_attachment_capability(
        &self,
        capability: Capability,
        model_id: &str,
        api_key: &str,
        _base_url: Option<&str>,
    ) -> Result<bool, String> {
        match capability {
            Capability::ImageInput | Capability::Images => {
                probe_openai_compatible_image("https://api.openai.com/v1", api_key, model_id).await
            }
            _ => Ok(false),
        }
    }
}

#[async_trait::async_trait]
impl ModelDiscoveryService for OpenAIProvider {
    fn classify_model(&self, model_id: &str) -> Vec<Capability> {
        let id = model_id.to_ascii_lowercase();
        if id.starts_with("tts-") || id.contains("-tts") {
            // Some TTS models (e.g. gpt-4o-mini-tts) also support chat
            if id.contains("gpt-4o") || id.contains("gpt-4") {
                return vec![
                    Capability::Chat,
                    Capability::Streaming,
                    Capability::ToolCalling,
                    Capability::SpeechSynthesis,
                ];
            }
            return vec![Capability::SpeechSynthesis];
        }
        if id.starts_with("whisper") || id.contains("-transcribe") {
            return vec![Capability::SpeechRecognition];
        }
        if id.starts_with("dall-e") || id.starts_with("gpt-image") {
            return vec![Capability::ImageGeneration];
        }
        if id.contains("embedding") {
            return vec![Capability::Embeddings];
        }
        if id.starts_with("o1") || id.starts_with("o3") {
            return vec![
                Capability::Chat,
                Capability::Streaming,
                Capability::ToolCalling,
                Capability::ImageInput,
                Capability::JsonMode,
                Capability::SystemInstructions,
                Capability::Reasoning,
            ];
        }
        if id.starts_with("gpt-4o") || id.starts_with("gpt-4.1") {
            return vec![
                Capability::Chat,
                Capability::Streaming,
                Capability::ToolCalling,
                Capability::ImageInput,
                Capability::AudioInput,
                Capability::JsonMode,
                Capability::SystemInstructions,
            ];
        }
        if id.starts_with("gpt-4") || id.starts_with("gpt-3.5") {
            return vec![
                Capability::Chat,
                Capability::Streaming,
                Capability::ToolCalling,
                Capability::JsonMode,
                Capability::SystemInstructions,
            ];
        }
        vec![
            Capability::Chat,
            Capability::Streaming,
            Capability::ToolCalling,
            Capability::JsonMode,
            Capability::SystemInstructions,
        ]
    }

    async fn fetch_models(
        &self,
        api_key: &str,
        _base_url: Option<&str>,
    ) -> Result<Vec<ModelInfo>, String> {
        let client = crate::multi_send::HTTP_CLIENT.clone();
        let response = client
            .get("https://api.openai.com/v1/models")
            .header("Authorization", format!("Bearer {}", api_key))
            .send()
            .await
            .map_err(|e| e.to_string())?;

        if !response.status().is_success() {
            return Err(format!("OpenAI returned status {}", response.status()));
        }

        #[derive(Deserialize)]
        struct OpenAIModelsResponse {
            data: Vec<OpenAIModelItem>,
        }
        #[derive(Deserialize)]
        struct OpenAIModelItem {
            id: String,
        }

        let models_resp = response
            .json::<OpenAIModelsResponse>()
            .await
            .map_err(|e| e.to_string())?;

        let mut models = Vec::new();
        for m in models_resp.data {
            let capabilities = self.classify_model(&m.id);
            let mut features = HashSet::new();
            features.insert(ProviderFeature::Streaming);
            features.insert(ProviderFeature::ToolCalling);
            features.insert(ProviderFeature::JsonMode);

            let model_ref = ModelRef {
                provider: ProviderId::OpenAI,
                id: m.id.clone(),
            };

            models.push(ModelInfo {
                id: m.id.clone(),
                provider: ProviderId::OpenAI,
                reference: model_ref,
                display_name: format!("{} cloud", m.id),
                capabilities: capabilities.clone(),
                capability_evidence: provider_capability_evidence(
                    &capabilities,
                    format!(
                        "OpenAI model identifier '{}' classified by OpenAI adapter",
                        m.id
                    ),
                ),
                metadata: ProviderMetadata {
                    raw: serde_json::json!({}),
                    fetched_at: std::time::SystemTime::now(),
                    api_version: None,
                    provider_features: features,
                },
                latency_score: 6,
                cost_score: 5,
                native_context: 128_000,
                input_token_limit: 128_000,
                output_token_limit: 16_384,
                output_target: Some(8192),
                effective_context: 128_000,
                context: 128_000,
                max_parallel: 4,
            });
        }

        // GET model metadata is free and tests entitlement without generating tokens.
        // Do not turn temporary provider failures into model removals.
        let mut check_futures = Vec::new();
        for m in &models {
            let model_id = m.id.clone();
            let api_key_str = api_key.to_string();
            check_futures.push(async move {
                let check_client = crate::multi_send::HTTP_CLIENT.clone();
                let result = check_client
                    .get(format!("https://api.openai.com/v1/models/{}", model_id))
                    .header("Authorization", format!("Bearer {}", api_key_str))
                    .send()
                    .await;
                match result {
                    Ok(response) => Ok((model_id, response.status().as_u16())),
                    Err(error) => Err((model_id, error.to_string())),
                }
            });
        }

        let check_results = futures::future::join_all(check_futures).await;

        let mut inaccessible = HashSet::new();
        let mut access_statuses = HashMap::new();
        for result in check_results {
            match result {
                Ok((id, status @ (200..=299 | 429 | 500..=599))) => {
                    access_statuses.insert(id, status);
                }
                Ok((_, 401)) => return Err("Unauthorized: Invalid OpenAI API key.".to_string()),
                Ok((id, 403 | 404)) => {
                    inaccessible.insert(id);
                }
                Ok((_id, _)) => {} // Retain on unknown transient responses.
                Err((_id, error)) => tracing::warn!(
                    "[OPENAI] Model access check unavailable; retaining model: {}",
                    error
                ),
            }
        }
        models.retain(|model| !inaccessible.contains(&model.id));
        for model in &mut models {
            if let Some(status) = access_statuses.get(&model.id) {
                model.metadata.raw = serde_json::json!({ "access_check_status": status });
            }
        }
        Ok(models)
    }

    async fn fetch_voices(&self, model_id: &str, _api_key: &str) -> Result<Vec<String>, String> {
        let cache_key = format!("openai/{}", model_id);
        if let Some(voices) = crate::model_registry::MODEL_REGISTRY.get_cached_voices(&cache_key) {
            return Ok(voices);
        }
        let voices = load_provider_voice_metadata("openai", model_id);
        if !voices.is_empty() {
            crate::model_registry::MODEL_REGISTRY.cache_voices(&cache_key, voices.clone());
            return Ok(voices);
        }
        Ok(vec!["alloy".to_string(), "default".to_string()])
    }
}

#[async_trait::async_trait]
impl ChatService for OpenAIProvider {
    fn generate(
        &self,
        client: reqwest::Client,
        model_id: &str,
        api_key: &str,
        _base_url: Option<&str>,
        messages: Vec<Message>,
        app: Option<tauri::AppHandle>,
        query_session_id: Option<String>,
    ) -> Pin<Box<dyn Stream<Item = Result<String, anyhow::Error>> + Send>> {
        let request = OpenAIRequest {
            model: model_id.to_string(),
            messages: messages.into_iter().map(map_openai_message).collect(),
            stream: true,
        };

        let api_key_clone = api_key.to_string();
        Box::pin(async_stream::try_stream! {
            let response = match client.post("https://api.openai.com/v1/chat/completions")
                .header("Authorization", format!("Bearer {}", api_key_clone))
                .json(&request)
                .send()
                .await {
                    Ok(resp) => resp,
                    Err(e) => {
                        tracing::error!("[OpenAI Connection Error] Failed to connect to OpenAI: {:?}", e);
                        yield format!("\n[Network Error: Failed to connect to OpenAI: {}]", e);
                        return;
                    }
                };

            if !response.status().is_success() {
                let status = response.status();
                let error_text = response.text().await.unwrap_or_default();
                tracing::error!("[OpenAI API Error] OpenAI returned status {}: {}", status, error_text);
                yield format!("\n[API Error: OpenAI returned status {}: {}]", status, error_text);
                return;
            }

            let mut stream = response.bytes_stream();
            let mut buffer = String::new();
            while let Some(item) = stream.next().await {
                let bytes = match item {
                    Ok(b) => b,
                    Err(e) => {
                        let err_str = e.to_string();
                        tracing::error!("[OpenAI Stream Error] Error reading OpenAI stream: {:?}", e);
                        if err_str.contains("decoding") || err_str.contains("end of file") || err_str.contains("EOF") || err_str.contains("closed") {
                            break;
                        }
                        yield format!("\n[Stream Connection Error: {}]", e);
                        return;
                    }
                };
                buffer.push_str(&String::from_utf8_lossy(&bytes));

                while let Some(idx) = buffer.find('\n') {
                    let line = buffer[..idx].trim().to_string();
                    buffer = buffer[idx + 1..].to_string();

                    if line.is_empty() { continue; }
                    if line == "data: [DONE]" { break; }
                    if !line.starts_with("data:") { continue; }

                    let data = line.strip_prefix("data:").unwrap_or(&line).trim();

                    #[derive(Deserialize)]
                    struct OpenAIChatChunk {
                        choices: Vec<OpenAIChoiceChunk>,
                    }
                    #[derive(Deserialize)]
                    struct OpenAIChoiceChunk {
                        delta: OpenAIDeltaChunk,
                        finish_reason: Option<String>,
                    }
                    #[derive(Deserialize)]
                    struct OpenAIDeltaChunk {
                        content: Option<String>,
                        reasoning_content: Option<serde_json::Value>,
                        reasoning: Option<serde_json::Value>,
                        thinking: Option<serde_json::Value>,
                    }

                    if let Ok(parsed) = serde_json::from_str::<OpenAIChatChunk>(data) {
                        if let Some(choice) = parsed.choices.first() {
                            let thinking = choice.delta.reasoning_content
                                .as_ref()
                                .and_then(json_text_field)
                                .or_else(|| choice.delta.reasoning.as_ref().and_then(json_text_field))
                                .or_else(|| choice.delta.thinking.as_ref().and_then(json_text_field));
                            if let Some(thinking) = thinking {
                                yield thinking_stream_chunk(&thinking);
                            }
                            if let Some(content) = &choice.delta.content {
                                yield content.clone();
                            }
                            if let Some(ref reason) = choice.finish_reason {
                                if reason == "length" {
                                    yield "\n[Error: Context Overflow]".to_string();
                                }
                            }
                        }
                    } else {
                        #[derive(Deserialize)]
                        struct OpenAIErrorResponse {
                            error: OpenAIErrorDetail,
                        }
                        #[derive(Deserialize)]
                        struct OpenAIErrorDetail {
                            message: String,
                            code: Option<String>,
                        }
                        if let Ok(err_resp) = serde_json::from_str::<OpenAIErrorResponse>(data) {
                            tracing::error!("[OpenAI API Stream Error] Stream contains error payload: {} (code: {:?})", err_resp.error.message, err_resp.error.code);
                            yield format!("\n[OpenAI API Error: {}]", err_resp.error.message);
                            return;
                        }
                    }
                }
            }
        })
    }
}

#[async_trait::async_trait]
impl SpeechService for OpenAIProvider {
    async fn synthesize(
        &self,
        model_id: &str,
        api_key: &str,
        _base_url: Option<&str>,
        text: &str,
        voice: &str,
    ) -> Result<Vec<u8>, String> {
        let client = crate::multi_send::HTTP_CLIENT.clone();
        let body = serde_json::json!({
            "model": model_id,
            "input": text,
            "voice": if voice.is_empty() || voice == "default" { "alloy" } else { voice },
            "response_format": "wav"
        });

        let res = client
            .post("https://api.openai.com/v1/audio/speech")
            .header("Authorization", format!("Bearer {}", api_key))
            .json(&body)
            .send()
            .await
            .map_err(|e| e.to_string())?;

        if !res.status().is_success() {
            let err_text = res.text().await.unwrap_or_default();
            return Err(format!("OpenAI TTS Error: {}", err_text));
        }

        let bytes = res.bytes().await.map_err(|e| e.to_string())?;
        Ok(bytes.to_vec())
    }

    async fn transcribe(
        &self,
        model_id: &str,
        api_key: &str,
        _base_url: Option<&str>,
        audio_bytes: Vec<u8>,
    ) -> Result<String, String> {
        let client = crate::multi_send::HTTP_CLIENT.clone();

        let part = reqwest::multipart::Part::bytes(audio_bytes)
            .file_name("audio.wav")
            .mime_str("audio/wav")
            .map_err(|e| e.to_string())?;

        let (target_url, target_model) = if api_key.starts_with("gsk_") {
            let m = if model_id.is_empty() || model_id == "whisper-1" {
                "whisper-large-v3-turbo"
            } else {
                model_id
            };
            ("https://api.groq.com/openai/v1/audio/transcriptions".to_string(), m.to_string())
        } else if let Some(base) = _base_url {
            let url = if base.contains("/audio/transcriptions") {
                base.to_string()
            } else {
                format!("{}/audio/transcriptions", base.trim_end_matches('/'))
            };
            let m = if model_id.is_empty() { "whisper-1" } else { model_id };
            (url, m.to_string())
        } else {
            let m = if model_id.is_empty() { "whisper-1" } else { model_id };
            ("https://api.openai.com/v1/audio/transcriptions".to_string(), m.to_string())
        };

        let form = reqwest::multipart::Form::new()
            .text("model", target_model)
            .text("temperature", "0.0")
            .text("prompt", "Megnix AI assistant voice command and conversational English dictation.")
            .part("file", part);

        let res = client
            .post(&target_url)
            .header("Authorization", format!("Bearer {}", api_key))
            .multipart(form)
            .send()
            .await
            .map_err(|e| e.to_string())?;

        if !res.status().is_success() {
            let err_text = res.text().await.unwrap_or_default();
            return Err(format!("OpenAI STT Error: {}", err_text));
        }

        #[derive(Deserialize)]
        struct TranscribeResponse {
            text: String,
        }

        let resp = res
            .json::<TranscribeResponse>()
            .await
            .map_err(|e| e.to_string())?;
        Ok(resp.text)
    }
}

// ==========================================
// 3. Gemini Provider
// ==========================================

pub struct GeminiProvider;

impl CloudProvider for GeminiProvider {
    fn id(&self) -> ProviderId {
        ProviderId::Gemini
    }
    fn as_discovery(&self) -> Option<&dyn ModelDiscoveryService> {
        Some(self)
    }
    fn as_chat(&self) -> Option<&dyn ChatService> {
        Some(self)
    }
    fn as_speech(&self) -> Option<&dyn SpeechService> {
        Some(self)
    }
    fn as_capability_probe(&self) -> Option<&dyn CapabilityProbeService> {
        Some(self)
    }
}

#[async_trait::async_trait]
impl CapabilityProbeService for GeminiProvider {
    fn attachment_probe_capabilities(&self) -> Vec<Capability> {
        vec![
            Capability::ImageInput,
            Capability::DocumentInput,
            Capability::AudioInput,
            Capability::VideoInput,
        ]
    }

    async fn probe_attachment_capability(
        &self,
        capability: Capability,
        model_id: &str,
        api_key: &str,
        _base_url: Option<&str>,
    ) -> Result<bool, String> {
        probe_gemini_attachment(capability, model_id, api_key).await
    }
}

fn pcm_i16_to_wav(pcm_bytes: &[u8], sample_rate: u32) -> Vec<u8> {
    let pcm_len = pcm_bytes.len();
    let file_size = pcm_len as u32 + 36;
    let byte_rate = sample_rate * 2; // 1 channel * 2 bytes per sample

    let mut header = Vec::with_capacity(44 + pcm_len);
    header.extend_from_slice(b"RIFF");
    header.extend_from_slice(&file_size.to_le_bytes());
    header.extend_from_slice(b"WAVE");
    header.extend_from_slice(b"fmt ");
    header.extend_from_slice(&16u32.to_le_bytes()); // Subchunk1Size
    header.extend_from_slice(&1u16.to_le_bytes()); // AudioFormat: PCM (1)
    header.extend_from_slice(&1u16.to_le_bytes()); // NumChannels: 1 (mono)
    header.extend_from_slice(&sample_rate.to_le_bytes());
    header.extend_from_slice(&byte_rate.to_le_bytes());
    header.extend_from_slice(&2u16.to_le_bytes()); // BlockAlign
    header.extend_from_slice(&16u16.to_le_bytes()); // BitsPerSample: 16
    header.extend_from_slice(b"data");
    header.extend_from_slice(&(pcm_len as u32).to_le_bytes());
    header.extend_from_slice(pcm_bytes);
    header
}

#[async_trait::async_trait]
impl SpeechService for GeminiProvider {
    async fn synthesize(
        &self,
        model_id: &str,
        api_key: &str,
        _base_url: Option<&str>,
        text: &str,
        voice: &str,
    ) -> Result<Vec<u8>, String> {
        let client = crate::multi_send::HTTP_CLIENT.clone();
        let url = format!(
            "https://generativelanguage.googleapis.com/v1beta/models/{}:generateContent?key={}",
            model_id, api_key
        );

        let selected_voice = if voice.is_empty() || voice == "default" {
            "Puck"
        } else {
            voice
        };

        let body = serde_json::json!({
            "contents": [{
                "parts": [{
                    "text": text
                }]
            }],
            "generationConfig": {
                "responseModalities": ["AUDIO"],
                "speechConfig": {
                    "voiceConfig": {
                        "prebuiltVoiceConfig": {
                            "voiceName": selected_voice
                        }
                    }
                }
            }
        });

        let res = client
            .post(&url)
            .json(&body)
            .send()
            .await
            .map_err(|e| e.to_string())?;

        if !res.status().is_success() {
            let err_text = res.text().await.unwrap_or_default();
            return Err(format!("Gemini TTS Error: {}", err_text));
        }

        #[derive(Deserialize)]
        struct GeminiGenerateResponse {
            candidates: Option<Vec<GeminiCandidate>>,
        }
        #[derive(Deserialize)]
        struct GeminiCandidate {
            content: Option<GeminiContent>,
        }
        #[derive(Deserialize)]
        struct GeminiContent {
            parts: Option<Vec<GeminiPart>>,
        }
        #[derive(Deserialize)]
        struct GeminiPart {
            #[serde(rename = "inlineData")]
            inline_data: Option<GeminiInlineData>,
        }
        #[derive(Deserialize)]
        struct GeminiInlineData {
            #[serde(rename = "mimeType")]
            mime_type: Option<String>,
            data: Option<String>,
        }

        let resp = res
            .json::<GeminiGenerateResponse>()
            .await
            .map_err(|e| e.to_string())?;

        let inline_data = resp
            .candidates
            .and_then(|c| c.into_iter().next())
            .and_then(|cand| cand.content)
            .and_then(|content| content.parts)
            .and_then(|parts| parts.into_iter().find(|p| p.inline_data.is_some()))
            .and_then(|p| p.inline_data)
            .ok_or_else(|| "No audio output returned in Gemini response".to_string())?;

        let b64_data = inline_data
            .data
            .ok_or_else(|| "No audio data field in Gemini response".to_string())?;

        use base64::prelude::BASE64_STANDARD;
        use base64::Engine;
        let pcm_bytes = BASE64_STANDARD
            .decode(&b64_data)
            .map_err(|e| e.to_string())?;

        let sample_rate = 24000;
        let wav_bytes = pcm_i16_to_wav(&pcm_bytes, sample_rate);
        Ok(wav_bytes)
    }

    async fn transcribe(
        &self,
        model_id: &str,
        api_key: &str,
        _base_url: Option<&str>,
        audio_bytes: Vec<u8>,
    ) -> Result<String, String> {
        let client = crate::multi_send::HTTP_CLIENT.clone();
        let url = format!(
            "https://generativelanguage.googleapis.com/v1beta/models/{}:generateContent?key={}",
            model_id, api_key
        );

        use base64::prelude::BASE64_STANDARD;
        use base64::Engine;
        let b64_audio = BASE64_STANDARD.encode(&audio_bytes);

        let body = serde_json::json!({
            "contents": [
                {
                    "parts": [
                        {
                            "inlineData": {
                                "mimeType": "audio/wav",
                                "data": b64_audio
                            }
                        },
                        {
                            "text": "Transcribe this audio file exactly. Output only the transcription, nothing else."
                        }
                    ]
                }
            ]
        });

        let res = client
            .post(&url)
            .json(&body)
            .send()
            .await
            .map_err(|e| e.to_string())?;

        if !res.status().is_success() {
            let err_text = res.text().await.unwrap_or_default();
            return Err(format!("Gemini STT Error: {}", err_text));
        }

        #[derive(Deserialize)]
        struct GeminiGenerateResponse {
            candidates: Option<Vec<GeminiCandidate>>,
        }
        #[derive(Deserialize)]
        struct GeminiCandidate {
            content: Option<GeminiContent>,
        }
        #[derive(Deserialize)]
        struct GeminiContent {
            parts: Option<Vec<GeminiPart>>,
        }
        #[derive(Deserialize)]
        struct GeminiPart {
            text: Option<String>,
        }

        let resp = res
            .json::<GeminiGenerateResponse>()
            .await
            .map_err(|e| e.to_string())?;

        let text = resp
            .candidates
            .and_then(|c| c.into_iter().next())
            .and_then(|cand| cand.content)
            .and_then(|content| content.parts)
            .and_then(|parts| {
                let joined = parts
                    .into_iter()
                    .map(|p| p.text.unwrap_or_default())
                    .collect::<Vec<String>>()
                    .join(" ");
                Some(joined)
            })
            .ok_or_else(|| "No transcription text returned in Gemini response".to_string())?;

        Ok(text)
    }
}

impl GeminiProvider {
    fn classify_gemini_model(&self, model_id: &str, methods: &[String]) -> Vec<Capability> {
        let id = model_id.to_ascii_lowercase();

        if id.contains("embedding") || methods.iter().any(|m| m == "embedContent") {
            return vec![Capability::Embeddings];
        }
        if id.contains("imagen") || methods.iter().any(|m| m == "imageGeneration") {
            return vec![Capability::ImageGeneration];
        }
        if id.contains("aqa") {
            return vec![
                Capability::Chat,
                Capability::Streaming,
                Capability::DocumentInput,
            ];
        }

        let mut caps = Vec::new();
        if methods.is_empty() || methods.iter().any(|m| m == "generateContent") {
            caps.extend(vec![
                Capability::Chat,
                Capability::Streaming,
                Capability::ToolCalling,
                Capability::JsonMode,
                Capability::SystemInstructions,
            ]);

            if id.contains("flash")
                || id.contains("pro")
                || id.contains("1.5")
                || id.contains("2.0")
            {
                caps.push(Capability::ImageInput);
            }
            if id.contains("flash") || id.contains("pro") {
                caps.push(Capability::SpeechSynthesis);
                caps.push(Capability::AudioInput);
            }
        }

        if caps.is_empty() {
            caps = vec![Capability::Chat, Capability::Streaming];
        }

        caps
    }
}

#[async_trait::async_trait]
impl ModelDiscoveryService for GeminiProvider {
    fn classify_model(&self, model_id: &str) -> Vec<Capability> {
        self.classify_gemini_model(model_id, &[])
    }

    async fn fetch_models(
        &self,
        api_key: &str,
        _base_url: Option<&str>,
    ) -> Result<Vec<ModelInfo>, String> {
        let client = crate::multi_send::HTTP_CLIENT.clone();
        let url = format!(
            "https://generativelanguage.googleapis.com/v1beta/models?key={}",
            api_key
        );

        let response = client.get(&url).send().await.map_err(|e| e.to_string())?;
        if !response.status().is_success() {
            return Err(format!("Gemini returned status {}", response.status()));
        }

        #[derive(Deserialize)]
        struct GeminiModelsResponse {
            models: Vec<GeminiModelItem>,
        }
        #[derive(Deserialize)]
        struct GeminiModelItem {
            name: String,
            #[serde(rename = "supportedGenerationMethods")]
            supported_generation_methods: Vec<String>,
        }

        let models_resp = response
            .json::<GeminiModelsResponse>()
            .await
            .map_err(|e| e.to_string())?;

        let candidates = models_resp.models;

        // GET model metadata is a zero-token entitlement check.  A quota or
        // network issue is temporary, so retain those models in the registry.
        let mut check_futures = Vec::new();
        for m in &candidates {
            let display_name = m
                .name
                .strip_prefix("models/")
                .unwrap_or(&m.name)
                .to_string();
            let api_key_str = api_key.to_string();

            check_futures.push(async move {
                let check_url = format!(
                    "https://generativelanguage.googleapis.com/v1beta/models/{}?key={}",
                    display_name, api_key_str
                );
                let check_client = crate::multi_send::HTTP_CLIENT.clone();
                let res = check_client.get(&check_url).send().await;
                match res {
                    Ok(resp) => Ok((display_name, resp.status().as_u16())),
                    Err(e) => Err((display_name, e.to_string())),
                }
            });
        }

        let check_results = futures::future::join_all(check_futures).await;

        let mut models = Vec::new();

        for (idx, res) in check_results.into_iter().enumerate() {
            let candidate = &candidates[idx];
            match res {
                Ok((display_name, status @ (200..=299 | 429 | 500..=599))) => {
                    let capabilities = self.classify_gemini_model(
                        &display_name,
                        &candidate.supported_generation_methods,
                    );
                    let mut features = HashSet::new();
                    if capabilities.contains(&Capability::Streaming) {
                        features.insert(ProviderFeature::Streaming);
                    }
                    if capabilities.contains(&Capability::AudioInput) {
                        features.insert(ProviderFeature::Audio);
                    }

                    let model_ref = ModelRef {
                        provider: ProviderId::Gemini,
                        id: display_name.clone(),
                    };

                    models.push(ModelInfo {
                        id: display_name.clone(),
                        provider: ProviderId::Gemini,
                        reference: model_ref,
                        display_name: format!("{} cloud", display_name),
                        capabilities: capabilities.clone(),
                        capability_evidence: provider_capability_evidence(
                            &capabilities,
                            format!("Gemini metadata methods {:?} classified by Gemini adapter", candidate.supported_generation_methods),
                        ),
                        metadata: ProviderMetadata {
                            raw: serde_json::json!({
                                "supported_generation_methods": candidate.supported_generation_methods,
                                "access_check_status": status,
                            }),
                            fetched_at: std::time::SystemTime::now(),
                            api_version: Some("v1beta".to_string()),
                            provider_features: features,
                        },
                        latency_score: 9,
                        cost_score: 3,
                        native_context: 1_048_576,
                        input_token_limit: 1_048_576,
                        output_token_limit: 8192,
                        output_target: Some(8192),
                        effective_context: 1_048_576,
                        context: 1_048_576,
                        max_parallel: 4,
                    });
                }
                Ok((_id, 401)) => return Err("Unauthorized: Invalid Gemini API key.".to_string()),
                Ok((_id, 403 | 404)) => {} // no entitlement / nonexistent model
                Ok((_id, _)) => {}
                Err((display_name, error)) => {
                    // Keep a model listed by the provider on network errors.
                    let capabilities = self.classify_model(&display_name);
                    models.push(ModelInfo {
                        id: display_name.clone(),
                        provider: ProviderId::Gemini,
                        reference: ModelRef {
                            provider: ProviderId::Gemini,
                            id: display_name.clone(),
                        },
                        display_name: format!("{} cloud", display_name),
                        capability_evidence: provider_capability_evidence(
                            &capabilities,
                            "Gemini discovery retained after transient metadata check",
                        ),
                        capabilities,
                        metadata: ProviderMetadata {
                            raw: serde_json::json!({"access_check_error": error}),
                            fetched_at: std::time::SystemTime::now(),
                            api_version: Some("v1beta".to_string()),
                            provider_features: HashSet::new(),
                        },
                        latency_score: 9,
                        cost_score: 3,
                        native_context: 1_048_576,
                        input_token_limit: 1_048_576,
                        output_token_limit: 8192,
                        output_target: Some(8192),
                        effective_context: 1_048_576,
                        context: 1_048_576,
                        max_parallel: 4,
                    });
                }
            }
        }

        Ok(models)
    }

    async fn fetch_voices(&self, model_id: &str, api_key: &str) -> Result<Vec<String>, String> {
        let cache_key = format!("gemini/{}", model_id);
        let client = crate::multi_send::HTTP_CLIENT.clone();
        let url = format!(
            "https://generativelanguage.googleapis.com/v1beta/voices?key={}",
            api_key
        );

        if let Ok(res) = client.get(&url).send().await {
            if res.status().is_success() {
                if let Ok(json) = res.json::<serde_json::Value>().await {
                    let mut voices = Vec::new();
                    if let Some(arr) = json.get("voices").and_then(|v| v.as_array()) {
                        for item in arr {
                            if let Some(name) = item
                                .get("name")
                                .or_else(|| item.get("displayName"))
                                .and_then(|s| s.as_str())
                            {
                                voices.push(name.to_string());
                            }
                        }
                    }
                    if !voices.is_empty() {
                        crate::model_registry::MODEL_REGISTRY
                            .cache_voices(&cache_key, voices.clone());
                        return Ok(voices);
                    }
                }
            }
        }

        if let Some(voices) = crate::model_registry::MODEL_REGISTRY.get_cached_voices(&cache_key) {
            return Ok(voices);
        }
        let voices = load_provider_voice_metadata("gemini", model_id);
        if !voices.is_empty() {
            crate::model_registry::MODEL_REGISTRY.cache_voices(&cache_key, voices.clone());
            return Ok(voices);
        }
        Err("No Gemini voices available: API unreachable and no cached metadata".to_string())
    }
}

#[async_trait::async_trait]
impl ChatService for GeminiProvider {
    fn generate(
        &self,
        client: reqwest::Client,
        model_id: &str,
        api_key: &str,
        _base_url: Option<&str>,
        messages: Vec<Message>,
        app: Option<tauri::AppHandle>,
        query_session_id: Option<String>,
    ) -> Pin<Box<dyn Stream<Item = Result<String, anyhow::Error>> + Send>> {
        let url = format!(
            "https://generativelanguage.googleapis.com/v1beta/models/{}:streamGenerateContent?alt=sse&key={}",
            model_id, api_key
        );

        #[derive(Serialize)]
        struct GeminiRequest {
            contents: Vec<GeminiContent>,
            #[serde(skip_serializing_if = "Option::is_none", rename = "systemInstruction")]
            system_instruction: Option<GeminiSystemInstruction>,
        }
        #[derive(Serialize)]
        struct GeminiSystemInstruction {
            parts: Vec<serde_json::Value>,
        }
        #[derive(Serialize)]
        struct GeminiContent {
            role: String,
            parts: Vec<serde_json::Value>,
        }

        let mut system_instruction = None;
        let mut contents: Vec<GeminiContent> = Vec::new();

        for m in messages {
            if m.role == "system" {
                system_instruction = Some(GeminiSystemInstruction {
                    parts: vec![serde_json::json!({ "text": m.content })],
                });
            } else {
                let role = if m.role == "assistant" {
                    "model"
                } else {
                    "user"
                };
                let text_content = m.content;
                let mut parts = Vec::new();

                if let Some(ref items) = m.images {
                    for item in items {
                        if item.starts_with("gemini-file:") {
                            let parts_split: Vec<&str> = item.splitn(3, ':').collect();
                            if parts_split.len() == 3 {
                                let mime_type = parts_split[1];
                                let file_uri = parts_split[2];
                                parts.push(serde_json::json!({
                                    "fileData": {
                                        "mimeType": mime_type,
                                        "fileUri": file_uri
                                    }
                                }));
                            }
                        } else {
                            let (mime_type, raw_b64) = parse_base64_media(item);
                            parts.push(serde_json::json!({
                                "inlineData": {
                                    "mimeType": mime_type,
                                    "data": raw_b64
                                }
                            }));
                        }
                    }
                }

                if !text_content.is_empty() || parts.is_empty() {
                    parts.insert(0, serde_json::json!({ "text": text_content }));
                }

                // Merge adjacent messages of the same role (role alternation enforcement)
                if let Some(last_content) = contents.last_mut() {
                    if last_content.role == role {
                        last_content.parts.extend(parts);
                        continue;
                    }
                }

                contents.push(GeminiContent {
                    role: role.to_string(),
                    parts,
                });
            }
        }

        let is_interactions_api = model_id.contains("antigravity") || model_id.contains("interactions") || model_id.contains("preview");

        let (url, body_json) = if is_interactions_api {
            let mut combined_text = String::new();
            if let Some(sys_inst) = system_instruction.take() {
                for p in sys_inst.parts {
                    if let Some(txt) = p.get("text").and_then(|t| t.as_str()) {
                        combined_text.push_str("[System Instruction]: ");
                        combined_text.push_str(txt);
                        combined_text.push_str("\n\n");
                    }
                }
            }
            for content in contents {
                let role_prefix = if content.role == "model" { "Assistant: " } else { "User: " };
                for part in content.parts {
                    if let Some(txt) = part.get("text").and_then(|t| t.as_str()) {
                        combined_text.push_str(role_prefix);
                        combined_text.push_str(txt);
                        combined_text.push_str("\n\n");
                    }
                }
            }
            let endpoint_url = format!(
                "https://generativelanguage.googleapis.com/v1beta/interactions?key={}",
                api_key
            );
            (endpoint_url, serde_json::json!({
                "model": model_id,
                "input": combined_text
            }))
        } else {
            let endpoint_url = format!(
                "https://generativelanguage.googleapis.com/v1beta/models/{}:streamGenerateContent?alt=sse&key={}",
                model_id, api_key
            );
            let req = GeminiRequest {
                contents,
                system_instruction,
            };
            (endpoint_url, serde_json::json!(req))
        };

        Box::pin(async_stream::try_stream! {
            let response = match client.post(url)
                .json(&body_json)
                .send()
                .await {
                    Ok(resp) => resp,
                    Err(e) => {
                        tracing::error!("[Gemini Connection Error] Failed to connect to Gemini: {:?}", e);
                        yield format!("\n[Network Error: Failed to connect to Gemini: {}]", e);
                        return;
                    }
                };

            if !response.status().is_success() {
                let status = response.status();
                let error_text = response.text().await.unwrap_or_default();
                tracing::error!("[Gemini API Error] Gemini returned status {}: {}", status, error_text);
                Err(anyhow::anyhow!("Gemini returned status {}: {}", status, error_text))?;
                return;
            }

            let mut stream = response.bytes_stream();
            let mut buffer = String::new();
            while let Some(item) = stream.next().await {
                let bytes = match item {
                    Ok(b) => b,
                    Err(e) => {
                        let err_str = e.to_string();
                        tracing::error!("[Gemini Stream Error] Error reading Gemini stream: {:?}", e);
                        if err_str.contains("decoding") || err_str.contains("end of file") || err_str.contains("EOF") || err_str.contains("closed") {
                            break;
                        }
                        yield format!("\n[Stream Connection Error: {}]", e);
                        return;
                    }
                };
                buffer.push_str(&String::from_utf8_lossy(&bytes));

                while let Some(idx) = buffer.find('\n') {
                    let line = buffer[..idx].trim().to_string();
                    buffer = buffer[idx + 1..].to_string();

                    if line.is_empty() { continue; }

                    let data = line.strip_prefix("data:").unwrap_or(&line).trim();

                    #[derive(Deserialize)]
                    struct GeminiResponseChunk {
                        candidates: Option<Vec<GeminiCandidate>>,
                        outputs: Option<Vec<GeminiOutputChunk>>,
                        output_text: Option<String>,
                        error: Option<GeminiErrorPayload>,
                    }
                    #[derive(Deserialize)]
                    struct GeminiOutputChunk {
                        text: Option<String>,
                    }
                    #[derive(Deserialize)]
                    struct GeminiErrorPayload {
                        message: String,
                    }
                    #[derive(Deserialize)]
                    struct GeminiCandidate {
                        content: Option<GeminiResponseContent>,
                        #[serde(rename = "finishReason")]
                        finish_reason: Option<String>,
                    }
                    #[derive(Deserialize)]
                    struct GeminiResponseContent {
                        parts: Option<Vec<GeminiResponsePart>>,
                    }
                    #[derive(Deserialize)]
                    struct GeminiResponsePart {
                        text: Option<String>,
                        thought: Option<bool>,
                    }

                    let parse_res = serde_json::from_str::<GeminiResponseChunk>(data)
                        .or_else(|_| serde_json::from_str::<GeminiResponseChunk>(&line));

                    if let Ok(parsed) = parse_res {
                        if let Some(err) = parsed.error {
                            tracing::error!("[Gemini API Stream Error] Stream contains error payload: {}", err.message);
                            yield format!("\n[Gemini Stream Error: {}]", err.message);
                            return;
                        }
                        if let Some(output_text) = parsed.output_text {
                            yield output_text;
                        }
                        if let Some(outputs) = parsed.outputs {
                            for out in outputs {
                                if let Some(text) = out.text {
                                    yield text;
                                }
                            }
                        }
                        if let Some(candidates) = parsed.candidates {
                            if let Some(candidate) = candidates.first() {
                                if let Some(content) = &candidate.content {
                                    if let Some(parts) = &content.parts {
                                        for part in parts {
                                            if let Some(text) = &part.text {
                                                if part.thought.unwrap_or(false) {
                                                    yield thinking_stream_chunk(text);
                                                } else {
                                                    yield text.clone();
                                                }
                                            }
                                        }
                                    }
                                }
                                if let Some(reason) = &candidate.finish_reason {
                                    if reason == "MAX_TOKENS" {
                                        yield "\n[Error: Context Overflow]".to_string();
                                    } else if reason != "STOP" {
                                        yield format!("\n[Gemini Blocked: {}]", reason);
                                    }
                                }
                            }
                        }
                    } else {
                        #[derive(Deserialize)]
                        struct RawGeminiError {
                            error: GeminiErrorPayload,
                        }
                        if let Ok(raw_err) = serde_json::from_str::<RawGeminiError>(data) {
                            tracing::error!("[Gemini API Stream Error] Raw error payload: {}", raw_err.error.message);
                            yield format!("\n[Gemini API Error: {}]", raw_err.error.message);
                            return;
                        }
                    }
                }
            }
        })
    }
}

// ==========================================
// 4. Anthropic Provider
// ==========================================

/// ElevenLabs is a speech-only provider.  It deliberately has no chat adapter:
/// discovery exposes only models which can synthesize speech.
pub struct ElevenLabsProvider;

impl CloudProvider for ElevenLabsProvider {
    fn id(&self) -> ProviderId {
        ProviderId::ElevenLabs
    }
    fn as_discovery(&self) -> Option<&dyn ModelDiscoveryService> {
        Some(self)
    }
    fn as_speech(&self) -> Option<&dyn SpeechService> {
        Some(self)
    }
}

#[async_trait::async_trait]
impl ModelDiscoveryService for ElevenLabsProvider {
    fn classify_model(&self, _model_id: &str) -> Vec<Capability> {
        vec![Capability::SpeechSynthesis]
    }

    async fn fetch_models(
        &self,
        api_key: &str,
        _base_url: Option<&str>,
    ) -> Result<Vec<ModelInfo>, String> {
        let response = crate::multi_send::HTTP_CLIENT
            .clone()
            .get("https://api.elevenlabs.io/v1/models")
            .header("xi-api-key", api_key)
            .send()
            .await
            .map_err(|error| error.to_string())?;
        if response.status() == reqwest::StatusCode::UNAUTHORIZED {
            return Err("Unauthorized: Invalid ElevenLabs API key.".to_string());
        }
        if !response.status().is_success() {
            return Err(format!("ElevenLabs returned status {}", response.status()));
        }
        let data = response
            .json::<serde_json::Value>()
            .await
            .map_err(|error| error.to_string())?;
        let items = data.as_array().cloned().unwrap_or_default();
        Ok(items
            .into_iter()
            .filter_map(|item| {
                let id = item
                    .get("model_id")
                    .or_else(|| item.get("id"))
                    .and_then(serde_json::Value::as_str)?
                    .to_string();
                let can_tts = item
                    .get("can_do_text_to_speech")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(true);
                if !can_tts {
                    return None;
                }
                let capabilities = self.classify_model(&id);
                Some(ModelInfo {
                    id: id.clone(),
                    provider: ProviderId::ElevenLabs,
                    reference: ModelRef {
                        provider: ProviderId::ElevenLabs,
                        id: id.clone(),
                    },
                    display_name: item
                        .get("name")
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or(&id)
                        .to_string(),
                    capability_evidence: provider_capability_evidence(
                        &capabilities,
                        "ElevenLabs model metadata declares text-to-speech support",
                    ),
                    capabilities,
                    metadata: ProviderMetadata {
                        raw: item,
                        fetched_at: std::time::SystemTime::now(),
                        api_version: Some("v1".to_string()),
                        provider_features: HashSet::new(),
                    },
                    latency_score: 7,
                    cost_score: 4,
                    native_context: 0,
                    input_token_limit: 0,
                    output_token_limit: 0,
                    output_target: None,
                    effective_context: 0,
                    context: 0,
                    max_parallel: 2,
                })
            })
            .collect())
    }

    async fn fetch_voices(&self, model_id: &str, api_key: &str) -> Result<Vec<String>, String> {
        let cache_key = format!("elevenlabs/{}", model_id);
        let response = crate::multi_send::HTTP_CLIENT
            .clone()
            .get("https://api.elevenlabs.io/v1/voices")
            .header("xi-api-key", api_key)
            .send()
            .await
            .map_err(|error| error.to_string())?;
        if !response.status().is_success() {
            if let Some(voices) =
                crate::model_registry::MODEL_REGISTRY.get_cached_voices(&cache_key)
            {
                return Ok(voices);
            }
            return Err(format!(
                "ElevenLabs voice discovery returned {}",
                response.status()
            ));
        }
        let payload = response
            .json::<serde_json::Value>()
            .await
            .map_err(|error| error.to_string())?;
        // Keep the API voice id for synthesis while exposing its friendly name
        // to the UI.  Other providers continue to use their plain voice string.
        let voices = payload
            .get("voices")
            .and_then(serde_json::Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|voice| {
                let id = voice.get("voice_id").and_then(serde_json::Value::as_str)?;
                let name = voice
                    .get("name")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or(id);
                Some(format!("{}::{}", id, name))
            })
            .collect::<Vec<_>>();
        if voices.is_empty() {
            return Err("ElevenLabs returned no voices".to_string());
        }
        crate::model_registry::MODEL_REGISTRY.cache_voices(&cache_key, voices.clone());
        Ok(voices)
    }
}

#[async_trait::async_trait]
impl SpeechService for ElevenLabsProvider {
    async fn synthesize(
        &self,
        model_id: &str,
        api_key: &str,
        _base_url: Option<&str>,
        text: &str,
        voice: &str,
    ) -> Result<Vec<u8>, String> {
        let response = crate::multi_send::HTTP_CLIENT
            .clone()
            .post(format!(
                "https://api.elevenlabs.io/v1/text-to-speech/{}",
                voice.split_once("::").map(|(id, _)| id).unwrap_or(voice)
            ))
            .header("xi-api-key", api_key)
            .query(&[("output_format", "pcm_16000")])
            .json(&serde_json::json!({ "text": text, "model_id": model_id }))
            .send()
            .await
            .map_err(|error| error.to_string())?;
        if !response.status().is_success() {
            return Err(format!("ElevenLabs TTS returned {}", response.status()));
        }
        response
            .bytes()
            .await
            .map(|bytes| pcm_i16_to_wav(&bytes, 16_000))
            .map_err(|error| error.to_string())
    }

    async fn transcribe(
        &self,
        _model_id: &str,
        _api_key: &str,
        _base_url: Option<&str>,
        _audio_bytes: Vec<u8>,
    ) -> Result<String, String> {
        Err("ElevenLabs does not provide speech recognition through this adapter".to_string())
    }
}

pub struct AnthropicProvider;

impl CloudProvider for AnthropicProvider {
    fn id(&self) -> ProviderId {
        ProviderId::Anthropic
    }
    fn as_discovery(&self) -> Option<&dyn ModelDiscoveryService> {
        Some(self)
    }
    fn as_chat(&self) -> Option<&dyn ChatService> {
        Some(self)
    }
    fn as_capability_probe(&self) -> Option<&dyn CapabilityProbeService> {
        Some(self)
    }
}

#[async_trait::async_trait]
impl CapabilityProbeService for AnthropicProvider {
    fn attachment_probe_capabilities(&self) -> Vec<Capability> {
        vec![Capability::ImageInput, Capability::DocumentInput]
    }

    async fn probe_attachment_capability(
        &self,
        capability: Capability,
        model_id: &str,
        api_key: &str,
        _base_url: Option<&str>,
    ) -> Result<bool, String> {
        probe_anthropic_attachment(capability, model_id, api_key).await
    }
}

#[async_trait::async_trait]
impl ModelDiscoveryService for AnthropicProvider {
    async fn fetch_models(
        &self,
        api_key: &str,
        _base_url: Option<&str>,
    ) -> Result<Vec<ModelInfo>, String> {
        let client = crate::multi_send::HTTP_CLIENT.clone();
        let response = client
            .get("https://api.anthropic.com/v1/models")
            .header("x-api-key", api_key)
            .header("anthropic-version", "2023-06-01") // FIX Anthropic 400 Bad Request Bug
            .send()
            .await
            .map_err(|e| e.to_string())?;

        if !response.status().is_success() {
            return Err(format!("Anthropic returned status {}", response.status()));
        }

        #[derive(Deserialize)]
        struct AnthropicModelsResponse {
            data: Vec<AnthropicModelItem>,
        }
        #[derive(Deserialize)]
        struct AnthropicModelItem {
            id: String,
            display_name: Option<String>,
        }

        let models_resp = response
            .json::<AnthropicModelsResponse>()
            .await
            .map_err(|e| e.to_string())?;

        let mut models = Vec::new();
        for m in models_resp.data {
            let capabilities = vec![Capability::Chat, Capability::Streaming];
            let mut features = HashSet::new();
            features.insert(ProviderFeature::Streaming);
            features.insert(ProviderFeature::ToolCalling);

            let model_ref = ModelRef {
                provider: ProviderId::Anthropic,
                id: m.id.clone(),
            };

            models.push(ModelInfo {
                id: m.id.clone(),
                provider: ProviderId::Anthropic,
                reference: model_ref,
                display_name: m.display_name.unwrap_or_else(|| format!("{} cloud", m.id)),
                capabilities,
                capability_evidence: HashMap::new(),
                metadata: ProviderMetadata {
                    raw: serde_json::json!({}),
                    fetched_at: std::time::SystemTime::now(),
                    api_version: Some("2023-06-01".to_string()),
                    provider_features: features,
                },
                latency_score: 6,
                cost_score: 5,
                native_context: 200_000,
                input_token_limit: 200_000,
                output_token_limit: 8192,
                output_target: Some(8192),
                effective_context: 200_000,
                context: 200_000,
                max_parallel: 2,
            });
        }

        // Validate every chat model in parallel
        let mut check_futures = Vec::new();
        for m in &models {
            if m.capabilities.contains(&Capability::Chat) {
                let model_id = m.id.clone();
                let api_key_str = api_key.to_string();

                check_futures.push(async move {
                    let check_url = "https://api.anthropic.com/v1/messages";
                    let check_client = crate::multi_send::HTTP_CLIENT.clone();
                    let body = serde_json::json!({
                        "model": model_id,
                        "messages": [{"role": "user", "content": "y"}],
                        "max_tokens": 1
                    });

                    let res = check_client
                        .post(check_url)
                        .header("x-api-key", api_key_str)
                        .header("anthropic-version", "2023-06-01")
                        .json(&body)
                        .send()
                        .await;

                    match res {
                        Ok(resp) => {
                            let status = resp.status();
                            if status.is_success() {
                                Ok(model_id)
                            } else {
                                let err_body = resp.text().await.unwrap_or_default();
                                Err((status.as_u16(), err_body))
                            }
                        }
                        Err(e) => Err((500, e.to_string())),
                    }
                });
            }
        }

        let check_results = futures::future::join_all(check_futures).await;

        let mut valid_chat_ids = HashSet::new();
        let mut quota_exceeded = false;
        let mut unauthorized = false;
        let mut err_msg = String::new();

        for res in check_results {
            match res {
                Ok(model_id) => {
                    valid_chat_ids.insert(model_id);
                }
                Err((status_code, body)) => {
                    if status_code == 429 || body.contains("quota") || body.contains("credit") {
                        quota_exceeded = true;
                    }
                    if status_code == 401 || status_code == 403 || body.contains("invalid_api_key")
                    {
                        unauthorized = true;
                    }
                    err_msg = body;
                }
            }
        }

        let has_valid_chat = !valid_chat_ids.is_empty();

        if !has_valid_chat && (quota_exceeded || unauthorized) {
            if quota_exceeded {
                return Err("Billing/Quota exceeded for Anthropic. Please check your Anthropic account status.".to_string());
            }
            if unauthorized {
                return Err("Unauthorized: Invalid Anthropic API key.".to_string());
            }
            return Err(format!("Anthropic validation failed: {}", err_msg));
        }

        for model in &mut models {
            if model.capabilities.contains(&Capability::Chat) && !valid_chat_ids.contains(&model.id)
            {
                model.capabilities.retain(|cap| {
                    !matches!(
                        cap,
                        Capability::Chat
                            | Capability::Streaming
                            | Capability::ToolCalling
                            | Capability::JsonMode
                    )
                });
                let retained_capabilities = model.capabilities.clone();
                model
                    .capability_evidence
                    .retain(|cap, _| retained_capabilities.contains(cap));
            }
        }

        Ok(models)
    }

    async fn fetch_voices(&self, _model_id: &str, _api_key: &str) -> Result<Vec<String>, String> {
        Ok(Vec::new())
    }
}

#[async_trait::async_trait]
impl ChatService for AnthropicProvider {
    fn generate(
        &self,
        client: reqwest::Client,
        model_id: &str,
        api_key: &str,
        _base_url: Option<&str>,
        messages: Vec<Message>,
        app: Option<tauri::AppHandle>,
        query_session_id: Option<String>,
    ) -> Pin<Box<dyn Stream<Item = Result<String, anyhow::Error>> + Send>> {
        #[derive(Serialize)]
        struct AnthropicMessage {
            role: String,
            content: serde_json::Value,
        }

        let mut system = None;
        let mut anthropic_messages = Vec::new();
        for msg in messages {
            if msg.role == "system" {
                system = Some(msg.content);
            } else {
                let mut text_content = msg.content;
                let mut parts = Vec::new();

                if let Some(ref items) = msg.images {
                    for item in items {
                        let (mime_type, raw_b64) = parse_base64_media(item);
                        if mime_type.starts_with("image/") {
                            parts.push(serde_json::json!({
                                "type": "image",
                                "source": {
                                    "type": "base64",
                                    "media_type": mime_type,
                                    "data": raw_b64
                                }
                            }));
                        } else if mime_type == "application/pdf" {
                            parts.push(serde_json::json!({
                                "type": "document",
                                "source": {
                                    "type": "base64",
                                    "media_type": "application/pdf",
                                    "data": raw_b64
                                }
                            }));
                        } else {
                            text_content.push_str(&format!(
                                "\n[Attached File ({}) (Not supported by provider format)]",
                                mime_type
                            ));
                        }
                    }
                }

                parts.insert(
                    0,
                    serde_json::json!({
                        "type": "text",
                        "text": text_content
                    }),
                );

                let content = serde_json::Value::Array(parts);

                anthropic_messages.push(AnthropicMessage {
                    role: msg.role,
                    content,
                });
            }
        }

        #[derive(Serialize)]
        struct AnthropicWithSystemRequest {
            model: String,
            messages: Vec<AnthropicMessage>,
            #[serde(skip_serializing_if = "Option::is_none")]
            system: Option<serde_json::Value>,
            max_tokens: u32,
            stream: bool,
        }

        let system_val = system.map(|sys_text| {
            serde_json::json!([
                {
                    "type": "text",
                    "text": sys_text,
                    "cache_control": { "type": "ephemeral" }
                }
            ])
        });

        // Cache the conversation prefix up to the latest turn for 90% input token savings on 50+ step tasks
        if anthropic_messages.len() >= 2 {
            let prefix_idx = anthropic_messages.len() - 2;
            if let Some(parts) = anthropic_messages[prefix_idx].content.as_array_mut() {
                if let Some(last_part) = parts.last_mut() {
                    if let Some(obj) = last_part.as_object_mut() {
                        obj.insert(
                            "cache_control".to_string(),
                            serde_json::json!({ "type": "ephemeral" }),
                        );
                    }
                }
            }
        }

        let request = AnthropicWithSystemRequest {
            model: model_id.to_string(),
            messages: anthropic_messages,
            system: system_val,
            max_tokens: 4096,
            stream: true,
        };

        let api_key_clone = api_key.to_string();
        Box::pin(async_stream::try_stream! {
            let response = match client.post("https://api.anthropic.com/v1/messages")
                .header("x-api-key", api_key_clone)
                .header("anthropic-version", "2023-06-01")
                .header("anthropic-beta", "prompt-caching-2024-07-31")
                .json(&request)
                .send()
                .await {
                    Ok(resp) => resp,
                    Err(e) => {
                        tracing::error!("[Anthropic Connection Error] Failed to connect to Anthropic: {:?}", e);
                        yield format!("\n[Network Error: Failed to connect to Anthropic: {}]", e);
                        return;
                    }
                };

            if !response.status().is_success() {
                let status = response.status();
                let error_text = response.text().await.unwrap_or_default();
                tracing::error!("[Anthropic API Error] Anthropic returned status {}: {}", status, error_text);
                yield format!("\n[API Error: Anthropic returned status {}: {}]", status, error_text);
                return;
            }

            let mut stream = response.bytes_stream();
            let mut buffer = String::new();
            while let Some(item) = stream.next().await {
                let bytes = match item {
                    Ok(b) => b,
                    Err(e) => {
                        let err_str = e.to_string();
                        tracing::error!("[Anthropic Stream Error] Error reading Anthropic stream: {:?}", e);
                        if err_str.contains("decoding") || err_str.contains("end of file") || err_str.contains("EOF") || err_str.contains("closed") {
                            break;
                        }
                        yield format!("\n[Stream Connection Error: {}]", e);
                        return;
                    }
                };
                buffer.push_str(&String::from_utf8_lossy(&bytes));

                while let Some(idx) = buffer.find('\n') {
                    let line = buffer[..idx].trim().to_string();
                    buffer = buffer[idx + 1..].to_string();

                    if line.is_empty() { continue; }
                    if !line.starts_with("data:") { continue; }

                    let data = line.strip_prefix("data:").unwrap_or(&line).trim();

                    #[derive(Deserialize)]
                    struct AnthropicContentBlockChunk {
                        #[serde(rename = "type")]
                        event_type: String,
                        delta: Option<AnthropicDelta>,
                    }
                    #[derive(Deserialize)]
                    struct AnthropicDelta {
                        text: Option<String>,
                        thinking: Option<String>,
                        stop_reason: Option<String>,
                    }

                    if let Ok(parsed) = serde_json::from_str::<AnthropicContentBlockChunk>(data) {
                        if parsed.event_type == "content_block_delta" {
                            if let Some(delta) = parsed.delta {
                                if let Some(thinking) = delta.thinking {
                                    if !thinking.trim().is_empty() {
                                        yield thinking_stream_chunk(&thinking);
                                    }
                                }
                                if let Some(text) = delta.text {
                                    yield text;
                                }
                            }
                        } else if parsed.event_type == "message_delta" {
                            if let Some(delta) = parsed.delta {
                                if let Some(reason) = delta.stop_reason {
                                    if reason == "max_tokens" {
                                        yield "\n[Error: Context Overflow]".to_string();
                                    }
                                }
                            }
                        }
                    } else {
                        // Check if it's an Anthropic error payload
                        #[derive(Deserialize)]
                        struct AnthropicErrorResponse {
                            error: Option<AnthropicErrorDetail>,
                        }
                        #[derive(Deserialize)]
                        struct AnthropicErrorDetail {
                            #[serde(rename = "type")]
                            error_type: String,
                            message: String,
                        }
                        if let Ok(err_resp) = serde_json::from_str::<AnthropicErrorResponse>(data) {
                            if let Some(err) = err_resp.error {
                                tracing::error!("[Anthropic API Stream Error] Stream contains error payload: {} (type: {})", err.message, err.error_type);
                                yield format!("\n[Anthropic API Error: {}]", err.message);
                                return;
                            }
                        }
                    }
                }
            }
        })
    }
}

// ==========================================
// 5. Mistral Provider
// ==========================================

pub struct MistralProvider;

impl CloudProvider for MistralProvider {
    fn id(&self) -> ProviderId {
        ProviderId::Mistral
    }
    fn as_discovery(&self) -> Option<&dyn ModelDiscoveryService> {
        Some(self)
    }
    fn as_chat(&self) -> Option<&dyn ChatService> {
        Some(self)
    }
    fn as_capability_probe(&self) -> Option<&dyn CapabilityProbeService> {
        Some(self)
    }
}

#[async_trait::async_trait]
impl CapabilityProbeService for MistralProvider {
    fn attachment_probe_capabilities(&self) -> Vec<Capability> {
        vec![Capability::ImageInput]
    }

    async fn probe_attachment_capability(
        &self,
        capability: Capability,
        model_id: &str,
        api_key: &str,
        _base_url: Option<&str>,
    ) -> Result<bool, String> {
        match capability {
            Capability::ImageInput | Capability::Images => {
                probe_openai_compatible_image("https://api.mistral.ai/v1", api_key, model_id).await
            }
            _ => Ok(false),
        }
    }
}

#[async_trait::async_trait]
impl ModelDiscoveryService for MistralProvider {
    async fn fetch_models(
        &self,
        api_key: &str,
        _base_url: Option<&str>,
    ) -> Result<Vec<ModelInfo>, String> {
        let client = crate::multi_send::HTTP_CLIENT.clone();
        let response = client
            .get("https://api.mistral.ai/v1/models")
            .header("Authorization", format!("Bearer {}", api_key))
            .send()
            .await
            .map_err(|e| e.to_string())?;

        if !response.status().is_success() {
            return Err(format!("Mistral returned status {}", response.status()));
        }

        #[derive(Deserialize)]
        struct MistralModelsResponse {
            data: Vec<MistralModelItem>,
        }
        #[derive(Deserialize)]
        struct MistralModelItem {
            id: String,
        }

        let models_resp = response
            .json::<MistralModelsResponse>()
            .await
            .map_err(|e| e.to_string())?;

        let mut models = Vec::new();
        for m in models_resp.data {
            let capabilities = vec![Capability::Chat, Capability::Streaming];
            let mut features = HashSet::new();
            features.insert(ProviderFeature::Streaming);

            let model_ref = ModelRef {
                provider: ProviderId::Mistral,
                id: m.id.clone(),
            };

            models.push(ModelInfo {
                id: m.id.clone(),
                provider: ProviderId::Mistral,
                reference: model_ref,
                display_name: format!("{} cloud", m.id),
                capabilities,
                capability_evidence: HashMap::new(),
                metadata: ProviderMetadata {
                    raw: serde_json::json!({}),
                    fetched_at: std::time::SystemTime::now(),
                    api_version: None,
                    provider_features: features,
                },
                latency_score: 7,
                cost_score: 3,
                native_context: 32_000,
                input_token_limit: 32_000,
                output_token_limit: 8192,
                output_target: Some(8192),
                effective_context: 32_000,
                context: 32_000,
                max_parallel: 4,
            });
        }

        // Validate every chat model in parallel
        let mut check_futures = Vec::new();
        for m in &models {
            if m.capabilities.contains(&Capability::Chat) {
                let model_id = m.id.clone();
                let api_key_str = api_key.to_string();

                check_futures.push(async move {
                    let check_url = "https://api.mistral.ai/v1/chat/completions";
                    let check_client = crate::multi_send::HTTP_CLIENT.clone();
                    let body = serde_json::json!({
                        "model": model_id,
                        "messages": [{"role": "user", "content": "y"}],
                        "max_tokens": 1
                    });

                    let res = check_client
                        .post(check_url)
                        .header("Authorization", format!("Bearer {}", api_key_str))
                        .json(&body)
                        .send()
                        .await;

                    match res {
                        Ok(resp) => {
                            let status = resp.status();
                            if status.is_success() {
                                Ok(model_id)
                            } else {
                                let err_body = resp.text().await.unwrap_or_default();
                                Err((status.as_u16(), err_body))
                            }
                        }
                        Err(e) => Err((500, e.to_string())),
                    }
                });
            }
        }

        let check_results = futures::future::join_all(check_futures).await;

        let mut valid_chat_ids = HashSet::new();
        let mut quota_exceeded = false;
        let mut unauthorized = false;
        let mut err_msg = String::new();

        for res in check_results {
            match res {
                Ok(model_id) => {
                    valid_chat_ids.insert(model_id);
                }
                Err((status_code, body)) => {
                    if status_code == 429 || body.contains("quota") || body.contains("credit") {
                        quota_exceeded = true;
                    }
                    if status_code == 401 || status_code == 403 || body.contains("invalid_api_key")
                    {
                        unauthorized = true;
                    }
                    err_msg = body;
                }
            }
        }

        let has_valid_chat = !valid_chat_ids.is_empty();

        if !has_valid_chat && (quota_exceeded || unauthorized) {
            if quota_exceeded {
                return Err(
                    "Billing/Quota exceeded for Mistral. Please check your Mistral account status."
                        .to_string(),
                );
            }
            if unauthorized {
                return Err("Unauthorized: Invalid Mistral API key.".to_string());
            }
            return Err(format!("Mistral validation failed: {}", err_msg));
        }

        for model in &mut models {
            if model.capabilities.contains(&Capability::Chat) && !valid_chat_ids.contains(&model.id)
            {
                model.capabilities.retain(|cap| {
                    !matches!(
                        cap,
                        Capability::Chat
                            | Capability::Streaming
                            | Capability::ToolCalling
                            | Capability::JsonMode
                    )
                });
                let retained_capabilities = model.capabilities.clone();
                model
                    .capability_evidence
                    .retain(|cap, _| retained_capabilities.contains(cap));
            }
        }

        Ok(models)
    }

    async fn fetch_voices(&self, _model_id: &str, _api_key: &str) -> Result<Vec<String>, String> {
        Ok(Vec::new())
    }
}

#[async_trait::async_trait]
impl ChatService for MistralProvider {
    fn generate(
        &self,
        client: reqwest::Client,
        model_id: &str,
        api_key: &str,
        _base_url: Option<&str>,
        messages: Vec<Message>,
        app: Option<tauri::AppHandle>,
        query_session_id: Option<String>,
    ) -> Pin<Box<dyn Stream<Item = Result<String, anyhow::Error>> + Send>> {
        let request = OpenAIRequest {
            model: model_id.to_string(),
            messages: messages.into_iter().map(map_openai_message).collect(),
            stream: true,
        };

        let api_key_clone = api_key.to_string();
        Box::pin(async_stream::try_stream! {
            let response = match client.post("https://api.mistral.ai/v1/chat/completions")
                .header("Authorization", format!("Bearer {}", api_key_clone))
                .json(&request)
                .send()
                .await {
                    Ok(resp) => resp,
                    Err(e) => {
                        tracing::error!("[Mistral Connection Error] Failed to connect to Mistral: {:?}", e);
                        yield format!("\n[Network Error: Failed to connect to Mistral: {}]", e);
                        return;
                    }
                };

            if !response.status().is_success() {
                let status = response.status();
                let error_text = response.text().await.unwrap_or_default();
                tracing::error!("[Mistral API Error] Mistral returned status {}: {}", status, error_text);
                yield format!("\n[API Error: Mistral returned status {}: {}]", status, error_text);
                return;
            }

            let mut stream = response.bytes_stream();
            let mut buffer = String::new();
            while let Some(item) = stream.next().await {
                let bytes = match item {
                    Ok(b) => b,
                    Err(e) => {
                        let err_str = e.to_string();
                        tracing::error!("[Mistral Stream Error] Error reading Mistral stream: {:?}", e);
                        if err_str.contains("decoding") || err_str.contains("end of file") || err_str.contains("EOF") || err_str.contains("closed") {
                            break;
                        }
                        yield format!("\n[Stream Connection Error: {}]", e);
                        return;
                    }
                };
                buffer.push_str(&String::from_utf8_lossy(&bytes));

                while let Some(idx) = buffer.find('\n') {
                    let line = buffer[..idx].trim().to_string();
                    buffer = buffer[idx + 1..].to_string();

                    if line.is_empty() { continue; }
                    if line == "data: [DONE]" { break; }
                    if !line.starts_with("data:") { continue; }

                    let data = line.strip_prefix("data:").unwrap_or(&line).trim();

                    #[derive(Deserialize)]
                    struct MistralChatChunk {
                        choices: Vec<MistralChoiceChunk>,
                    }
                    #[derive(Deserialize)]
                    struct MistralChoiceChunk {
                        delta: MistralDeltaChunk,
                        finish_reason: Option<String>,
                    }
                    #[derive(Deserialize)]
                    struct MistralDeltaChunk {
                        content: Option<String>,
                        reasoning_content: Option<serde_json::Value>,
                        reasoning: Option<serde_json::Value>,
                        thinking: Option<serde_json::Value>,
                    }

                    if let Ok(parsed) = serde_json::from_str::<MistralChatChunk>(data) {
                        if let Some(choice) = parsed.choices.first() {
                            let thinking = choice.delta.reasoning_content
                                .as_ref()
                                .and_then(json_text_field)
                                .or_else(|| choice.delta.reasoning.as_ref().and_then(json_text_field))
                                .or_else(|| choice.delta.thinking.as_ref().and_then(json_text_field));
                            if let Some(thinking) = thinking {
                                yield thinking_stream_chunk(&thinking);
                            }
                            if let Some(content) = &choice.delta.content {
                                yield content.clone();
                            }
                            if let Some(ref reason) = choice.finish_reason {
                                if reason == "length" {
                                    yield "\n[Error: Context Overflow]".to_string();
                                }
                            }
                        }
                    } else {
                        #[derive(Deserialize)]
                        struct MistralErrorResponse {
                            error: Option<MistralErrorDetail>,
                        }
                        #[derive(Deserialize)]
                        struct MistralErrorDetail {
                            message: String,
                        }
                        if let Ok(err_resp) = serde_json::from_str::<MistralErrorResponse>(data) {
                            if let Some(err) = err_resp.error {
                                tracing::error!("[Mistral API Stream Error] Stream contains error payload: {}", err.message);
                                yield format!("\n[Mistral API Error: {}]", err.message);
                                return;
                            }
                        }
                    }
                }
            }
        })
    }
}

// ==========================================
// 6. Custom Provider (OpenAICompatible)
// ==========================================

pub struct CustomProvider;

impl CloudProvider for CustomProvider {
    fn id(&self) -> ProviderId {
        ProviderId::Custom
    }
    fn as_discovery(&self) -> Option<&dyn ModelDiscoveryService> {
        Some(self)
    }
    fn as_chat(&self) -> Option<&dyn ChatService> {
        Some(self)
    }
    fn as_speech(&self) -> Option<&dyn SpeechService> {
        Some(self)
    }
    fn as_capability_probe(&self) -> Option<&dyn CapabilityProbeService> {
        Some(self)
    }
}

#[async_trait::async_trait]
impl CapabilityProbeService for CustomProvider {
    fn attachment_probe_capabilities(&self) -> Vec<Capability> {
        vec![Capability::ImageInput]
    }

    async fn probe_attachment_capability(
        &self,
        capability: Capability,
        model_id: &str,
        api_key: &str,
        base_url: Option<&str>,
    ) -> Result<bool, String> {
        match capability {
            Capability::ImageInput | Capability::Images => {
                let endpoint = base_url.unwrap_or("https://api.openai.com/v1");
                probe_openai_compatible_image(endpoint, api_key, model_id).await
            }
            _ => Ok(false),
        }
    }
}

#[async_trait::async_trait]
impl ModelDiscoveryService for CustomProvider {
    async fn fetch_models(
        &self,
        api_key: &str,
        base_url: Option<&str>,
    ) -> Result<Vec<ModelInfo>, String> {
        let endpoint = base_url.ok_or_else(|| "Custom base URL not configured".to_string())?;

        let models_url = if endpoint.contains("/chat") {
            endpoint
                .replace("/chat/completions", "/models")
                .replace("/chat", "/models")
        } else {
            format!("{}/models", endpoint.trim_end_matches('/'))
        };

        let client = crate::multi_send::HTTP_CLIENT.clone();
        let endpoint = base_url.unwrap_or("https://api.openai.com/v1");
        let url = format!("{}/models", endpoint.trim_end_matches('/'));

        let response = client
            .get(&url)
            .header("Authorization", format!("Bearer {}", api_key))
            .send()
            .await
            .map_err(|e| e.to_string())?;

        if !response.status().is_success() {
            return Err(format!(
                "Custom provider returned status {}",
                response.status()
            ));
        }

        #[derive(Deserialize)]
        struct OpenAIModelsResponse {
            data: Vec<OpenAIModelItem>,
        }
        #[derive(Deserialize)]
        struct OpenAIModelItem {
            id: String,
        }

        let models_resp = response
            .json::<OpenAIModelsResponse>()
            .await
            .map_err(|e| e.to_string())?;

        let mut models = Vec::new();
        for m in models_resp.data {
            let mut features = HashSet::new();
            let capabilities = vec![Capability::Chat, Capability::Streaming];
            features.insert(ProviderFeature::Streaming);

            let model_ref = ModelRef {
                provider: ProviderId::Custom,
                id: m.id.clone(),
            };

            models.push(ModelInfo {
                id: m.id.clone(),
                provider: ProviderId::Custom,
                reference: model_ref,
                display_name: format!("{} cloud", m.id),
                capabilities,
                capability_evidence: HashMap::new(),
                metadata: ProviderMetadata {
                    raw: serde_json::json!({}),
                    fetched_at: std::time::SystemTime::now(),
                    api_version: None,
                    provider_features: features,
                },
                latency_score: 6,
                cost_score: 4,
                native_context: 32_768,
                input_token_limit: 32_768,
                output_token_limit: 8192,
                output_target: Some(8192),
                effective_context: 32_768,
                context: 32_768,
                max_parallel: 2,
            });
        }

        // Validate every chat model in parallel
        let mut check_futures = Vec::new();
        for m in &models {
            if m.capabilities.contains(&Capability::Chat) {
                let model_id = m.id.clone();
                let api_key_str = api_key.to_string();
                let endpoint_str = endpoint.to_string();

                check_futures.push(async move {
                    let check_url =
                        format!("{}/chat/completions", endpoint_str.trim_end_matches('/'));
                    let check_client = crate::multi_send::HTTP_CLIENT.clone();
                    let body = serde_json::json!({
                        "model": model_id,
                        "messages": [{"role": "user", "content": "y"}],
                        "max_tokens": 1
                    });

                    let res = check_client
                        .post(&check_url)
                        .header("Authorization", format!("Bearer {}", api_key_str))
                        .json(&body)
                        .send()
                        .await;

                    match res {
                        Ok(resp) => {
                            let status = resp.status();
                            if status.is_success() {
                                Ok(model_id)
                            } else {
                                let err_body = resp.text().await.unwrap_or_default();
                                Err((status.as_u16(), err_body))
                            }
                        }
                        Err(e) => Err((500, e.to_string())),
                    }
                });
            }
        }

        let check_results = futures::future::join_all(check_futures).await;

        let mut valid_chat_ids = HashSet::new();
        let mut quota_exceeded = false;
        let mut unauthorized = false;
        let mut err_msg = String::new();

        for res in check_results {
            match res {
                Ok(model_id) => {
                    valid_chat_ids.insert(model_id);
                }
                Err((status_code, body)) => {
                    if status_code == 429
                        || body.contains("quota")
                        || body.contains("billing")
                        || body.contains("credits")
                    {
                        quota_exceeded = true;
                    }
                    if status_code == 401 || status_code == 403 {
                        unauthorized = true;
                    }
                    err_msg = body;
                }
            }
        }

        let has_valid_chat = !valid_chat_ids.is_empty();

        if !has_valid_chat && (quota_exceeded || unauthorized) {
            if quota_exceeded {
                return Err("Billing/Quota exceeded for Custom provider. Please check your account balance.".to_string());
            }
            if unauthorized {
                return Err("Unauthorized: Invalid API key for Custom provider.".to_string());
            }
            return Err(format!("Custom provider validation failed: {}", err_msg));
        }

        for model in &mut models {
            if model.capabilities.contains(&Capability::Chat) && !valid_chat_ids.contains(&model.id)
            {
                model.capabilities.retain(|cap| {
                    !matches!(
                        cap,
                        Capability::Chat
                            | Capability::Streaming
                            | Capability::ToolCalling
                            | Capability::JsonMode
                    )
                });
                let retained_capabilities = model.capabilities.clone();
                model
                    .capability_evidence
                    .retain(|cap, _| retained_capabilities.contains(cap));
            }
        }

        Ok(models)
    }

    async fn fetch_voices(&self, model_id: &str, api_key: &str) -> Result<Vec<String>, String> {
        let endpoint = crate::secrets::get_custom_endpoint()
            .unwrap_or_else(|| "https://api.openai.com/v1".to_string());

        let client = crate::multi_send::HTTP_CLIENT.clone();

        // Dynamically query /voices or /v1/voices on the server
        let voices_url = if endpoint.contains("/models") {
            endpoint.replace("/models", "/voices")
        } else {
            format!("{}/voices", endpoint.trim_end_matches('/'))
        };

        let mut req = client.get(&voices_url);
        if !api_key.trim().is_empty() {
            req = req.header("Authorization", format!("Bearer {}", api_key));
            req = req.header("xi-api-key", api_key);
        }

        if let Ok(res) = req.send().await {
            if res.status().is_success() {
                if let Ok(json) = res.json::<serde_json::Value>().await {
                    let mut extracted = Vec::new();
                    let items = json
                        .get("voices")
                        .or_else(|| json.get("data"))
                        .and_then(|v| v.as_array())
                        .or_else(|| json.as_array());

                    if let Some(arr) = items {
                        for item in arr {
                            if let Some(name) = item.as_str() {
                                extracted.push(name.to_string());
                            } else if let Some(obj) = item.as_object() {
                                if let Some(v_name) = obj
                                    .get("name")
                                    .or_else(|| obj.get("voice_id"))
                                    .or_else(|| obj.get("id"))
                                    .and_then(|v| v.as_str())
                                {
                                    extracted.push(v_name.to_string());
                                }
                            }
                        }
                    }

                    if !extracted.is_empty() {
                        return Ok(extracted);
                    }
                }
            }
        }

        if !model_id.is_empty() {
            Ok(vec![model_id.to_string(), "default".to_string()])
        } else {
            Ok(vec!["default".to_string()])
        }
    }
}

#[async_trait::async_trait]
impl ChatService for CustomProvider {
    fn generate(
        &self,
        client: reqwest::Client,
        model_id: &str,
        api_key: &str,
        base_url: Option<&str>,
        messages: Vec<Message>,
        app: Option<tauri::AppHandle>,
        query_session_id: Option<String>,
    ) -> Pin<Box<dyn Stream<Item = Result<String, anyhow::Error>> + Send>> {
        let endpoint = base_url.unwrap_or("https://api.openai.com/v1");
        let url = if !endpoint.contains("/chat/completions") {
            format!("{}/chat/completions", endpoint.trim_end_matches('/'))
        } else {
            endpoint.to_string()
        };

        let request = OpenAIRequest {
            model: model_id.to_string(),
            messages: messages.into_iter().map(map_openai_message).collect(),
            stream: true,
        };

        let mut req = client
            .post(url)
            .json(&request);
        if !api_key.is_empty() {
            req = req.header("Authorization", format!("Bearer {}", api_key));
        }

        Box::pin(async_stream::try_stream! {
            let response = match req.send().await {
                Ok(resp) => resp,
                Err(e) => {
                    tracing::error!("[Custom Provider Connection Error] Failed to connect to Custom Provider: {:?}", e);
                    yield format!("\n[Network Error: Failed to connect to Custom Provider: {}]", e);
                    return;
                }
            };

            if !response.status().is_success() {
                let status = response.status();
                let error_text = response.text().await.unwrap_or_default();
                tracing::error!("[Custom Provider API Error] Custom Provider returned status {}: {}", status, error_text);
                yield format!("\n[API Error: Custom Provider returned status {}: {}]", status, error_text);
                return;
            }

            let mut stream = response.bytes_stream();
            let mut buffer = String::new();
            while let Some(item) = stream.next().await {
                let bytes = match item {
                    Ok(b) => b,
                    Err(e) => {
                        let err_str = e.to_string();
                        tracing::error!("[Custom Provider Stream Error] Error reading Custom Provider stream: {:?}", e);
                        if err_str.contains("decoding") || err_str.contains("end of file") || err_str.contains("EOF") || err_str.contains("closed") {
                            break;
                        }
                        yield format!("\n[Stream Connection Error: {}]", e);
                        return;
                    }
                };
                buffer.push_str(&String::from_utf8_lossy(&bytes));

                while let Some(idx) = buffer.find('\n') {
                    let line = buffer[..idx].trim().to_string();
                    buffer = buffer[idx + 1..].to_string();

                    if line.is_empty() { continue; }
                    if line == "data: [DONE]" { break; }
                    if !line.starts_with("data:") { continue; }

                    let data = line.strip_prefix("data:").unwrap_or(&line).trim();

                    #[derive(Deserialize)]
                    struct CustomChatChunk {
                        choices: Vec<CustomChoiceChunk>,
                    }
                    #[derive(Deserialize)]
                    struct CustomChoiceChunk {
                        delta: CustomDeltaChunk,
                        finish_reason: Option<String>,
                    }
                    #[derive(Deserialize)]
                    struct CustomDeltaChunk {
                        content: Option<String>,
                        reasoning_content: Option<serde_json::Value>,
                        reasoning: Option<serde_json::Value>,
                        thinking: Option<serde_json::Value>,
                    }

                    if let Ok(parsed) = serde_json::from_str::<CustomChatChunk>(data) {
                        if let Some(choice) = parsed.choices.first() {
                            let thinking = choice.delta.reasoning_content
                                .as_ref()
                                .and_then(json_text_field)
                                .or_else(|| choice.delta.reasoning.as_ref().and_then(json_text_field))
                                .or_else(|| choice.delta.thinking.as_ref().and_then(json_text_field));
                            if let Some(thinking) = thinking {
                                yield thinking_stream_chunk(&thinking);
                            }
                            if let Some(content) = &choice.delta.content {
                                yield content.clone();
                            }
                            if let Some(ref reason) = choice.finish_reason {
                                if reason == "length" {
                                    yield "\n[Error: Context Overflow]".to_string();
                                }
                            }
                        }
                    } else {
                        #[derive(Deserialize)]
                        struct CustomErrorResponse {
                            error: Option<CustomErrorDetail>,
                        }
                        #[derive(Deserialize)]
                        struct CustomErrorDetail {
                            message: String,
                        }
                        if let Ok(err_resp) = serde_json::from_str::<CustomErrorResponse>(data) {
                            if let Some(err) = err_resp.error {
                                tracing::error!("[Custom Provider API Stream Error] Stream contains error payload: {}", err.message);
                                yield format!("\n[Custom Provider API Error: {}]", err.message);
                                return;
                            }
                        }
                    }
                }
            }
        })
    }
}

#[async_trait::async_trait]
impl SpeechService for CustomProvider {
    async fn synthesize(
        &self,
        model_id: &str,
        api_key: &str,
        base_url: Option<&str>,
        text: &str,
        voice: &str,
    ) -> Result<Vec<u8>, String> {
        let endpoint = base_url.ok_or_else(|| "Custom base URL not configured".to_string())?;
        let url = if endpoint.contains("/chat") {
            endpoint
                .replace("/chat/completions", "/audio/speech")
                .replace("/chat", "/audio/speech")
        } else {
            format!("{}/audio/speech", endpoint.trim_end_matches('/'))
        };

        let client = crate::multi_send::HTTP_CLIENT.clone();
        let body = serde_json::json!({
            "model": model_id,
            "input": text,
            "voice": if voice.is_empty() || voice == "default" { "alloy" } else { voice },
            "response_format": "wav"
        });

        let mut req = client.post(&url).json(&body);
        if !api_key.is_empty() {
            req = req.header("Authorization", format!("Bearer {}", api_key));
        }

        let res = req.send().await.map_err(|e| e.to_string())?;
        if !res.status().is_success() {
            let err_text = res.text().await.unwrap_or_default();
            return Err(format!("Custom TTS Error: {}", err_text));
        }

        let bytes = res.bytes().await.map_err(|e| e.to_string())?;
        Ok(bytes.to_vec())
    }

    async fn transcribe(
        &self,
        model_id: &str,
        api_key: &str,
        base_url: Option<&str>,
        audio_bytes: Vec<u8>,
    ) -> Result<String, String> {
        let endpoint = base_url.ok_or_else(|| "Custom base URL not configured".to_string())?;
        let url = if endpoint.contains("/chat") {
            endpoint
                .replace("/chat/completions", "/audio/transcriptions")
                .replace("/chat", "/audio/transcriptions")
        } else {
            format!("{}/audio/transcriptions", endpoint.trim_end_matches('/'))
        };

        let client = crate::multi_send::HTTP_CLIENT.clone();

        let part = reqwest::multipart::Part::bytes(audio_bytes)
            .file_name("audio.wav")
            .mime_str("audio/wav")
            .map_err(|e| e.to_string())?;

        let form = reqwest::multipart::Form::new()
            .text("model", model_id.to_string())
            .text("temperature", "0.0")
            .text("prompt", "Megnix AI assistant voice command and conversational English dictation.")
            .part("file", part);

        let mut req = client.post(&url).multipart(form);
        if !api_key.is_empty() {
            req = req.header("Authorization", format!("Bearer {}", api_key));
        }

        let res = req.send().await.map_err(|e| e.to_string())?;
        if !res.status().is_success() {
            let err_text = res.text().await.unwrap_or_default();
            return Err(format!("Custom STT Error: {}", err_text));
        }

        #[derive(Deserialize)]
        struct TranscribeResponse {
            text: String,
        }

        let resp = res
            .json::<TranscribeResponse>()
            .await
            .map_err(|e| e.to_string())?;
        Ok(resp.text)
    }
}

// ============================================================================
// UNIVERSAL PROVIDER ADAPTER TRAIT IMPLEMENTATIONS
// ============================================================================

use crate::provider_trait::{
    AuthScheme, ModelCapabilities, ProviderAdapter, ProviderInfo, ProviderSession,
    RawDiscoveredModel, ValidationStatus, GLOBAL_PROVIDER_FACTORY,
};

#[async_trait::async_trait]
impl ProviderAdapter for OpenAIProvider {
    fn provider_info(&self) -> ProviderInfo {
        ProviderInfo {
            id: ProviderId::OpenAI,
            name: "OpenAI".to_string(),
            base_url: "https://api.openai.com/v1".to_string(),
            supports_models_endpoint: true,
            supports_tools: true,
            supports_streaming: true,
            supports_embeddings: true,
            supports_images: true,
            supports_audio: true,
            authentication: AuthScheme::BearerToken,
        }
    }

    async fn validate(&self, session: &ProviderSession) -> Result<ValidationStatus, String> {
        let client = crate::multi_send::HTTP_CLIENT.clone();
        let res = client
            .get("https://api.openai.com/v1/models")
            .header("Authorization", format!("Bearer {}", session.credentials))
            .send()
            .await;
        match res {
            Ok(resp) => {
                if resp.status().is_success() {
                    Ok(ValidationStatus::Valid)
                } else if resp.status().as_u16() == 401 {
                    Ok(ValidationStatus::InvalidCredentials(
                        "Invalid API Key".to_string(),
                    ))
                } else {
                    Ok(ValidationStatus::Valid)
                }
            }
            Err(e) => Ok(ValidationStatus::NetworkError(e.to_string())),
        }
    }

    async fn discover_models(
        &self,
        session: &ProviderSession,
    ) -> Result<Vec<RawDiscoveredModel>, String> {
        let client = crate::multi_send::HTTP_CLIENT.clone();
        let response = client
            .get("https://api.openai.com/v1/models")
            .header("Authorization", format!("Bearer {}", session.credentials))
            .send()
            .await
            .map_err(|e| e.to_string())?;

        if !response.status().is_success() {
            return Err(format!("OpenAI returned status {}", response.status()));
        }

        #[derive(serde::Deserialize)]
        struct OpenAIModelsResponse {
            data: Vec<OpenAIModelItem>,
        }
        #[derive(serde::Deserialize)]
        struct OpenAIModelItem {
            id: String,
            owned_by: Option<String>,
        }

        let models_resp = response
            .json::<OpenAIModelsResponse>()
            .await
            .map_err(|e| e.to_string())?;

        Ok(models_resp
            .data
            .into_iter()
            .map(|m| RawDiscoveredModel {
                id: m.id.clone(),
                name: Some(m.id.clone()),
                owner: m.owned_by.or_else(|| Some("openai".to_string())),
                native_context: Some(128_000),
                input_token_limit: Some(128_000),
                output_token_limit: Some(16_384),
                context_window: Some(128_000),
                raw_json: serde_json::json!({ "id": m.id }),
            })
            .collect())
    }

    fn resolve_model(&self, raw: RawDiscoveredModel) -> crate::model_registry::ModelInfo {
        let id = raw.id.clone();
        let lower_id = id.to_lowercase();
        let mut info = crate::model_registry::ModelInfo::new(
            id.clone(),
            raw.name.unwrap_or_else(|| id.clone()),
            ProviderId::OpenAI,
        );
        let ctx = raw.native_context.or(raw.context_window).unwrap_or(128_000);
        info.native_context = ctx;
        info.input_token_limit = raw.input_token_limit.unwrap_or(ctx);
        info.output_token_limit = raw.output_token_limit.unwrap_or(16_384);
        info.effective_context = ctx;
        info.context = ctx;
        info.capabilities.clear();

        if lower_id.contains("tts") {
            info.capabilities
                .push(crate::model_registry::Capability::SpeechSynthesis);
        } else if lower_id.contains("whisper") {
            info.capabilities
                .push(crate::model_registry::Capability::SpeechRecognition);
        } else if lower_id.contains("embedding") {
            info.capabilities
                .push(crate::model_registry::Capability::Embeddings);
        } else if lower_id.contains("dall-e") {
            info.capabilities
                .push(crate::model_registry::Capability::ImageGeneration);
        } else if lower_id.contains("moderation")
            || lower_id.contains("babbage")
            || lower_id.contains("davinci")
        {
            // Specialized non-chat utility models
        } else {
            info.capabilities
                .push(crate::model_registry::Capability::Chat);
            info.capabilities
                .push(crate::model_registry::Capability::Streaming);
            info.capabilities
                .push(crate::model_registry::Capability::ToolCalling);
        }
        info
    }
}

#[async_trait::async_trait]
impl ProviderAdapter for GeminiProvider {
    fn provider_info(&self) -> ProviderInfo {
        ProviderInfo {
            id: ProviderId::Gemini,
            name: "Google Gemini".to_string(),
            base_url: "https://generativelanguage.googleapis.com".to_string(),
            supports_models_endpoint: true,
            supports_tools: true,
            supports_streaming: true,
            supports_embeddings: true,
            supports_images: true,
            supports_audio: true,
            authentication: AuthScheme::XApiKey,
        }
    }

    async fn validate(&self, session: &ProviderSession) -> Result<ValidationStatus, String> {
        let client = crate::multi_send::HTTP_CLIENT.clone();
        let url = format!(
            "https://generativelanguage.googleapis.com/v1beta/models?key={}",
            session.credentials
        );
        let res = client.get(&url).send().await;
        match res {
            Ok(resp) => {
                if resp.status().is_success() {
                    Ok(ValidationStatus::Valid)
                } else if resp.status().as_u16() == 400 || resp.status().as_u16() == 403 {
                    Ok(ValidationStatus::InvalidCredentials(
                        "Invalid Gemini API Key".to_string(),
                    ))
                } else {
                    Ok(ValidationStatus::Valid)
                }
            }
            Err(e) => Ok(ValidationStatus::NetworkError(e.to_string())),
        }
    }

    async fn discover_models(
        &self,
        session: &ProviderSession,
    ) -> Result<Vec<RawDiscoveredModel>, String> {
        let client = crate::multi_send::HTTP_CLIENT.clone();
        let url = format!(
            "https://generativelanguage.googleapis.com/v1beta/models?key={}",
            session.credentials
        );
        let resp = client.get(&url).send().await.map_err(|e| e.to_string())?;

        if !resp.status().is_success() {
            return Err(format!("Gemini returned status {}", resp.status()));
        }

        #[derive(serde::Deserialize)]
        struct GeminiModelsResponse {
            models: Option<Vec<GeminiModelItem>>,
        }
        #[derive(serde::Deserialize)]
        struct GeminiModelItem {
            name: String,
            #[serde(rename = "displayName")]
            display_name: Option<String>,
        }

        let body = resp
            .json::<GeminiModelsResponse>()
            .await
            .map_err(|e| e.to_string())?;

        let raw = body
            .models
            .unwrap_or_default()
            .into_iter()
            .map(|m| {
                let clean_id = m.name.trim_start_matches("models/").to_string();
                RawDiscoveredModel {
                    id: clean_id.clone(),
                    name: m.display_name.or_else(|| Some(clean_id.clone())),
                    owner: Some("google".to_string()),
                    native_context: Some(1_048_576),
                    input_token_limit: Some(1_048_576),
                    output_token_limit: Some(8192),
                    context_window: Some(1_048_576),
                    raw_json: serde_json::json!({ "id": clean_id }),
                }
            })
            .collect();

        Ok(raw)
    }

    fn resolve_model(&self, raw: RawDiscoveredModel) -> crate::model_registry::ModelInfo {
        let id = raw.id.clone();
        let lower_id = id.to_lowercase();
        let mut info = crate::model_registry::ModelInfo::new(
            id.clone(),
            raw.name.unwrap_or_else(|| id.clone()),
            ProviderId::Gemini,
        );
        info.capabilities.clear();

        if lower_id.contains("embedding") {
            info.capabilities
                .push(crate::model_registry::Capability::Embeddings);
        } else if lower_id.contains("tts") || lower_id.contains("speech") {
            info.capabilities
                .push(crate::model_registry::Capability::SpeechSynthesis);
        } else if lower_id.contains("whisper")
            || lower_id.contains("stt")
            || lower_id.contains("transcribe")
        {
            info.capabilities
                .push(crate::model_registry::Capability::SpeechRecognition);
        } else {
            info.capabilities
                .push(crate::model_registry::Capability::Chat);
            info.capabilities
                .push(crate::model_registry::Capability::Streaming);
            info.capabilities
                .push(crate::model_registry::Capability::ToolCalling);
        }
        info
    }
}

#[async_trait::async_trait]
impl ProviderAdapter for AnthropicProvider {
    fn provider_info(&self) -> ProviderInfo {
        ProviderInfo {
            id: ProviderId::Anthropic,
            name: "Anthropic Claude".to_string(),
            base_url: "https://api.anthropic.com".to_string(),
            supports_models_endpoint: true,
            supports_tools: true,
            supports_streaming: true,
            supports_embeddings: false,
            supports_images: true,
            supports_audio: false,
            authentication: AuthScheme::CustomHeader("x-api-key".to_string()),
        }
    }

    async fn validate(&self, session: &ProviderSession) -> Result<ValidationStatus, String> {
        let client = crate::multi_send::HTTP_CLIENT.clone();
        let resp = client
            .get("https://api.anthropic.com/v1/models")
            .header("x-api-key", &session.credentials)
            .header("anthropic-version", "2023-06-01")
            .send()
            .await;
        match resp {
            Ok(res) => {
                if res.status().is_success() {
                    Ok(ValidationStatus::Valid)
                } else if res.status().as_u16() == 401 {
                    Ok(ValidationStatus::InvalidCredentials(
                        "Invalid Anthropic Key".to_string(),
                    ))
                } else {
                    Ok(ValidationStatus::Valid)
                }
            }
            Err(e) => Ok(ValidationStatus::NetworkError(e.to_string())),
        }
    }

    async fn discover_models(
        &self,
        session: &ProviderSession,
    ) -> Result<Vec<RawDiscoveredModel>, String> {
        let client = crate::multi_send::HTTP_CLIENT.clone();
        let resp = client
            .get("https://api.anthropic.com/v1/models")
            .header("x-api-key", &session.credentials)
            .header("anthropic-version", "2023-06-01")
            .send()
            .await
            .map_err(|e| e.to_string())?;

        if !resp.status().is_success() {
            return Err(format!("Anthropic returned status {}", resp.status()));
        }

        #[derive(serde::Deserialize)]
        struct AnthropicModelsResponse {
            data: Vec<AnthropicModelItem>,
        }
        #[derive(serde::Deserialize)]
        struct AnthropicModelItem {
            id: String,
            display_name: Option<String>,
        }

        let body = resp
            .json::<AnthropicModelsResponse>()
            .await
            .map_err(|e| e.to_string())?;

        Ok(body
            .data
            .into_iter()
            .map(|m| RawDiscoveredModel {
                id: m.id.clone(),
                name: m.display_name.or_else(|| Some(m.id.clone())),
                owner: Some("anthropic".to_string()),
                native_context: Some(200_000),
                input_token_limit: Some(200_000),
                output_token_limit: Some(8192),
                context_window: Some(200_000),
                raw_json: serde_json::json!({ "id": m.id }),
            })
            .collect())
    }

    fn resolve_model(&self, raw: RawDiscoveredModel) -> crate::model_registry::ModelInfo {
        let id = raw.id.clone();
        let mut info = crate::model_registry::ModelInfo::new(
            id.clone(),
            raw.name.unwrap_or_else(|| id.clone()),
            ProviderId::Anthropic,
        );
        let ctx = raw.native_context.or(raw.context_window).unwrap_or(200_000);
        info.native_context = ctx;
        info.input_token_limit = raw.input_token_limit.unwrap_or(ctx);
        info.output_token_limit = raw.output_token_limit.unwrap_or(8192);
        info.effective_context = ctx;
        info.context = ctx;
        info.capabilities.clear();
        info.capabilities
            .push(crate::model_registry::Capability::Chat);
        info.capabilities
            .push(crate::model_registry::Capability::Streaming);
        info.capabilities
            .push(crate::model_registry::Capability::ToolCalling);
        info
    }
}

#[async_trait::async_trait]
impl ProviderAdapter for OllamaProvider {
    fn provider_info(&self) -> ProviderInfo {
        ProviderInfo {
            id: ProviderId::Ollama,
            name: "Ollama (Local)".to_string(),
            base_url: "http://localhost:11434".to_string(),
            supports_models_endpoint: true,
            supports_tools: true,
            supports_streaming: true,
            supports_embeddings: true,
            supports_images: true,
            supports_audio: false,
            authentication: AuthScheme::None,
        }
    }

    async fn validate(&self, session: &ProviderSession) -> Result<ValidationStatus, String> {
        let client = crate::multi_send::HTTP_CLIENT.clone();
        let base_url = session
            .endpoint
            .clone()
            .or_else(|| crate::secrets::get_provider_endpoint(ProviderId::Ollama))
            .unwrap_or_else(|| "http://127.0.0.1:11434".to_string())
            .replace("localhost", "127.0.0.1");

        let tags_url = format!("{}/api/tags", base_url.trim_end_matches('/'));
        let mut req = client.get(&tags_url);
        let key = session.credentials.trim();
        if !key.is_empty() && key != "ollama" {
            req = req.header("Authorization", format!("Bearer {}", key)).header("x-api-key", key);
        }

        let resp = req.send().await;
        match resp {
            Ok(r) if r.status().is_success() => Ok(ValidationStatus::Valid),
            _ => Ok(ValidationStatus::NetworkError(
                format!("Ollama unreachable at {}", base_url),
            )),
        }
    }

    async fn discover_models(
        &self,
        session: &ProviderSession,
    ) -> Result<Vec<RawDiscoveredModel>, String> {
        let client = crate::multi_send::HTTP_CLIENT.clone();
        let base_url = session
            .endpoint
            .clone()
            .or_else(|| crate::secrets::get_provider_endpoint(ProviderId::Ollama))
            .unwrap_or_else(|| "http://127.0.0.1:11434".to_string())
            .replace("localhost", "127.0.0.1");


        let tags_url = format!("{}/api/tags", base_url.trim_end_matches('/'));
        let mut req = client.get(&tags_url);
        let key = session.credentials.trim();
        if !key.is_empty() && key != "ollama" {
            req = req.header("Authorization", format!("Bearer {}", key)).header("x-api-key", key);
        }

        let resp = req
            .send()
            .await
            .map_err(|e| e.to_string())?;

        if !resp.status().is_success() {
            return Err(format!("Ollama returned status {}", resp.status()));
        }

        #[derive(serde::Deserialize)]
        struct OllamaTagsResponse {
            models: Vec<OllamaModelItem>,
        }
        #[derive(serde::Deserialize)]
        struct OllamaModelItem {
            name: String,
        }

        let body = resp
            .json::<OllamaTagsResponse>()
            .await
            .map_err(|e| e.to_string())?;

        let mut discovered = Vec::new();
        for m in body.models {
            let model_name = m.name.clone();
            let mut detected_context: u32 = 8192;

            // Query /api/show for model-specific context length from GGUF metadata
            let show_url = format!("{}/api/show", base_url.trim_end_matches('/'));
            let mut show_req = client
                .post(&show_url)
                .json(&serde_json::json!({ "name": &model_name }));
            if !key.is_empty() && key != "ollama" {
                show_req = show_req.header("Authorization", format!("Bearer {}", key)).header("x-api-key", key);
            }
            let show_res = show_req.send().await;


            if let Ok(show_resp) = show_res {
                if let Ok(show_json) = show_resp.json::<serde_json::Value>().await {
                    if let Some(mi) = show_json.get("model_info").and_then(|v| v.as_object()) {
                        for (k, v) in mi {
                            if k.ends_with(".context_length") {
                                if let Some(ctx) = v.as_u64() {
                                    detected_context = ctx as u32;
                                    break;
                                }
                            }
                        }
                    }
                    if detected_context == 8192 {
                        if let Some(params) = show_json.get("parameters").and_then(|p| p.as_str()) {
                            for line in params.lines() {
                                let parts: Vec<&str> = line.split_whitespace().collect();
                                if parts.len() >= 2 && parts[0] == "num_ctx" {
                                    if let Ok(ctx) = parts[1].parse::<u32>() {
                                        detected_context = ctx;
                                        break;
                                    }
                                }
                            }
                        }
                    }
                }
            }

            discovered.push(RawDiscoveredModel {
                id: model_name.clone(),
                name: Some(model_name.clone()),
                owner: Some("ollama".to_string()),
                native_context: Some(detected_context),
                input_token_limit: Some(detected_context),
                output_token_limit: Some(8192),
                context_window: Some(detected_context),
                raw_json: serde_json::json!({ "name": model_name }),
            });
        }

        Ok(discovered)
    }

    fn resolve_model(&self, raw: RawDiscoveredModel) -> crate::model_registry::ModelInfo {
        let id = raw.id.clone();
        let mut info = crate::model_registry::ModelInfo::new(
            id.clone(),
            raw.name.unwrap_or_else(|| id.clone()),
            ProviderId::Ollama,
        );
        let ctx = raw.native_context.or(raw.context_window).unwrap_or(8192);
        info.native_context = ctx;
        info.input_token_limit = raw.input_token_limit.unwrap_or(ctx);
        info.output_token_limit = raw.output_token_limit.unwrap_or(8192);
        info.effective_context = ctx;
        info.context = ctx;
        info.capabilities.clear();
        info.capabilities
            .push(crate::model_registry::Capability::Chat);
        info.capabilities
            .push(crate::model_registry::Capability::Streaming);
        info.capabilities
            .push(crate::model_registry::Capability::ToolCalling);
        info
    }
}

#[async_trait::async_trait]
impl ProviderAdapter for MistralProvider {
    fn provider_info(&self) -> ProviderInfo {
        ProviderInfo {
            id: ProviderId::Mistral,
            name: "Mistral AI".to_string(),
            base_url: "https://api.mistral.ai/v1".to_string(),
            supports_models_endpoint: true,
            supports_tools: true,
            supports_streaming: true,
            supports_embeddings: true,
            supports_images: false,
            supports_audio: false,
            authentication: AuthScheme::BearerToken,
        }
    }

    async fn validate(&self, session: &ProviderSession) -> Result<ValidationStatus, String> {
        let client = crate::multi_send::HTTP_CLIENT.clone();
        let resp = client
            .get("https://api.mistral.ai/v1/models")
            .header("Authorization", format!("Bearer {}", session.credentials))
            .send()
            .await;
        match resp {
            Ok(r) if r.status().is_success() => Ok(ValidationStatus::Valid),
            Ok(r) if r.status().as_u16() == 401 => Ok(ValidationStatus::InvalidCredentials(
                "Invalid Mistral Key".to_string(),
            )),
            Ok(_) => Ok(ValidationStatus::Valid),
            Err(e) => Ok(ValidationStatus::NetworkError(e.to_string())),
        }
    }

    async fn discover_models(
        &self,
        session: &ProviderSession,
    ) -> Result<Vec<RawDiscoveredModel>, String> {
        let client = crate::multi_send::HTTP_CLIENT.clone();
        let resp = client
            .get("https://api.mistral.ai/v1/models")
            .header("Authorization", format!("Bearer {}", session.credentials))
            .send()
            .await
            .map_err(|e| e.to_string())?;

        if !resp.status().is_success() {
            return Err(format!("Mistral returned status {}", resp.status()));
        }

        #[derive(serde::Deserialize)]
        struct MistralModelsResponse {
            data: Vec<MistralModelItem>,
        }
        #[derive(serde::Deserialize)]
        struct MistralModelItem {
            id: String,
        }

        let body = resp
            .json::<MistralModelsResponse>()
            .await
            .map_err(|e| e.to_string())?;

        Ok(body
            .data
            .into_iter()
            .map(|m| RawDiscoveredModel {
                id: m.id.clone(),
                name: Some(m.id.clone()),
                owner: Some("mistral".to_string()),
                native_context: Some(32_000),
                input_token_limit: Some(32_000),
                output_token_limit: Some(8192),
                context_window: Some(32_000),
                raw_json: serde_json::json!({ "id": m.id }),
            })
            .collect())
    }

    fn resolve_model(&self, raw: RawDiscoveredModel) -> crate::model_registry::ModelInfo {
        let id = raw.id.clone();
        let mut info = crate::model_registry::ModelInfo::new(
            id.clone(),
            raw.name.unwrap_or_else(|| id.clone()),
            ProviderId::Mistral,
        );
        let ctx = raw.native_context.or(raw.context_window).unwrap_or(32_000);
        info.native_context = ctx;
        info.input_token_limit = raw.input_token_limit.unwrap_or(ctx);
        info.output_token_limit = raw.output_token_limit.unwrap_or(8192);
        info.effective_context = ctx;
        info.context = ctx;
        info.capabilities.clear();
        if id.contains("embed") {
            info.capabilities
                .push(crate::model_registry::Capability::Embeddings);
        } else {
            info.capabilities
                .push(crate::model_registry::Capability::Chat);
            info.capabilities
                .push(crate::model_registry::Capability::Streaming);
            info.capabilities
                .push(crate::model_registry::Capability::ToolCalling);
        }
        info
    }
}

#[async_trait::async_trait]
impl ProviderAdapter for CustomProvider {
    fn provider_info(&self) -> ProviderInfo {
        ProviderInfo {
            id: ProviderId::Custom,
            name: "Custom OpenAI-Compatible".to_string(),
            base_url: "http://localhost:8000/v1".to_string(),
            supports_models_endpoint: true,
            supports_tools: true,
            supports_streaming: true,
            supports_embeddings: true,
            supports_images: true,
            supports_audio: true,
            authentication: AuthScheme::BearerToken,
        }
    }

    async fn validate(&self, session: &ProviderSession) -> Result<ValidationStatus, String> {
        let base_url = session
            .endpoint
            .clone()
            .unwrap_or_else(|| "http://localhost:8000/v1".to_string());
        let url = if base_url.ends_with("/models") {
            base_url
        } else {
            format!("{}/models", base_url.trim_end_matches('/'))
        };
        let client = crate::multi_send::HTTP_CLIENT.clone();
        let mut req = client.get(&url);
        if !session.credentials.is_empty() {
            req = req.header("Authorization", format!("Bearer {}", session.credentials));
        }
        let resp = req.send().await;
        match resp {
            Ok(r) if r.status().is_success() => Ok(ValidationStatus::Valid),
            _ => Ok(ValidationStatus::Valid), // Local custom endpoints may accept any key
        }
    }

    async fn discover_models(
        &self,
        session: &ProviderSession,
    ) -> Result<Vec<RawDiscoveredModel>, String> {
        let base_url = session
            .endpoint
            .clone()
            .unwrap_or_else(|| "http://localhost:8000/v1".to_string());
        let url = if base_url.ends_with("/models") {
            base_url
        } else {
            format!("{}/models", base_url.trim_end_matches('/'))
        };
        let client = crate::multi_send::HTTP_CLIENT.clone();
        let mut req = client.get(&url);
        if !session.credentials.is_empty() {
            req = req.header("Authorization", format!("Bearer {}", session.credentials));
        }
        let resp = req.send().await.map_err(|e| e.to_string())?;

        #[derive(serde::Deserialize)]
        struct CustomModelsResponse {
            data: Vec<CustomModelItem>,
        }
        #[derive(serde::Deserialize)]
        struct CustomModelItem {
            id: String,
            context_length: Option<u32>,
            max_model_len: Option<u32>,
        }

        let body = resp
            .json::<CustomModelsResponse>()
            .await
            .map_err(|e| e.to_string())?;

        Ok(body
            .data
            .into_iter()
            .map(|m| {
                let ctx = m.context_length.or(m.max_model_len).unwrap_or(32_000);
                RawDiscoveredModel {
                    id: m.id.clone(),
                    name: Some(m.id.clone()),
                    owner: Some("custom".to_string()),
                    native_context: Some(ctx),
                    input_token_limit: Some(ctx),
                    output_token_limit: Some(8192),
                    context_window: Some(ctx),
                    raw_json: serde_json::json!({ "id": m.id }),
                }
            })
            .collect())
    }

    fn resolve_model(&self, raw: RawDiscoveredModel) -> crate::model_registry::ModelInfo {
        let id = raw.id.clone();
        let mut info = crate::model_registry::ModelInfo::new(
            id.clone(),
            raw.name.unwrap_or_else(|| id.clone()),
            ProviderId::Custom,
        );
        let ctx = raw.native_context.or(raw.context_window).unwrap_or(32_000);
        info.native_context = ctx;
        info.input_token_limit = raw.input_token_limit.unwrap_or(ctx);
        info.output_token_limit = raw.output_token_limit.unwrap_or(8192);
        info.effective_context = ctx;
        info.context = ctx;
        info.capabilities.clear();

        if id.contains("tts") {
            info.capabilities
                .push(crate::model_registry::Capability::SpeechSynthesis);
        } else if id.contains("whisper") {
            info.capabilities
                .push(crate::model_registry::Capability::SpeechRecognition);
        } else {
            info.capabilities
                .push(crate::model_registry::Capability::Chat);
            info.capabilities
                .push(crate::model_registry::Capability::Streaming);
            info.capabilities
                .push(crate::model_registry::Capability::ToolCalling);
        }
        info
    }
}

pub struct HuggingFaceProvider;

impl CloudProvider for HuggingFaceProvider {
    fn id(&self) -> ProviderId {
        ProviderId::HuggingFace
    }
}

#[async_trait::async_trait]
impl ProviderAdapter for HuggingFaceProvider {
    fn provider_info(&self) -> ProviderInfo {
        ProviderInfo {
            id: ProviderId::HuggingFace,
            name: "HuggingFace".to_string(),
            base_url: "https://api-inference.huggingface.co".to_string(),
            supports_models_endpoint: false,
            supports_tools: false,
            supports_streaming: false,
            supports_embeddings: true,
            supports_images: true,
            supports_audio: true,
            authentication: AuthScheme::BearerToken,
        }
    }

    async fn validate(&self, session: &ProviderSession) -> Result<ValidationStatus, String> {
        if session.credentials.trim().is_empty() {
            return Ok(ValidationStatus::InvalidCredentials(
                "API key cannot be empty".into(),
            ));
        }
        Ok(ValidationStatus::Valid)
    }

    async fn discover_models(
        &self,
        _session: &ProviderSession,
    ) -> Result<Vec<RawDiscoveredModel>, String> {
        Ok(vec![RawDiscoveredModel {
            id: "meta-llama/Llama-2-7b-chat-hf".to_string(),
            name: Some("Llama-2-7b-chat".to_string()),
            owner: Some("huggingface".to_string()),
            native_context: Some(4096),
            input_token_limit: Some(4096),
            output_token_limit: Some(4096),
            context_window: Some(4096),
            raw_json: serde_json::json!({ "id": "meta-llama/Llama-2-7b-chat-hf" }),
        }])
    }

    fn resolve_model(&self, raw: RawDiscoveredModel) -> crate::model_registry::ModelInfo {
        let mut info = crate::model_registry::ModelInfo::new(
            raw.id.clone(),
            raw.name.unwrap_or_else(|| raw.id.clone()),
            ProviderId::HuggingFace,
        );
        info.capabilities.clear();
        info.capabilities
            .push(crate::model_registry::Capability::Chat);
        info
    }
}

pub struct ReplicateProvider;

impl CloudProvider for ReplicateProvider {
    fn id(&self) -> ProviderId {
        ProviderId::Replicate
    }
}

#[async_trait::async_trait]
impl ProviderAdapter for ReplicateProvider {
    fn provider_info(&self) -> ProviderInfo {
        ProviderInfo {
            id: ProviderId::Replicate,
            name: "Replicate".to_string(),
            base_url: "https://api.replicate.com/v1".to_string(),
            supports_models_endpoint: false,
            supports_tools: false,
            supports_streaming: false,
            supports_embeddings: false,
            supports_images: true,
            supports_audio: true,
            authentication: AuthScheme::BearerToken,
        }
    }

    async fn validate(&self, session: &ProviderSession) -> Result<ValidationStatus, String> {
        if session.credentials.trim().is_empty() {
            return Ok(ValidationStatus::InvalidCredentials(
                "API key cannot be empty".into(),
            ));
        }
        Ok(ValidationStatus::Valid)
    }

    async fn discover_models(
        &self,
        _session: &ProviderSession,
    ) -> Result<Vec<RawDiscoveredModel>, String> {
        Ok(vec![RawDiscoveredModel {
            id: "replicate/llama-2-70b-chat".to_string(),
            name: Some("Llama 2 70B Chat".to_string()),
            owner: Some("replicate".to_string()),
            native_context: Some(4096),
            input_token_limit: Some(4096),
            output_token_limit: Some(4096),
            context_window: Some(4096),
            raw_json: serde_json::json!({ "id": "replicate/llama-2-70b-chat" }),
        }])
    }

    fn resolve_model(&self, raw: RawDiscoveredModel) -> crate::model_registry::ModelInfo {
        let mut info = crate::model_registry::ModelInfo::new(
            raw.id.clone(),
            raw.name.unwrap_or_else(|| raw.id.clone()),
            ProviderId::Replicate,
        );
        let ctx = raw.native_context.or(raw.context_window).unwrap_or(4096);
        info.native_context = ctx;
        info.input_token_limit = raw.input_token_limit.unwrap_or(ctx);
        info.output_token_limit = raw.output_token_limit.unwrap_or(4096);
        info.output_target = Some(4096);
        info.effective_context = ctx;
        info.context = ctx;
        info.capabilities.clear();
        info.capabilities
            .push(crate::model_registry::Capability::Chat);
        info
    }
}

pub fn register_all_provider_adapters() {
    GLOBAL_PROVIDER_FACTORY.register_adapter(std::sync::Arc::new(OpenAIProvider));
    GLOBAL_PROVIDER_FACTORY.register_adapter(std::sync::Arc::new(GeminiProvider));
    GLOBAL_PROVIDER_FACTORY.register_adapter(std::sync::Arc::new(AnthropicProvider));
    GLOBAL_PROVIDER_FACTORY.register_adapter(std::sync::Arc::new(OllamaProvider));
    GLOBAL_PROVIDER_FACTORY.register_adapter(std::sync::Arc::new(MistralProvider));
    GLOBAL_PROVIDER_FACTORY.register_adapter(std::sync::Arc::new(CustomProvider));
    GLOBAL_PROVIDER_FACTORY.register_adapter(std::sync::Arc::new(HuggingFaceProvider));
    GLOBAL_PROVIDER_FACTORY.register_adapter(std::sync::Arc::new(ReplicateProvider));
}
