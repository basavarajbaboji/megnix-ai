// Voice Orchestrator - Central Event-Driven Controller
// This is the brain of the voice system
// All subsystems communicate through VoiceEvent messages
// FULL-DUPLEX: mic stays active during all states, AEC handles echo

use crate::audio::{AudioCapture, AudioPlayback};
use crate::voice::piper_tts::PiperTts;
use crate::voice_events::VoiceEvent;
use crate::voice_state::VoiceState;

// removed text_filter
use crate::voice_constants;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use tauri::{AppHandle, Emitter};
use tokio::sync::mpsc::{channel, Receiver, Sender};
// M3: Removed whisper_worker (using browser STT)
// use crate::whisper_worker;
use parking_lot::RwLock;

use crate::voice::tts_native::NativeTts;
use once_cell::sync::Lazy;

pub static EDGE_VOICE_CACHE: Lazy<Arc<RwLock<Option<Vec<msedge_tts::voice::Voice>>>>> =
    Lazy::new(|| Arc::new(RwLock::new(None)));

pub fn get_cached_edge_voices() -> anyhow::Result<Vec<msedge_tts::voice::Voice>> {
    if let Some(ref cached) = *EDGE_VOICE_CACHE.read() {
        return Ok(cached.clone());
    }
    let voices = match msedge_tts::voice::get_voices_list() {
        Ok(v) if !v.is_empty() => v,
        Ok(_) | Err(_) => {
            let fallback_json = r#"[
                {"Name":"Microsoft Server Speech Text to Speech Voice (en-US, AriaNeural)","ShortName":"en-US-AriaNeural","Gender":"Female","Locale":"en-US","SuggestedCodec":"audio-24khz-48kbitrate-mono-mp3","FriendlyName":"Microsoft Aria Online (Natural) - English (United States)","Status":"GA"},
                {"Name":"Microsoft Server Speech Text to Speech Voice (en-US, GuyNeural)","ShortName":"en-US-GuyNeural","Gender":"Male","Locale":"en-US","SuggestedCodec":"audio-24khz-48kbitrate-mono-mp3","FriendlyName":"Microsoft Guy Online (Natural) - English (United States)","Status":"GA"},
                {"Name":"Microsoft Server Speech Text to Speech Voice (en-US, JennyNeural)","ShortName":"en-US-JennyNeural","Gender":"Female","Locale":"en-US","SuggestedCodec":"audio-24khz-48kbitrate-mono-mp3","FriendlyName":"Microsoft Jenny Online (Natural) - English (United States)","Status":"GA"},
                {"Name":"Microsoft Server Speech Text to Speech Voice (en-US, ChristopherNeural)","ShortName":"en-US-ChristopherNeural","Gender":"Male","Locale":"en-US","SuggestedCodec":"audio-24khz-48kbitrate-mono-mp3","FriendlyName":"Microsoft Christopher Online (Natural) - English (United States)","Status":"GA"},
                {"Name":"Microsoft Server Speech Text to Speech Voice (en-GB, SoniaNeural)","ShortName":"en-GB-SoniaNeural","Gender":"Female","Locale":"en-GB","SuggestedCodec":"audio-24khz-48kbitrate-mono-mp3","FriendlyName":"Microsoft Sonia Online (Natural) - English (United Kingdom)","Status":"GA"},
                {"Name":"Microsoft Server Speech Text to Speech Voice (en-GB, RyanNeural)","ShortName":"en-GB-RyanNeural","Gender":"Male","Locale":"en-GB","SuggestedCodec":"audio-24khz-48kbitrate-mono-mp3","FriendlyName":"Microsoft Ryan Online (Natural) - English (United Kingdom)","Status":"GA"},
                {"Name":"Microsoft Server Speech Text to Speech Voice (en-IN, NeerjaNeural)","ShortName":"en-IN-NeerjaNeural","Gender":"Female","Locale":"en-IN","SuggestedCodec":"audio-24khz-48kbitrate-mono-mp3","FriendlyName":"Microsoft Neerja Online (Natural) - English (India)","Status":"GA"},
                {"Name":"Microsoft Server Speech Text to Speech Voice (en-IN, PrabhatNeural)","ShortName":"en-IN-PrabhatNeural","Gender":"Male","Locale":"en-IN","SuggestedCodec":"audio-24khz-48kbitrate-mono-mp3","FriendlyName":"Microsoft Prabhat Online (Natural) - English (India)","Status":"GA"},
                {"Name":"Microsoft Server Speech Text to Speech Voice (hi-IN, SwaraNeural)","ShortName":"hi-IN-SwaraNeural","Gender":"Female","Locale":"hi-IN","SuggestedCodec":"audio-24khz-48kbitrate-mono-mp3","FriendlyName":"Microsoft Swara Online (Natural) - Hindi (India)","Status":"GA"},
                {"Name":"Microsoft Server Speech Text to Speech Voice (hi-IN, MadhurNeural)","ShortName":"hi-IN-MadhurNeural","Gender":"Male","Locale":"hi-IN","SuggestedCodec":"audio-24khz-48kbitrate-mono-mp3","FriendlyName":"Microsoft Madhur Online (Natural) - Hindi (India)","Status":"GA"}
            ]"#;
            serde_json::from_str(fallback_json).unwrap_or_default()
        }
    };
    *EDGE_VOICE_CACHE.write() = Some(voices.clone());
    Ok(voices)
}

