// src-tauri/src/agent/policy.rs
// Phase 3: PolicyEngine & Decision Subsystem

use super::canonical_state::CanonicalAgentState;
use super::progress::ProgressEvidence;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum PolicyDecision {
    Continue,
    Retry { reason: String },
    Replan { reason: String },
    Delegate { worker_type: String, sub_task: String },
    AskUser { prompt: String },
    Complete { summary: String },
    Abort { reason: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PolicyOutcome {
    pub decision: PolicyDecision,
    pub confidence: f32,
    pub reason: String,
}

pub struct PolicyEngine;

impl PolicyEngine {
    /// Evaluates current state, progress evidence, and stagnant turn count to yield a PolicyOutcome
    pub fn evaluate(
        state: &CanonicalAgentState,
        evidence: &ProgressEvidence,
        consecutive_stagnant_turns: usize,
    ) -> PolicyOutcome {
        // 1. Check for explicit completion signals in task blockers
        if state.task.plan.iter().all(|s| s.status == crate::agent::task_state::StepStatus::Completed)
            && !state.task.plan.is_empty()
        {
            return PolicyOutcome {
                decision: PolicyDecision::Complete {
                    summary: "All plan steps successfully completed.".to_string(),
                },
                confidence: 0.98,
                reason: "Plan objectives verified completed.".to_string(),
            };
        }

        // 2. Check stagnant turns (3 consecutive 0-progress turns)
        if consecutive_stagnant_turns >= 3 {
            return PolicyOutcome {
                decision: PolicyDecision::Replan {
                    reason: format!(
                        "Stasis detected: {} consecutive actions produced 0 progress evidence.",
                        consecutive_stagnant_turns
                    ),
                },
                confidence: 0.92,
                reason: "3 consecutive stagnant turns triggered automatic replan.".to_string(),
            };
        }

        // 3. Check for repeated duplicate action loops
        if evidence.duplicate_action {
            return PolicyOutcome {
                decision: PolicyDecision::Retry {
                    reason: "Duplicate action call pattern detected. Pivot tool parameters.".to_string(),
                },
                confidence: 0.88,
                reason: "Duplicate action detected in recent ledger history.".to_string(),
            };
        }

        // 4. Default: Continue execution
        PolicyOutcome {
            decision: PolicyDecision::Continue,
            confidence: 0.95,
            reason: "Progress evidence verified. Continue execution.".to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_policy_engine_stasis_replan() {
        let state = CanonicalAgentState::new("t1", "test");
        let ev = ProgressEvidence::default();
        let outcome = PolicyEngine::evaluate(&state, &ev, 3);
        assert!(matches!(outcome.decision, PolicyDecision::Replan { .. }));
        assert_eq!(outcome.confidence, 0.92);
    }

    #[test]
    fn test_scenario_positive_progress_chain() {
        use crate::agent::progress::ProgressEvaluator;
        use crate::agent::state_reducer::{ActionOutcome, StateReducer};
        use crate::memory::knowledge_store::Observation;

        let mut state = CanonicalAgentState::new("task-scenario-1", "Refactor db connection retry in src/db.rs");
        state.task.plan = vec![
            crate::agent::task_state::TaskStep {
                step_id: "step-1".to_string(),
                objective: "Inspect src/db.rs".to_string(),
                status: crate::agent::task_state::StepStatus::Pending,
            },
            crate::agent::task_state::TaskStep {
                step_id: "step-2".to_string(),
                objective: "Write refactored logic".to_string(),
                status: crate::agent::task_state::StepStatus::Pending,
            },
        ];

        // TURN 1: Read file -> Knowledge gained
        let outcome_1 = ActionOutcome {
            action_id: "act-1".to_string(),
            action_type: "file_system_op".to_string(),
            arguments: serde_json::json!({"op": "read", "path": "src/db.rs"}),
            success: true,
            message: "File read successfully".to_string(),
            observations: vec![Observation {
                source_step: 1,
                action_id: "act-1".to_string(),
                kind: "file_read".to_string(),
                source: "src/db.rs".to_string(),
                content: "pub fn connect_with_retry() {}".to_string(),
                affected_resources: vec!["src/db.rs".to_string()],
                timestamp: 100,
            }],
            affected_resources: vec![],
            artifacts: vec![],
            errors: vec![],
            timestamp: 100,
        };
        StateReducer::apply(&mut state, &outcome_1);
        let ev_1 = ProgressEvaluator::evaluate(&state, &outcome_1);
        let policy_1 = PolicyEngine::evaluate(&state, &ev_1, 0);

        assert_eq!(policy_1.decision, PolicyDecision::Continue);
        assert_eq!(policy_1.confidence, 0.95);
        assert!(ev_1.has_progress());
        assert_eq!(ev_1.new_symbols_found, 1);

        // Mark step 1 completed
        state.task.plan[0].status = crate::agent::task_state::StepStatus::Completed;

        // TURN 2: Write file -> File modified
        let outcome_2 = ActionOutcome {
            action_id: "act-2".to_string(),
            action_type: "file_system_op".to_string(),
            arguments: serde_json::json!({"op": "write", "path": "src/db.rs"}),
            success: true,
            message: "File updated".to_string(),
            observations: vec![],
            affected_resources: vec!["src/db.rs".to_string()],
            artifacts: vec![],
            errors: vec![],
            timestamp: 200,
        };
        StateReducer::apply(&mut state, &outcome_2);
        let ev_2 = ProgressEvaluator::evaluate(&state, &outcome_2);
        state.task.plan[1].status = crate::agent::task_state::StepStatus::Completed;
        let policy_2 = PolicyEngine::evaluate(&state, &ev_2, 0);

        assert!(matches!(policy_2.decision, PolicyDecision::Complete { .. }));
        assert_eq!(policy_2.confidence, 0.98);
    }

    #[test]
    fn test_scenario_stasis_oscillation_replan() {
        use crate::agent::progress::ProgressEvaluator;
        use crate::agent::state_reducer::{ActionOutcome, StateReducer};

        let mut state = CanonicalAgentState::new("task-scenario-2", "Search for missing config");
        let outcome = ActionOutcome {
            action_id: "act-read".to_string(),
            action_type: "file_system_op".to_string(),
            arguments: serde_json::json!({"op": "search", "query": "missing_config"}),
            success: true,
            message: "0 matches found".to_string(),
            observations: vec![],
            affected_resources: vec![],
            artifacts: vec![],
            errors: vec![],
            timestamp: 100,
        };

        // Execute 3 consecutive zero-evidence turns
        for _ in 0..3 {
            StateReducer::apply(&mut state, &outcome);
        }
        let ev = ProgressEvaluator::evaluate(&state, &outcome);
        let policy = PolicyEngine::evaluate(&state, &ev, 3);

        assert!(matches!(policy.decision, PolicyDecision::Replan { .. }));
        assert_eq!(policy.confidence, 0.92);
    }

    #[test]
    fn test_scenario_duplicate_action_pivot() {
        use crate::agent::progress::ProgressEvaluator;
        use crate::agent::state_reducer::{ActionOutcome, StateReducer};

        let mut state = CanonicalAgentState::new("task-scenario-3", "Run terminal build");
        let outcome = ActionOutcome {
            action_id: "act-term".to_string(),
            action_type: "terminal_op".to_string(),
            arguments: serde_json::json!({"command": "cargo build"}),
            success: false,
            message: "Build error".to_string(),
            observations: vec![],
            affected_resources: vec![],
            artifacts: vec![],
            errors: vec!["error[E0425]: cannot find value `foo`".to_string()],
            timestamp: 100,
        };

        StateReducer::apply(&mut state, &outcome);
        StateReducer::apply(&mut state, &outcome);

        let ev = ProgressEvaluator::evaluate(&state, &outcome);
        assert!(ev.duplicate_action);

        let policy = PolicyEngine::evaluate(&state, &ev, 1);
        assert!(matches!(policy.decision, PolicyDecision::Retry { .. }));
        assert_eq!(policy.confidence, 0.88);
    }
}
