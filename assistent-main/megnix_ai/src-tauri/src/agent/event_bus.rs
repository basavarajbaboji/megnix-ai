// src-tauri/src/agent/event_bus.rs
// Durable Ordered Event Dispatch System for Megnix Agent Runtime

use crate::agent::canonical_state::CanonicalAgentState;
use crate::agent::state_reducer::StateReducer;
use crate::transcript::{StepStatus, TranscriptEngine};
use crate::world_model::WorldModel;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "event_type", content = "data")]
pub enum AgentEvent {
    ToolRequested {
        action_id: String,
        action_name: String,
        args: serde_json::Value,
        timestamp: u64,
    },
    ToolSucceeded {
        action_id: String,
        action_name: String,
        output: serde_json::Value,
        elapsed_ms: u64,
        timestamp: u64,
    },
    ToolFailed {
        action_id: String,
        action_name: String,
        error: String,
        elapsed_ms: u64,
        timestamp: u64,
    },
    FileObserved {
        path: String,
        exists: bool,
        size_bytes: u64,
        modified_at: u64,
        timestamp: u64,
    },
    ProcessObserved {
        pid: u32,
        status: String,
        cmd_line: String,
        timestamp: u64,
    },
    UserMessage {
        content: String,
        timestamp: u64,
    },
    AgentDecision {
        action_summary: String,
        plan: Vec<String>,
        timestamp: u64,
    },
}

impl AgentEvent {
    pub fn timestamp(&self) -> u64 {
        match self {
            AgentEvent::ToolRequested { timestamp, .. }
            | AgentEvent::ToolSucceeded { timestamp, .. }
            | AgentEvent::ToolFailed { timestamp, .. }
            | AgentEvent::FileObserved { timestamp, .. }
            | AgentEvent::ProcessObserved { timestamp, .. }
            | AgentEvent::UserMessage { timestamp, .. }
            | AgentEvent::AgentDecision { timestamp, .. } => *timestamp,
        }
    }
}

pub struct EventBus;

impl EventBus {
    /// Synchronous, ordered event reduction ensuring state mutations have delivery guarantees.
    /// Order of execution: Persist to Transcript -> Mutate WorldModel -> Mutate CanonicalAgentState.
    pub fn dispatch(
        event: &AgentEvent,
        session_id: &str,
        state: &mut CanonicalAgentState,
        world: &mut WorldModel,
        transcript: Option<&TranscriptEngine>,
    ) {
        // 1. Persist event to transcript if available
        if let Some(eng) = transcript {
            match event {
                AgentEvent::UserMessage { content, .. } => {
                    eng.append_user_input(session_id, content);
                }
                AgentEvent::AgentDecision {
                    action_summary,
                    plan,
                    ..
                } => {
                    let summary = format!("[DECISION]: {}\nPlan: {:?}", action_summary, plan);
                    eng.append_planner_response(session_id, None, None, Some(summary));
                }
                AgentEvent::ToolSucceeded {
                    action_name,
                    output,
                    ..
                } => {
                    let out_str = output
                        .as_str()
                        .map(|s| s.to_string())
                        .unwrap_or_else(|| output.to_string());
                    eng.append_tool_execution(session_id, action_name, &out_str, StepStatus::Done);
                }
                AgentEvent::ToolFailed {
                    action_name, error, ..
                } => {
                    eng.append_tool_execution(session_id, action_name, error, StepStatus::Error);
                }
                AgentEvent::FileObserved {
                    path,
                    exists,
                    size_bytes,
                    ..
                } => {
                    let msg = format!(
                        "File Observation: {} | Exists: {} | Size: {} bytes",
                        path, exists, size_bytes
                    );
                    eng.append_tool_execution(session_id, "file_observer", &msg, StepStatus::Done);
                }
                AgentEvent::ProcessObserved {
                    pid,
                    status,
                    cmd_line,
                    ..
                } => {
                    let msg = format!(
                        "Process Observation: PID {} | Status: {} | Cmd: {}",
                        pid, status, cmd_line
                    );
                    eng.append_tool_execution(
                        session_id,
                        "process_observer",
                        &msg,
                        StepStatus::Done,
                    );
                }
                _ => {}
            }
        }

        // 2. Reduce event into WorldModel (OS Machine State)
        world.apply_event(event);

        // 3. Reduce event into CanonicalAgentState (Task Intent State)
        StateReducer::apply_event(state, event);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_event_bus_dispatch_delivery() {
        let mut state = CanonicalAgentState::new("task-1", "Test goal");
        let mut world = WorldModel::default();

        let event = AgentEvent::ToolSucceeded {
            action_id: "act-1".to_string(),
            action_name: "write_file".to_string(),
            output: serde_json::json!({ "path": "test.txt", "bytes": 100 }),
            elapsed_ms: 15,
            timestamp: 1000,
        };

        EventBus::dispatch(&event, "session-1", &mut state, &mut world, None);

        assert_eq!(state.version, 2);
        assert_eq!(state.ledger.entries.len(), 1);
    }
}
