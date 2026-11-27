use crate::backend::Message;
use crate::character_db;
use crate::config;
use crate::connectors;
use crate::connectors::Connector;
use crate::database::Database;
use crate::google;
use crate::health;
use crate::ipc_gateway;
use crate::media::processor_trait::MediaProcessor;
use crate::microsoft;
use crate::multi_send;
use crate::process_supervisor;
use crate::providers;
use crate::runtime;
use crate::secrets;
use crate::smart_live;
use crate::voice::tts_native;
use crate::voice::voice_orchestrator::VoiceOrchestrator;
use crate::voice_state;
use crate::wake_word;
use crate::{
    action_friendly_name, action_from_legacy_target, action_results_need_recovery,
    build_context_prompt, debug_log, download_once, emit_stream_event,
    generate_smart_session_title, get_recovery_advice, get_winget_package_id,
    load_history_with_tools, repair_json_payload, resolve_mirrors, run_web_search_pipeline,
    sanitize_persona_output, select_best_detected_model, speak_text_with_global_tts_settings,
    stop_all_tts, summarize_intermediate_steps, update_and_summarize_results, ActivationRequest,
    ActivePairingSession, ActiveTaskGuard, AppState, ClientFileMetadata, DownloadError,
    EmailSearchResult, OrganizationDetails, PairedNodeInfo, PairingResponse, PairingStatus,
    SessionInfo, TerminalTargetRef, WebSearchContext, MEGNIX_CONFIG, NEXT_SEQUENCE_ID,
};
use futures::StreamExt;
use once_cell::sync::Lazy;
use parking_lot::RwLock;
use serde_json::Value;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::sync::Mutex;

static AVAILABLE_VOICES_CACHE: Lazy<parking_lot::RwLock<Option<serde_json::Value>>> =
    Lazy::new(|| parking_lot::RwLock::new(None));

// ============== Voice Commands ==============

#[tauri::command]
pub async fn start_live(state: tauri::State<'_, Mutex<AppState>>) -> Result<String, String> {
    crate::security::license_manager::require_active_license()?;
    let state = state.lock().await;
    state.voice.start_session().map_err(|e| e.to_string())?;
    Ok(state.voice.get_state().as_str().to_string())
}

#[tauri::command]
pub async fn stop_live(state: tauri::State<'_, Mutex<AppState>>) -> Result<(), String> {
    let state = state.lock().await;

    // Stop TTS immediately when exiting live mode (increment to invalidate everything)
    let new_session = state.live_session_id.fetch_add(1, Ordering::SeqCst) + 1;
    stop_all_tts(&state, new_session);

    state.voice.stop_session().map_err(|e| e.to_string())?;

    // OPTIMIZE: Pause smart live instead of destroying it — keeps audio pipeline alive
    // for instant restart on next start_smart_live call.
    if let Some(ref mode) = state.smart_live_mode {
        if mode.is_running() {
            mode.pause();
            println!("[SMART_LIVE] Paused via stop_live (resources preserved)");
        }
    }

    // DON'T stop persistent TTS — keep Piper process alive across toggles.
    // Persistent TTS is cleaned up on app exit via Drop.

    Ok(())
}

#[tauri::command]
pub async fn speak_live(
    app: AppHandle,
    state: tauri::State<'_, Mutex<AppState>>,
    text: String,
) -> Result<(), String> {
    speak_text_with_global_tts_settings(&app, state, text, None, None, None).await
}

#[tauri::command]
pub async fn interrupt_live(state: tauri::State<'_, Mutex<AppState>>) -> Result<(), String> {
    let mut state_guard = state.lock().await;
    let rust_speaking = state_guard.voice.get_state() == crate::voice_state::VoiceState::Speaking;
    let has_active_stream = state_guard.runtime_state.active_task.is_some();
    let assistant_speaking = crate::audio::is_assistant_speaking();

    // Allow interruption when the backend is actively speaking OR when a live response stream
    // is still in flight (for browser/web TTS, which does not drive the Rust voice state).
    if !rust_speaking && !has_active_stream && !assistant_speaking {
        tracing::debug!("[INTERRUPT_LIVE] Ignored - nothing active to interrupt.");
        return Ok(());
    }

    crate::audio::set_assistant_speaking(false);

    // 1. Set interrupt flag for instant audio silence
    state_guard
        .live_interrupt_flag
        .store(true, std::sync::atomic::Ordering::SeqCst);

    // 2. Bump session ID to invalidate old tokens and audio
    let new_session = state_guard
        .live_session_id
        .fetch_add(1, std::sync::atomic::Ordering::SeqCst)
        + 1;
    println!(
        "[INTERRUPT_LIVE] Session invalidated, new ID: {}",
        new_session
    );

    // 3. Stop Native TTS using the NEW session ID (which skips everything <= it)
    stop_all_tts(&state_guard, new_session);

    // 4. Also trigger old orchestrator interrupt for compatibility
    if rust_speaking {
        state_guard.voice.trigger_interrupt();
    }

    // 5. M1: Cancel active LLM stream (stop wasting compute)
    if let Some(task) = state_guard.runtime_state.active_task.take() {
        task.cancel_token.cancel();
        println!("[INTERRUPT_LIVE] LLM stream/task cancelled");
    }

    Ok(())
}

#[tauri::command]
pub async fn get_live_state(state: tauri::State<'_, Mutex<AppState>>) -> Result<String, String> {
    let state = state.lock().await;
    Ok(state.voice.get_state().as_str().to_string())
}

