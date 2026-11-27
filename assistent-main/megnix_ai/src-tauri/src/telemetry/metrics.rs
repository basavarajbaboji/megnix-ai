// src-tauri/src/telemetry/metrics.rs
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuntimeMetrics {
    pub routing_ms: u64,
    pub assembly_ms: u64,
    pub decode_tps: f32,
    pub cache_hit: bool,
}

pub struct TelemetryController {
    pub sampling_rate: f32, // Fix 10: Percentage factor for metric capture (e.g. 0.1 for 10% sampling)
    pub call_counter: AtomicU64,
}

impl TelemetryController {
    pub fn new(sampling_rate: f32) -> Self {
        Self {
            sampling_rate,
            call_counter: AtomicU64::new(0),
        }
    }

    /// Decides if active tracing/timing should be sampled under current settings (Fix 10)
    pub fn should_sample(&self) -> bool {
        let count = self.call_counter.fetch_add(1, Ordering::Relaxed);
        let cycle = if self.sampling_rate > 0.0 {
            (1.0 / self.sampling_rate) as u64
        } else {
            return false;
        };
        if cycle == 0 {
            return true;
        }
        count % cycle == 0
    }
}
