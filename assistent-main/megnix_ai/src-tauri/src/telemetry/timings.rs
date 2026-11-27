// src-tauri/src/telemetry/timings.rs
use std::time::Instant;

pub struct TimingScope {
    pub start: Instant,
    pub name: String,
}

impl TimingScope {
    pub fn begin(name: &str) -> Self {
        Self {
            start: Instant::now(),
            name: name.to_string(),
        }
    }

    pub fn elapsed_ms(&self) -> u64 {
        self.start.elapsed().as_millis() as u64
    }
}