#[tauri::command]
pub async fn speak_tts(
    state: tauri::State<'_, Mutex<AppState>>,
    app: AppHandle,
    text: String,
    engine: Option<String>,
    phonemes: Option<Vec<i64>>,
    sequence_id: Option<u64>,
) -> Result<(), String> {
    println!(
        "[SPEAK_TTS] Command called with text length: {}",
        text.len()
    );

    speak_text_with_global_tts_settings(&app, state, text, engine, phonemes, sequence_id).await
}

#[tauri::command]
pub async fn stop_tts(state: tauri::State<'_, Mutex<AppState>>) -> Result<(), String> {
    let state = state.lock().await;
    let new_session = state.voice.increment_session_id();
    stop_all_tts(&state, new_session);
    Ok(())
}

#[tauri::command]
pub async fn is_tts_speaking(state: tauri::State<'_, Mutex<AppState>>) -> Result<bool, String> {
    let state = state.lock().await;
    Ok(state.voice.get_state() == voice_state::VoiceState::Speaking)
}

#[tauri::command]
pub async fn save_audio_to_downloads(
    filename: String,
    base64_bytes: String,
) -> Result<String, String> {
    use base64::{engine::general_purpose::STANDARD, Engine as _};
    let bytes = STANDARD
        .decode(&base64_bytes)
        .map_err(|e| format!("Invalid base64 payload: {}", e))?;

    let mut download_dir = dirs_next::download_dir()
        .ok_or_else(|| "Could not find Downloads directory".to_string())?;
    download_dir.push(&filename);

    std::fs::write(&download_dir, bytes)
        .map_err(|e| format!("Failed to write file to downloads: {}", e))?;
    Ok(download_dir.to_string_lossy().to_string())
}

// ============== TTS Voice Selection Commands ==============

/// Get available TTS voices for both engines
#[tauri::command]
pub async fn get_available_tts_voices(app: tauri::AppHandle) -> Result<serde_json::Value, String> {
    if let Some(ref cached) = *AVAILABLE_VOICES_CACHE.read() {
        return Ok(cached.clone());
    }

    // Piper is the primary high-quality engine, Windows SAPI is fallback
    let windows_voices = tts_native::NativeTts::list_available_voices().unwrap_or_else(|e| {
        eprintln!("[TTS] Failed to list Windows voices: {}", e);
        vec![]
    });

    let piper_voices = crate::piper_support::list_voice_names(Some(&app));

    let edge_voices: Vec<String> = match crate::voice::voice_orchestrator::get_cached_edge_voices() {
        Ok(voices) => {
            let list: Vec<String> = voices
                .into_iter()
                .filter_map(|v| v.short_name.or(v.friendly_name))
                .collect();
            if list.is_empty() {
                vec![
                    "en-US-AriaNeural".to_string(),
                    "en-US-GuyNeural".to_string(),
                    "en-US-JennyNeural".to_string(),
                    "en-US-ChristopherNeural".to_string(),
                    "en-US-EricNeural".to_string(),
                    "en-US-MichelleNeural".to_string(),
                    "en-GB-SoniaNeural".to_string(),
                    "en-GB-RyanNeural".to_string(),
                    "en-IN-NeerjaNeural".to_string(),
                    "en-IN-PrabhatNeural".to_string(),
                    "hi-IN-SwaraNeural".to_string(),
                    "hi-IN-MadhurNeural".to_string(),
                ]
            } else {
                list
            }
        }
        Err(e) => {
            eprintln!("[EDGE_TTS] Dynamic voice fetch failed: {}", e);
            vec![
                "en-US-AriaNeural".to_string(),
                "en-US-GuyNeural".to_string(),
                "en-US-JennyNeural".to_string(),
                "en-US-ChristopherNeural".to_string(),
                "en-US-EricNeural".to_string(),
                "en-US-MichelleNeural".to_string(),
                "en-GB-SoniaNeural".to_string(),
                "en-GB-RyanNeural".to_string(),
                "en-IN-NeerjaNeural".to_string(),
                "en-IN-PrabhatNeural".to_string(),
                "hi-IN-SwaraNeural".to_string(),
                "hi-IN-MadhurNeural".to_string(),
                "es-ES-ElviraNeural".to_string(),
                "es-ES-AlvaroNeural".to_string(),
                "fr-FR-DeniseNeural".to_string(),
                "fr-FR-HenriNeural".to_string(),
                "de-DE-KatjaNeural".to_string(),
                "de-DE-ConradNeural".to_string(),
                "it-IT-ElsaNeural".to_string(),
                "it-IT-DiegoNeural".to_string(),
                "ja-JP-NanamiNeural".to_string(),
                "ja-JP-KeitaNeural".to_string(),
                "zh-CN-XiaoxiaoNeural".to_string(),
                "zh-CN-YunxiNeural".to_string(),
            ]
        }
    };

    let cloud_tts_models: Vec<serde_json::Value> = crate::model_registry::MODEL_REGISTRY
        .tts_models()
        .into_iter()
        .map(|m| {
            serde_json::json!({
                "id": m.id,
                "display_name": m.display_name,
                "provider": m.provider.as_str(),
                "provider_status": crate::model_registry::MODEL_REGISTRY.get_provider_status(m.provider).as_str(),
            })
        })
        .collect();

    let result = serde_json::json!({
        "piper": piper_voices,
        "windows": windows_voices,
        "edge": edge_voices,
        "cloud": cloud_tts_models
    });

    *AVAILABLE_VOICES_CACHE.write() = Some(result.clone());
    Ok(result)
}

