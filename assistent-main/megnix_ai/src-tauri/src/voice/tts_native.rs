// Native Text-to-Speech using Windows SAPI via tts crate
// Handles speech synthesis with state-aware playback control
// Refactored to Actor pattern to ensure Send+Sync compatibility (COM objects are thread-affine)

use crate::tts_prosody::TtsProsody;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::Arc;
use tauri::{AppHandle, Emitter};
use tts::Tts;

#[derive(Debug)]
enum TtsMessage {
    Speak(u64, String, TtsProsody), // Added session ID
    SetVoice(String),
    Stop(u64), // Added session ID
    Exit,
}

/// Native TTS controller (Actor Handle)
#[derive(Clone)]
pub struct NativeTts {
    tx: Arc<std::sync::Mutex<Sender<TtsMessage>>>,
    is_speaking: Arc<AtomicBool>,
    interrupt: Arc<AtomicBool>, // NEW: Instant interrupt signal
    last_valid_session: Arc<AtomicU64>,
}

impl NativeTts {
    pub fn new(app: Option<AppHandle>) -> anyhow::Result<Self> {
        let config = crate::config::load_config().unwrap_or_default();
        let configured_voice = config.settings.tts_windows_voice;

        let (tx, rx) = channel::<TtsMessage>();
        let is_speaking = Arc::new(AtomicBool::new(false));
        let interrupt = Arc::new(AtomicBool::new(false));
        let last_valid_session = Arc::new(AtomicU64::new(0));

        let is_speaking_clone = is_speaking.clone();
        let interrupt_clone = interrupt.clone();
        let last_valid_session_clone = last_valid_session.clone();
        let app_clone = app.clone();

        // Spawn TTS thread
        std::thread::spawn(move || {
            let mut tts = match Tts::default() {
                Ok(t) => t,
                Err(e) => {
                    eprintln!("[TTS] Failed to init SAPI: {}", e);
                    if let Some(ref handle) = app_clone {
                        let _ = tauri::Emitter::emit(handle, "tts-speech-error", e.to_string());
                    }
                    return;
                }
            };

            // Set configured voice if specified
            if !configured_voice.is_empty() {
                if let Ok(voices) = tts.voices() {
                    for voice in voices {
                        if voice.name() == configured_voice {
                            if let Err(e) = tts.set_voice(&voice) {
                                eprintln!(
                                    "[TTS] Failed to set voice '{}': {}",
                                    configured_voice, e
                                );
                            } else {
                                println!("[TTS] Set voice to: {}", configured_voice);
                            }
                            break;
                        }
                    }
                }
            }

            println!("[TTS] Worker thread started");

            while let Ok(msg) = rx.recv() {
                match msg {
                    TtsMessage::Speak(session_id, text, prosody) => {
                        // Skip if this message is from an invalidated session
                        if session_id < last_valid_session_clone.load(Ordering::SeqCst) {
                            println!("[TTS] [Session {}] Skipping stale message", session_id);
                            continue;
                        }

                        is_speaking_clone.store(true, Ordering::SeqCst);
                        crate::audio::set_assistant_speaking(true);
                        println!(
                            "[TTS] [Session {}] Speaking: {}",
                            session_id,
                            crate::safe_truncate_str(&text, 50)
                        );

                        if let Some(ref handle) = app_clone {
                            let _ = tauri::Emitter::emit(
                                handle,
                                "tts-speech-start",
                                serde_json::Value::Null,
                            );
                        }

                        apply_prosody(&mut tts, prosody);

                        if let Err(e) = tts.speak(&text, false) {
                            eprintln!("[TTS] Error speaking: {}", e);
                            if let Some(ref handle) = app_clone {
                                let _ =
                                    tauri::Emitter::emit(handle, "tts-speech-error", e.to_string());
                            }
                        }

                        // Wait for it to start speaking (with a timeout, e.g. 300ms)
                        let start = std::time::Instant::now();
                        while let Ok(false) = tts.is_speaking() {
                            if start.elapsed().as_millis() > 300 {
                                break;
                            }
                            std::thread::sleep(std::time::Duration::from_millis(10));
                        }

                        // Wait until done, but CHECK INTERRUPT and SESSION
                        let mut was_interrupted = false;
                        loop {
                            if interrupt_clone.load(std::sync::atomic::Ordering::SeqCst)
                                || session_id
                                    < last_valid_session_clone
                                        .load(std::sync::atomic::Ordering::SeqCst)
                            {
                                let _ = tts.stop();
                                was_interrupted = true;
                                break;
                            }
                            match tts.is_speaking() {
                                Ok(true) => {
                                    std::thread::sleep(std::time::Duration::from_millis(50))
                                }
                                Ok(false) => break,
                                Err(_) => break,
                            }
                        }

                        is_speaking_clone.store(false, std::sync::atomic::Ordering::SeqCst);
                        crate::audio::set_assistant_speaking(false);

                        if let Some(ref handle) = app_clone {
                            let _ = tauri::Emitter::emit(
                                handle,
                                "tts-speech-done",
                                serde_json::Value::Null,
                            );
                        }
                        println!(
                            "[TTS] [Session {}] {}",
                            session_id,
                            if was_interrupted {
                                "Interrupted"
                            } else {
                                "Complete"
                            }
                        );
                    }
                    TtsMessage::SetVoice(voice_name) => {
                        if let Ok(voices) = tts.voices() {
                            for voice in voices {
                                if voice.name() == voice_name {
                                    let _ = tts.set_voice(&voice);
                                    break;
                                }
                            }
                        }
                    }
                    TtsMessage::Stop(session_id) => {
                        println!("[TTS] Stop requested for session {}", session_id);
                        last_valid_session_clone
                            .store(session_id, std::sync::atomic::Ordering::SeqCst);
                        interrupt_clone.store(true, std::sync::atomic::Ordering::SeqCst);
                        let _ = tts.stop();
                        is_speaking_clone.store(false, std::sync::atomic::Ordering::SeqCst);
                        crate::audio::set_assistant_speaking(false);
                    }
                    TtsMessage::Exit => break,
                }
            }
        });

        Ok(Self {
            tx: Arc::new(std::sync::Mutex::new(tx)),
            is_speaking,
            interrupt,
            last_valid_session,
        })
    }

