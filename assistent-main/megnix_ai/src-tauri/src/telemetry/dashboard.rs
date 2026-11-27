// src-tauri/src/telemetry/dashboard.rs
use super::metrics::RuntimeMetrics;
use std::time::{Duration, Instant};

pub struct DashboardBatcher {
    pub last_flush: Instant,
    pub flush_interval: Duration,
    pub pending_metrics: Vec<RuntimeMetrics>,
}

impl DashboardBatcher {
    pub fn new() -> Self {
        Self {
            last_flush: Instant::now(),
            flush_interval: Duration::from_millis(250), // Fix 11: Hard-coded 250ms sliding window
            pending_metrics: Vec::new(),
        }
    }

    /// Adds a metric to the pending queue and returns a batched list if the 250ms window has elapsed (Fix 11)
    pub fn push_metric(&mut self, metric: RuntimeMetrics) -> Option<Vec<RuntimeMetrics>> {
        self.pending_metrics.push(metric);

        if self.last_flush.elapsed() >= self.flush_interval {
            self.last_flush = Instant::now();
            let batched = std::mem::take(&mut self.pending_metrics);
            println!(
                "[TELEMETRY] Flushing {} batched telemetry events in 250ms window.",
                batched.len()
            );
            Some(batched)
        } else {
            None
        }
    }
}
