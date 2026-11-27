// src-tauri/src/stt_worker.rs
// Pluggable STT Worker: sends audio to any registered STTEngine via async tokio task.
// Supports Pause/Resume lifecycle to avoid costly re-initialization across live mode toggles.

use crate::voice::stt_engine::{STTEngine, STTEvent};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::Emitter;
use tokio::sync::mpsc;

pub enum STTCommand {
    Audio(Vec<f32>),
    Pause,
    Resume,
    Stop,
}

pub struct STTWorker {
    tx: mpsc::Sender<STTCommand>,
    is_paused: Arc<AtomicBool>,
}

impl STTWorker {
    /// Create a new STTWorker with a pluggable speech-to-text engine.
    pub fn new(
        mut engine: Box<dyn STTEngine>,
        app_handle: tauri::AppHandle,
    ) -> anyhow::Result<Self> {
        let (tx, mut rx) = mpsc::channel::<STTCommand>(100);
        let is_paused = Arc::new(AtomicBool::new(false));
        let is_paused_clone = is_paused.clone();

        tauri::async_runtime::spawn(async move {
            tracing::info!(
                "[STT_WORKER] Started background task with engine: {}",
                engine.name()
            );

            // Trigger start_session lifecycle (one-time cost)
            if let Err(e) = engine.start_session().await {
                tracing::error!(
                    "[STT_WORKER] Failed to start engine '{}' session: {}",
                    engine.name(),
                    e
                );
                let _ = app_handle.emit(
                    "smart-live-warning",
                    format!("Failed to start STT engine session: {}", e),
                );
            }

            let mut paused = false;

            while let Some(cmd) = rx.recv().await {
                match cmd {
                    STTCommand::Pause => {
                        if !paused {
                            tracing::info!("[STT_WORKER] Paused — ignoring audio until resumed");
                            paused = true;
                            is_paused_clone.store(true, Ordering::SeqCst);
                            // Flush any buffered audio on pause
                            if let Ok(Some(STTEvent::Final { text, language, language_probability })) = engine.flush().await {
                                if let Some(lang) = &language {
                                    let _ = app_handle.emit(
                                        "smart-live-language",
                                        serde_json::json!({
                                            "language": lang,
                                            "probability": language_probability
                                        }),
                                    );
                                }
                                if !text.trim().is_empty() {
                                    let _ = app_handle.emit("stt-final-result", text.clone());
                                    let _ = app_handle.emit("smart-stt-result", text);
                                }
                            }
                        }
                    }
                    STTCommand::Resume => {
                        if paused {
                            tracing::info!("[STT_WORKER] Resumed — accepting audio again");
                            paused = false;
                            is_paused_clone.store(false, Ordering::SeqCst);
                            // Reset engine state for clean resume (clears buffers, not session)
                            let _ = engine.reset().await;
                        }
                    }
                    STTCommand::Audio(samples) => {
                        // Skip processing when paused — audio is silently dropped
                        if paused {
                            continue;
                        }
                        // Feed samples to the pluggable engine asynchronously
                        match engine.process_audio(&samples).await {
                            Ok(Some(STTEvent::Partial(text))) => {
                                if !text.trim().is_empty() {
                                    let _ = app_handle.emit("stt-partial-result", text.clone());
                                    let _ = app_handle.emit("smart-stt-partial", text);
                                }
                            }
                            Ok(Some(STTEvent::Final {
                                text,
                                language,
                                language_probability,
                            })) => {
                                if let Some(lang) = &language {
                                    let _ = app_handle.emit(
                                        "smart-live-language",
                                        serde_json::json!({
                                            "language": lang,
                                            "probability": language_probability
                                        }),
                                    );
                                }
                                if !text.trim().is_empty() {
                                    let _ = app_handle.emit("stt-final-result", text.clone());
                                    let _ = app_handle.emit("smart-stt-result", text);
                                }
                            }
                            Ok(None) => {}
                            Err(e) => {
                                tracing::error!(
                                    "[STT_WORKER] Engine '{}' error: {}",
                                    engine.name(),
                                    e
                                );
                                let _ = app_handle
                                    .emit("smart-live-warning", format!("STT Engine error: {}", e));
                            }
                        }
                    }
                    STTCommand::Stop => {
                        // Flush any remaining audio asynchronously
                        match engine.flush().await {
                            Ok(Some(STTEvent::Final {
                                text,
                                language,
                                language_probability,
                            })) => {
                                if let Some(lang) = &language {
                                    let _ = app_handle.emit(
                                        "smart-live-language",
                                        serde_json::json!({
                                            "language": lang,
                                            "probability": language_probability
                                        }),
                                    );
                                }
                                if !text.trim().is_empty() {
                                    let _ = app_handle.emit("stt-final-result", text.clone());
                                    let _ = app_handle.emit("smart-stt-result", text);
                                }
                            }
                            _ => {}
                        }
                        break;
                    }
                }
            }

            // Trigger end_session lifecycle
            if let Err(e) = engine.end_session().await {
                tracing::error!(
                    "[STT_WORKER] Failed to end engine '{}' session: {}",
                    engine.name(),
                    e
                );
            }

            tracing::info!("[STT_WORKER] Background task stopped.");
        });

        Ok(Self { tx, is_paused })
    }

    pub fn send_audio(&self, samples: Vec<f32>) {
        let _ = self.tx.try_send(STTCommand::Audio(samples));
    }

    /// Pause the STT worker — audio is silently dropped until resumed.
    /// The engine session stays alive (no re-initialization needed on resume).
    pub fn pause(&self) {
        let _ = self.tx.try_send(STTCommand::Pause);
    }

    /// Resume the STT worker — audio processing restarts without re-initializing the engine.
    pub fn resume(&self) {
        let _ = self.tx.try_send(STTCommand::Resume);
    }

    /// Check if the worker is currently paused.
    pub fn is_paused(&self) -> bool {
        self.is_paused.load(Ordering::SeqCst)
    }
}

impl Drop for STTWorker {
    fn drop(&mut self) {
        let _ = self.tx.try_send(STTCommand::Stop);
    }
}
