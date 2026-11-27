// src-tauri/src/stt_engine.rs
// Dynamic Pluggable Speech-To-Text (STT) Abstraction Layer
// Any engine (local model, cloud API, OS-native, ONNX, etc.) can be registered
// at runtime and hot-swapped without recompilation.
// Production-grade async pipeline: metadata, VAD, GPU, format negotiation, registry.

use async_trait::async_trait;
use hound::{WavSpec, WavWriter};
use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct STTCapabilities {
    pub streaming: bool,
    pub partial_results: bool,
    pub multilingual: bool,
    pub requires_gpu: bool,
    pub supports_vad: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum AudioSampleRate {
    Hz16000 = 16000,
    Hz48000 = 48000,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum AudioChannels {
    Mono = 1,
    Stereo = 2,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioFormat {
    pub sample_rate: AudioSampleRate,
    pub channels: AudioChannels,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum EngineHealth {
    Ready,
    Loading,
    Degraded,
    Failed,
}

/// What kind of STT backend this engine represents.
/// This lets a future settings UI group engines logically.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum EngineKind {
    /// Runs entirely on-device with a local model file (Whisper.cpp, ONNX, etc.)
    Local,
    /// Calls a cloud/remote API (Google STT, Deepgram, AssemblyAI, etc.)
    CloudAPI,
    /// Uses the host OS speech recognition (Windows SAPI, macOS Dictation, etc.)
    System,
}

/// Metadata about a registered STT engine, returned when listing engines.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct STTEngineInfo {
    pub name: String,
    pub kind: EngineKind,
    pub display_name: String,
    pub description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", content = "payload")]
pub enum STTEvent {
    #[serde(rename = "partial")]
    Partial(String),
    #[serde(rename = "final")]
    Final {
        text: String,
        language: Option<String>,
        language_probability: Option<f32>,
    },
}

#[async_trait]
pub trait STTEngine: Send + Sync {
    /// Return the name of the STT engine (e.g. "Whisper", "Placeholder").
    fn name(&self) -> &str;

    /// Return current health status of the engine.
    fn health(&self) -> EngineHealth;

    /// Return capabilities supported by this STT engine.
    fn capabilities(&self) -> STTCapabilities;

    /// Negotiate the preferred audio format for this engine.
    fn preferred_audio_format(&self) -> AudioFormat;

    /// Start a new streaming/transcription session.
    async fn start_session(&mut self) -> anyhow::Result<()>;

    /// Feed audio samples to the STT engine.
    /// The samples are floats formatted according to preferred_audio_format.
    /// Returns any new transcription event (partial or final) parsed in this frame.
    async fn process_audio(&mut self, samples: &[f32]) -> anyhow::Result<Option<STTEvent>>;

    /// Flush any remaining audio in buffers and finalize speech-to-text.
    async fn flush(&mut self) -> anyhow::Result<Option<STTEvent>>;

    /// End the current streaming/transcription session.
    async fn end_session(&mut self) -> anyhow::Result<()>;

    /// Reset any internal state, buffers, and tracking metrics.
    async fn reset(&mut self) -> anyhow::Result<()>;
}

// ==========================================
// 1. Placeholder STT Engine Implementation
// ==========================================

pub struct PlaceholderEngine {
    audio_count: usize,
    health: EngineHealth,
}

impl PlaceholderEngine {
    pub fn new() -> Self {
        Self {
            audio_count: 0,
            health: EngineHealth::Ready,
        }
    }
}

#[async_trait]
impl STTEngine for PlaceholderEngine {
    fn name(&self) -> &str {
        "Placeholder"
    }

    fn health(&self) -> EngineHealth {
        self.health
    }

    fn capabilities(&self) -> STTCapabilities {
        STTCapabilities {
            streaming: true,
            partial_results: false,
            multilingual: true,
            requires_gpu: false,
            supports_vad: false,
        }
    }

    fn preferred_audio_format(&self) -> AudioFormat {
        AudioFormat {
            sample_rate: AudioSampleRate::Hz16000,
            channels: AudioChannels::Mono,
        }
    }

    async fn start_session(&mut self) -> anyhow::Result<()> {
        self.audio_count = 0;
        tracing::info!("[STT_PLACEHOLDER] Starting new STT session");
        Ok(())
    }

    async fn process_audio(&mut self, samples: &[f32]) -> anyhow::Result<Option<STTEvent>> {
        self.audio_count += samples.len();
        Ok(None)
    }

    async fn flush(&mut self) -> anyhow::Result<Option<STTEvent>> {
        if self.audio_count > 0 {
            tracing::info!(
                "[STT_PLACEHOLDER] Flushing accumulated audio: {} samples",
                self.audio_count
            );
            self.audio_count = 0;
        }
        Ok(None)
    }

    async fn end_session(&mut self) -> anyhow::Result<()> {
        self.audio_count = 0;
        tracing::info!("[STT_PLACEHOLDER] Session closed.");
        Ok(())
    }

    async fn reset(&mut self) -> anyhow::Result<()> {
        self.audio_count = 0;
        Ok(())
    }
}

// ==========================================
// 2. Engine Factory Registry (fully dynamic)
// ==========================================

pub type STTEngineFactory = Box<dyn Fn() -> anyhow::Result<Box<dyn STTEngine>> + Send + Sync>;

struct RegistryEntry {
    factory: STTEngineFactory,
    info: STTEngineInfo,
}

pub struct STTEngineRegistry {
    entries: Mutex<HashMap<String, RegistryEntry>>,
}

impl STTEngineRegistry {
    pub fn new() -> Self {
        let registry = Self {
            entries: Mutex::new(HashMap::new()),
        };

        // Register default placeholder engine factory
        registry.register_with_info(
            "placeholder",
            STTEngineInfo {
                name: "placeholder".into(),
                kind: EngineKind::Local,
                display_name: "No STT (Silent)".into(),
                description: "Placeholder engine that accepts audio but produces no transcription. Used as fallback.".into(),
            },
            Box::new(|| Ok(Box::new(PlaceholderEngine::new()) as Box<dyn STTEngine>)),
        );

        registry
    }

    /// Register an engine with full metadata. This is the preferred method.
    pub fn register_with_info(&self, name: &str, info: STTEngineInfo, factory: STTEngineFactory) {
        if let Ok(mut lock) = self.entries.lock() {
            lock.insert(name.to_lowercase(), RegistryEntry { factory, info });
        }
    }

    /// Shortcut: register with minimal metadata (backwards compat).
    pub fn register(&self, name: &str, factory: STTEngineFactory) {
        self.register_with_info(
            name,
            STTEngineInfo {
                name: name.to_lowercase(),
                kind: EngineKind::Local,
                display_name: name.to_string(),
                description: String::new(),
            },
            factory,
        );
    }

    /// Instantiate an engine by registry key.
    pub fn create_engine(&self, name: &str) -> anyhow::Result<Box<dyn STTEngine>> {
        // If it's a dynamic cloud STT model (format: provider/model)
        let trimmed_name = name.trim();
        if trimmed_name.contains('/') {
            let parts: Vec<&str> = trimmed_name.splitn(2, '/').collect();
            if parts.len() == 2 {
                let provider_str = parts[0];
                let model_id = parts[1].to_string();
                if let Some(provider) = crate::providers::ProviderId::from_str(provider_str) {
                    return Ok(
                        Box::new(CloudWhisperEngine::new_with_model(model_id, provider))
                            as Box<dyn STTEngine>,
                    );
                }
            }
        }

        let name_lower = trimmed_name.to_lowercase();
        let lock = self
            .entries
            .lock()
            .map_err(|_| anyhow::anyhow!("STT Registry lock failed"))?;
        let entry = lock
            .get(&name_lower)
            .ok_or_else(|| anyhow::anyhow!("STT Engine '{}' is not registered", name))?;

        (entry.factory)()
    }

    /// List all registered engine keys.
    pub fn list_engines(&self) -> Vec<String> {
        if let Ok(lock) = self.entries.lock() {
            lock.keys().cloned().collect()
        } else {
            Vec::new()
        }
    }

    /// List all registered engines with full metadata (for UI display).
    pub fn list_engines_info(&self) -> Vec<STTEngineInfo> {
        if let Ok(lock) = self.entries.lock() {
            lock.values()
                .filter(|e| e.info.name != "placeholder")
                .map(|e| e.info.clone())
                .collect()
        } else {
            Vec::new()
        }
    }

    /// Check if a specific engine is registered.
    pub fn has_engine(&self, name: &str) -> bool {
        if name.contains('/') {
            let parts: Vec<&str> = name.split('/').collect();
            if parts.len() == 2 {
                let provider_str = parts[0];
                if crate::providers::ProviderId::from_str(provider_str).is_some() {
                    return true;
                }
            }
        }
        if let Ok(lock) = self.entries.lock() {
            lock.contains_key(&name.to_lowercase())
        } else {
            false
        }
    }
}

// ==========================================
// 2b. Global Active Engine Preference
// ==========================================

/// The currently selected STT engine name. Defaults to Windows Voice Services.
/// Changed at runtime by the user via Tauri commands or settings UI.
/// smart_live.rs reads this to know which engine to spawn.
pub static ACTIVE_ENGINE_NAME: Lazy<Mutex<String>> =
    Lazy::new(|| Mutex::new("adaptive-hybrid".to_string()));

/// Synchronize the active engine from AppConfig on startup or reload.
pub fn sync_from_config(config: &crate::config::Config) {
    let mode = config.settings.voice_mode.trim().to_lowercase();
    if mode == "offline" {
        let _ = set_active_engine_name("windows-wvs");
        return;
    } else if mode == "online" {
        let _ = set_active_engine_name("whisper-api");
        return;
    } else if mode == "hybrid" {
        let _ = set_active_engine_name("adaptive-hybrid");
        return;
    }

    let configured = config.settings.stt_engine.trim();
    if !configured.is_empty() {
        let _ = set_active_engine_name(configured);
    }
}

/// Get the name of the currently active engine.
pub fn get_active_engine_name() -> String {
    if let Ok(guard) = ACTIVE_ENGINE_NAME.lock() {
        if *guard != "adaptive-hybrid" && *guard != "windows-wvs" {
            return guard.clone();
        }
        // Check persisted config
        if let Ok(cfg) = crate::config::load_config() {
            let mode = cfg.settings.voice_mode.trim().to_lowercase();
            if mode == "offline" {
                return "windows-wvs".to_string();
            } else if mode == "online" {
                return "whisper-api".to_string();
            } else if mode == "hybrid" {
                return "adaptive-hybrid".to_string();
            }

            let configured = cfg.settings.stt_engine.trim();
            if !configured.is_empty() && configured != "windows-wvs" && configured != "adaptive-hybrid" {
                return normalize_engine_name(configured);
            }
        }
        guard.clone()
    } else {
        "adaptive-hybrid".to_string()
    }
}

fn normalize_engine_name(name: &str) -> String {
    let trimmed = name.trim();
    if let Some((provider, model)) = trimmed.split_once('/') {
        if let Some(provider_id) = crate::providers::ProviderId::from_str(provider) {
            return format!("{}/{}", provider_id.as_str(), model);
        }
    }

    match trimmed.to_lowercase().as_str() {
        "hybrid" | "adaptive" | "adaptive-hybrid" | "auto" => "adaptive-hybrid".to_string(),
        "browser" | "native" | "placeholder" | "" | "windows" | "windows-wvs" | "offline" => "windows-wvs".to_string(),
        "whisper-cloud" | "whisper_cloud" | "cloud" | "online" => "whisper-api".to_string(),
        "whisper-local" | "whisper_local" | "whisper" | "whisper-tiny" | "whisper-base" => "whisper-local".to_string(),
        other => other.to_string(),
    }
}

/// Set the active engine name. Returns an error if the engine isn't registered.
pub fn set_active_engine_name(name: &str) -> anyhow::Result<()> {
    let normalized = normalize_engine_name(name);
    if !STT_REGISTRY.has_engine(&normalized) {
        anyhow::bail!(
            "Cannot set active engine to '{}': not registered in STT_REGISTRY",
            name
        );
    }
    if let Ok(mut lock) = ACTIVE_ENGINE_NAME.lock() {
        *lock = normalized.clone();
        tracing::info!("[STT] Active engine switched to: {}", normalized);
        Ok(())
    } else {
        anyhow::bail!("Failed to lock ACTIVE_ENGINE_NAME")
    }
}

/// Create an engine instance from the currently active selection,
/// with automatic fallback to placeholder if it fails.
pub fn create_active_engine() -> Box<dyn STTEngine> {
    let name = get_active_engine_name();
    match STT_REGISTRY.create_engine(&name) {
        Ok(engine) => {
            tracing::info!("[STT] Created engine: {}", engine.name());
            engine
        }
        Err(e) => {
            tracing::warn!(
                "[STT] Failed to create '{}': {} — falling back to placeholder",
                name,
                e
            );
            STT_REGISTRY
                .create_engine("placeholder")
                .expect("PlaceholderEngine must always be available")
        }
    }
}

/// Create an STT engine suitable for backend transcription of static audio/video files
pub fn create_backend_engine() -> Box<dyn STTEngine> {
    let name = get_active_engine_name();
    match STT_REGISTRY.create_engine(&name) {
        Ok(engine) => {
            tracing::info!("[STT] Created backend engine: {}", engine.name());
            engine
        }
        Err(_) => {
            create_active_engine()
        }
    }
}

// ==========================================
// Windows Native Offline Speech Engine
// ==========================================

fn find_windows_stt_binary() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            candidates.push(parent.join("binaries").join("windows_stt.exe"));
            candidates.push(parent.join("windows_stt.exe"));
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("src-tauri").join("binaries").join("windows_stt.exe"));
        candidates.push(cwd.join("binaries").join("windows_stt.exe"));
        candidates.push(cwd.join("windows_stt.exe"));
    }
    for c in candidates {
        if c.is_file() {
            return Some(c);
        }
    }
    None
}