/// Unified IPC endpoint to receive voice state changes from frontend/Web TTS
#[tauri::command]
pub async fn notify_voice_state(
    state: tauri::State<'_, Mutex<AppState>>,
    session_id: u64,
    voice_state: String,
) -> Result<(), String> {
    let state_guard = state.lock().await;
    println!(
        "[VOICE_STATE] State notification received: session={}, state={}",
        session_id, voice_state
    );
    match voice_state.to_uppercase().as_str() {
        "PREPARING" => state_guard
            .voice
            .transition_to_external(crate::voice_state::VoiceState::Preparing),
        "SYNTHESIZING" => state_guard
            .voice
            .transition_to_external(crate::voice_state::VoiceState::Synthesizing),
        "PLAYING" | "SPEAKING" => {
            crate::audio::set_assistant_speaking(true);
            state_guard
                .voice
                .transition_to_external(crate::voice_state::VoiceState::Playing)
        }
        "INTERRUPTED" => {
            crate::audio::set_assistant_speaking(false);
            state_guard
                .voice
                .transition_to_external(crate::voice_state::VoiceState::Interrupted)
        }
        "FINISHED" => {
            crate::audio::set_assistant_speaking(false);
            state_guard
                .voice
                .transition_to_external(crate::voice_state::VoiceState::Finished)
        }
        "IDLE" => {
            crate::audio::set_assistant_speaking(false);
            state_guard
                .voice
                .transition_to_external(crate::voice_state::VoiceState::Idle)
        }
        "LISTENING" => {
            crate::audio::set_assistant_speaking(false);
            state_guard
                .voice
                .transition_to_external(crate::voice_state::VoiceState::Listening)
        }
        _ => {}
    }
    Ok(())
}

/// Set the active TTS voice for Windows, Edge, Piper or Cloud engines
#[tauri::command]
pub async fn set_tts_voice(
    state: tauri::State<'_, Mutex<AppState>>,
    engine: String,
    voice: String,
) -> Result<(), String> {
    println!("[TTS_SETTINGS] Setting {} voice to: {}", engine, voice);

    let mut config = config::load_config().map_err(|e| e.to_string())?;
    let requested_engine = engine.trim().to_string();
    let engine_lower = requested_engine.to_lowercase();
    let builtin_engine = matches!(engine_lower.as_str(), "windows" | "piper" | "edge" | "web");
    let engine_to_store = if builtin_engine {
        engine_lower.clone()
    } else {
        requested_engine.clone()
    };
    config.settings.tts_engine = engine_to_store.clone();

    match engine_lower.as_str() {
        "windows" => {
            config.settings.tts_windows_voice = voice.clone();
            config::save_config(&config).map_err(|e| e.to_string())?;
            let app_state = state.inner().lock().await;
            if let Some(native_tts) = app_state.native_tts.as_ref() {
                let _ = native_tts.set_voice(&voice);
            }
            println!("[TTS_SETTINGS] Windows voice saved");
        }
        "edge" => {
            if !voice.trim().is_empty() {
                config.settings.tts_edge_voice = voice.clone();
            }
            config::save_config(&config).map_err(|e| e.to_string())?;
            println!("[TTS_SETTINGS] Edge Neural Voice saved: {}", voice);
        }
        "piper" => {
            let voice_changed = config.settings.tts_piper_voice != voice || config.settings.tts_voice != voice;
            if !voice.trim().is_empty() {
                config.settings.tts_piper_voice = voice.clone();
                config.settings.tts_voice = voice.clone();
            }
            config::save_config(&config).map_err(|e| e.to_string())?;
            println!("[TTS_SETTINGS] Piper voice saved");
            if voice_changed {
                let app_state = state.inner().lock().await;
                let _ = app_state.voice.reload_tts();
                let _ = app_state.voice.start_persistent_tts();
            }
        }
        "web" => {
            config::save_config(&config).map_err(|e| e.to_string())?;
            println!("[TTS_SETTINGS] Web Browser TTS selected");
        }
        _ => {
            let is_dynamic_cloud_tts = requested_engine.contains('/')
                && requested_engine
                    .split_once('/')
                    .and_then(|(provider, _)| crate::providers::ProviderId::from_str(provider))
                    .is_some();

            if is_dynamic_cloud_tts {
                if !voice.trim().is_empty() {
                    config.settings.tts_cloud_voice = voice.clone();
                    config.settings.tts_voice = voice.clone();
                }
                config::save_config(&config).map_err(|e| e.to_string())?;
                println!(
                    "[TTS_SETTINGS] Cloud TTS model {} selected with voice: {}",
                    engine_to_store, voice
                );
            } else {
                return Err(format!("Unsupported TTS engine: {}", requested_engine));
            }
        }
    }

    Ok(())
}

