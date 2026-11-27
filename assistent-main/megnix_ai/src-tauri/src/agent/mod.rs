pub mod auditor;
pub mod canonical_state;
pub mod duplicate_guard;
pub mod event_bus;
pub mod execution_ledger;
pub mod iteration_guard;
pub mod policy;
pub mod progress;
pub mod session_rollup;
pub mod state_reducer;
pub mod task_state;
pub mod telemetry;

pub use auditor::{AgentAuditor, StepAudit, TaskAuditReport};
pub use canonical_state::{ActiveSkillGuard, CanonicalAgentState};
pub use event_bus::{AgentEvent, EventBus};
pub use session_rollup::{build_auto_rollup, render_session_history_envelope, SessionRollup};
pub use duplicate_guard::{GuardDecision, StateAwareDuplicateGuard};
pub use execution_ledger::{ExecutionLedger, LedgerEntry};
pub use iteration_guard::{EscalationLevel, IterationProgressGuard};
pub use policy::{PolicyDecision, PolicyEngine, PolicyOutcome};
pub use progress::{ProgressEvidence, ProgressEvaluator};
pub use state_reducer::{ActionOutcome, StateReducer};
pub use task_state::{Assumption, AssumptionStatus, StepStatus, TaskState, TaskStep};
pub use telemetry::{
    CausalTrace, OperationalTelemetry, ReasoningTrace, StepAuditLog, TelemetryLogger,
};

use crate::executor::uia::UiaClient;
use crate::voice::tts_native::NativeTts;
use anyhow::{anyhow, Result};
use once_cell::sync::Lazy;
use parking_lot::RwLock;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};

// ============================================================================
// TYPES
// ============================================================================

fn default_args() -> serde_json::Value {
    serde_json::json!({})
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommandCall {
    #[serde(alias = "command")]
    pub name: String,
    #[serde(default = "default_args")]
    pub args: serde_json::Value,
    #[serde(default)]
    pub id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommandResult {
    pub command_id: String,
    pub command_name: String,
    pub success: bool,
    pub result: serde_json::Value,
    pub error: Option<String>,
    #[serde(default)]
    pub security_check: Option<serde_json::Value>,
}

/// Agent Processor - handles command detection
pub struct AgentProcessor;

impl AgentProcessor {
    /// Detect commands from LLM response using modern patterns
    /// Supports multiple formats: <cmd> tags, JSON, function calls
    pub fn detect_commands(response: &str) -> Vec<CommandCall> {
        let mut commands = Vec::new();

        // ONLY extract commands that are strictly enclosed in <cmd> tags.
        if let Some(cmd_tags) = Self::extract_cmd_tags(response) {
            commands.extend(cmd_tags);
        }

        commands
    }

    /// Extract commands from <cmd>...</cmd> tags
    fn extract_cmd_tags(text: &str) -> Option<Vec<CommandCall>> {
        // Use (?s) flag for DotAll mode to match across newlines
        let re = Regex::new(r"(?s)<cmd>(.*?)</cmd>").ok()?;
        let mut result = Vec::new();

        for (idx, caps) in re.captures_iter(text).enumerate() {
            let json_str = caps[1].trim();

            // 1. Try modern Meta-Tool Action style (an array of actions)
            if let Ok(actions) = serde_json::from_str::<Vec<serde_json::Value>>(json_str) {
                for (a_idx, action) in actions.iter().enumerate() {
                    if let Some(name) = action.get("action").and_then(|v| v.as_str()) {
                        result.push(CommandCall {
                            name: name.to_string(),
                            args: action.clone(),
                            id: format!("cmd_{}_{}", idx, a_idx),
                        });
                    }
                }
                continue;
            }

            // 2. Try single object style (common for high-data commands)
            if let Ok(action) = serde_json::from_str::<serde_json::Value>(json_str) {
                if let Some(name) = action.get("action").and_then(|v| v.as_str()) {
                    result.push(CommandCall {
                        name: name.to_string(),
                        args: action.clone(),
                        id: format!("cmd_{}", idx),
                    });
                    continue;
                }

                // 3. Try legacy "commands": [...] style
                if let Some(cmds) = action.get("commands").and_then(|v| v.as_array()) {
                    for cmd in cmds {
                        if let (Some(name), Some(args)) = (
                            cmd.get("name").and_then(|v| v.as_str()),
                            cmd.get("arguments").or_else(|| cmd.get("args")),
                        ) {
                            result.push(CommandCall {
                                name: name.to_string(),
                                args: args.clone(),
                                id: format!("cmd_{}", idx),
                            });
                        }
                    }
                }
            }
        }

        if !result.is_empty() {
            Some(result)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_detect_json_commands() {
        let response =
            r#"<cmd>{"commands": [{"name": "get_active_windows", "arguments": {}}]}</cmd>"#;
        let commands = AgentProcessor::detect_commands(response);
        assert!(!commands.is_empty());
        assert_eq!(commands[0].name, "get_active_windows");
    }

    #[test]
    fn test_detect_modern_action_commands() {
        let response =
            r#"<cmd>[{"action": "file_system_op", "op": "read", "path": "test.txt"}]</cmd>"#;
        let commands = AgentProcessor::detect_commands(response);
        assert!(!commands.is_empty());
        assert_eq!(commands[0].name, "file_system_op");
        assert_eq!(commands[0].args["op"], "read");
    }

    #[test]
    fn test_canonical_state_observation() {
        let mut state = CanonicalAgentState::new("test-task-1", "Test Goal");
        let outcome = ActionOutcome {
            action_id: "step-1".to_string(),
            action_type: "web_search".to_string(),
            arguments: serde_json::json!({"query": "Megnix AI"}),
            success: true,
            message: "Search completed successfully".to_string(),
            observations: vec![crate::memory::knowledge_store::Observation {
                source_step: 1,
                action_id: "step-1".to_string(),
                kind: "web_search".to_string(),
                source: "Google".to_string(),
                content: "Megnix AI is an open source AI assistant".to_string(),
                affected_resources: vec!["https://megnix.ai".to_string()],
                timestamp: 1000,
            }],
            affected_resources: vec!["https://megnix.ai".to_string()],
            artifacts: vec![],
            errors: vec![],
            timestamp: 1000,
        };

        StateReducer::apply(&mut state, &outcome);

        assert_eq!(state.version, 2);
        assert_eq!(state.ledger.entries.len(), 1);
        assert_eq!(state.knowledge.observations.len(), 1);
        assert_eq!(
            state.knowledge.observations[0].content,
            "Megnix AI is an open source AI assistant"
        );
    }
}
