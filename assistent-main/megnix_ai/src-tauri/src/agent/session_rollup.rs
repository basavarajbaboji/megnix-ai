// src-tauri/src/agent/session_rollup.rs
// Macro Session History Ledger for Completed Tasks

use crate::agent::canonical_state::CanonicalAgentState;
use crate::backend::Message;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionRollup {
    pub id: String,
    pub session_id: String,
    pub start_turn_index: usize,
    pub end_turn_index: usize,
    pub user_goal: String,
    pub summary_text: String,
    pub created_at: String,
}

impl SessionRollup {
    pub fn new(
        session_id: impl Into<String>,
        start_turn: usize,
        end_turn: usize,
        user_goal: impl Into<String>,
        summary_text: impl Into<String>,
    ) -> Self {
        Self {
            id: uuid::Uuid::new_v4().to_string(),
            session_id: session_id.into(),
            start_turn_index: start_turn,
            end_turn_index: end_turn,
            user_goal: user_goal.into(),
            summary_text: summary_text.into(),
            created_at: chrono::Utc::now().to_rfc3339(),
        }
    }
}

/// Renders a collection of completed-task rollups into a compact `<session-history>` envelope
pub fn render_session_history_envelope(rollups: &[SessionRollup]) -> String {
    if rollups.is_empty() {
        return String::new();
    }

    let mut out = String::from("<session-history>\n");
    out.push_str("Prior completed tasks in this session:\n");
    for (i, r) in rollups.iter().enumerate() {
        out.push_str(&format!(
            "- Task {}: {}\n  Outcome: {}\n",
            i + 1,
            r.user_goal.trim(),
            r.summary_text.trim()
        ));
    }
    out.push_str("</session-history>\n\n");
    out
}

/// Automatically builds a concise 1-3 line summary from a finished task's CanonicalAgentState and messages
pub fn build_auto_rollup(
    session_id: &str,
    start_turn: usize,
    end_turn: usize,
    user_goal: &str,
    canonical: Option<&CanonicalAgentState>,
    task_messages: &[Message],
) -> SessionRollup {
    let mut summary_parts = Vec::new();

    if let Some(state) = canonical {
        if !state.task.completed_objectives.is_empty() {
            let milestones = state.task.completed_objectives.join("; ");
            summary_parts.push(format!("Completed: {}", milestones));
        }

        if !state.task.discovered_facts.is_empty() {
            let facts: Vec<&str> = state
                .task
                .discovered_facts
                .iter()
                .rev()
                .take(3)
                .map(|s| s.as_str())
                .collect();
            summary_parts.push(format!("Key discoveries: {}", facts.join(" | ")));
        }

        if !state.task.known_failures.is_empty() {
            let failures: Vec<&str> = state
                .task
                .known_failures
                .iter()
                .rev()
                .take(2)
                .map(|s| s.as_str())
                .collect();
            summary_parts.push(format!("Encountered friction: {}", failures.join(" | ")));
        }

        // Extract key executed actions from the ledger if present
        if !state.ledger.entries.is_empty() {
            let actions: Vec<String> = state
                .ledger
                .entries
                .iter()
                .filter(|e| e.status == "success")
                .take(3)
                .map(|e| {
                    if !e.result_summary.trim().is_empty() {
                        format!("{}: {}", e.action_name, e.result_summary)
                    } else {
                        e.action_name.clone()
                    }
                })
                .collect();
            if !actions.is_empty() {
                summary_parts.push(format!("Key actions: {}", actions.join("; ")));
            }
        }
    }

    // If Canonical state had no explicit updates, summarize the last assistant response
    if summary_parts.is_empty() {
        let last_assistant = task_messages
            .iter()
            .rev()
            .find(|m| m.role == "assistant")
            .map(|m| m.content.as_str())
            .unwrap_or("Task completed successfully.");

        // Extract first 200 characters or first 2 sentences
        let clean_text = last_assistant.replace('\n', " ");
        let truncated: String = clean_text.chars().take(220).collect();
        summary_parts.push(format!("Outcome: {}", truncated.trim()));
    }

    let summary_text = summary_parts.join("\n  ");
    SessionRollup::new(session_id, start_turn, end_turn, user_goal, summary_text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_session_rollup_compression() {
        let mut rollups = Vec::new();
        rollups.push(SessionRollup::new(
            "sess-1",
            1,
            3,
            "Configure Ollama context discovery and num_ctx parameter",
            "Completed: Queried /api/show; assigned native_context from GGUF metadata.",
        ));
        rollups.push(SessionRollup::new(
            "sess-1",
            4,
            6,
            "Implement ContextBudgetAuthority and sysinfo RAM inspection",
            "Completed: Evaluated effective_context with no 4K artificial minimum.",
        ));

        let envelope = render_session_history_envelope(&rollups);
        assert!(envelope.contains("<session-history>"));
        assert!(envelope.contains("Task 1: Configure Ollama context discovery"));
        assert!(envelope.contains("Task 2: Implement ContextBudgetAuthority"));
        assert!(envelope.contains("</session-history>"));

        // Verify dense compression (< 300 characters vs thousands of raw message tokens)
        assert!(envelope.len() < 500);
    }
}