/// Get current TTS settings
#[tauri::command]
pub async fn get_tts_settings(
    state: tauri::State<'_, Mutex<AppState>>,
) -> Result<serde_json::Value, String> {
    let config = config::load_config().map_err(|e| e.to_string())?;

    let configured_stt = config.settings.stt_engine.clone();
    let stt_engine = if crate::voice::stt_engine::STT_REGISTRY.has_engine(&configured_stt) {
        configured_stt
    } else {
        crate::voice::stt_engine::get_active_engine_name()
    };

    let state_guard = state.lock().await;
    let mut custom_models = Vec::new();

    // Dynamically append cloud TTS models from global MODEL_REGISTRY
    for m in crate::model_registry::MODEL_REGISTRY.tts_models() {
        let id = format!("{}/{}", m.provider.as_str(), m.id);
        let name = format!("{} (CLOUD TTS)", m.display_name);
        let voices = crate::model_registry::MODEL_REGISTRY
            .get_cached_voices(&id)
            .unwrap_or_default();
        custom_models.push(serde_json::json!({
            "id": id,
            "name": name,
            "path": "",
            "family": "Cloud TTS",
            "voices": voices,
            "provider_status": crate::model_registry::MODEL_REGISTRY.get_provider_status(m.provider).as_str(),
        }));
    }

    Ok(serde_json::json!({
        "engine": if config.settings.tts_engine.trim().is_empty() {
            config::default_tts_engine()
        } else {
            config.settings.tts_engine.clone()
        },
        "piper_voice": if !config.settings.tts_piper_voice.trim().is_empty() {
            &config.settings.tts_piper_voice
        } else {
            &config.settings.tts_voice
        },
        "windows_voice": config.settings.tts_windows_voice,
        "edge_voice": config.settings.tts_edge_voice,
        "tts_speed": config.settings.tts_speed,
        "voice_mode": if config.settings.voice_mode.trim().is_empty() {
            "hybrid".to_string()
        } else {
            config.settings.voice_mode.clone()
        },
        "stt_engine": stt_engine,
        "stt_model": config.settings.stt_model,
        "stt_model_path": config.settings.stt_model_path,
        "whisper_api_key": config.secrets.whisper_api_key,
        "custom_models": custom_models
    }))
}

/// Fetch available voices for a cloud TTS model
#[tauri::command]
pub async fn fetch_tts_voices(
    _state: tauri::State<'_, Mutex<AppState>>,
    provider: String,
    model_id: String,
    force_refresh: Option<bool>,
) -> Result<Vec<String>, String> {
    let p_id = crate::providers::ProviderId::from_str(&provider)
        .ok_or_else(|| format!("Invalid provider: {}", provider))?;

    let cache_key = format!("{}/{}", provider, model_id);
    if !force_refresh.unwrap_or(false) {
        if let Some(voices) = crate::model_registry::MODEL_REGISTRY.get_cached_voices(&cache_key) {
            return Ok(voices);
        }
    }

    let adapter = crate::provider_adapters::PROVIDER_MANAGER
        .get(p_id)
        .ok_or_else(|| format!("No adapter registered for provider {:?}", p_id))?;

    let api_key = crate::secrets::get_api_key(p_id).unwrap_or_default();

    let discovery = adapter
        .as_discovery()
        .ok_or_else(|| format!("Provider {:?} does not support ModelDiscoveryService", p_id))?;

    let voices = discovery.fetch_voices(&model_id, &api_key).await?;
    crate::model_registry::MODEL_REGISTRY.cache_voices(&cache_key, voices.clone());

    Ok(voices)
}

/// Save Whisper API key
#[tauri::command]
pub async fn save_whisper_api_key(api_key: String) -> Result<(), String> {
    let mut config = config::load_config().map_err(|e| e.to_string())?;
    config.secrets.whisper_api_key = api_key;
    config::save_config(&config).map_err(|e| e.to_string())?;
    println!("[CLOUD_WHISPER] Saved dedicated Whisper API key");
    Ok(())
}

/// Set active STT engine (persists to config AND switches the live runtime engine)
#[tauri::command]
pub async fn set_stt_engine(
    engine: String,
    state: tauri::State<'_, Mutex<AppState>>,
) -> Result<(), String> {
    // Validate the engine exists in the registry before persisting
    crate::voice::stt_engine::set_active_engine_name(&engine).map_err(|e| e.to_string())?;

    // Invalidate and stop any active or paused smart_live_mode session
    // so the next start_smart_live call re-initializes with the newly selected engine!
    {
        let mut state_guard = state.lock().await;
        if let Some(mut mode) = state_guard.smart_live_mode.take() {
            println!("[VOICE] STT engine switched to '{}' — terminating old live audio session", engine);
            mode.stop();
        }
    }

    // Persist to config file so the choice survives restarts
    let mut config = config::load_config().map_err(|e| e.to_string())?;
    config.settings.stt_engine = engine;
    config::save_config(&config).map_err(|e| e.to_string())?;
    Ok(())
}

/// List all registered STT engines with metadata (for settings UI)
#[tauri::command]
pub async fn list_stt_engines(
    _state: tauri::State<'_, Mutex<AppState>>,
) -> Result<serde_json::Value, String> {
    let mut engines = crate::voice::stt_engine::STT_REGISTRY.list_engines_info();
    let active = crate::voice::stt_engine::get_active_engine_name();

    for m in crate::model_registry::MODEL_REGISTRY.stt_models() {
        let name = format!("{}/{}", m.provider.as_str(), m.id);
        let display_name = format!("{} (CLOUD STT)", m.display_name);
        engines.push(crate::voice::stt_engine::STTEngineInfo {
            name,
            kind: crate::voice::stt_engine::EngineKind::CloudAPI,
            display_name,
            description: format!(
                "Dynamic cloud speech recognition model {} via {}",
                m.id,
                m.provider.as_str()
            ),
        });
    }

    Ok(serde_json::json!({
        "engines": engines,
        "active": active,
    }))
}

