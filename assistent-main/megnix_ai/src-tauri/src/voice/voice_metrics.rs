// Performance benchmarking metrics recorder for TTS pipeline

use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SessionMetricsReport {
    pub session_id: u64,
    pub llm_first_token_ms: u64,
    pub sentence_ready_ms: u64,
    pub synthesis_start_ms: u64,
    pub pcm_ready_ms: u64,
    pub playback_start_ms: u64,
    pub playback_end_ms: u64,
    pub interrupt_latency_ms: u64,
}

#[derive(Debug, Clone)]
pub struct VoiceMetrics {
    pub llm_first_token: Arc<AtomicU64>,
    pub sentence_ready: Arc<AtomicU64>,
    pub synthesis_start: Arc<AtomicU64>,
    pub pcm_ready: Arc<AtomicU64>,
    pub playback_start: Arc<AtomicU64>,
    pub playback_end: Arc<AtomicU64>,
    pub interrupt_latency: Arc<AtomicU64>,
}

impl Default for VoiceMetrics {
    fn default() -> Self {
        Self {
            llm_first_token: Arc::new(AtomicU64::new(0)),
            sentence_ready: Arc::new(AtomicU64::new(0)),
            synthesis_start: Arc::new(AtomicU64::new(0)),
            pcm_ready: Arc::new(AtomicU64::new(0)),
            playback_start: Arc::new(AtomicU64::new(0)),
            playback_end: Arc::new(AtomicU64::new(0)),
            interrupt_latency: Arc::new(AtomicU64::new(0)),
        }
    }
}

impl VoiceMetrics {
    pub fn mark_synthesis_start(&self) {
        let now = now_ms();
        self.synthesis_start.store(now, Ordering::Relaxed);
    }

    pub fn mark_playback_start(&self) {
        let now = now_ms();
        self.playback_start.store(now, Ordering::Relaxed);
    }

    pub fn mark_playback_end(&self) {
        let now = now_ms();
        self.playback_end.store(now, Ordering::Relaxed);
    }

    pub fn report(&self, session_id: u64) -> SessionMetricsReport {
        SessionMetricsReport {
            session_id,
            llm_first_token_ms: self.llm_first_token.load(Ordering::Relaxed),
            sentence_ready_ms: self.sentence_ready.load(Ordering::Relaxed),
            synthesis_start_ms: self.synthesis_start.load(Ordering::Relaxed),
            pcm_ready_ms: self.pcm_ready.load(Ordering::Relaxed),
            playback_start_ms: self.playback_start.load(Ordering::Relaxed),
            playback_end_ms: self.playback_end.load(Ordering::Relaxed),
            interrupt_latency_ms: self.interrupt_latency.load(Ordering::Relaxed),
        }
    }
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}
