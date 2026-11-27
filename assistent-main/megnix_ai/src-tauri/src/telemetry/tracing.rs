// src-tauri/src/telemetry/tracing.rs
pub struct TraceScope {
    pub trace_id: String,
    pub operation: String,
}

impl TraceScope {
    pub fn enter(trace_id: &str, operation: &str) -> Self {
        println!("[TRACE] Entered scope {} (ID: {})", operation, trace_id);
        Self {
            trace_id: trace_id.to_string(),
            operation: operation.to_string(),
        }
    }
}

impl Drop for TraceScope {
    fn drop(&mut self) {
        println!(
            "[TRACE] Exited scope {} (ID: {})",
            self.operation, self.trace_id
        );
    }
}