/// Get the currently active STT engine name
#[tauri::command]
pub async fn get_stt_engine() -> Result<String, String> {
    Ok(crate::voice::stt_engine::get_active_engine_name())
}

/// Get current voice mode: "hybrid", "offline", or "online"
#[tauri::command]
pub async fn get_voice_mode() -> Result<String, String> {
    let config = config::load_config().unwrap_or_default();
    let mode = config.settings.voice_mode.trim().to_lowercase();
    if mode.is_empty() {
        Ok("hybrid".to_string())
    } else {
        Ok(mode)
    }
}

/// Set voice mode: "hybrid", "offline", or "online".
/// Automatically routes STT/TTS engines to match constraints and resets live session.
#[tauri::command]
pub async fn set_voice_mode(
    mode: String,
    state: tauri::State<'_, Mutex<AppState>>,
) -> Result<(), String> {
    let normalized = mode.trim().to_lowercase();
    if normalized != "offline" && normalized != "online" && normalized != "hybrid" {
        return Err(format!(
            "Invalid voice mode '{}'. Must be 'offline', 'online', or 'hybrid'.",
            mode
        ));
    }

    let mut config = config::load_config().map_err(|e| e.to_string())?;
    config.settings.voice_mode = normalized.clone();

    // Map to corresponding STT engine
    let target_stt = match normalized.as_str() {
        "offline" => "windows-wvs",
        "online" => "whisper-api",
        _ => "adaptive-hybrid",
    };
    let _ = crate::voice::stt_engine::set_active_engine_name(target_stt);
    config.settings.stt_engine = target_stt.to_string();

    // Enforce offline TTS constraint
    if normalized == "offline" && (config.settings.tts_engine == "edge" || config.settings.tts_engine.contains('/')) {
        config.settings.tts_engine = "piper".to_string();
    }

    config::save_config(&config).map_err(|e| e.to_string())?;

    // Invalidate and terminate any running smart live session so new mode is applied cleanly
    {
        let mut state_guard = state.lock().await;
        if let Some(mut live_session) = state_guard.smart_live_mode.take() {
            println!(
                "[VOICE] Voice mode switched to '{}' — terminating old audio session",
                normalized
            );
            live_session.stop();
        }
    }

    println!("[VOICE] Successfully switched voice mode to '{}'", normalized);
    Ok(())
}

/// Persist STT routing/model configuration for future local/API engines.
#[tauri::command]
pub async fn set_stt_model_config(
    engine: Option<String>,
    model: Option<String>,
    model_path: Option<String>,
) -> Result<(), String> {
    let mut config = config::load_config().map_err(|e| e.to_string())?;

    if let Some(engine_name) = engine {
        crate::voice::stt_engine::set_active_engine_name(&engine_name)
            .map_err(|e| e.to_string())?;
        config.settings.stt_engine = engine_name;
    }

    if let Some(model_name) = model {
        config.settings.stt_model = model_name;
    }

    if let Some(path) = model_path {
        config.settings.stt_model_path = path;
    }

    config::save_config(&config).map_err(|e| e.to_string())?;
    Ok(())
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub struct LocalSTTModelInfo {
    pub name: String,
    pub path: String,
    pub is_active: bool,
}

fn has_model_weights_inside(dir: &std::path::Path) -> bool {
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_file() {
                let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("");
                if matches!(ext, "bin" | "onnx" | "pt" | "safetensors" | "gguf") {
                    return true;
                }
            }
        }
    }
    false
}

/// List available local STT model files in src-tauri/models/ or configured model path
#[tauri::command]
pub async fn get_local_stt_models() -> Result<Vec<LocalSTTModelInfo>, String> {
    let config = config::load_config().unwrap_or_default();
    let active_path = config.settings.stt_model_path.trim().to_string();
    let active_model_name = config.settings.stt_model.trim().to_string();

    let mut models = Vec::new();
    let mut search_dirs = Vec::new();
    search_dirs.push(std::path::PathBuf::from("src-tauri/models"));
    search_dirs.push(std::path::PathBuf::from("models"));
    if let Ok(cwd) = std::env::current_dir() {
        search_dirs.push(cwd.join("src-tauri/models"));
        search_dirs.push(cwd.join("models"));
    }

    let mut found_names = std::collections::HashSet::new();

    for dir in search_dirs {
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                let is_file = path.is_file();
                let is_dir = path.is_dir();

                if is_file || is_dir {
                    if let Some(name_os) = path.file_name() {
                        let name = name_os.to_string_lossy().to_string();
                        if name.starts_with('.') {
                            continue;
                        }

                        // Only consider valid model files or directories containing actual model weights
                        let is_valid_model = if is_file {
                            let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
                            matches!(ext, "bin" | "onnx" | "pt" | "safetensors" | "gguf")
                        } else {
                            has_model_weights_inside(&path)
                        };

                        if is_valid_model && !found_names.contains(&name) {
                            found_names.insert(name.clone());
                            let path_str = path.to_string_lossy().to_string();
                            let is_active = (!active_path.is_empty() && path_str == active_path)
                                || (!active_model_name.is_empty() && name == active_model_name);
                            models.push(LocalSTTModelInfo {
                                name,
                                path: path_str,
                                is_active,
                            });
                        }
                    }
                }
            }
        }
    }

    // Add active model if specified in config and not yet found in search directories
    if !active_path.is_empty() {
        let active_name = if !active_model_name.is_empty() {
            active_model_name.clone()
        } else {
            std::path::Path::new(&active_path)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(&active_path)
                .to_string()
        };

        if !found_names.contains(&active_name) {
            models.push(LocalSTTModelInfo {
                name: active_name,
                path: active_path,
                is_active: true,
            });
        }
    }

    Ok(models)
}

