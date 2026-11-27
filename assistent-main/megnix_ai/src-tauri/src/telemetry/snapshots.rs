// src-tauri/src/telemetry/snapshots.rs
use std::time::SystemTime;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct TelemetrySnapshot {
    pub timestamp: u64,
    pub trace_id: String,
    pub operation_name: String,
    pub duration_ms: u64,
}

impl TelemetrySnapshot {
    pub fn new(trace_id: String, operation_name: String, duration_ms: u64) -> Self {
        let timestamp = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();

        Self {
            timestamp,
            trace_id,
            operation_name,
            duration_ms,
        }
    }
}
