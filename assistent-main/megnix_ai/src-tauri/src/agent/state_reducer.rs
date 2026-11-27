use super::canonical_state::CanonicalAgentState;
use super::event_bus::AgentEvent;
use super::execution_ledger::LedgerEntry;
use crate::memory::knowledge_store::Observation;
use serde::{Deserialize, Serialize};

/// ActionOutcome - Normalized execution event produced by tool dispatches.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActionOutcome {
    pub action_id: String,
    pub action_type: String,
    pub arguments: serde_json::Value,
    pub success: bool,
    pub message: String,
    pub observations: Vec<Observation>,
    pub affected_resources: Vec<String>,
    pub artifacts: Vec<String>,
    pub errors: Vec<String>,
    pub timestamp: u64,
}

pub struct StateReducer;

impl StateReducer {
    /// Structurally reduce AgentEvent enums into CanonicalAgentState & ProvenFacts
    pub fn apply_event(state: &mut CanonicalAgentState, event: &AgentEvent) {
        match event {
            AgentEvent::ToolSucceeded {
                action_id,
                action_name,
                output,
                timestamp,
                ..
            } => {
                let sequence = state.ledger.entries.len() + 1;
                state.ledger.append(LedgerEntry {
                    sequence,
                    step: state.task.plan.len(),
                    action_id: action_id.clone(),
                    action_name: action_name.clone(),
                    args: output.clone(),
                    status: "SUCCESS".to_string(),
                    result_summary: format!("Tool {} succeeded", action_name),
                    timestamp: *timestamp,
                });

                if action_name == "write_file"
                    || action_name == "edit_file"
                    || action_name == "create_document"
                {
                    if let Some(path) = output.get("path").and_then(|p| p.as_str()) {
                        state.knowledge.track_artifact(path);
                        state.proven_facts.push(crate::agent::canonical_state::ProvenFact {
                            fact: format!("File created/updated: {}", path),
                            source: action_name.clone(),
                            observed_at: *timestamp,
                            verification_status: crate::world_model::VerificationStatus::Verified,
                            confidence: crate::world_model::ConfidenceLevel::High,
                        });
                    }
                }
                state.task.open_blockers.clear();
            }
            AgentEvent::ToolFailed {
                action_id,
                action_name,
                error,
                timestamp,
                ..
            } => {
                let sequence = state.ledger.entries.len() + 1;
                state.ledger.append(LedgerEntry {
                    sequence,
                    step: state.task.plan.len(),
                    action_id: action_id.clone(),
                    action_name: action_name.clone(),
                    args: serde_json::Value::Null,
                    status: "FAILED".to_string(),
                    result_summary: error.clone(),
                    timestamp: *timestamp,
                });
                let fail_msg = format!("Action '{}' failed: {}", action_name, error);
                if !state.task.known_failures.contains(&fail_msg) {
                    state.task.known_failures.push(fail_msg.clone());
                }
                state.task.open_blockers.push(fail_msg);
            }
            AgentEvent::AgentDecision {
                action_summary,
                plan,
                ..
            } => {
                state.task.current_objective = action_summary.clone();
                if !plan.is_empty() {
                    state.task.plan = plan
                        .iter()
                        .enumerate()
                        .map(|(i, p)| crate::agent::task_state::TaskStep {
                            step_id: format!("step-{}", i + 1),
                            objective: p.clone(),
                            status: crate::agent::task_state::StepStatus::Pending,
                        })
                        .collect();
                }
            }
            _ => {}
        }
        state.version += 1;
    }
    /// Apply an ActionOutcome to atomically mutate CanonicalAgentState
    pub fn apply(state: &mut CanonicalAgentState, outcome: &ActionOutcome) {
        // 1. Record immutable ledger event
        let sequence = state.ledger.entries.len() + 1;
        state.ledger.append(LedgerEntry {
            sequence,
            step: state.task.plan.len(),
            action_id: outcome.action_id.clone(),
            action_name: outcome.action_type.clone(),
            args: outcome.arguments.clone(),
            status: if outcome.success {
                "SUCCESS".to_string()
            } else {
                "FAILED".to_string()
            },
            result_summary: outcome.message.clone(),
            timestamp: outcome.timestamp,
        });

        // 2. Ingest deterministic observations into KnowledgeStore and discovered_facts
        for obs in &outcome.observations {
            state.knowledge.add_observation(obs.clone());
            if !obs.content.is_empty() {
                let fact = format!("[{}] {}", obs.kind, obs.content);
                if !state.task.discovered_facts.contains(&fact) {
                    state.task.discovered_facts.push(fact);
                }
            }
        }
        for res in &outcome.affected_resources {
            let res_fact = format!("Accessed resource: {}", res);
            if !state.task.discovered_facts.contains(&res_fact) {
                state.task.discovered_facts.push(res_fact);
            }
        }
        for artifact in &outcome.artifacts {
            state.knowledge.track_artifact(artifact);
        }

        // 3. Update task blockers and failures
        if !outcome.success {
            let fail_msg = format!("Action '{}' failed: {}", outcome.action_type, outcome.message);
            if !state.task.known_failures.contains(&fail_msg) {
                state.task.known_failures.push(fail_msg.clone());
            }
            state.task.open_blockers.push(fail_msg);
        } else {
            state.task.open_blockers.clear();
        }

        // 4. Handle AI explicit state_update action if present
        if outcome.action_type == "task_state_update"
            || outcome.action_type == "state_update"
            || outcome.action_type.starts_with("Working Memory")
            || outcome.action_type.starts_with("Updating Working Memory")
            || outcome.arguments.get("current_objective").is_some()
        {
            if let Some(obj) = outcome.arguments.get("current_objective").and_then(|v| v.as_str()) {
                state.task.current_objective = obj.to_string();
            }
            if let Some(completed) = outcome.arguments.get("completed_milestone").and_then(|v| v.as_str()) {
                if !state.task.completed_objectives.contains(&completed.to_string()) {
                    state.task.completed_objectives.push(completed.to_string());
                }
            }
            if let Some(fact) = outcome.arguments.get("discovered_fact").and_then(|v| v.as_str()) {
                let fact_str = fact.to_string();
                if !state.task.discovered_facts.contains(&fact_str) {
                    state.task.discovered_facts.push(fact_str);
                }
            }
        }

        state.version += 1;
    }
}
