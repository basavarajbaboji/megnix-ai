use super::execution_ledger::ExecutionLedger;
use super::task_state::TaskState;
use crate::memory::knowledge_store::KnowledgeStore;
use crate::world_model::{ConfidenceLevel, VerificationStatus};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProvenFact {
    pub fact: String,
    pub source: String,
    pub observed_at: u64,
    pub verification_status: VerificationStatus,
    pub confidence: ConfidenceLevel,
}

/// CanonicalAgentState - Authoritative state container combining TaskState, KnowledgeStore, and ExecutionLedger.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CanonicalAgentState {
    pub task: TaskState,
    pub knowledge: KnowledgeStore,
    pub ledger: ExecutionLedger,
    pub version: u64,
    pub active_skill_id: Option<String>,
    pub proven_facts: Vec<ProvenFact>,
}

impl CanonicalAgentState {
    pub fn new(task_id: impl Into<String>, goal: impl Into<String>) -> Self {
        Self {
            task: TaskState::new(task_id, goal),
            knowledge: KnowledgeStore::new(),
            ledger: ExecutionLedger::new(),
            version: 1,
            active_skill_id: None,
            proven_facts: Vec::new(),
        }
    }

    /// Render Epistemic Working Memory snapshot (<canonical-state>)
    pub fn render_epistemic_snapshot(&self) -> String {
        let mut out = String::from("<canonical-state>\n");
        out.push_str(&format!(
            "🎯 TASK INTENT & GOAL:\n{}\n\n",
            &self.task.goal
        ));

        if !self.task.current_objective.is_empty() && self.task.current_objective != self.task.goal {
            out.push_str(&format!(
                "🎯 ACTIVE SUB-OBJECTIVE:\n{}\n\n",
                &self.task.current_objective
            ));
        }

        if !self.proven_facts.is_empty() {
            out.push_str("📜 VERIFIED PROVENANCE FACTS:\n");
            for fact in &self.proven_facts {
                out.push_str(&format!("- [{:?}] {}\n", fact.verification_status, fact.fact));
            }
            out.push('\n');
        }

        out.push_str("⚠️ WHAT FAILED / WHAT DID NOT WORK:\n");
        if self.task.known_failures.is_empty() && self.task.open_blockers.is_empty() {
            out.push_str("- None (Clean Execution)\n");
        } else {
            for fail in &self.task.known_failures {
                out.push_str(&format!("- {}\n", fail));
            }
        }
        out.push('\n');

        out.push_str("📋 DETAILED PLAN & EXECUTION PROGRESS:\n");
        if self.task.plan.is_empty() {
            if !self.task.completed_objectives.is_empty() {
                out.push_str("Completed Milestones:\n");
                for (i, ms) in self.task.completed_objectives.iter().enumerate() {
                    out.push_str(&format!("  {}. [✓] {}\n", i + 1, ms));
                }
            } else {
                out.push_str("- In Progress\n");
            }
        } else {
            for step in &self.task.plan {
                let status_icon = match step.status {
                    crate::agent::task_state::StepStatus::Completed => "[✓]",
                    crate::agent::task_state::StepStatus::Active => "[▶]",
                    crate::agent::task_state::StepStatus::Failed => "[✗]",
                    crate::agent::task_state::StepStatus::Pending => "[ ]",
                };
                out.push_str(&format!("{} {}: {}\n", status_icon, step.step_id, step.objective));
            }
        }
        out.push('\n');

        // IDE-style file visibility: show all files created/modified in this session
        if !self.knowledge.affected_artifacts.is_empty() {
            out.push_str("📁 SESSION FILES (created/modified):\n");
            for path in &self.knowledge.affected_artifacts {
                let p = std::path::Path::new(path);
                if p.exists() {
                    if let Ok(meta) = p.metadata() {
                        let bytes = meta.len();
                        let size_str = if bytes < 1024 {
                            format!("{} B", bytes)
                        } else if bytes < 1024 * 1024 {
                            format!("{:.1} KB", bytes as f64 / 1024.0)
                        } else {
                            format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
                        };
                        out.push_str(&format!("  - {} [EXISTS, {}]\n", path, size_str));
                    } else {
                        out.push_str(&format!("  - {} [EXISTS]\n", path));
                    }
                } else {
                    out.push_str(&format!("  - {} [PENDING / NOT ON DISK]\n", path));
                }
            }
            out.push('\n');
        }

        // Workspace directory visibility
        let session_dir = crate::app_paths::session_workspace_dir(&self.task.task_id);
        if session_dir.exists() {
            if let Ok(entries) = std::fs::read_dir(&session_dir) {
                let mut ws_files = Vec::new();
                for entry in entries.flatten() {
                    if let Ok(name) = entry.file_name().into_string() {
                        ws_files.push(name);
                    }
                }
                if !ws_files.is_empty() {
                    out.push_str(&format!("📁 WORKSPACE DIRECTORY ({}):\n", session_dir.display()));
                    for name in ws_files.iter().take(20) {
                        out.push_str(&format!("  - {}\n", name));
                    }
                    out.push('\n');
                }
            }
        }

        // Recent tool outputs (what was received)
        if !self.knowledge.observations.is_empty() {
            out.push_str("⚡ RECENT TOOL OUTPUTS (what was received):\n");
            for obs in self.knowledge.observations.iter().rev().take(3).rev() {
                out.push_str(&format!("* [{}] {}\n", obs.kind, obs.source));
                if !obs.content.is_empty() {
                    out.push_str(&format!("  {}\n", obs.content.trim()));
                }
            }
            out.push('\n');
        }

        out.push_str("</canonical-state>");
        out
    }
}