/// Voice Orchestrator - handles state machine and event routing
#[derive(Clone)]
pub struct VoiceOrchestrator {
    state: Arc<RwLock<VoiceState>>,
    // Priority-separated event queues: control events never dropped
    control_tx: Sender<VoiceEvent>,
    data_tx: Sender<VoiceEvent>,
    control_rx: Arc<RwLock<Option<Receiver<VoiceEvent>>>>,
    data_rx: Arc<RwLock<Option<Receiver<VoiceEvent>>>>,
    tts: Arc<RwLock<Arc<PiperTts>>>,
    audio: Arc<AudioCapture>,
    audio_output: Arc<AudioPlayback>, // Interruptible audio output

    app_handle: Arc<RwLock<Option<AppHandle>>>,
    current_session_id: Arc<AtomicU64>, // Session invalidation
    current_turn_id: Arc<AtomicU64>,    // Per-response turn tracking
    pending_user_input: Arc<RwLock<Option<String>>>, // Full-duplex: queued user speech during TTS
    native_tts: Arc<RwLock<Option<Arc<NativeTts>>>>,
}

impl VoiceOrchestrator {
    pub fn new(app: Option<AppHandle>, session_id: Arc<AtomicU64>) -> anyhow::Result<Self> {
        let (control_tx, control_rx) = channel(voice_constants::CONTROL_QUEUE_CAPACITY);
        let (data_tx, data_rx) = channel(voice_constants::DATA_QUEUE_CAPACITY);

        let audio_output = Arc::new(AudioPlayback::new());
        let tts = Arc::new(RwLock::new(Arc::new(PiperTts::new(
            app.clone(),
            audio_output.clone(),
        )?)));
        let native_tts = Arc::new(RwLock::new(None));

        Ok(Self {
            state: Arc::new(RwLock::new(VoiceState::Idle)),
            control_tx,
            data_tx,
            control_rx: Arc::new(RwLock::new(Some(control_rx))),
            data_rx: Arc::new(RwLock::new(Some(data_rx))),
            tts,
            audio: Arc::new(AudioCapture::new()?),
            audio_output,
            app_handle: Arc::new(RwLock::new(app)),
            current_session_id: session_id,
            current_turn_id: Arc::new(AtomicU64::new(0)),
            pending_user_input: Arc::new(RwLock::new(None)),
            native_tts,
        })
    }

    /// Increment session ID (invalidates all in-flight STT/TTS results)
    pub fn increment_session_id(&self) -> u64 {
        let id = self.current_session_id.fetch_add(1, Ordering::SeqCst) + 1;
        println!("[ORCHESTRATOR] Session ID incremented to {}", id);
        id
    }

    pub fn set_app_handle(&self, handle: AppHandle) {
        *self.app_handle.write() = Some(handle);
    }

    pub fn set_native_tts(&self, native_tts: Option<Arc<NativeTts>>) {
        *self.native_tts.write() = native_tts;
    }

    /// Get current state
    pub fn get_state(&self) -> VoiceState {
        *self.state.read()
    }

    /// Set local STT worker channel (Removed in M3)
    pub fn set_local_stt_tx(&self, _tx: std::sync::mpsc::SyncSender<()>) {
        // *self.local_stt_tx.write() = Some(tx);
    }

    /// Send an event into the orchestrator
    /// Routes to control queue (guaranteed) or data queue (droppable)
    pub fn send_event(&self, event: VoiceEvent) {
        match &event {
            // Critical events → control queue, never silently dropped
            VoiceEvent::StopSession | VoiceEvent::UserInterrupt | VoiceEvent::Error(_) => {
                if let Err(e) = self.control_tx.try_send(event) {
                    // StopSession MUST NOT be dropped — blocking fallback
                    tracing::error!("Control event failed to send: {} — using blocking", e);
                    let tx = self.control_tx.clone();
                    let evt = e.into_inner();
                    tauri::async_runtime::spawn(async move {
                        let _ = tx.send(evt).await;
                    });
                }
            }
            // Data events → data queue, droppable under backpressure
            _ => {
                if let Err(_) = self.data_tx.try_send(event) {
                    // AudioData drop is safe — next frame will arrive
                }
            }
        }
    }

    /// Start the event loop (runs in background)
    /// Priority-biased: control events always processed before data events
    pub fn start_event_loop(&self) {
        let control_rx_opt = self.control_rx.write().take();
        let data_rx_opt = self.data_rx.write().take();

        if control_rx_opt.is_none() || data_rx_opt.is_none() {
            println!("[ORCHESTRATOR] Event loop already running or consumed");
            return;
        }
        let mut control_rx = control_rx_opt.unwrap();
        let mut data_rx = data_rx_opt.unwrap();
        let orchestrator = self.clone();

        println!("[ORCHESTRATOR] Event loop started (priority-biased)");

        tauri::async_runtime::spawn(async move {
            loop {
                // biased: always check control queue first
                tokio::select! {
                    biased;
                    Some(event) = control_rx.recv() => {
                        orchestrator.handle_event(event).await;
                    }
                    Some(event) = data_rx.recv() => {
                        orchestrator.handle_event(event).await;
                    }
                    else => break,
                }
            }
            println!("[ORCHESTRATOR] Event loop stopped");
        });
    }