fn encode_wav_in_memory(samples: &[f32], sample_rate: u32) -> anyhow::Result<Vec<u8>> {
    let spec = WavSpec {
        channels: 1,
        sample_rate,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };

    if samples.is_empty() {
        return Ok(Vec::new());
    }

    // 1. High-pass DC offset removal filter (~60Hz cutoff at 16kHz)
    // Eliminates laptop microphone DC bias, USB ground hum, and fan rumble.
    let r = 0.985_f32;
    let mut prev_x = 0.0_f32;
    let mut prev_y = 0.0_f32;
    let mut filtered = Vec::with_capacity(samples.len());

    for &x in samples {
        let y = x - prev_x + r * prev_y;
        prev_x = x;
        prev_y = y;
        filtered.push(y);
    }

    // 2. Whole-utterance peak normalization (brings soft/distant voices to optimal 0.85 peak)
    // Avoids chunk-by-chunk fluttering and preserves natural speech dynamics cleanly.
    let peak = filtered.iter().fold(0.0_f32, |max, &s| max.max(s.abs()));
    let gain = if peak > 0.001 {
        (0.85 / peak).clamp(1.0, 15.0)
    } else {
        1.0
    };

    let mut cursor = Cursor::new(Vec::new());
    {
        let mut writer = WavWriter::new(&mut cursor, spec)?;
        for sample in filtered {
            let boosted = (sample * gain).clamp(-1.0, 1.0);
            let sample_i16 = (boosted * 32767.0) as i16;
            writer.write_sample(sample_i16)?;
        }
        writer.finalize()?;
    }

    Ok(cursor.into_inner())
}