/// Import a local STT model file (.bin or .onnx) into src-tauri/models/ and activate it
#[tauri::command]
pub async fn import_stt_model_file(file_path: String) -> Result<LocalSTTModelInfo, String> {
    let source_path = std::path::Path::new(&file_path);
    if !source_path.exists() {
        return Err("Selected model file does not exist".to_string());
    }

    let file_name = source_path
        .file_name()
        .ok_or_else(|| "Invalid file path".to_string())?;

    // Create src-tauri/models directory if needed
    let models_dir = std::path::PathBuf::from("src-tauri/models");
    let _ = std::fs::create_dir_all(&models_dir);

    let dest_path = models_dir.join(file_name);
    if source_path != dest_path {
        std::fs::copy(source_path, &dest_path)
            .map_err(|e| format!("Failed to copy model file to models directory: {}", e))?;

        // Automatically copy any companion files (tokenizer.json, config.json, vocabulary.txt, etc.) if present in source folder
        if let Some(parent_dir) = source_path.parent() {
            for companion in &["tokenizer.json", "config.json", "vocabulary.txt", "tokenizer.model", "vocab.json", "merges.txt"] {
                let comp_source = parent_dir.join(companion);
                if comp_source.exists() && comp_source.is_file() {
                    let comp_dest = models_dir.join(companion);
                    let _ = std::fs::copy(&comp_source, &comp_dest);
                }
            }
        }
    }

    let dest_path_str = dest_path.to_string_lossy().to_string();
    let model_name_str = file_name.to_string_lossy().to_string();

    // Update config
    let mut config = config::load_config().map_err(|e| e.to_string())?;
    config.settings.stt_model_path = dest_path_str.clone();
    config.settings.stt_model = model_name_str.clone();
    config::save_config(&config).map_err(|e| e.to_string())?;

    Ok(LocalSTTModelInfo {
        name: model_name_str,
        path: dest_path_str,
        is_active: true,
    })
}

/// Set TTS speaking speed
#[tauri::command]
pub async fn set_tts_speed(
    _state: tauri::State<'_, Mutex<AppState>>,
    speed: f32,
) -> Result<(), String> {
    let mut config = config::load_config().map_err(|e| e.to_string())?;
    config.settings.tts_speed = speed;
    config::save_config(&config).map_err(|e| e.to_string())?;

    Ok(())
}

/// Start smart live mode with continuous mic capture for barge-in detection
#[tauri::command]
pub async fn start_smart_live(
    app: tauri::AppHandle,
    state: tauri::State<'_, Mutex<AppState>>,
    engine: Option<String>,
) -> Result<(), String> {
    crate::security::license_manager::require_active_license()?;

    let desired_engine = if let Some(ref req_eng) = engine {
        let trimmed = req_eng.trim();
        if !trimmed.is_empty() {
            let _ = crate::voice::stt_engine::set_active_engine_name(trimmed);
        }
        crate::voice::stt_engine::get_active_engine_name()
    } else {
        crate::voice::stt_engine::get_active_engine_name()
    };

    let mut state = state.lock().await;

    // Check if running smart_live_mode exists and matches the desired engine
    if let Some(ref mut mode) = state.smart_live_mode {
        if mode.is_running() && mode.active_engine() == desired_engine {
            if mode.is_paused() {
                println!("[SMART_LIVE] Resuming paused smart live mode for '{}' (instant restart)...", desired_engine);
                mode.resume();

                // Resume voice orchestrator session
                if let Err(e) = state.voice.start_session() {
                    return Err(format!("Failed to resume voice session: {}", e));
                }

                crate::assistant_state::update_state(&app, |s| {
                    s.live_mode_active = true;
                });
                return Ok(());
            } else {
                println!("[SMART_LIVE] Smart live mode already running with engine '{}'", desired_engine);
                return Ok(());
            }
        } else {
            // Engine changed or not running: stop old mode cleanly
            println!(
                "[SMART_LIVE] Pipeline engine mismatch (running='{}', requested='{}') — stopping previous session",
                mode.active_engine(),
                desired_engine
            );
            mode.stop();
            state.smart_live_mode = None;
        }
    }

    println!("[SMART_LIVE] Starting smart live mode with engine '{}' (full initialization)...", desired_engine);

    // Generate a fresh session ID for this live mode run
    crate::execution_context::new_session();

    let echo_canceller = state.echo_canceller.clone();

    // V4-OPTIMIZE: Atomic session start BEFORE mic thread begins
    // Ensures Orchestrator is in Listening state before any events arrive
    if let Err(e) = state.voice.start_session() {
        return Err(format!("Failed to initialize voice session: {}", e));
    }

    // Initialize persistent Piper process if selected in settings
    // This is idempotent — won't spawn a second process if already running
    if let Err(e) = state.voice.start_persistent_tts() {
        tracing::warn!("[SMART_LIVE] Failed to start persistent TTS: {}", e);
    }

    match smart_live::SmartLiveMode::start(
        app.clone(),
        echo_canceller,
        (*state.voice_telemetry).clone(),
    )
    .await
    {
        Ok(mode) => {
            println!("[SMART_LIVE] Started successfully with engine '{}'!", mode.active_engine());
            state.smart_live_mode = Some(mode);
            crate::assistant_state::update_state(&app, |s| {
                s.live_mode_active = true;
            });
            Ok(())
        }
        Err(e) => {
            eprintln!("[SMART_LIVE] Failed to start: {}", e);
            Err(format!("Failed to start smart live: {}", e))
        }
    }
}

