// src-tauri/src/runtime/envelope.rs
// Phase 4: Pluggable RuntimeEnvelope & Prompt Injection Layer

use crate::agent::canonical_state::CanonicalAgentState;

/// Provider-neutral structured prompt envelope
pub struct PromptEnvelope {
    pub mission: String,
    pub active_subgoal: String,
    pub last_action: String,
    pub last_outcome: String,
    pub progress_summary: String,
    pub budget_remaining_turns: usize,
}

pub trait RuntimeEnvelope: Send + Sync {
    fn build_system(&self) -> String;
    fn build_runtime_state(&self, state: &CanonicalAgentState, remaining_turns: usize) -> String;
}

/// Standard Runtime Envelope Builder
pub struct StandardRuntimeEnvelope;

impl RuntimeEnvelope for StandardRuntimeEnvelope {
    fn build_system(&self) -> String {
        "You are Megnix AI Agent operating inside a desktop environment.".to_string()
    }

    fn build_runtime_state(&self, state: &CanonicalAgentState, remaining_turns: usize) -> String {
        let last_entry = state.ledger.entries.last();
        let last_action = last_entry
            .map(|e| e.action_name.clone())
            .unwrap_or_else(|| "None".to_string());
        let last_outcome = last_entry
            .map(|e| format!("{} - {}", e.status, e.result_summary))
            .unwrap_or_else(|| "Initial turn".to_string());

        let active_obj = if state.task.current_objective.is_empty() {
            "Executing active task step"
        } else {
            &state.task.current_objective
        };

        format!(
            "[RUNTIME STATE]\n\
             Mission: {}\n\
             Active Subgoal: {}\n\
             Last Action: {}\n\
             Last Outcome: {}\n\
             State Version: v{}\n\
             Ledger History Count: {}\n\
             Available Budget: {} turn(s) remaining\n\
             Instruction: Output <cmd>[...]</cmd> to execute next action, or <task_complete> if done.\n",
            state.task.goal,
            active_obj,
            last_action,
            last_outcome,
            state.version,
            state.ledger.entries.len(),
            remaining_turns
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_runtime_envelope_builder() {
        let state = CanonicalAgentState::new("t1", "Fix database connection retry");
        let envelope = StandardRuntimeEnvelope;
        let prompt = envelope.build_runtime_state(&state, 20);
        assert!(prompt.contains("Mission: Fix database connection retry"));
        assert!(prompt.contains("20 turn(s) remaining"));
    }
}