pub struct WindowsNativeSpeechEngine {
    buffer: Vec<f32>,
    health: EngineHealth,
    is_speaking: bool,
    silence_samples: usize,
    speech_samples: usize,
}

impl WindowsNativeSpeechEngine {
    pub fn new() -> Self {
        Self {
            buffer: Vec::new(),
            health: EngineHealth::Ready,
            is_speaking: false,
            silence_samples: 0,
            speech_samples: 0,
        }
    }

    pub fn transcribe_buffer_data(buffer: &[f32], speech_samples: usize) -> anyhow::Result<Option<STTEvent>> {
        if buffer.is_empty() || speech_samples < 800 {
            return Ok(None);
        }

        let temp_file = std::env::temp_dir().join(format!("megnix_stt_{}.wav", uuid::Uuid::new_v4()));
        let wav_bytes = encode_wav_in_memory(buffer, 16000)?;
        if let Err(e) = std::fs::write(&temp_file, wav_bytes) {
            anyhow::bail!("Failed to write temporary WAV: {}", e);
        }

        let binary = find_windows_stt_binary().unwrap_or_else(|| PathBuf::from("windows_stt.exe"));
        let mut cmd = std::process::Command::new(&binary);
        cmd.arg(&temp_file);

        let config = crate::config::load_config().unwrap_or_default();
        let target_lang = if config.settings.tts_piper_voice.starts_with("hi_") || config.settings.tts_voice.starts_with("hi_") {
            "hi-IN"
        } else {
            "en-US"
        };
        cmd.arg(target_lang);

        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW
        }

        let output = cmd.output();
        let _ = std::fs::remove_file(&temp_file);

        let text = match output {
            Ok(out) if out.status.success() => {
                String::from_utf8_lossy(&out.stdout).trim().to_string()
            }
            Ok(out) => {
                let err = String::from_utf8_lossy(&out.stderr);
                tracing::warn!("[WINDOWS_STT] windows_stt.exe stderr: {}", err);
                String::new()
            }
            Err(e) => {
                tracing::warn!("[WINDOWS_STT] Failed to spawn windows_stt.exe: {}", e);
                String::new()
            }
        };

        if !text.is_empty() {
            tracing::info!("[WINDOWS_STT] Transcribed text: \"{}\"", text);
            Ok(Some(STTEvent::Final {
                text,
                language: Some("en".to_string()),
                language_probability: Some(1.0),
            }))
        } else {
            Ok(None)
        }
    }

    fn transcribe_current_buffer(&mut self) -> anyhow::Result<Option<STTEvent>> {
        let res = Self::transcribe_buffer_data(&self.buffer, self.speech_samples);
        self.buffer.clear();
        self.is_speaking = false;
        self.silence_samples = 0;
        self.speech_samples = 0;
        res
    }
}

#[async_trait]
impl STTEngine for WindowsNativeSpeechEngine {
    fn name(&self) -> &str {
        "windows-wvs"
    }

    fn health(&self) -> EngineHealth {
        self.health
    }

    fn capabilities(&self) -> STTCapabilities {
        STTCapabilities {
            streaming: true,
            partial_results: false,
            multilingual: false,
            requires_gpu: false,
            supports_vad: true,
        }
    }

    fn preferred_audio_format(&self) -> AudioFormat {
        AudioFormat {
            sample_rate: AudioSampleRate::Hz16000,
            channels: AudioChannels::Mono,
        }
    }

    async fn start_session(&mut self) -> anyhow::Result<()> {
        self.buffer.clear();
        self.is_speaking = false;
        self.silence_samples = 0;
        self.speech_samples = 0;
        tracing::info!("[WINDOWS_STT] Started offline session using Windows native speech recognition");
        Ok(())
    }

    async fn process_audio(&mut self, samples: &[f32]) -> anyhow::Result<Option<STTEvent>> {
        self.buffer.extend_from_slice(samples);

        let energy: f32 = samples.iter().map(|&s| s * s).sum::<f32>() / (samples.len().max(1) as f32);
        let rms = energy.sqrt();

        // Dual-threshold Schmitt trigger hysteresis:
        // Sensitive start (0.0025) and resilient continuation (0.0012) preserves weak consonants and syllable tails
        let speech_threshold = if self.is_speaking { 0.0012 } else { 0.0025 };

        if rms > speech_threshold {
            self.speech_samples += samples.len();
            self.silence_samples = 0;
            self.is_speaking = true;
        } else if self.is_speaking {
            self.silence_samples += samples.len();
        }

        // 700ms endpointing silence: allows natural conversational pauses between words without cutting sentences in half
        let silence_threshold = 11200; // 700ms trailing silence @ 16kHz
        let min_speech = 2400; // 150ms minimum speech (filters isolated breath/clicks)
        let max_buffer = 16000 * 10; // 10s max buffer

        if (self.silence_samples >= silence_threshold && self.speech_samples >= min_speech) || self.buffer.len() >= max_buffer {
            return self.transcribe_current_buffer();
        }

        Ok(None)
    }