    /// Handle a single event based on current state
    async fn handle_event(&self, event: VoiceEvent) {
        let current_state = self.get_state();
        println!("[ORCHESTRATOR] {} + {} ->", current_state, event.name());

        match (&current_state, event) {
            // ==================== IDLE ====================
            (VoiceState::Idle, VoiceEvent::StartSession) => {
                println!("[ORCHESTRATOR] Starting Session (SmartLive owns real-time mic pipeline)...");
                self.transition_to(VoiceState::Listening);

                // Notify legacy audio handle (no-op compatibility)
                let _ = self.audio.start_with_vad();
            }

            // (Removed redundant Idle/Listening interrupt recovery to prevent session churn)

            // ==================== LISTENING ====================
            (VoiceState::Listening, VoiceEvent::UserSpeechStart) => {
                // User started talking - just log, stay in Listening
                println!("[ORCHESTRATOR] User speech detected");
            }

            (VoiceState::Listening, VoiceEvent::UserSpeechEnd(text)) => {
                // Full-duplex: AEC cleans echo, TextFilter handles residuals
                println!("[ORCHESTRATOR] User said: {}", crate::safe_truncate_str(&text, 50));
                self.transition_to(VoiceState::Thinking);
                // LLM triggering is currently external (Stage 1 logic)
                // In future, we can trigger LLM backend here directly
            }

            // ==================== THINKING ====================
            (VoiceState::Thinking, VoiceEvent::LLMReplyChunk(chunk)) => {
                // Streaming chunk
                println!(
                    "[ORCHESTRATOR] LLM chunk: {}...",
                    crate::safe_truncate_str(&chunk, 30)
                );
            }

            (VoiceState::Thinking, VoiceEvent::LLMReplyDone(full_response)) => {
                println!("[ORCHESTRATOR] LLM done, starting TTS");

                // FULL-DUPLEX: mic stays active, AEC handles echo cancellation
                // No more self.audio.stop() — session-scoped mic lifetime
                println!("[ORCHESTRATOR] Full-duplex: mic continues during TTS (AEC active)");

                // Bump turn ID for this response
                self.current_turn_id.fetch_add(1, Ordering::SeqCst);

                self.transition_to(VoiceState::Speaking);

                let orchestrator_clone = self.clone();
                let response = full_response.clone();

                // Spawn blocking TTS task using Unified TTS dispatcher
                tokio::task::spawn_blocking(move || {
                    orchestrator_clone.send_event(VoiceEvent::TTSStart);
                    if let Err(e) = orchestrator_clone.speak_unified(&response, None, None) {
                        println!(
                            "[ORCHESTRATOR] [Session {}] TTS error: {}",
                            orchestrator_clone.current_session_id.load(Ordering::SeqCst),
                            e
                        );
                        orchestrator_clone.send_event(VoiceEvent::Error(e.to_string()));
                    }
                    orchestrator_clone.send_event(VoiceEvent::TTSDone);
                });
            }

            // ==================== SPEAKING ====================
            (VoiceState::Speaking, VoiceEvent::TTSDone) => {
                println!("[ORCHESTRATOR] TTS finished, back to listening");
                self.transition_to(VoiceState::Listening);

                // FULL-DUPLEX: mic was never stopped, no resume needed
                // Check if user spoke during TTS (overlapped input)
                if let Some(input) = self.pending_user_input.write().take() {
                    println!(
                        "[ORCHESTRATOR] Processing queued user input from during TTS: {}",
                        crate::safe_truncate_str(&input, 50)
                    );
                    self.send_event(VoiceEvent::UserSpeechEnd(input));
                }
            }

            // FULL-DUPLEX: Handle user speech detected DURING TTS playback
            (VoiceState::Speaking, VoiceEvent::UserSpeechEnd(text)) => {
                println!(
                    "[ORCHESTRATOR] Full-duplex: speech detected during TTS: {}",
                    crate::safe_truncate_str(&text, 50)
                );
                if self.get_state() == VoiceState::Speaking {
                    *self.pending_user_input.write() = Some(text);
                    self.send_event(VoiceEvent::UserInterrupt);
                }
            }

            (VoiceState::Speaking, VoiceEvent::UserInterrupt) => {
                // IDEMPOTENT GUARD: double-check state inside handler to prevent race corruption
                if self.get_state() != VoiceState::Speaking {
                    tracing::debug!(
                        "[ORCHESTRATOR] Ignoring stale interrupt (race: no longer Speaking)"
                    );
                    return;
                }

                // BARGE-IN: Instant silence + session invalidation
                println!("[ORCHESTRATOR] User interrupted! Executing barge-in...");

                // 1. Audio: instant silence via interrupt flag
                self.audio_output.interrupt();

                // 2. Logic: bump session ID to invalidate old tokens
                let old_session = self.current_session_id.fetch_add(1, Ordering::SeqCst);
                println!(
                    "[ORCHESTRATOR] Session {} invalidated, now {}",
                    old_session,
                    old_session + 1
                );

                // 3. Stop active TTS (Native) using the NEW session ID
                let tts = self.tts.read().clone();
                let _ = tts.stop(old_session + 1);

                // 4. Transition back to listening
                self.transition_to(VoiceState::Listening);

                // 5. FULL-DUPLEX: mic was never stopped — no resume needed
                // Process any queued user speech from overlapped input
                if let Some(input) = self.pending_user_input.write().take() {
                    println!(
                        "[ORCHESTRATOR] Auto-processing barge-in speech: {}",
                        crate::safe_truncate_str(&input, 50)
                    );
                    self.send_event(VoiceEvent::UserSpeechEnd(input));
                }
            }

            // Gated fallthrough for UserInterrupt: ignore in all other states (Idle, Listening, Thinking)
            (_, VoiceEvent::UserInterrupt) => {
                tracing::debug!(state = ?current_state, "[ORCHESTRATOR] Ignoring interrupt — not Speaking");
            }

            // ==================== GLOBAL HANDLERS ====================
            (_, VoiceEvent::StopSession) => {
                println!("[ORCHESTRATOR] Deterministic shutdown...");
                // 1. Invalidate session (prevents stale events)
                let session_id = self.current_session_id.load(Ordering::SeqCst);
                // 2. Stop TTS
                let tts = self.tts.read().clone();
                let _ = tts.stop(session_id);
                // 3. Stop audio capture
                self.audio.stop();
                // 4. Stop audio output
                self.audio_output.shutdown();
                *self.pending_user_input.write() = None;
                self.current_turn_id.store(0, Ordering::SeqCst);

                // 6. Transition last (after all cleanup)
                self.transition_to(VoiceState::Idle);

                // 7. V4-3: Global SeqCst fence to ensure all cleanup is visible system-wide
                std::sync::atomic::fence(Ordering::SeqCst);
            }

            (_, VoiceEvent::Error(e)) => {
                println!("[ORCHESTRATOR] Error: {}", e);
            }

            // ============ STT Data (Full-Duplex: process in all active states) ============
            (state, VoiceEvent::AudioData(_samples)) if state.should_process_stt() => {
                // STT data processing is managed via the pluggable STTWorker / STT_REGISTRY pipeline
            }
            // Ignore audio data in idle/non-active states
            (_, VoiceEvent::AudioData(_)) => {}

            // Ignore events that don't match current state
            (state, event) => {
                // Reduce noise - optional logging
                // println!("[ORCHESTRATOR] Ignored: {:?} in state {:?}", event.name(), state);
            }
        }
    }