/// Stop smart live mode (pause instead of full teardown for instant restart)
#[tauri::command]
pub async fn stop_smart_live(
    app: tauri::AppHandle,
    state: tauri::State<'_, Mutex<AppState>>,
) -> Result<(), String> {
    let state = state.lock().await;

    // OPTIMIZE: Pause instead of destroying — keeps cpal stream, STT worker,
    // VAD, and resamplers alive for instant resume on next start_smart_live.
    if let Some(ref mode) = state.smart_live_mode {
        if mode.is_running() {
            mode.pause();
            println!("[SMART_LIVE] Paused (resources preserved for instant restart).");
        }
    }

    // DON'T stop persistent TTS — keep Piper process alive across toggles.
    // It will be cleaned up on app exit via Drop.

    crate::assistant_state::update_state(&app, |s| {
        s.live_mode_active = false;
    });
    Ok(())
}

// ============== Wake Word Commands ==============

/// Start background wake word listener
#[tauri::command]
pub async fn start_wake_listener(
    app: tauri::AppHandle,
    state_handle: tauri::State<'_, Mutex<AppState>>,
) -> Result<serde_json::Value, String> {
    use crate::config::load_config;
    use crate::wake_word::{WakeWordListener, WAKE_LISTENER};

    println!("[WAKE_WORD] START_WAKE_LISTENER COMMAND CALLED");

    let state = state_handle.lock().await;

    // Check if already running
    {
        let listener = WAKE_LISTENER.lock().map_err(|e| {
            println!("[WAKE_WORD] Lock error: {}", e);
            e.to_string()
        })?;
        if listener.is_some() {
            println!("[WAKE_WORD] Already running, returning");
            return Ok(serde_json::json!({
                "success": false,
                "message": "Wake listener already running"
            }));
        }
    }

    // V4: Start background wake word listener
    println!("[WAKE_WORD] Starting listener...");
    let listener = wake_word::WakeWordListener::start(app.clone()).map_err(|e| {
        println!("[WAKE_WORD] Listener start error: {}", e);
        e.to_string()
    })?;

    {
        let mut lock = WAKE_LISTENER.lock().map_err(|e| e.to_string())?;
        *lock = Some(listener);
    }

    println!("[WAKE_WORD] Listener started via command - SUCCESS");

    Ok(serde_json::json!({
        "success": true,
        "message": "Wake word listener started"
    }))
}

/// Stop wake word listener
#[tauri::command]
pub async fn stop_wake_listener() -> Result<serde_json::Value, String> {
    use crate::wake_word::WAKE_LISTENER;

    let mut lock = WAKE_LISTENER.lock().map_err(|e| e.to_string())?;

    if let Some(mut listener) = lock.take() {
        listener.stop();
        println!("[WAKE_WORD] Listener stopped via command");
        Ok(serde_json::json!({
            "success": true,
            "message": "Wake word listener stopped"
        }))
    } else {
        Ok(serde_json::json!({
            "success": false,
            "message": "No wake listener running"
        }))
    }
}

/// Set custom wake phrase
#[tauri::command]
pub async fn set_wake_phrase(phrase: String) -> Result<serde_json::Value, String> {
    use crate::wake_word::WAKE_LISTENER;

    let lock = WAKE_LISTENER.lock().map_err(|e| e.to_string())?;

    if let Some(listener) = lock.as_ref() {
        listener.set_phrase(phrase.clone());
        Ok(serde_json::json!({
            "success": true,
            "message": format!("Wake phrase set to: {}", phrase)
        }))
    } else {
        Err("Wake listener not running".to_string())
    }
}

/// Pause wake detection (during TTS)
#[tauri::command]
pub async fn pause_wake_listener() -> Result<serde_json::Value, String> {
    use crate::wake_word::WAKE_LISTENER;

    let lock = WAKE_LISTENER.lock().map_err(|e| e.to_string())?;

    if let Some(listener) = lock.as_ref() {
        listener.pause();
        Ok(serde_json::json!({
            "success": true,
            "message": "Wake listener paused"
        }))
    } else {
        Ok(serde_json::json!({
            "success": false,
            "message": "No wake listener running"
        }))
    }
}

/// Resume wake detection
#[tauri::command]
pub async fn resume_wake_listener() -> Result<serde_json::Value, String> {
    use crate::wake_word::WAKE_LISTENER;

    let lock = WAKE_LISTENER.lock().map_err(|e| e.to_string())?;

    if let Some(listener) = lock.as_ref() {
        listener.resume();
        Ok(serde_json::json!({
            "success": true,
            "message": "Wake listener resumed"
        }))
    } else {
        Ok(serde_json::json!({
            "success": false,
            "message": "No wake listener running"
        }))
    }
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct ImportResult {
    pub success: bool,
    pub imported_voices: Vec<String>,
    pub warnings: Vec<String>,
}

fn collect_importable_files(
    dir: &std::path::Path,
    out: &mut Vec<std::path::PathBuf>,
    depth: usize,
) {
    if depth > 3 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_importable_files(&path, out, depth + 1);
        } else {
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_lowercase();
            if ext == "onnx" || ext == "json" {
                out.push(path);
            }
        }
    }
}

