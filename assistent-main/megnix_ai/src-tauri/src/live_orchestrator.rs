// src/live_orchestrator.rs
// Central coordinator for interruptible live mode with session-based invalidation

use std::sync::{
    atomic::{AtomicBool, AtomicU64, Ordering},
    Arc,
};

use std::sync::mpsc;

use crate::{
    audio_worker::AudioOutputWorker,
    worker_commands::{AudioCommand, LlmCommand, TtsCommand},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LiveVoiceState {
    Idle,
    Listening,
    Thinking,
    Speaking,
}

#[derive(Debug)]
pub enum LiveVoiceEvent {
    UserInterrupt,
    // STT result (user finished speaking)
    SttCommitted { transcript: String },

    // LLM stream events
    LlmToken { session: u64, text: String },
    LlmCompleted { session: u64 },

    // TTS finished playing
    TtsFinished { session: u64 },

    // Stop the session
    StopSession,
}

pub struct LiveOrchestrator {
    pub state: LiveVoiceState,
    pub audio_worker: AudioOutputWorker,
    pub llm_tx: mpsc::Sender<LlmCommand>,
    pub tts_tx: mpsc::Sender<TtsCommand>,
    pub current_session_id: Arc<AtomicU64>,
    pub interrupt_flag: Arc<AtomicBool>,
}

impl LiveOrchestrator {
    pub fn new(
        audio_worker: AudioOutputWorker,
        llm_tx: mpsc::Sender<LlmCommand>,
        tts_tx: mpsc::Sender<TtsCommand>,
        current_session_id: Arc<AtomicU64>,
        interrupt_flag: Arc<AtomicBool>,
    ) -> Self {
        Self {
            state: LiveVoiceState::Listening,
            audio_worker,
            llm_tx,
            tts_tx,
            current_session_id,
            interrupt_flag,
        }
    }

    pub fn handle_event(&mut self, event: LiveVoiceEvent) {
        println!("[LIVE_ORCH] State: {:?}, Event: {:?}", self.state, event);

        match (&self.state, event) {
            // User finished speaking → send to LLM as new session
            (LiveVoiceState::Listening, LiveVoiceEvent::SttCommitted { transcript }) => {
                let old = self.current_session_id.load(Ordering::SeqCst);
                let new_session = old + 1;
                self.current_session_id.store(new_session, Ordering::SeqCst);

                println!(
                    "[LIVE_ORCH] New session {} for user text: '{}'",
                    new_session, transcript
                );

                // Ask LLM to generate
                let _ = self.llm_tx.send(LlmCommand::Generate {
                    session: new_session,
                    prompt: transcript,
                });

                self.state = LiveVoiceState::Thinking;
            }

            // LIVE LLM TOKEN
            (LiveVoiceState::Thinking, LiveVoiceEvent::LlmToken { session, text })
            | (LiveVoiceState::Speaking, LiveVoiceEvent::LlmToken { session, text }) => {
                let current = self.current_session_id.load(Ordering::SeqCst);
                if session != current {
                    // stale token from old session
                    println!("[LIVE_ORCH] Ignoring stale token from session {}", session);
                    return;
                }

                // Forward to TTS with same session
                let _ = self.tts_tx.send(TtsCommand::Speak { session, text });

                // If we weren't speaking yet, we will be soon (when audio arrives)
                if self.state == LiveVoiceState::Thinking {
                    self.state = LiveVoiceState::Speaking;
                }
            }

            // LLM finished, but we might still be speaking if TTS still streaming
            (LiveVoiceState::Thinking, LiveVoiceEvent::LlmCompleted { session })
            | (LiveVoiceState::Speaking, LiveVoiceEvent::LlmCompleted { session }) => {
                let current = self.current_session_id.load(Ordering::SeqCst);
                if session != current {
                    return;
                }
                println!("[LIVE_ORCH] LLM session {} completed.", session);
                // No state change yet; we usually wait until audio naturally ends.
            }

            // TTS finished playing
            (LiveVoiceState::Speaking, LiveVoiceEvent::TtsFinished { session }) => {
                let current = self.current_session_id.load(Ordering::SeqCst);
                if session != current {
                    return;
                }
                println!(
                    "[LIVE_ORCH] TTS finished for session {}, back to listening.",
                    session
                );
                self.state = LiveVoiceState::Listening;
            }

            // BARGE-IN: user talks while Speaking
            (LiveVoiceState::Speaking, LiveVoiceEvent::UserInterrupt) => {
                self.handle_barge_in();
            }

            // BARGE-IN from Thinking state
            (LiveVoiceState::Thinking, LiveVoiceEvent::UserInterrupt) => {
                self.handle_barge_in();
            }

            // Stop session from any state
            (_, LiveVoiceEvent::StopSession) => {
                println!("[LIVE_ORCH] StopSession received.");
                self.handle_barge_in();
                self.state = LiveVoiceState::Idle;
            }

            _ => {
                // ignore other combinations for now
                println!("[LIVE_ORCH] Ignoring event in current state.");
            }
        }
    }

    fn handle_barge_in(&mut self) {
        println!("[LIVE_ORCH] BARGE-IN detected!");

        let old_session = self.current_session_id.load(Ordering::SeqCst);
        let new_session = old_session + 1;

        // 1. Audio: instant silence
        self.interrupt_flag.store(true, Ordering::SeqCst);
        self.audio_worker.interrupt(); // same flag, explicit for clarity

        // 2. Logic: invalidate old session
        self.current_session_id.store(new_session, Ordering::SeqCst);

        println!(
            "[LIVE_ORCH] Session {} invalidated, now {}",
            old_session, new_session
        );

        // 3. Cancel workers (best-effort)
        let _ = self.llm_tx.send(LlmCommand::Cancel {
            session: old_session,
        });
        let _ = self.tts_tx.send(TtsCommand::Cancel {
            session: old_session,
        });
        let _ = self.audio_worker.send(AudioCommand::StopPlayback);

        // 4. Transition
        self.state = LiveVoiceState::Listening;
        println!("[LIVE_ORCH] State → Listening, session now {}", new_session);
    }

    /// Get current state
    pub fn get_state(&self) -> LiveVoiceState {
        self.state
    }

    /// Get current session ID
    pub fn get_session_id(&self) -> u64 {
        self.current_session_id.load(Ordering::SeqCst)
    }
}