    /// Transition to a new state and emit to frontend
    /// Validates transition against state machine rules
    fn transition_to(&self, new_state: VoiceState) {
        let old_state = *self.state.read();
        // Block illegal transitions
        if !VoiceState::is_valid_transition(old_state, new_state) {
            tracing::error!(from = %old_state, to = %new_state, "[ORCHESTRATOR] ILLEGAL transition blocked");
            return;
        }
        if old_state != new_state {
            println!("[ORCHESTRATOR] State: {} -> {}", old_state, new_state);
            *self.state.write() = new_state;

            // Emit to frontend (for UI)
            if let Some(ref handle) = *self.app_handle.read() {
                let state = new_state.as_str();
                let _ = handle.emit("voice-state-change", state);
                let _ = handle.emit("live-state-change", state);
            }
        }
    }

    fn emit_to_frontend(&self, event: &str, payload: &str) {
        if let Some(ref handle) = *self.app_handle.read() {
            let _ = handle.emit(event, payload);
        }
    }

    // ============ Public API ============

    /// Start a voice session
    pub fn start_session(&self) -> anyhow::Result<()> {
        // Ensure event loop is started.
        // Note: start_event_loop() must be called externally (e.g. in lib.rs setup).
        // But for safety, we can try starting it if not started?
        // No, `event_rx` is moved. We can't check easily without lock.
        // We assume lib.rs calls start_event_loop().

        self.send_event(VoiceEvent::StartSession);
        Ok(())
    }

    /// Stop the voice session
    pub fn stop_session(&self) -> anyhow::Result<()> {
        self.send_event(VoiceEvent::StopSession);
        Ok(())
    }

    /// Call when user speech is complete (from STT)
    pub fn on_user_speech(&self, text: String) {
        self.send_event(VoiceEvent::UserSpeechEnd(text));
    }

    /// Call when LLM response is ready
    pub fn on_llm_response(&self, text: String) {
        self.send_event(VoiceEvent::LLMReplyDone(text));
    }

    /// Call to trigger interrupt (from VAD in Stage 2)
    pub fn trigger_interrupt(&self) {
        self.send_event(VoiceEvent::UserInterrupt);
    }

    /// Interrupt active audio output immediately across all engines
    pub fn interrupt_audio(&self) {
        self.audio_output.interrupt();
    }

    /// Stop TTS immediately for a specific session
    pub fn stop_tts(&self, session_id: u64) -> anyhow::Result<()> {
        let tts = self.tts.read().clone();
        let _ = tts.stop(session_id);
        self.interrupt_audio();
        Ok(())
    }

    /// External state transition callback (from Web TTS or external commands)
    pub fn transition_to_external(&self, new_state: VoiceState) {
        self.transition_to(new_state);
    }
}

fn split_text_into_chunks(text: &str) -> Vec<String> {
    let mut raw_chunks = Vec::new();
    let mut current_chunk = String::new();

    let abbreviations = [
        "mr.", "mrs.", "dr.", "prof.", "sr.", "jr.", "vs.", "e.g.", "i.e.", "u.s.", "st.",
    ];

    let words: Vec<&str> = text.split_whitespace().collect();
    for word in words {
        current_chunk.push_str(word);
        current_chunk.push(' ');

        let lower = word.to_lowercase();
        let is_abbrev = abbreviations
            .iter()
            .any(|&ab| lower == ab || lower.ends_with(ab));

        let ends_with_delimiter = (word.ends_with('.')
            && !is_abbrev
            && !word
                .chars()
                .take(word.len().saturating_sub(1))
                .all(|c| c.is_numeric()))
            || word.ends_with('?')
            || word.ends_with('!')
            || word.ends_with(';')
            || word.ends_with(':')
            || (word.ends_with(',') && current_chunk.len() > 35);

        if ends_with_delimiter || current_chunk.len() > 120 {
            let trimmed = current_chunk.trim().to_string();
            if !trimmed.is_empty() {
                raw_chunks.push(trimmed);
            }
            current_chunk.clear();
        }
    }

    let remaining = current_chunk.trim().to_string();
    if !remaining.is_empty() {
        raw_chunks.push(remaining);
    }

    if raw_chunks.is_empty() && !text.trim().is_empty() {
        raw_chunks.push(text.trim().to_string());
    }

    // Smart Short-Chunk Merging (<30 chars / <5 words threshold)
    // Merges micro-sentences (e.g. "I am ready.", "Hello.", "Okay.") into the next chunk
    let mut merged_chunks = Vec::new();
    let mut buffer = String::new();

    for chunk in raw_chunks {
        if !buffer.is_empty() {
            buffer.push(' ');
        }
        buffer.push_str(&chunk);

        if buffer.len() >= 30 || buffer.split_whitespace().count() >= 5 {
            merged_chunks.push(buffer.clone());
            buffer.clear();
        }
    }

    if !buffer.is_empty() {
        if let Some(last) = merged_chunks.last_mut() {
            last.push(' ');
            last.push_str(&buffer);
        } else {
            merged_chunks.push(buffer);
        }
    }

    merged_chunks
}

