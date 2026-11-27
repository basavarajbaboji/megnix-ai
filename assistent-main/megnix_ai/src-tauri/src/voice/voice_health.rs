// Health Monitor for long-running voice actors and subprocesses

use crate::voice::voice_registry::EngineHealthStatus;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

pub struct VoiceHealthMonitor {
    last_heartbeat_ms: Arc<AtomicU64>,
}

impl Default for VoiceHealthMonitor {
    fn default() -> Self {
        Self::new()
    }
}

impl VoiceHealthMonitor {
    pub fn new() -> Self {
        Self {
            last_heartbeat_ms: Arc::new(AtomicU64::new(now_ms())),
        }
    }

    pub fn record_heartbeat(&self) {
        self.last_heartbeat_ms.store(now_ms(), Ordering::Relaxed);
    }

    pub fn evaluate_health(&self, max_stale_ms: u64) -> EngineHealthStatus {
        let elapsed = now_ms().saturating_sub(self.last_heartbeat_ms.load(Ordering::Relaxed));
        if elapsed > max_stale_ms {
            EngineHealthStatus::Dead
        } else {
            EngineHealthStatus::Healthy
        }
    }
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}