    async fn flush(&mut self) -> anyhow::Result<Option<STTEvent>> {
        self.transcribe_current_buffer()
    }

    async fn end_session(&mut self) -> anyhow::Result<()> {
        self.buffer.clear();
        self.is_speaking = false;
        self.silence_samples = 0;
        self.speech_samples = 0;
        Ok(())
    }

    async fn reset(&mut self) -> anyhow::Result<()> {
        self.buffer.clear();
        self.is_speaking = false;
        self.silence_samples = 0;
        self.speech_samples = 0;
        Ok(())
    }
}

// Static central factory registry
pub static STT_REGISTRY: Lazy<STTEngineRegistry> = Lazy::new(|| {
    let registry = STTEngineRegistry::new();

    registry.register_with_info(
        "adaptive-hybrid",
        STTEngineInfo {
            name: "adaptive-hybrid".into(),
            kind: EngineKind::Local,
            display_name: "Adaptive Hybrid (Auto Offline/Cloud)".into(),
            description: "Intelligent auto-switching: uses Cloud Whisper when available/online and instantly falls back to 100% offline Windows STT when offline or on latency.".into(),
        },
        Box::new(|| Ok(Box::new(AdaptiveHybridEngine::new()) as Box<dyn STTEngine>)),
    );

    registry.register_with_info(
        "windows-wvs",
        STTEngineInfo {
            name: "windows-wvs".into(),
            kind: EngineKind::System,
            display_name: "Windows Voice Services (Offline STT)".into(),
            description: "Default on-device offline speech recognition via native Windows Speech Recognizer (100% offline).".into(),
        },
        Box::new(|| Ok(Box::new(WindowsNativeSpeechEngine::new()) as Box<dyn STTEngine>)),
    );

    registry.register_with_info(
        "whisper-api",
        STTEngineInfo {
            name: "whisper-api".into(),
            kind: EngineKind::CloudAPI,
            display_name: "Whisper Cloud".into(),
            description: "Cloud Speech-to-Text using OpenAI's or Groq's Whisper endpoints.".into(),
        },
        Box::new(|| Ok(Box::new(CloudWhisperEngine::new()) as Box<dyn STTEngine>)),
    );

    registry.register_with_info(
        "whisper-local",
        STTEngineInfo {
            name: "whisper-local".into(),
            kind: EngineKind::Local,
            display_name: "Whisper Local (Offline STT)".into(),
            description: "On-device offline Speech-to-Text using local Whisper models or native Windows Speech Recognizer.".into(),
        },
        Box::new(|| {
            #[cfg(feature = "local-whisper")]
            {
                let configured = crate::config::load_config().ok().map(|config| config.settings);
                let model_path = if let Some(settings) = configured {
                    if !settings.stt_model_path.trim().is_empty() {
                        settings.stt_model_path
                    } else {
                        resolve_whisper_model_path(Some(settings.stt_model.as_str()))
                    }
                } else {
                    resolve_whisper_model_path(Some("tiny"))
                };
                if std::path::Path::new(&model_path).exists() {
                    return Ok(Box::new(WhisperEngine::new(model_path)) as Box<dyn STTEngine>);
                }
            }
            tracing::info!("[STT] Using Windows Native Speech Recognition for offline STT");
            Ok(Box::new(WindowsNativeSpeechEngine::new()) as Box<dyn STTEngine>)
        }),
    );

    // Register native Rust Whisper engines only when the optional dependency is enabled.
    #[cfg(feature = "local-whisper")]
    registry.register_with_info(
        "whisper-tiny",
        STTEngineInfo {
            name: "whisper-tiny".into(),
            kind: EngineKind::Local,
            display_name: "Whisper Tiny (Local)".into(),
            description:
                "Fast offline Whisper route using src-tauri/models/ggml-tiny.bin when available."
                    .into(),
        },
        Box::new(|| {
            let model_path = resolve_whisper_model_path(Some("tiny"));
            Ok(Box::new(WhisperEngine::new(model_path)) as Box<dyn STTEngine>)
        }),
    );

    #[cfg(feature = "local-whisper")]
    registry.register_with_info(
        "whisper-base",
        STTEngineInfo {
            name: "whisper-base".into(),
            kind: EngineKind::Local,
            display_name: "Whisper Base (Local)".into(),
            description:
                "Offline Whisper route using src-tauri/models/ggml-base.bin when available.".into(),
        },
        Box::new(|| {
            let model_path = resolve_whisper_model_path(Some("base"));
            Ok(Box::new(WhisperEngine::new(model_path)) as Box<dyn STTEngine>)
        }),
    );

    // Configurable Whisper alias. Uses settings.stt_model_path first, then
    // settings.stt_model, and finally tiny. This is the extension point for
    // locally downloaded Whisper-family models without changing the route name.
    #[cfg(feature = "local-whisper")]
    registry.register_with_info(
        "whisper",
        STTEngineInfo {
            name: "whisper".into(),
            kind: EngineKind::Local,
            display_name: "Whisper (Configured Local)".into(),
            description: "OpenAI Whisper running natively via whisper.cpp. Uses the configured STT model path/model.".into(),
        },
        Box::new(|| {
            let configured = crate::config::load_config().ok().map(|config| config.settings);
            let model_path = if let Some(settings) = configured {
                if !settings.stt_model_path.trim().is_empty() {
                    settings.stt_model_path
                } else {
                    resolve_whisper_model_path(Some(settings.stt_model.as_str()))
                }
            } else {
                resolve_whisper_model_path(Some("tiny"))
            };
            Ok(Box::new(WhisperEngine::new(model_path)) as Box<dyn STTEngine>)
        }),
    );

    // Future engines are registered here or at runtime via register_with_info():
    // - "deepgram"    → EngineKind::CloudAPI
    // - "google-stt"  → EngineKind::CloudAPI
    // - "windows-sapi" → EngineKind::System
    // - "faster-whisper-onnx" → EngineKind::Local
    // External plugins can call STT_REGISTRY.register_with_info() at any time.

    registry
});

// ==========================================
// 3. Cloud Whisper STT Engine Option
// ==========================================

use std::time::Duration;

pub struct CloudWhisperEngine {
    buffer: Vec<f32>,
    health: EngineHealth,
    is_speaking: bool,
    silence_samples: usize,
    speech_samples: usize,
    api_key: String,
    custom_endpoint: Option<String>,
    pub model_id: Option<String>,
    pub provider_id: Option<crate::providers::ProviderId>,
}

impl CloudWhisperEngine {
    pub fn new() -> Self {
        Self {
            buffer: Vec::new(),
            health: EngineHealth::Loading,
            is_speaking: false,
            silence_samples: 0,
            speech_samples: 0,
            api_key: String::new(),
            custom_endpoint: None,
            model_id: None,
            provider_id: None,
        }
    }