fn resolve_edge_voice<'a>(
    voices: &'a [msedge_tts::voice::Voice],
    selected_voice: &str,
) -> anyhow::Result<&'a msedge_tts::voice::Voice> {
    if voices.is_empty() {
        anyhow::bail!("No Edge TTS voices available in list");
    }

    let clean_key = |s: &str| -> String {
        s.chars()
            .filter(|c| c.is_alphanumeric())
            .collect::<String>()
            .to_lowercase()
    };

    let clean_target = clean_key(selected_voice);

    // 1. Direct exact or substring matching on short_name, name, or friendly_name
    if !clean_target.is_empty() {
        if let Some(matched) = voices.iter().find(|v| {
            let clean_sname = v.short_name.as_deref().map(clean_key).unwrap_or_default();
            let clean_name = clean_key(&v.name);
            let clean_fname = v.friendly_name.as_deref().map(clean_key).unwrap_or_default();

            clean_sname == clean_target
                || clean_name == clean_target
                || clean_fname == clean_target
                || (!clean_sname.is_empty()
                    && (clean_target.contains(&clean_sname) || clean_sname.contains(&clean_target)))
                || (!clean_name.is_empty()
                    && (clean_target.contains(&clean_name) || clean_name.contains(&clean_target)))
                || (!clean_fname.is_empty()
                    && (clean_target.contains(&clean_fname) || clean_fname.contains(&clean_target)))
        }) {
            println!(
                "[EDGE_TTS] Successfully matched voice: {} (requested: '{}')",
                matched.short_name.as_deref().unwrap_or(&matched.name),
                selected_voice
            );
            return Ok(matched);
        }
    }

    // 2. Fallback: try finding an English voice or first voice in list
    let fallback = voices
        .iter()
        .find(|v| {
            v.short_name
                .as_deref()
                .map(|s| s.to_lowercase().starts_with("en-us"))
                .unwrap_or(false)
        })
        .or_else(|| {
            voices.iter().find(|v| {
                v.short_name
                    .as_deref()
                    .map(|s| s.to_lowercase().starts_with("en"))
                    .unwrap_or(false)
            })
        })
        .or_else(|| voices.first())
        .ok_or_else(|| anyhow::anyhow!("No Edge TTS voices available"))?;

    println!(
        "[EDGE_TTS] Voice '{}' not found, falling back to: {}",
        selected_voice,
        fallback.short_name.as_deref().unwrap_or(&fallback.name)
    );

    Ok(fallback)
}

