// src-tauri/src/voice_telemetry.rs
// Industrial telemetry for voice pipeline
// All counters use AtomicU64 with saturating addition (V4 hardening)

use serde::Serialize;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

#[derive(Serialize)]
pub struct VoiceTelemetrySnapshot {
    pub total_sessions: u64,
    pub stt_requests: u64,
    pub api_timeouts: u64,
    pub barge_ins: u64,
    pub aec_resets: u64,
    pub hallucination_discards: u64,
    pub memory_stt_samples: u64,
    pub memory_aec_ref_samples: u64,
    pub memory_aec_mic_samples: u64,
}

#[derive(Clone)]
pub struct VoiceTelemetry {
    pub total_sessions: Arc<AtomicU64>,
    pub stt_requests: Arc<AtomicU64>,
    pub api_timeouts: Arc<AtomicU64>,
    pub barge_ins: Arc<AtomicU64>,
    pub aec_resets: Arc<AtomicU64>,
    pub hallucination_discards: Arc<AtomicU64>,
    // Memory metrics (current size)
    pub memory_stt_samples: Arc<AtomicU64>,
    pub memory_aec_ref_samples: Arc<AtomicU64>,
    pub memory_aec_mic_samples: Arc<AtomicU64>,
}

impl VoiceTelemetry {
    pub fn new() -> Self {
        Self {
            total_sessions: Arc::new(AtomicU64::new(0)),
            stt_requests: Arc::new(AtomicU64::new(0)),
            api_timeouts: Arc::new(AtomicU64::new(0)),
            barge_ins: Arc::new(AtomicU64::new(0)),
            aec_resets: Arc::new(AtomicU64::new(0)),
            hallucination_discards: Arc::new(AtomicU64::new(0)),
            memory_stt_samples: Arc::new(AtomicU64::new(0)),
            memory_aec_ref_samples: Arc::new(AtomicU64::new(0)),
            memory_aec_mic_samples: Arc::new(AtomicU64::new(0)),
        }
    }

    // V4 Hardening: All additions use saturating_add to prevent wrapping/resetting telemetry
    fn saturating_inc(atomic: &AtomicU64) {
        let _ = atomic.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |old| {
            Some(old.saturating_add(1))
        });
    }

    pub fn record_session(&self) {
        Self::saturating_inc(&self.total_sessions);
    }
    pub fn record_stt_request(&self) {
        Self::saturating_inc(&self.stt_requests);
    }
    pub fn record_api_timeout(&self) {
        Self::saturating_inc(&self.api_timeouts);
    }
    pub fn record_barge_in(&self) {
        Self::saturating_inc(&self.barge_ins);
    }
    pub fn record_aec_reset(&self) {
        Self::saturating_inc(&self.aec_resets);
    }
    pub fn record_hallucination_discard(&self) {
        Self::saturating_inc(&self.hallucination_discards);
    }

    // Memory metrics are current values, not cumulative counters
    pub fn update_memory_metrics(&self, stt: usize, aec_ref: usize, aec_mic: usize) {
        self.memory_stt_samples.store(stt as u64, Ordering::Relaxed);
        self.memory_aec_ref_samples
            .store(aec_ref as u64, Ordering::Relaxed);
        self.memory_aec_mic_samples
            .store(aec_mic as u64, Ordering::Relaxed);
    }

    pub fn get_snapshot(&self) -> VoiceTelemetrySnapshot {
        VoiceTelemetrySnapshot {
            total_sessions: self.total_sessions.load(Ordering::Relaxed),
            stt_requests: self.stt_requests.load(Ordering::Relaxed),
            api_timeouts: self.api_timeouts.load(Ordering::Relaxed),
            barge_ins: self.barge_ins.load(Ordering::Relaxed),
            aec_resets: self.aec_resets.load(Ordering::Relaxed),
            hallucination_discards: self.hallucination_discards.load(Ordering::Relaxed),
            memory_stt_samples: self.memory_stt_samples.load(Ordering::Relaxed),
            memory_aec_ref_samples: self.memory_aec_ref_samples.load(Ordering::Relaxed),
            memory_aec_mic_samples: self.memory_aec_mic_samples.load(Ordering::Relaxed),
        }
    }
}

impl Default for VoiceTelemetry {
    fn default() -> Self {
        Self::new()
    }
}
