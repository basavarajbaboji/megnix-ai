use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::Arc;
use tauri::{AppHandle, Emitter};
use tokio::sync::broadcast;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum DeliveryClass {
    ExactlyOnce, // Mandatory Security & Audit
    AtLeastOnce, // System Telemetry & Metrics
    BestEffort,  // UI Streaming Refresh
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EventEnvelope {
    pub version: u32, // Version 1
    pub timestamp: String,
    pub correlation_id: Uuid,
    pub invocation_id: Option<Uuid>,
    pub session_id: String,
    pub sequence_id: u64,
    pub topic: String,
    pub delivery_class: DeliveryClass,
    pub payload: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EventPayload {
    pub session_id: String,
    pub timestamp: String,
    pub sequence_id: u64,
    pub event_data: EventData,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", content = "payload", rename_all = "snake_case")]
pub enum EventData {
    // Session State Lifecycle
    SessionOpened {
        root_path: Option<String>,
    },
    SessionClosed,
    GoalUpdated {
        new_goal: String,
    },

    // Task Graph Scheduling
    TaskPlanned {
        task_id: String,
        title: String,
        dependencies: Vec<String>,
    },
    TaskStarted {
        task_id: String,
    },
    TaskAwaitingApproval {
        task_id: String,
        action_description: String,
    },
    TaskApproved {
        task_id: String,
    },
    TaskCompleted {
        task_id: String,
        result_summary: String,
    },
    TaskFailed {
        task_id: String,
        error: String,
    },
    TaskSkipped {
        task_id: String,
    },

    // Capability Executions
    CapabilityInvocation {
        capability_id: String,
        input: serde_json::Value,
    },
    CapabilityProgress {
        capability_id: String,
        percentage: f32,
        message: String,
    },
    CapabilityResult {
        capability_id: String,
        status: String,
    },

    // Tool Execution Hooks (Phase 6 & 6.5)
    ToolStarted {
        invocation_id: Uuid,
        correlation_id: Uuid,
        tool_name: String,
    },
    ToolFinished {
        invocation_id: Uuid,
        correlation_id: Uuid,
        tool_name: String,
        status: String,
    },
    SecurityBlocked {
        correlation_id: Uuid,
        tool_name: String,
        reason: String,
    },
    HookModified {
        correlation_id: Uuid,
        tool_name: String,
        action: String,
    },
    ProviderSwitched {
        correlation_id: Uuid,
        from_provider: String,
        to_provider: String,
        reason: String,
    },

    // Resource Monitor
    SystemTelemetry {
        cpu_utilization: f32,
        ram_used_bytes: u64,
        active_processes: usize,
    },
}

pub struct EventBus {
    sender: broadcast::Sender<EventEnvelope>,
    legacy_sender: broadcast::Sender<EventPayload>,
    sequence_counter: std::sync::atomic::AtomicU64,
}

impl EventBus {
    pub fn new() -> Self {
        let (sender, _) = broadcast::channel(2048);
        let (legacy_sender, _) = broadcast::channel(1024);
        Self {
            sender,
            legacy_sender,
            sequence_counter: std::sync::atomic::AtomicU64::new(0),
        }
    }

    /// Publish versioned EventEnvelope (Phase 6.5 Backbone)
    pub fn publish_envelope(&self, envelope: EventEnvelope) {
        let _ = self.sender.send(envelope);
    }

    /// Helper to construct and publish a versioned envelope
    pub fn publish_event(
        &self,
        correlation_id: Uuid,
        invocation_id: Option<Uuid>,
        session_id: &str,
        topic: &str,
        delivery_class: DeliveryClass,
        payload: Value,
    ) {
        let sequence_id = self
            .sequence_counter
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let envelope = EventEnvelope {
            version: 1,
            timestamp: Utc::now().to_rfc3339(),
            correlation_id,
            invocation_id,
            session_id: session_id.to_string(),
            sequence_id,
            topic: topic.to_string(),
            delivery_class,
            payload,
        };
        let _ = self.sender.send(envelope);
    }

    /// Legacy publish method for backward compatibility
    pub fn publish(&self, session_id: &str, event_data: EventData) {
        let sequence_id = self
            .sequence_counter
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let payload = EventPayload {
            session_id: session_id.to_string(),
            timestamp: Utc::now().to_rfc3339(),
            sequence_id,
            event_data: event_data.clone(),
        };
        let _ = self.legacy_sender.send(payload);

        // Also map into envelope topic
        let correlation_id = Uuid::new_v4();
        let topic = match &event_data {
            EventData::ToolStarted { .. } => "tool_started",
            EventData::ToolFinished { .. } => "tool_finished",
            EventData::SecurityBlocked { .. } => "security_blocked",
            EventData::HookModified { .. } => "hook_modified",
            EventData::ProviderSwitched { .. } => "provider_switched",
            _ => "system_event",
        };

        if let Ok(value) = serde_json::to_value(&event_data) {
            self.publish_event(
                correlation_id,
                None,
                session_id,
                topic,
                DeliveryClass::BestEffort,
                value,
            );
        }
    }

    pub fn start_tauri_bridge(&self, app_handle: AppHandle) {
        let mut receiver = self.sender.subscribe();
        let mut legacy_receiver = self.legacy_sender.subscribe();
        let app_handle_clone = app_handle.clone();

        tauri::async_runtime::spawn(async move {
            println!("[EVENT_BUS] Tauri Event Bridge (Envelopes) Started");
            while let Ok(envelope) = receiver.recv().await {
                let _ = app_handle_clone.emit("megnix://event_envelope", &envelope);
            }
        });

        tauri::async_runtime::spawn(async move {
            println!("[EVENT_BUS] Tauri Event Bridge (Legacy) Started");
            while let Ok(event) = legacy_receiver.recv().await {
                let _ = app_handle.emit("megnix://event", &event);
            }
        });
    }
}

// Global static lazy EventBus
pub static EVENT_BUS: once_cell::sync::Lazy<Arc<EventBus>> =
    once_cell::sync::Lazy::new(|| Arc::new(EventBus::new()));