impl VoiceOrchestrator {
    fn speak_single_chunk(
        &self,
        clean_text: &str,
        engine: &str,
        session_id: u64,
        speed: f32,
        phonemes: Option<Vec<i64>>,
        config: &crate::config::Config,
    ) -> anyhow::Result<()> {
        if clean_text.trim().is_empty() {
            return Ok(());
        }
        let prosody = crate::tts_prosody::TtsProsody::from_text(clean_text, speed);

        match engine {
            "windows" => {
                let native_tts = self.native_tts.read().clone();
                if let Some(ref tts) = native_tts {
                    tts.speak_with_prosody(clean_text, session_id, prosody)?;

                    let start = std::time::Instant::now();
                    while !tts.is_speaking() && start.elapsed().as_millis() < 300 {
                        std::thread::sleep(std::time::Duration::from_millis(2));
                    }

                    while tts.is_speaking() {
                        if session_id < self.current_session_id.load(Ordering::SeqCst) {
                            break;
                        }
                        std::thread::sleep(std::time::Duration::from_millis(2));
                    }
                    Ok(())
                } else {
                    anyhow::bail!("Windows SAPI TTS is unavailable");
                }
            }
            "edge" => {
                let selected_voice = if !config.settings.tts_edge_voice.trim().is_empty() {
                    config.settings.tts_edge_voice.trim().to_string()
                } else {
                    "en-US-AriaNeural".to_string()
                };

                let (_rt, handle) = match tokio::runtime::Handle::try_current() {
                    Ok(h) => (None, h),
                    Err(_) => {
                        let rt = tokio::runtime::Runtime::new()
                            .map_err(|e| anyhow::anyhow!("Failed to build Tokio runtime: {}", e))?;
                        let h = rt.handle().clone();
                        (Some(rt), h)
                    }
                };

                let clean_text_owned = clean_text.to_string();
                let mp3_bytes = handle.block_on(async {
                    use msedge_tts::{tts::client::connect, tts::SpeechConfig};
                    let voices = get_cached_edge_voices()?;
                    let voice = resolve_edge_voice(&voices, &selected_voice)?;

                    let mut speech_config = SpeechConfig::from(voice);
                    let rate_pct = ((speed - 1.0) * 100.0) as i32;
                    speech_config.rate = rate_pct;
                    speech_config.pitch = 0;

                    let mut client =
                        connect().map_err(|e| anyhow::anyhow!("Edge connect failed: {}", e))?;
                    let audio_res = client
                        .synthesize(&clean_text_owned, &speech_config)
                        .map_err(|e| anyhow::anyhow!("Edge synthesize failed: {}", e))?;
                    Ok::<Vec<u8>, anyhow::Error>(audio_res.audio_bytes)
                })?;

                let audio = self.audio_output.clone();
                let interrupt_flag = audio.get_interrupt_flag();
                let is_cancelled = move || interrupt_flag.load(std::sync::atomic::Ordering::SeqCst);

                audio.play_wav_bytes_with_cancel(mp3_bytes, is_cancelled)?;
                Ok(())
            }
            "piper" => {
                let tts = self.tts.read().clone();
                tts.speak(clean_text, session_id, speed)?;

                let start = std::time::Instant::now();
                while !tts.is_speaking() && start.elapsed().as_millis() < 300 {
                    std::thread::sleep(std::time::Duration::from_millis(2));
                }

                while tts.is_speaking() {
                    if session_id < self.current_session_id.load(Ordering::SeqCst) {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(2));
                }
                Ok(())
            }
            custom_engine => {
                if custom_engine.contains('/') {
                    let parts: Vec<&str> = custom_engine.splitn(2, '/').collect();
                    let provider_str = parts[0];
                    let model_id = parts[1];
                    if let Some(provider_id) = crate::providers::ProviderId::from_str(provider_str)
                    {
                        let adapter = crate::provider_adapters::PROVIDER_MANAGER
                            .get(provider_id)
                            .ok_or_else(|| {
                                anyhow::anyhow!(
                                    "No adapter registered for provider {:?}",
                                    provider_id
                                )
                            })?;

                        let speech = adapter.as_speech().ok_or_else(|| {
                            anyhow::anyhow!(
                                "Provider {:?} does not support SpeechService",
                                provider_id
                            )
                        })?;

                        let api_key =
                            crate::secrets::get_api_key(provider_id).ok_or_else(|| {
                                anyhow::anyhow!(
                                    "No API key configured for provider {:?}",
                                    provider_id
                                )
                            })?;

                        let base_url = if provider_id == crate::providers::ProviderId::Custom {
                            crate::secrets::get_custom_endpoint()
                        } else {
                            None
                        };

                        let voice = if !config.settings.tts_cloud_voice.is_empty() {
                            config.settings.tts_cloud_voice.clone()
                        } else {
                            config.settings.tts_voice.clone()
                        };

                        let (_rt, rt) = match tokio::runtime::Handle::try_current() {
                            Ok(h) => (None, h),
                            Err(_) => {
                                let rt = tokio::runtime::Runtime::new().map_err(|e| {
                                    anyhow::anyhow!("Failed to build Tokio runtime: {}", e)
                                })?;
                                let h = rt.handle().clone();
                                (Some(rt), h)
                            }
                        };
                        let bytes = rt
                            .block_on(async {
                                speech
                                    .synthesize(
                                        model_id,
                                        &api_key,
                                        base_url.as_deref(),
                                        clean_text,
                                        &voice,
                                    )
                                    .await
                            })
                            .map_err(|e| anyhow::anyhow!("Cloud TTS synthesis failed: {}", e))?;

                        let audio = self.audio_output.clone();
                        let interrupt_flag = audio.get_interrupt_flag();
                        let is_cancelled =
                            move || interrupt_flag.load(std::sync::atomic::Ordering::SeqCst);

                        audio.play_wav_bytes_with_cancel(bytes, is_cancelled)?;
                        Ok(())
                    } else {
                        anyhow::bail!(
                            "Unsupported provider format in engine ID: {}",
                            custom_engine
                        );
                    }
                } else {
                    anyhow::bail!("Engine '{}' is not supported.", custom_engine);
                }
            }
        }
    }

    fn synthesize_chunk_bytes(
        &self,
        clean_text: &str,
        engine: &str,
        session_id: u64,
        speed: f32,
        config: &crate::config::Config,
        handle: &tokio::runtime::Handle,
    ) -> anyhow::Result<Vec<u8>> {
        if clean_text.trim().is_empty() {
            return Ok(Vec::new());
        }

        match engine {
            "edge" => {
                let selected_voice = if !config.settings.tts_edge_voice.trim().is_empty() {
                    config.settings.tts_edge_voice.trim().to_string()
                } else {
                    "en-US-AriaNeural".to_string()
                };

                let clean_text_owned = clean_text.to_string();
                handle.block_on(async {
                    use msedge_tts::{tts::client::connect, tts::SpeechConfig};
                    let voices = get_cached_edge_voices()?;
                    let voice = resolve_edge_voice(&voices, &selected_voice)?;

                    let mut speech_config = SpeechConfig::from(voice);
                    let rate_pct = ((speed - 1.0) * 100.0) as i32;
                    speech_config.rate = rate_pct;
                    speech_config.pitch = 0;

                    let mut client =
                        connect().map_err(|e| anyhow::anyhow!("Edge connect failed: {}", e))?;
                    let audio_res = client
                        .synthesize(&clean_text_owned, &speech_config)
                        .map_err(|e| anyhow::anyhow!("Edge synthesize failed: {}", e))?;
                    Ok::<Vec<u8>, anyhow::Error>(audio_res.audio_bytes)
                })
            }
            custom_engine if custom_engine.contains('/') => {
                let parts: Vec<&str> = custom_engine.splitn(2, '/').collect();
                let provider_str = parts[0];
                let model_id = parts[1];
                if let Some(provider_id) = crate::providers::ProviderId::from_str(provider_str) {
                    let adapter = crate::provider_adapters::PROVIDER_MANAGER
                        .get(provider_id)
                        .ok_or_else(|| {
                            anyhow::anyhow!("No adapter registered for provider {:?}", provider_id)
                        })?;

                    let speech = adapter.as_speech().ok_or_else(|| {
                        anyhow::anyhow!("Provider {:?} does not support SpeechService", provider_id)
                    })?;

                    let api_key = crate::secrets::get_api_key(provider_id).ok_or_else(|| {
                        anyhow::anyhow!("No API key configured for provider {:?}", provider_id)
                    })?;

                    let base_url = if provider_id == crate::providers::ProviderId::Custom {
                        crate::secrets::get_custom_endpoint()
                    } else {
                        None
                    };

                    let voice = if !config.settings.tts_cloud_voice.is_empty() {
                        config.settings.tts_cloud_voice.clone()
                    } else {
                        config.settings.tts_voice.clone()
                    };

                    let clean_text_owned = clean_text.to_string();
                    handle
                        .block_on(async {
                            speech
                                .synthesize(
                                    model_id,
                                    &api_key,
                                    base_url.as_deref(),
                                    &clean_text_owned,
                                    &voice,
                                )
                                .await
                        })
                        .map_err(|e| anyhow::anyhow!("Cloud TTS synthesis failed: {}", e))
                } else {
                    anyhow::bail!(
                        "Unsupported provider format in engine ID: {}",
                        custom_engine
                    );
                }
            }
            _ => anyhow::bail!("Engine '{}' does not support byte synthesis", engine),
        }
    }