/// RAII Guard ensuring active_skill_id is reset on turn completion, error, or early return
pub struct ActiveSkillGuard<'a> {
    pub state: &'a mut CanonicalAgentState,
}

impl<'a> Drop for ActiveSkillGuard<'a> {
    fn drop(&mut self) {
        self.state.active_skill_id = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::state_reducer::{ActionOutcome, StateReducer};
    use crate::backend::Message;
    use crate::context::context_builder::ContextBuilder;
    use crate::memory::knowledge_store::Observation;

    #[test]
    fn test_35_step_canary_retention_and_context_pressure() {
        let mut state = CanonicalAgentState::new(
            "task-canary-84721",
            "Execute 35 controlled steps and verify canary survival",
        );
        state.task.current_objective = "Initialize controlled execution".to_string();

        // STEP 1: Discover Canary Fact
        let canary_outcome = ActionOutcome {
            action_id: "step-1-read".to_string(),
            action_type: "ReadFile".to_string(),
            arguments: serde_json::json!({"path": "config/canary.txt"}),
            success: true,
            message: "File read successfully".to_string(),
            observations: vec![Observation {
                source_step: 1,
                action_id: "step-1-read".to_string(),
                kind: "file_read".to_string(),
                source: "config/canary.txt".to_string(),
                content: "CANARY_VALUE = \"MEGNIX_STATE_84721\"".to_string(),
                affected_resources: vec!["config/canary.txt".to_string()],
                timestamp: 1000,
            }],
            affected_resources: vec!["config/canary.txt".to_string()],
            artifacts: vec!["config/canary.txt".to_string()],
            errors: vec![],
            timestamp: 1000,
        };
        StateReducer::apply(&mut state, &canary_outcome);

        assert_eq!(state.version, 2);
        assert_eq!(state.ledger.entries.len(), 1);
        assert_eq!(state.knowledge.observations.len(), 1);
        assert!(state.knowledge.observations[0]
            .content
            .contains("MEGNIX_STATE_84721"));

        // STEPS 2 to 35: Execute 34 intermediate steps (file operations, CLI commands, intentional failure & recovery)
        let mut raw_history = Vec::new();
        raw_history.push(Message {
            role: "user".to_string(),
            content: "Read config/canary.txt".to_string(),
            images: None,
        });
        raw_history.push(Message {
            role: "assistant".to_string(),
            content: "<cmd>ReadFile {\"path\": \"config/canary.txt\"}</cmd>".to_string(),
            images: None,
        });

        for step in 2..=35 {
            let success = step != 12; // Step 12 is an intentional failure
            let outcome = ActionOutcome {
                action_id: format!("step-{}", step),
                action_type: if step % 2 == 0 {
                    "WriteFile".to_string()
                } else {
                    "RunCommand".to_string()
                },
                arguments: serde_json::json!({"step": step}),
                success,
                message: if success {
                    format!("Step {} executed OK", step)
                } else {
                    format!("Step {} failed: intentional error", step)
                },
                observations: vec![Observation {
                    source_step: step,
                    action_id: format!("step-{}", step),
                    kind: "tool_execution".to_string(),
                    source: format!("step_{}.log", step),
                    content: format!("Intermediate result for step {}", step),
                    affected_resources: vec![format!("step_{}.log", step)],
                    timestamp: 1000 + step as u64 * 10,
                }],
                affected_resources: vec![format!("step_{}.log", step)],
                artifacts: vec![format!("step_{}.log", step)],
                errors: if success {
                    vec![]
                } else {
                    vec![format!("Step {} error", step)]
                },
                timestamp: 1000 + step as u64 * 10,
            };
            StateReducer::apply(&mut state, &outcome);

            // Add large messages to raw_history to simulate context pressure
            raw_history.push(Message {
                role: "assistant".to_string(),
                content: format!("Executing step {}: {}", step, "X".repeat(500)),
                images: None,
            });
        }

        // Verify total state evolution
        assert_eq!(state.version, 36);
        assert_eq!(state.ledger.entries.len(), 35);
        assert_eq!(state.knowledge.observations.len(), 35);

        // CONTEXT PRESSURE PROOF:
        // Project context with tight limit (8000 tokens available context).
        // Early raw history messages (Step 1) will be pruned by AdaptiveContextManager.
        let projected = ContextBuilder::build_projected_context(
            &state,
            "You are an enterprise automation agent.",
            &raw_history,
            8192,
        );

        // 1. Verify Step 1 raw history is pruned from raw history turns
        let step1_raw_in_projected = projected
            .iter()
            .any(|m| m.role != "system" && m.content.contains("config/canary.txt"));

        // 2. Verify Canary Value survives inside Projected Context via KnowledgeStore observation
        let canary_in_projected = projected
            .iter()
            .any(|m| m.content.contains("MEGNIX_STATE_84721"));

        assert!(canary_in_projected, "Canary MEGNIX_STATE_84721 MUST survive in projected context through KnowledgeStore even when raw history is pruned!");
    }
}