    pub fn new_with_model(model_id: String, provider_id: crate::providers::ProviderId) -> Self {
        Self {
            buffer: Vec::new(),
            health: EngineHealth::Loading,
            is_speaking: false,
            silence_samples: 0,
            speech_samples: 0,
            api_key: String::new(),
            custom_endpoint: None,
            model_id: Some(model_id),
            provider_id: Some(provider_id),
        }
    }

    pub async fn transcribe_buffer_data(&self, buffer: &[f32]) -> anyhow::Result<Option<STTEvent>> {
        if buffer.is_empty() {
            return Ok(None);
        }

        let provider = self
            .provider_id
            .unwrap_or(crate::providers::ProviderId::OpenAI);
        let model = self
            .model_id
            .clone()
            .unwrap_or_else(|| "whisper-1".to_string());

        tracing::info!(
            "[CLOUD_WHISPER] Transcribing using provider {:?} and model {}",
            provider,
            model
        );

        // Encode buffer to WAV in memory
        let wav_bytes = encode_wav_in_memory(buffer, 16000)?;

        let effective_api_key = if !self.api_key.trim().is_empty() {
            self.api_key.clone()
        } else if let Some(k) = crate::secrets::get_api_key(provider) {
            if !k.trim().is_empty() {
                k
            } else {
                crate::config::load_config()
                    .map(|c| c.secrets.whisper_api_key)
                    .unwrap_or_default()
            }
        } else {
            crate::config::load_config()
                .map(|c| c.secrets.whisper_api_key)
                .unwrap_or_default()
        };

        if effective_api_key.trim().is_empty() {
            anyhow::bail!("No API key configured for provider {:?}", provider);
        }

        let adapter = crate::provider_adapters::PROVIDER_MANAGER
            .get(provider)
            .ok_or_else(|| anyhow::anyhow!("No adapter registered for provider {:?}", provider))?;

        let speech = adapter.as_speech().ok_or_else(|| {
            anyhow::anyhow!("Provider {:?} does not support SpeechService", provider)
        })?;

        let base_url = if provider == crate::providers::ProviderId::Custom {
            crate::secrets::get_custom_endpoint()
        } else {
            None
        };

        let text = speech
            .transcribe(&model, &effective_api_key, base_url.as_deref(), wav_bytes)
            .await
            .map_err(|e| {
                let err_str = e.to_string();
                if err_str.contains("dns")
                    || err_str.contains("connection")
                    || err_str.contains("network")
                    || err_str.contains("offline")
                    || err_str.contains("connect")
                    || err_str.contains("tcp")
                {
                    anyhow::anyhow!("Cloud STT Error: Unable to connect to {} (offline).", provider.as_str())
                } else {
                    anyhow::anyhow!(e)
                }
            })?;

        let text = text.trim().to_string();
        tracing::info!("[CLOUD_WHISPER] Transcription result: \"{}\"", text);

        if text.is_empty() {
            return Ok(None);
        }

        Ok(Some(STTEvent::Final {
            text,
            language: None,
            language_probability: None,
        }))
    }

    async fn transcribe_current_buffer(&self) -> anyhow::Result<Option<STTEvent>> {
        self.transcribe_buffer_data(&self.buffer).await
    }
}

#[async_trait]
impl STTEngine for CloudWhisperEngine {
    fn name(&self) -> &str {
        if let Some(ref m) = self.model_id {
            m.as_str()
        } else {
            "whisper-api"
        }
    }

    fn health(&self) -> EngineHealth {
        self.health
    }

    fn capabilities(&self) -> STTCapabilities {
        STTCapabilities {
            streaming: true,
            partial_results: false,
            multilingual: true,
            requires_gpu: false,
            supports_vad: true,
        }
    }

    fn preferred_audio_format(&self) -> AudioFormat {
        AudioFormat {
            sample_rate: AudioSampleRate::Hz16000,
            channels: AudioChannels::Mono,
        }
    }

    async fn start_session(&mut self) -> anyhow::Result<()> {
        self.buffer.clear();
        self.is_speaking = false;
        self.silence_samples = 0;
        self.speech_samples = 0;

        let provider = self
            .provider_id
            .unwrap_or(crate::providers::ProviderId::OpenAI);

        let whisper_key = if provider == crate::providers::ProviderId::OpenAI {
            crate::config::load_config()
                .ok()
                .and_then(|c| {
                    let k = c.secrets.whisper_api_key.clone();
                    if k.trim().is_empty() {
                        None
                    } else {
                        Some(k)
                    }
                })
                .or_else(|| crate::secrets::get_api_key(crate::providers::ProviderId::OpenAI))
                .or_else(|| {
                    crate::config::load_config().ok().and_then(|c| {
                        let k = c.secrets.openai_api_key.clone();
                        if k.trim().is_empty() {
                            None
                        } else {
                            Some(k)
                        }
                    })
                })
        } else {
            crate::secrets::get_api_key(provider)
        };

        if let Some(key) = whisper_key {
            self.api_key = key;
            self.health = EngineHealth::Ready;
        } else {
            self.health = EngineHealth::Failed;
            anyhow::bail!(
                "No API key found for provider {:?}. Please configure it in Settings.",
                provider
            );
        }

        if provider == crate::providers::ProviderId::Custom {
            self.custom_endpoint = crate::secrets::get_custom_endpoint();
        } else {
            self.custom_endpoint =
                crate::providers::get_provider(provider).map(|p| p.base_url.to_string());
        }

        tracing::info!(
            "[CLOUD_WHISPER] STT Session started for provider {:?}",
            provider
        );
        Ok(())
    }

    async fn process_audio(&mut self, samples: &[f32]) -> anyhow::Result<Option<STTEvent>> {
        if self.health == EngineHealth::Failed {
            anyhow::bail!("Cloud Whisper engine failed to initialize due to missing API Key.");
        }

        // Compute RMS for the incoming chunk
        let rms: f32 = if samples.is_empty() {
            0.0
        } else {
            (samples.iter().map(|&s| s * s).sum::<f32>() / samples.len() as f32).sqrt()
        };

        // Standard RMS voice activity threshold (highly sensitive for soft/distant voice)
        let has_speech = rms > 0.0025;

        if has_speech {
            self.is_speaking = true;
            self.speech_samples += samples.len();
            self.silence_samples = 0;
        } else if self.is_speaking {
            self.silence_samples += samples.len();
        }

        if !self.is_speaking {
            return Ok(None);
        }

        self.buffer.extend_from_slice(samples);
        if self.buffer.len() > crate::voice_constants::STT_MAX_BUFFER {
            let excess = self.buffer.len() - crate::voice_constants::STT_MAX_BUFFER;
            self.buffer.drain(..excess);
        }

        // Check if user stopped speaking (silence duration >= 1.5 seconds)
        // 1.5 seconds at 16000 Hz sample rate is 24000 samples
        let silence_threshold = 16000; // 1.0s: faster finalization with less uploaded silence
        let speech_threshold = (crate::voice_constants::STT_MIN_DURATION * 16000.0) as usize;

        let silence_timeout_reached = self.is_speaking && self.silence_samples >= silence_threshold;
        let max_buffer_reached = self.buffer.len() >= crate::voice_constants::STT_MAX_BUFFER;

        if (silence_timeout_reached && self.speech_samples >= speech_threshold)
            || max_buffer_reached
        {
            tracing::info!(
                "[CLOUD_WHISPER] Committing transcription (silence timeout: {}, max buffer: {}). Buffer size: {} samples.",
                silence_timeout_reached,
                max_buffer_reached,
                self.buffer.len()
            );

            // Execute transcription
            let result = self.transcribe_current_buffer().await;

            // Reset state
            self.buffer.clear();
            self.is_speaking = false;
            self.silence_samples = 0;
            self.speech_samples = 0;

            return result;
        }

        Ok(None)
    }