#[tauri::command]
pub async fn import_piper_voices(
    app: tauri::AppHandle,
    paths: Vec<String>,
) -> Result<ImportResult, String> {
    let active_dir = crate::piper_support::resolve_piper_dir(Some(&app));
    let active_voices_dir = active_dir.join("voices");

    // CARGO_MANIFEST_DIR path for dev mode
    let manifest_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("piper")
        .join("voices");
    let manifest_dir_exists = manifest_dir.exists() && manifest_dir.is_dir();

    // Ensure active voices directory exists
    if !active_voices_dir.exists() {
        std::fs::create_dir_all(&active_voices_dir)
            .map_err(|e| format!("Failed to create voices directory in active path: {}", e))?;
    }

    let mut imported_voices = Vec::new();
    let mut warnings = Vec::new();

    // Flatten directories in the input paths
    let mut files_to_process = Vec::new();
    for p in paths {
        let path = std::path::PathBuf::from(&p);
        if !path.exists() {
            warnings.push(format!("Path does not exist: {}", p));
            continue;
        }
        if path.is_dir() {
            collect_importable_files(&path, &mut files_to_process, 0);
        } else {
            files_to_process.push(path);
        }
    }

    if files_to_process.is_empty() {
        return Ok(ImportResult {
            success: false,
            imported_voices,
            warnings: vec!["No files found to import.".to_string()],
        });
    }

    for file_path in files_to_process {
        let ext = file_path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();
        let file_name = match file_path.file_name().and_then(|n| n.to_str()) {
            Some(n) => n,
            None => continue,
        };

        if ext == "onnx" {
            let voice_name = file_path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or(file_name);

            // Check if corresponding JSON config is next to it
            // Try .onnx.json first, then .json
            let mut json_source = file_path.with_extension("onnx.json");
            if !json_source.exists() {
                json_source = file_path.with_extension("json");
            }

            // Copy ONNX file to active path
            let active_dest_onnx = active_voices_dir.join(file_name);
            if let Err(e) = std::fs::copy(&file_path, &active_dest_onnx) {
                warnings.push(format!(
                    "Failed to copy model {} to active path: {}",
                    file_name, e
                ));
                continue;
            }

            // Copy ONNX file to manifest path for dev mode if it exists
            if manifest_dir_exists {
                let manifest_dest_onnx = manifest_dir.join(file_name);
                let _ = std::fs::copy(&file_path, &manifest_dest_onnx);
            }

            if !imported_voices.contains(&voice_name.to_string()) {
                imported_voices.push(voice_name.to_string());
            }

            // Handle json config file if exists
            if json_source.exists() {
                let json_name = format!("{}.onnx.json", voice_name);
                let active_dest_json = active_voices_dir.join(&json_name);
                let _ = std::fs::copy(&json_source, &active_dest_json);

                if manifest_dir_exists {
                    let manifest_dest_json = manifest_dir.join(&json_name);
                    let _ = std::fs::copy(&json_source, &manifest_dest_json);
                }
            } else {
                warnings.push(format!(
                    "Model '{}' imported, but its JSON config was not found. Default settings will be used.",
                    voice_name
                ));
            }
        } else if ext == "json" {
            // Find what the voice name should be
            let voice_name = if file_name.ends_with(".onnx.json") {
                &file_name[..file_name.len() - 10]
            } else {
                file_path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or(file_name)
            };

            let json_dest_name = format!("{}.onnx.json", voice_name);

            // Check if corresponding model is next to it
            let onnx_source = file_path.with_file_name(format!("{}.onnx", voice_name));

            // Copy JSON file to active path
            let active_dest_json = active_voices_dir.join(&json_dest_name);
            if let Err(e) = std::fs::copy(&file_path, &active_dest_json) {
                warnings.push(format!(
                    "Failed to copy JSON {} to active path: {}",
                    file_name, e
                ));
                continue;
            }

            // Copy JSON file to manifest path for dev mode if it exists
            if manifest_dir_exists {
                let manifest_dest_json = manifest_dir.join(&json_dest_name);
                let _ = std::fs::copy(&file_path, &manifest_dest_json);
            }

            if !onnx_source.exists() {
                warnings.push(format!(
                    "Config file '{}' imported, but its corresponding model file '{}.onnx' was not found.",
                    json_dest_name, voice_name
                ));
            } else {
                let model_name = format!("{}.onnx", voice_name);
                let active_dest_onnx = active_voices_dir.join(&model_name);
                if !active_dest_onnx.exists() {
                    let _ = std::fs::copy(&onnx_source, &active_dest_onnx);
                    if manifest_dir_exists {
                        let manifest_dest_onnx = manifest_dir.join(&model_name);
                        let _ = std::fs::copy(&onnx_source, &manifest_dest_onnx);
                    }
                    if !imported_voices.contains(&voice_name.to_string()) {
                        imported_voices.push(voice_name.to_string());
                    }
                }
            }
        }
    }

    if !imported_voices.is_empty() {
        *AVAILABLE_VOICES_CACHE.write() = None;
    }

    Ok(ImportResult {
        success: true,
        imported_voices,
        warnings,
    })
}