    /// Speak text using the universal parallel producer-consumer pipeline for all TTS engines
    pub fn speak_unified(
        &self,
        text: &str,
        engine_override: Option<String>,
        phonemes: Option<Vec<i64>>,
    ) -> anyhow::Result<()> {
        let clean_text = sanitize_for_speech(text);
        if clean_text.trim().is_empty() {
            return Ok(());
        }

        let config = crate::config::load_config().map_err(|e| anyhow::anyhow!(e))?;
        let mut engine = engine_override.unwrap_or_else(|| config.settings.tts_engine.clone());
        let voice_mode = config.settings.voice_mode.trim().to_lowercase();

        // Pure Offline Mode enforcement: NEVER use Edge or Cloud TTS if mode is "offline"
        if voice_mode == "offline" && (engine == "edge" || engine.contains('/')) {
            tracing::info!(
                "[ORCHESTRATOR] Voice mode is pure offline; re-routing TTS from '{}' to local engine",
                engine
            );
            engine = if config.settings.tts_engine == "windows" {
                "windows".to_string()
            } else {
                "piper".to_string()
            };
        }

        let speed = config.settings.tts_speed;
        let session_id = self.current_session_id.load(Ordering::SeqCst);

        let chunks = split_text_into_chunks(&clean_text);

        println!(
            "[ORCHESTRATOR] Universal Parallel Producer-Consumer Speak: [Engine: {}] [Session: {}] [Total Chunks: {}]",
            engine,
            session_id,
            chunks.len()
        );

        // Universal TTS Start Event
        self.emit_to_frontend("tts-speech-start", "");

        if engine == "edge" || engine.contains('/') {
            let (tx, mut rx) = tokio::sync::mpsc::channel::<Vec<u8>>(50);
            let orchestrator = self.clone();
            let engine_clone = engine.clone();
            let chunks_clone = chunks.clone();
            let config_clone = config.clone();

            // 1. PRODUCER TASK: Synthesizes ALL chunks continuously in background without waiting for playback!
            std::thread::spawn(move || {
                let (_rt, handle) = match tokio::runtime::Handle::try_current() {
                    Ok(h) => (None, h),
                    Err(_) => {
                        let rt = match tokio::runtime::Runtime::new() {
                            Ok(r) => r,
                            Err(e) => {
                                eprintln!("[PRODUCER] Failed to create Tokio runtime: {}", e);
                                return;
                            }
                        };
                        let h = rt.handle().clone();
                        (Some(rt), h)
                    }
                };

                for (idx, chunk) in chunks_clone.iter().enumerate() {
                    if session_id < orchestrator.current_session_id.load(Ordering::SeqCst) {
                        println!(
                            "[PRODUCER] Session {} interrupted — aborting producer",
                            session_id
                        );
                        break;
                    }
                    println!(
                        "[PRODUCER] Synthesizing Chunk {}/{} in background: \"{}\"",
                        idx + 1,
                        chunks_clone.len(),
                        chunk
                    );
                    match orchestrator.synthesize_chunk_bytes(
                        chunk,
                        &engine_clone,
                        session_id,
                        speed,
                        &config_clone,
                        &handle,
                    ) {
                        Ok(bytes) => {
                            if !bytes.is_empty() {
                                if let Err(e) = tx.blocking_send(bytes) {
                                    eprintln!(
                                        "[PRODUCER] Channel send error (consumer dropped): {}",
                                        e
                                    );
                                    break;
                                }
                            }
                        }
                        Err(e) => {
                            eprintln!("[PRODUCER] Chunk {} synthesis error: {}", idx + 1, e);
                            if config_clone.settings.voice_mode.to_lowercase() != "online" {
                                println!("[ORCHESTRATOR] Synthesis failed for '{}' ({}); triggering local fallback", engine_clone, e);
                                let fallback_engine = if config_clone.settings.tts_engine == "windows" { "windows" } else { "piper" };
                                let _ = orchestrator.speak_single_chunk(
                                    chunk,
                                    fallback_engine,
                                    session_id,
                                    speed,
                                    None,
                                    &config_clone,
                                );
                            }
                        }
                    }
                }
            });

            // 2. CONSUMER PLAYBACK LOOP (Current Thread): Plays audio chunks sequentially as they arrive from RAM with 0ms gap!
            let audio = self.audio_output.clone();
            let interrupt_flag = audio.get_interrupt_flag();

            while let Some(audio_bytes) = rx.blocking_recv() {
                if session_id < self.current_session_id.load(Ordering::SeqCst) {
                    println!(
                        "[CONSUMER] Session {} interrupted — stopping continuous playback",
                        session_id
                    );
                    break;
                }
                let flag = interrupt_flag.clone();
                let is_cancelled = move || flag.load(std::sync::atomic::Ordering::SeqCst);
                if let Err(e) = audio.play_wav_bytes_with_cancel(audio_bytes, is_cancelled) {
                    eprintln!("[CONSUMER] Playback error: {}", e);
                }
            }
        } else {
            // FALLBACK PIPELINE FOR THREAD-AFFINE NATIVE SAPI & PIPER ENGINES
            for (idx, chunk) in chunks.iter().enumerate() {
                if session_id < self.current_session_id.load(Ordering::SeqCst) {
                    break;
                }
                if let Err(e) = self.speak_single_chunk(
                    chunk,
                    &engine,
                    session_id,
                    speed,
                    phonemes.clone(),
                    &config,
                ) {
                    eprintln!("[ORCHESTRATOR] Chunk {} speech error: {}", idx + 1, e);
                }
            }
        }

        // Universal TTS Done Event
        self.emit_to_frontend("tts-speech-done", "");

        Ok(())
    }