    /// Speak text (non-blocking)
    pub fn speak(&self, text: &str, session_id: u64) -> anyhow::Result<()> {
        self.speak_with_prosody(text, session_id, TtsProsody::default())
    }

    /// Speak text with dynamic tone/prosody (non-blocking)
    pub fn speak_with_prosody(
        &self,
        text: &str,
        session_id: u64,
        prosody: TtsProsody,
    ) -> anyhow::Result<()> {
        // Clear interrupt flag if we are starting a NEW session
        if session_id
            >= self
                .last_valid_session
                .load(std::sync::atomic::Ordering::SeqCst)
        {
            self.interrupt
                .store(false, std::sync::atomic::Ordering::SeqCst);
        }

        if let Ok(tx) = self.tx.lock() {
            tx.send(TtsMessage::Speak(session_id, text.to_string(), prosody))?;
        }
        Ok(())
    }

    /// Set voice by name
    pub fn set_voice(&self, voice_name: &str) -> anyhow::Result<()> {
        if let Ok(tx) = self.tx.lock() {
            tx.send(TtsMessage::SetVoice(voice_name.to_string()))?;
        }
        Ok(())
    }

    /// Stop current speech immediately for a specific session ID
    pub fn stop(&self, session_id: u64) -> anyhow::Result<()> {
        self.last_valid_session
            .store(session_id, std::sync::atomic::Ordering::SeqCst);
        self.interrupt
            .store(true, std::sync::atomic::Ordering::SeqCst);
        if let Ok(tx) = self.tx.lock() {
            tx.send(TtsMessage::Stop(session_id))?;
        }
        Ok(())
    }

    /// Check if currently speaking
    pub fn is_speaking(&self) -> bool {
        self.is_speaking.load(Ordering::SeqCst)
    }

    /// Get available Windows TTS voices (static method, creates temp TTS instance)
    pub fn list_available_voices() -> anyhow::Result<Vec<String>> {
        // Create a temporary TTS instance to query voices
        // This runs on the calling thread, which is fine for a one-time query
        let tts = Tts::default().map_err(|e| anyhow::anyhow!("Failed to init TTS: {}", e))?;
        let voices = tts
            .voices()
            .map_err(|e| anyhow::anyhow!("Failed to get voices: {}", e))?;

        let voice_names: Vec<String> = voices.iter().map(|v| v.name().to_string()).collect();
        println!("[TTS] Available Windows voices: {:?}", voice_names);
        Ok(voice_names)
    }
}

fn apply_prosody(tts: &mut Tts, prosody: TtsProsody) {
    let features = tts.supported_features();

    if features.rate {
        let rate = prosody.rate.clamp(tts.min_rate(), tts.max_rate());
        let _ = tts.set_rate(rate);
    }
    if features.pitch {
        let pitch = prosody.pitch.clamp(tts.min_pitch(), tts.max_pitch());
        let _ = tts.set_pitch(pitch);
    }
    if features.volume {
        let volume = prosody.volume.clamp(tts.min_volume(), tts.max_volume());
        let _ = tts.set_volume(volume);
    }
}

impl Default for NativeTts {
    fn default() -> Self {
        Self::new(None).expect("Failed to initialize TTS")
    }
}
