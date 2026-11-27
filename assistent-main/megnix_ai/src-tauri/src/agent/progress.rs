// src-tauri/src/agent/progress.rs
// Phase 2: Evidence-Based Progress & Measurement Subsystem

use super::canonical_state::CanonicalAgentState;
use super::state_reducer::ActionOutcome;
use serde::{Deserialize, Serialize};

/// Structured evidence derived from a single tool execution turn
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ProgressEvidence {
    pub files_modified: usize,
    pub new_symbols_found: usize,
    pub tests_passed: usize,
    pub tests_failed: usize,
    pub errors_introduced: usize,
    pub duplicate_action: bool,
    pub knowledge_gained: bool,
}

impl ProgressEvidence {
    /// Returns true if this step produced meaningful progress evidence
    pub fn has_progress(&self) -> bool {
        self.files_modified > 0
            || self.new_symbols_found > 0
            || self.tests_passed > 0
            || self.knowledge_gained
    }
}

/// Evaluates execution outcomes against state to produce deterministic ProgressEvidence
pub struct ProgressEvaluator;

impl ProgressEvaluator {
    pub fn evaluate(state: &CanonicalAgentState, outcome: &ActionOutcome) -> ProgressEvidence {
        let mut evidence = ProgressEvidence::default();

        // 1. Check file modifications
        evidence.files_modified = outcome.affected_resources.len() + outcome.artifacts.len();

        // 2. Check knowledge gain & observations
        if !outcome.observations.is_empty() {
            evidence.knowledge_gained = true;
        }
        for obs in &outcome.observations {
            if obs.content.contains("fn ") || obs.content.contains("struct ") || obs.content.contains("pub ") {
                evidence.new_symbols_found += 1;
            }
        }

        // 3. Check duplicate action execution in ledger
        let action_name = &outcome.action_type;
        let recent_matches = state
            .ledger
            .entries
            .iter()
            .rev()
            .take(3)
            .filter(|e| e.action_name == *action_name)
            .count();

        if recent_matches >= 2 {
            evidence.duplicate_action = true;
        }

        // 4. Inspect test output patterns
        let msg_lower = outcome.message.to_lowercase();
        if msg_lower.contains("test result: ok") || msg_lower.contains("tests passed") {
            evidence.tests_passed += 1;
        } else if msg_lower.contains("test failed") || msg_lower.contains("FAILED") {
            evidence.tests_failed += 1;
        }

        if !outcome.success && !outcome.errors.is_empty() {
            evidence.errors_introduced += outcome.errors.len();
        }

        evidence
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_progress_evaluator_evidence() {
        let state = CanonicalAgentState::new("t1", "test");
        let outcome = ActionOutcome {
            action_id: "a1".to_string(),
            action_type: "file_system_op".to_string(),
            arguments: serde_json::json!({}),
            success: true,
            message: "test result: ok. 5 passed".to_string(),
            observations: vec![],
            affected_resources: vec!["src/main.rs".to_string()],
            artifacts: vec![],
            errors: vec![],
            timestamp: 100,
        };

        let ev = ProgressEvaluator::evaluate(&state, &outcome);
        assert!(ev.has_progress());
        assert_eq!(ev.files_modified, 1);
        assert_eq!(ev.tests_passed, 1);
    }
}