    /// Start the persistent Piper process if "piper" is selected as the TTS engine
    pub fn start_persistent_tts(&self) -> anyhow::Result<()> {
        let config = crate::config::load_config().map_err(|e| anyhow::anyhow!(e))?;
        if config.settings.tts_engine == "piper" {
            println!("[ORCHESTRATOR] Selected TTS engine is piper. Initializing persistent Piper process.");
            let tts = self.tts.read();
            tts.start_persistent()?;
        } else {
            println!(
                "[ORCHESTRATOR] Selected TTS engine is '{}', not 'piper'. Skipping persistent Piper startup.",
                config.settings.tts_engine
            );
        }
        Ok(())
    }

    /// Stop the persistent Piper process
    pub fn stop_persistent_tts(&self) {
        println!("[ORCHESTRATOR] Stopping persistent Piper process.");
        let tts = self.tts.read();
        tts.stop_persistent();
    }

    /// Reload the Piper TTS instance (e.g., when the voice model or speed changes)
    pub fn reload_tts(&self) -> anyhow::Result<()> {
        println!("[ORCHESTRATOR] Reloading TTS engine...");
        self.stop_persistent_tts();
        let app = self.app_handle.read().clone();
        let new_tts = Arc::new(PiperTts::new(app, self.audio_output.clone())?);
        *self.tts.write() = new_tts;
        Ok(())
    }

    /// Set the text filter for full-duplex echo rejection (Removed)
    pub fn set_text_filter(&mut self, _filter: ()) {}

    /// Get current turn ID
    pub fn current_turn_id(&self) -> u64 {
        self.current_turn_id.load(Ordering::SeqCst)
    }

    /// Access the internal audio output engine
    pub fn audio_output(&self) -> Arc<AudioPlayback> {
        self.audio_output.clone()
    }
}

impl Default for VoiceOrchestrator {
    fn default() -> Self {
        Self::new(None, Arc::new(AtomicU64::new(0))).expect("Failed to create voice orchestrator")
    }
}

/// Sanitize text for TTS - remove all formatting, keep only speakable content
/// Design principle: "If a human wouldn't say it out loud, don't speak it."
fn sanitize_for_speech(text: &str) -> String {
    let mut result = text.to_string();

    // Rule 1: Remove markdown/formatting symbols
    let symbols_to_remove = [
        '#', '*', '_', '`', '|', '>', '<', '=', '[', ']', '{', '}', '~',
    ];
    for sym in &symbols_to_remove {
        result = result.replace(*sym, "");
    }

    // Rule 2: Remove markdown links [text](url) -> text
    let link_regex = regex::Regex::new(r"\[([^\]]+)\]\([^)]+\)").unwrap();
    result = link_regex.replace_all(&result, "$1").to_string();

    // Rule 3: Remove URLs
    let url_regex = regex::Regex::new(r"https?://\S+").unwrap();
    result = url_regex.replace_all(&result, "").to_string();

    // Rule 4: Remove code blocks (```...```)
    let code_block_regex = regex::Regex::new(r"```[\s\S]*?```").unwrap();
    result = code_block_regex.replace_all(&result, "").to_string();

    // Rule 9: Strip emojis from speech (they sound weird in TTS)
    let emoji_regex = regex::Regex::new(r"[\x{1F600}-\x{1F64F}\x{1F300}-\x{1F5FF}\x{1F680}-\x{1F6FF}\x{1F1E6}-\x{1F1FF}\x{2600}-\x{26FF}\x{2700}-\x{27BF}\x{1F900}-\x{1F9FF}\x{1FA70}-\x{1FAFF}]").unwrap();
    result = emoji_regex.replace_all(&result, "").to_string();

    // Rule 10: Collapse multiple spaces
    let multi_space_regex = regex::Regex::new(r"\s{2,}").unwrap();
    result = multi_space_regex.replace_all(&result, " ").to_string();

    // Rule 11: Clean up multiple periods
    let multi_period_regex = regex::Regex::new(r"\.(\s*\.)+").unwrap();
    result = multi_period_regex.replace_all(&result, ".").to_string();

    result.trim().to_string()
}

fn split_into_sentences(text: &str) -> Vec<String> {
    let mut sentences = Vec::new();
    let mut current = String::new();

    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        current.push(ch);

        if (ch == '.' || ch == '!' || ch == '?')
            && (i + 1 == chars.len() || chars[i + 1].is_whitespace())
        {
            let trimmed = current.trim().to_string();
            if !trimmed.is_empty() {
                sentences.push(trimmed);
            }
            current.clear();
        }
        i += 1;
    }

    let trimmed = current.trim().to_string();
    if !trimmed.is_empty() {
        sentences.push(trimmed);
    }

    sentences
}