    async fn flush(&mut self) -> anyhow::Result<Option<STTEvent>> {
        if self.buffer.is_empty() || self.speech_samples < 1600 {
            // Require at least 0.1s of speech to flush
            self.buffer.clear();
            self.is_speaking = false;
            self.silence_samples = 0;
            self.speech_samples = 0;
            return Ok(None);
        }

        tracing::info!(
            "[CLOUD_WHISPER] Flushing session. Buffer size: {} samples.",
            self.buffer.len()
        );
        let result = self.transcribe_current_buffer().await;

        self.buffer.clear();
        self.is_speaking = false;
        self.silence_samples = 0;
        self.speech_samples = 0;

        Ok(result.ok().flatten())
    }

    async fn end_session(&mut self) -> anyhow::Result<()> {
        self.buffer.clear();
        self.is_speaking = false;
        self.silence_samples = 0;
        self.speech_samples = 0;
        tracing::info!("[CLOUD_WHISPER] STT Session ended");
        Ok(())
    }

    async fn reset(&mut self) -> anyhow::Result<()> {
        self.buffer.clear();
        self.is_speaking = false;
        self.silence_samples = 0;
        self.speech_samples = 0;
        Ok(())
    }
}

// ==========================================
// 4. Adaptive Hybrid STT Engine
// ==========================================
// Intelligently routes between Cloud Whisper and Local System STT.
// Guarantees zero dropped speech and unbroken live mode across offline/online transitions.

pub struct AdaptiveHybridEngine {
    cloud: CloudWhisperEngine,
    system: WindowsNativeSpeechEngine,
    buffer: Vec<f32>,
    health: EngineHealth,
    is_speaking: bool,
    silence_samples: usize,
    speech_samples: usize,
}

impl AdaptiveHybridEngine {
    pub fn new() -> Self {
        Self {
            cloud: CloudWhisperEngine::new(),
            system: WindowsNativeSpeechEngine::new(),
            buffer: Vec::new(),
            health: EngineHealth::Ready,
            is_speaking: false,
            silence_samples: 0,
            speech_samples: 0,
        }
    }
}

#[async_trait]
impl STTEngine for AdaptiveHybridEngine {
    fn name(&self) -> &str {
        "adaptive-hybrid"
    }

    fn health(&self) -> EngineHealth {
        self.health
    }

    fn capabilities(&self) -> STTCapabilities {
        STTCapabilities {
            streaming: true,
            partial_results: false,
            multilingual: true,
            requires_gpu: false,
            supports_vad: true,
        }
    }

    fn preferred_audio_format(&self) -> AudioFormat {
        AudioFormat {
            sample_rate: AudioSampleRate::Hz16000,
            channels: AudioChannels::Mono,
        }
    }

    async fn start_session(&mut self) -> anyhow::Result<()> {
        self.buffer.clear();
        self.is_speaking = false;
        self.silence_samples = 0;
        self.speech_samples = 0;
        let _ = self.cloud.start_session().await;
        let _ = self.system.start_session().await;
        tracing::info!("[HYBRID_STT] Started session with Adaptive Hybrid STT Engine");
        Ok(())
    }

    async fn process_audio(&mut self, samples: &[f32]) -> anyhow::Result<Option<STTEvent>> {
        self.buffer.extend_from_slice(samples);

        let energy: f32 = samples.iter().map(|&s| s * s).sum::<f32>() / (samples.len().max(1) as f32);
        let rms = energy.sqrt();

        // Dual-threshold Schmitt trigger hysteresis:
        // Sensitive start (0.0025) and resilient continuation (0.0012) preserves weak consonants and syllable tails
        let speech_threshold = if self.is_speaking { 0.0012 } else { 0.0025 };

        if rms > speech_threshold {
            self.speech_samples += samples.len();
            self.silence_samples = 0;
            self.is_speaking = true;
        } else if self.is_speaking {
            self.silence_samples += samples.len();
        }

        // 700ms endpointing silence: allows natural conversational pauses between words without cutting sentences in half
        let silence_threshold = 11200; // 700ms trailing silence @ 16kHz
        let min_speech = 2400; // 150ms minimum speech (filters isolated breath/clicks)
        let max_buffer = 16000 * 10; // 10s max buffer

        if (self.silence_samples >= silence_threshold && self.speech_samples >= min_speech) || self.buffer.len() >= max_buffer {
            let buffer_to_process = self.buffer.clone();
            let speech_count = self.speech_samples;

            self.buffer.clear();
            self.is_speaking = false;
            self.silence_samples = 0;
            self.speech_samples = 0;

            let config = crate::config::load_config().unwrap_or_default();
            let voice_mode = config.settings.voice_mode.to_lowercase();

            if voice_mode == "offline" {
                tracing::info!("[HYBRID_STT] Pure offline mode selected: using local speech recognizer");
                return WindowsNativeSpeechEngine::transcribe_buffer_data(&buffer_to_process, speech_count);
            }

            if voice_mode == "online" {
                tracing::info!("[HYBRID_STT] Pure online mode selected: using cloud Whisper");
                return self.cloud.transcribe_buffer_data(&buffer_to_process).await;
            }

            // Hybrid mode: attempt cloud if key is present, fallback to local
            let provider = self.cloud.provider_id.unwrap_or(crate::providers::ProviderId::OpenAI);
            let has_key = crate::secrets::get_api_key(provider)
                .map(|k| !k.trim().is_empty())
                .unwrap_or(false)
                || !config.secrets.whisper_api_key.trim().is_empty();

            if has_key {
                match tokio::time::timeout(
                    std::time::Duration::from_millis(3500),
                    self.cloud.transcribe_buffer_data(&buffer_to_process),
                ).await {
                    Ok(Ok(Some(event))) => {
                        return Ok(Some(event));
                    }
                    Ok(Ok(None)) => {
                        tracing::debug!("[HYBRID_STT] Cloud returned empty text; trying local fallback");
                    }
                    Ok(Err(e)) => {
                        tracing::warn!("[HYBRID_STT] Cloud transcription failed ({}); falling back to local STT", e);
                    }
                    Err(_) => {
                        tracing::warn!("[HYBRID_STT] Cloud transcription timed out; falling back to local STT");
                    }
                }
            }

            return WindowsNativeSpeechEngine::transcribe_buffer_data(&buffer_to_process, speech_count);
        }

        Ok(None)
    }

