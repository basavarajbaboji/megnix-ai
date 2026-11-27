// src-tauri/src/agent/duplicate_guard.rs
// State-Aware Action Deduplication & Stagnation Detection Engine

use super::canonical_state::CanonicalAgentState;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum GuardDecision {
    Allow,
    BlockRedundant {
        existing_observation: String,
        reason: String,
    },
}

pub struct StateAwareDuplicateGuard;

impl StateAwareDuplicateGuard {
    /// Inspects CanonicalAgentState to block redundant idempotent tool executions
    pub fn check_action(
        state: &CanonicalAgentState,
        action_name: &str,
        args: &serde_json::Value,
    ) -> GuardDecision {
        // Only guard idempotent read-only or search actions
        let is_idempotent = action_name == "web_search"
            || action_name == "memory_op"
            || action_name == "SystemInfo"
            || (action_name == "file_system_op"
                && args
                    .get("op")
                    .and_then(|o| o.as_str())
                    .map(|op| op == "read" || op == "list" || op == "search" || op == "tree")
                    .unwrap_or(false))
            || action_name.ends_with(".read")
            || action_name.ends_with(".list");

        if !is_idempotent {
            return GuardDecision::Allow;
        }

        // Check if identical successful call already exists in ledger
        for entry in state.ledger.entries.iter().rev() {
            if entry.action_name == action_name
                && entry.args == *args
                && entry.status.to_uppercase() == "SUCCESS"
            {
                // If this is a file read, verify the file hasn't been modified since
                if action_name == "file_system_op" {
                    if let Some(path) = args.get("path").and_then(|p| p.as_str()) {
                        let file_modified_after = state.ledger.entries.iter().any(|e| {
                            e.sequence > entry.sequence
                                && (e.action_name == "file_system_op"
                                    || e.action_name == "write_multiple_files")
                                && e.args.get("path").and_then(|p| p.as_str()) == Some(path)
                                && e.args
                                    .get("op")
                                    .and_then(|o| o.as_str())
                                    .map(|op| op == "write" || op == "replace" || op == "append")
                                    .unwrap_or(false)
                        });
                        if file_modified_after {
                            // File was modified after previous read, allow re-reading fresh state
                            return GuardDecision::Allow;
                        }
                    }
                }

                return GuardDecision::BlockRedundant {
                    existing_observation: entry.result_summary.clone(),
                    reason: format!(
                        "Redundant action detected: '{}' with identical arguments was already executed successfully in step {}. Result is already in working memory. Proceed with next action or synthesize answer.",
                        action_name, entry.step
                    ),
                };
            }
        }

        GuardDecision::Allow
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::canonical_state::CanonicalAgentState;
    use crate::agent::state_reducer::{ActionOutcome, StateReducer};

    #[test]
    fn test_duplicate_guard_blocking() {
        let mut state = CanonicalAgentState::new("task-123", "Search for Megnix");
        let outcome = ActionOutcome {
            action_id: "step-1".to_string(),
            action_type: "web_search".to_string(),
            arguments: serde_json::json!({"query": "Megnix AI"}),
            success: true,
            message: "Search completed".to_string(),
            observations: vec![],
            affected_resources: vec![],
            artifacts: vec![],
            errors: vec![],
            timestamp: 1000,
        };
        StateReducer::apply(&mut state, &outcome);

        // Identical web_search should be blocked as redundant
        let decision = StateAwareDuplicateGuard::check_action(
            &state,
            "web_search",
            &serde_json::json!({"query": "Megnix AI"}),
        );

        assert!(matches!(decision, GuardDecision::BlockRedundant { .. }));

        // Different query should be Allowed
        let decision_new = StateAwareDuplicateGuard::check_action(
            &state,
            "web_search",
            &serde_json::json!({"query": "Other Query"}),
        );

        assert_eq!(decision_new, GuardDecision::Allow);
    }
}
