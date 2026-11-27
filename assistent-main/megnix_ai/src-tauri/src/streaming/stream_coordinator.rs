// src-tauri/src/streaming/stream_coordinator.rs
// Dedicated StreamCoordinator - Manages chunk buffering, resets, and clean failovers

use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum StreamState {
    Active,
    FailoverReset {
        reason: String,
        from_provider: String,
    },
    Committed,
    Failed(String),
}

pub struct StreamCoordinator {
    pub correlation_id: Uuid,
    pub session_id: String,
    pub active_provider: String,
    chunk_buffer: Mutex<Vec<String>>,
    chunks_sent_to_ui: Mutex<usize>,
    state: Mutex<StreamState>,
}

impl StreamCoordinator {
    pub fn new(correlation_id: Uuid, session_id: &str, primary_provider: &str) -> Self {
        Self {
            correlation_id,
            session_id: session_id.to_string(),
            active_provider: primary_provider.to_string(),
            chunk_buffer: Mutex::new(Vec::new()),
            chunks_sent_to_ui: Mutex::new(0),
            state: Mutex::new(StreamState::Active),
        }
    }

    /// Process incoming chunk from provider
    pub fn on_chunk(&self, chunk: &str) -> Option<String> {
        let mut buffer = self.chunk_buffer.lock().unwrap();
        let mut sent_count = self.chunks_sent_to_ui.lock().unwrap();

        buffer.push(chunk.to_string());
        *sent_count += 1;

        Some(chunk.to_string())
    }

    /// Handle mid-stream provider failover safely
    pub fn handle_failover(&self, new_provider: &str, error_reason: &str) {
        let mut buffer = self.chunk_buffer.lock().unwrap();
        let mut sent_count = self.chunks_sent_to_ui.lock().unwrap();
        let mut state = self.state.lock().unwrap();

        let old_provider = self.active_provider.clone();

        // Publish ProviderSwitched event to backbone
        crate::event_bus::EVENT_BUS.publish_event(
            self.correlation_id,
            None,
            &self.session_id,
            "provider_switched",
            crate::event_bus::DeliveryClass::AtLeastOnce,
            serde_json::json!({
                "from_provider": old_provider,
                "to_provider": new_provider,
                "reason": error_reason,
                "sent_chunks_cleared": *sent_count,
            }),
        );

        // Reset buffer state to prevent duplicated output
        buffer.clear();
        *sent_count = 0;
        *state = StreamState::FailoverReset {
            reason: error_reason.to_string(),
            from_provider: old_provider,
        };
    }

    pub fn commit(&self) {
        let mut state = self.state.lock().unwrap();
        *state = StreamState::Committed;
    }
}