    async fn flush(&mut self) -> anyhow::Result<Option<STTEvent>> {
        if self.buffer.is_empty() || self.speech_samples < 800 {
            self.buffer.clear();
            self.is_speaking = false;
            self.silence_samples = 0;
            self.speech_samples = 0;
            return Ok(None);
        }

        let buffer_to_process = self.buffer.clone();
        let speech_count = self.speech_samples;
        self.buffer.clear();
        self.is_speaking = false;
        self.silence_samples = 0;
        self.speech_samples = 0;

        let config = crate::config::load_config().unwrap_or_default();
        if config.settings.voice_mode.to_lowercase() == "online" {
            self.cloud.transcribe_buffer_data(&buffer_to_process).await
        } else {
            WindowsNativeSpeechEngine::transcribe_buffer_data(&buffer_to_process, speech_count)
        }
    }

    async fn end_session(&mut self) -> anyhow::Result<()> {
        self.buffer.clear();
        self.is_speaking = false;
        self.silence_samples = 0;
        self.speech_samples = 0;
        let _ = self.cloud.end_session().await;
        let _ = self.system.end_session().await;
        Ok(())
    }

    async fn reset(&mut self) -> anyhow::Result<()> {
        self.buffer.clear();
        self.is_speaking = false;
        self.silence_samples = 0;
        self.speech_samples = 0;
        let _ = self.cloud.reset().await;
        let _ = self.system.reset().await;
        Ok(())
    }
}

// ==========================================
// 5. Whisper STT Engine Implementation
// ==========================================

#[cfg(feature = "local-whisper")]
pub struct WhisperEngine {
    context: Option<whisper_rs::WhisperContext>,
    buffer: Vec<f32>,
    model_path: String,
    health: EngineHealth,
    last_transcribe: std::time::Instant,
    is_speaking: bool,
    silence_samples: usize,
    speech_samples: usize,
}

pub struct SystemSpeechRouteEngine {
    route_name: &'static str,
    health: EngineHealth,
}

impl SystemSpeechRouteEngine {
    pub fn new(route_name: &'static str) -> Self {
        Self {
            route_name,
            health: EngineHealth::Ready,
        }
    }
}

#[async_trait]
impl STTEngine for SystemSpeechRouteEngine {
    fn name(&self) -> &str {
        self.route_name
    }

    fn health(&self) -> EngineHealth {
        self.health
    }

    fn capabilities(&self) -> STTCapabilities {
        STTCapabilities {
            streaming: true,
            partial_results: true,
            multilingual: true,
            requires_gpu: false,
            supports_vad: false,
        }
    }

    fn preferred_audio_format(&self) -> AudioFormat {
        AudioFormat {
            sample_rate: AudioSampleRate::Hz16000,
            channels: AudioChannels::Mono,
        }
    }

    async fn start_session(&mut self) -> anyhow::Result<()> {
        tracing::info!(
            "[SYSTEM_STT] Route '{}' active; frontend system recognizer supplies transcripts.",
            self.route_name
        );
        Ok(())
    }

    async fn process_audio(&mut self, _samples: &[f32]) -> anyhow::Result<Option<STTEvent>> {
        Ok(None)
    }

    async fn flush(&mut self) -> anyhow::Result<Option<STTEvent>> {
        Ok(None)
    }

    async fn end_session(&mut self) -> anyhow::Result<()> {
        Ok(())
    }

    async fn reset(&mut self) -> anyhow::Result<()> {
        Ok(())
    }
}

#[cfg(feature = "local-whisper")]
impl WhisperEngine {
    pub fn new(model_path: String) -> Self {
        let mut engine = Self {
            context: None,
            buffer: Vec::new(),
            model_path,
            health: EngineHealth::Loading,
            last_transcribe: std::time::Instant::now(),
            is_speaking: false,
            silence_samples: 0,
            speech_samples: 0,
        };
        let _ = engine.initialize();
        engine
    }

    fn initialize(&mut self) -> anyhow::Result<()> {
        tracing::info!("[WHISPER_ENGINE] Loading model from: {}", self.model_path);
        let ctx_params = whisper_rs::WhisperContextParameters::default();
        match whisper_rs::WhisperContext::new_with_params(&self.model_path, ctx_params) {
            Ok(context) => {
                self.context = Some(context);
                self.health = EngineHealth::Ready;
                tracing::info!("[WHISPER_ENGINE] Successfully initialized model.");
                Ok(())
            }
            Err(e) => {
                self.health = EngineHealth::Failed;
                anyhow::bail!(
                    "Failed to initialize Whisper engine from path {}: {:?}",
                    self.model_path,
                    e
                )
            }
        }
    }
}

#[async_trait]
#[cfg(feature = "local-whisper")]
impl STTEngine for WhisperEngine {
    fn name(&self) -> &str {
        "Whisper"
    }

    fn health(&self) -> EngineHealth {
        self.health
    }

    fn capabilities(&self) -> STTCapabilities {
        STTCapabilities {
            streaming: true,
            partial_results: true,
            multilingual: true,
            requires_gpu: false,
            supports_vad: true,
        }
    }

    fn preferred_audio_format(&self) -> AudioFormat {
        AudioFormat {
            sample_rate: AudioSampleRate::Hz16000,
            channels: AudioChannels::Mono,
        }
    }

    async fn start_session(&mut self) -> anyhow::Result<()> {
        if self.health == EngineHealth::Failed || self.context.is_none() {
            self.initialize()?;
        }
        self.buffer.clear();
        self.is_speaking = false;
        self.silence_samples = 0;
        self.speech_samples = 0;
        self.last_transcribe = std::time::Instant::now();
        Ok(())
    }

    async fn process_audio(&mut self, samples: &[f32]) -> anyhow::Result<Option<STTEvent>> {
        let context = self
            .context
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("Whisper context not initialized"))?;

        // RMS Voice Activity Detection
        let rms: f32 = if samples.is_empty() {
            0.0
        } else {
            (samples.iter().map(|&s| s * s).sum::<f32>() / samples.len() as f32).sqrt()
        };

        let has_speech = rms > 0.0025;

        if has_speech {
            self.is_speaking = true;
            self.speech_samples += samples.len();
            self.silence_samples = 0;
        } else if self.is_speaking {
            self.silence_samples += samples.len();
        }

        if !self.is_speaking {
            return Ok(None);
        }

        self.buffer.extend_from_slice(samples);
        if self.buffer.len() > crate::voice_constants::STT_MAX_BUFFER {
            let excess = self.buffer.len() - crate::voice_constants::STT_MAX_BUFFER;
            self.buffer.drain(..excess);
        }

        let silence_threshold = 16000; // 1.0s silence at 16kHz
        let speech_threshold = (crate::voice_constants::STT_MIN_DURATION * 16000.0) as usize;

        let silence_timeout_reached = self.is_speaking && self.silence_samples >= silence_threshold;
        let max_buffer_reached = self.buffer.len() >= crate::voice_constants::STT_MAX_BUFFER;

        if (silence_timeout_reached && self.speech_samples >= speech_threshold)
            || max_buffer_reached
        {
            let mut state = context
                .create_state()
                .map_err(|e| anyhow::anyhow!("Failed to create Whisper state: {:?}", e))?;

            let mut params =
                whisper_rs::FullParams::new(whisper_rs::SamplingStrategy::Greedy { best_of: 0 });
            params.set_n_threads(whisper_thread_count());
            params.set_language(None); // None = Auto language detection for multilingual models
            params.set_print_special(false);
            params.set_print_progress(false);
            params.set_print_realtime(false);
            params.set_print_timestamps(false);

            if let Err(e) = state.full(params, &self.buffer) {
                self.buffer.clear();
                self.is_speaking = false;
                self.silence_samples = 0;
                self.speech_samples = 0;
                tracing::warn!("[WHISPER_ENGINE] Local Whisper transcription failed: {:?}", e);
                return Ok(None);
            }

            let num_segments = state
                .full_n_segments()
                .map_err(|e| anyhow::anyhow!("Failed to get segment count: {:?}", e))?;

            let mut text = String::new();
            for i in 0..num_segments {
                if let Ok(segment) = state.full_get_segment_text(i) {
                    text.push_str(&segment);
                }
            }

            self.buffer.clear();
            self.is_speaking = false;
            self.silence_samples = 0;
            self.speech_samples = 0;

            let text = text.trim().to_string();
            if !text.is_empty() {
                return Ok(Some(STTEvent::Final {
                    text,
                    language: None,
                    language_probability: None,
                }));
            }
        }

        Ok(None)
    }

    async fn flush(&mut self) -> anyhow::Result<Option<STTEvent>> {
        let context = self
            .context
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("Whisper context not initialized"))?;

        if self.buffer.is_empty() || self.speech_samples < 1600 {
            self.buffer.clear();
            self.is_speaking = false;
            self.silence_samples = 0;
            self.speech_samples = 0;
            return Ok(None);
        }

        let mut state = context
            .create_state()
            .map_err(|e| anyhow::anyhow!("Failed to create Whisper state: {:?}", e))?;

        let mut params =
            whisper_rs::FullParams::new(whisper_rs::SamplingStrategy::Greedy { best_of: 0 });
        params.set_n_threads(whisper_thread_count());
        params.set_language(None); // Auto language detection
        params.set_print_special(false);
        params.set_print_progress(false);
        params.set_print_realtime(false);
        params.set_print_timestamps(false);

        if let Err(e) = state.full(params, &self.buffer) {
            self.buffer.clear();
            self.is_speaking = false;
            self.silence_samples = 0;
            self.speech_samples = 0;
            anyhow::bail!("Whisper final transcription failed: {:?}", e);
        }

        let num_segments = state
            .full_n_segments()
            .map_err(|e| anyhow::anyhow!("Failed to get segment count: {:?}", e))?;

        let mut text = String::new();
        for i in 0..num_segments {
            if let Ok(segment) = state.full_get_segment_text(i) {
                text.push_str(&segment);
            }
        }

        self.buffer.clear();
        self.is_speaking = false;
        self.silence_samples = 0;
        self.speech_samples = 0;
        let text = text.trim().to_string();

        if text.is_empty() {
            return Ok(None);
        }

        Ok(Some(STTEvent::Final {
            text,
            language: None,
            language_probability: None,
        }))
    }

    async fn end_session(&mut self) -> anyhow::Result<()> {
        self.buffer.clear();
        self.is_speaking = false;
        self.silence_samples = 0;
        self.speech_samples = 0;
        Ok(())
    }

    async fn reset(&mut self) -> anyhow::Result<()> {
        self.buffer.clear();
        self.is_speaking = false;
        self.silence_samples = 0;
        self.speech_samples = 0;
        Ok(())
    }
}

#[cfg(feature = "local-whisper")]
fn whisper_thread_count() -> i32 {
    std::thread::available_parallelism()
        .map(|n| n.get().saturating_sub(1).clamp(1, 4) as i32)
        .unwrap_or(2)
}

// ==========================================
// 6. Whisper Model Resolution Helpers
// ==========================================

#[cfg(feature = "local-whisper")]
fn resolve_whisper_model_path(model: Option<&str>) -> String {
    use std::path::PathBuf;

    let normalized_model = model
        .map(|m| m.trim().to_lowercase())
        .filter(|m| !m.is_empty())
        .unwrap_or_else(|| "tiny".to_string());

    let preferred_file = match normalized_model.as_str() {
        "base" | "whisper-base" | "ggml-base" => "ggml-base.bin",
        "tiny" | "whisper-tiny" | "ggml-tiny" => "ggml-tiny.bin",
        other if other.ends_with(".bin") => other,
        _ => "ggml-tiny.bin",
    };

    let mut relative_candidates = Vec::new();
    relative_candidates.push(PathBuf::from("models").join(preferred_file));
    relative_candidates.push(
        PathBuf::from("src-tauri")
            .join("models")
            .join(preferred_file),
    );
    if preferred_file != "ggml-tiny.bin" {
        relative_candidates.push(PathBuf::from("models").join("ggml-tiny.bin"));
        relative_candidates.push(
            PathBuf::from("src-tauri")
                .join("models")
                .join("ggml-tiny.bin"),
        );
    }

    for base in candidate_search_roots() {
        for relative in &relative_candidates {
            let candidate = base.join(relative);
            if candidate.exists() {
                return candidate.display().to_string();
            }
        }
    }

    // Default Fallback
    "src-tauri/models/ggml-tiny.bin".to_string()
}

#[cfg(feature = "local-whisper")]
fn candidate_search_roots() -> Vec<std::path::PathBuf> {
    use std::path::{Path, PathBuf};
    let mut roots = Vec::new();

    if let Ok(cwd) = std::env::current_dir() {
        roots.push(cwd);
    }

    if let Ok(exe) = std::env::current_exe() {
        let mut current = exe.parent().map(Path::to_path_buf);
        while let Some(dir) = current {
            if !roots.iter().any(|existing| existing == &dir) {
                roots.push(dir.clone());
            }
            current = dir.parent().map(Path::to_path_buf);
        }
    }

    roots
}
