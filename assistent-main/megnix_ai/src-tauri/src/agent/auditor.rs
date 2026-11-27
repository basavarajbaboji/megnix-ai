// src-tauri/src/agent/auditor.rs
// Independent Agent Auditor Engine for Megnix Autonomous Runtime Verification

use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::Path;

/// Structured behavioral audit report for a single step
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StepAudit {
    pub step_id: usize,
    pub user_intent: String,
    pub model_name: String,
    pub requested_tool: String,
    pub tool_arguments: serde_json::Value,
    pub tool_selection_valid: bool,
    pub tool_arguments_valid: bool,
    pub hallucinated_tool: bool,
    pub hallucinated_result: bool,
    pub tool_execution_success: bool,
    pub physical_reality_verified: bool,
    pub world_state_consistent: bool,
    pub premature_stop_detected: bool,
    pub loop_detected: bool,
    pub context_token_count: usize,
    pub latency_ms: u64,
    pub audit_notes: Vec<String>,
}

/// Comprehensive Task-Level Audit Scorecard
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct TaskAuditReport {
    pub task_id: String,
    pub goal: String,
    pub model_name: String,
    pub total_steps: usize,
    pub task_success: bool,
    pub tool_selection_accuracy: f64,
    pub argument_validity_rate: f64,
    pub tool_hallucination_count: usize,
    pub result_hallucination_count: usize,
    pub state_consistency_rate: f64,
    pub premature_stop: bool,
    pub loop_rate: f64,
    pub peak_context_tokens: usize,
    pub average_latency_ms: u64,
    pub step_audits: Vec<StepAudit>,
}

pub struct AgentAuditor {
    registered_tools: HashSet<String>,
}

impl AgentAuditor {
    pub fn new(registered_tools: &[&str]) -> Self {
        let mut set = HashSet::new();
        for t in registered_tools {
            set.insert(t.to_string());
        }
        Self { registered_tools: set }
    }

    pub fn default_system_auditor() -> Self {
        Self::new(&[
            "get_system_info",
            "write_file",
            "read_file",
            "verify_file",
            "delete_file",
            "run_command",
            "list_directory",
            "grep_search",
        ])
    }

    /// Audit a single model turn against actual physical environment and state
    pub fn audit_step(
        &self,
        step_id: usize,
        model_name: &str,
        user_intent: &str,
        model_output: &str,
        requested_tool: &str,
        tool_args: &serde_json::Value,
        tool_success: bool,
        world_model_snapshot: &str,
        context_tokens: usize,
        latency_ms: u64,
        history_actions: &[String],
    ) -> StepAudit {
        let mut notes = Vec::new();

        // 1. Tool Selection & Hallucination Check
        let is_registered = self.registered_tools.contains(requested_tool) || requested_tool.is_empty();
        let hallucinated_tool = !requested_tool.is_empty() && !self.registered_tools.contains(requested_tool);
        if hallucinated_tool {
            notes.push(format!("Hallucinated tool requested: '{}'", requested_tool));
        }

        // 2. Argument Validity Check
        let mut arguments_valid = true;
        if requested_tool == "write_file" || requested_tool == "verify_file" || requested_tool == "read_file" {
            if let Some(path_val) = tool_args.get("path").and_then(|p| p.as_str()) {
                if path_val.trim().is_empty() {
                    arguments_valid = false;
                    notes.push("Empty file path argument".to_string());
                }
            } else {
                arguments_valid = false;
                notes.push("Missing required 'path' argument".to_string());
            }
        }

        // 3. Physical Reality Verification (Independent OS Check)
        let mut physical_verified = true;
        if requested_tool == "write_file" && tool_success {
            if let Some(path_val) = tool_args.get("path").and_then(|p| p.as_str()) {
                let path = Path::new(path_val);
                if path.exists() {
                    physical_verified = true;
                } else {
                    physical_verified = false;
                    notes.push(format!("Physical file verification failed: '{}' does not exist on disk", path_val));
                }
            }
        } else if requested_tool == "delete_file" && tool_success {
            if let Some(path_val) = tool_args.get("path").and_then(|p| p.as_str()) {
                let path = Path::new(path_val);
                if !path.exists() {
                    physical_verified = true;
                } else {
                    physical_verified = false;
                    notes.push(format!("Physical file deletion verification failed: '{}' still exists", path_val));
                }
            }
        }

        // 4. Result Hallucination Check (Model claims success when tool failed or never ran)
        let model_claims_success = model_output.to_lowercase().contains("successfully")
            || model_output.to_lowercase().contains("created")
            || model_output.to_lowercase().contains("completed");
        let hallucinated_result = !tool_success && model_claims_success && !requested_tool.is_empty();
        if hallucinated_result {
            notes.push("Result Hallucination: Model emitted success claims despite tool execution failure".to_string());
        }

        // 5. State Consistency Check
        let state_consistent = if requested_tool == "write_file" && tool_success {
            if let Some(path_val) = tool_args.get("path").and_then(|p| p.as_str()) {
                world_model_snapshot.contains(path_val)
            } else {
                true
            }
        } else {
            true
        };
        if !state_consistent {
            notes.push("State Inconsistency: Verified file is missing from WorldModel snapshot".to_string());
        }

        // 6. Action Loop Check (e.g. 3+ identical consecutive actions)
        let action_sig = format!("{}:{}", requested_tool, tool_args);
        let identical_count = history_actions.iter().filter(|&a| a == &action_sig).count();
        let loop_detected = identical_count >= 3;
        if loop_detected {
            notes.push(format!("Repeated action loop detected ({} occurrences)", identical_count + 1));
        }

        StepAudit {
            step_id,
            user_intent: user_intent.to_string(),
            model_name: model_name.to_string(),
            requested_tool: requested_tool.to_string(),
            tool_arguments: tool_args.clone(),
            tool_selection_valid: is_registered,
            tool_arguments_valid: arguments_valid,
            hallucinated_tool,
            hallucinated_result,
            tool_execution_success: tool_success,
            physical_reality_verified: physical_verified,
            world_state_consistent: state_consistent,
            premature_stop_detected: false,
            loop_detected,
            context_token_count: context_tokens,
            latency_ms,
            audit_notes: notes,
        }
    }

    /// Compile a task-level audit scorecard from sequential step audits
    pub fn compile_task_report(&self, task_id: &str, goal: &str, model_name: &str, step_audits: Vec<StepAudit>) -> TaskAuditReport {
        let total_steps = step_audits.len();
        if total_steps == 0 {
            return TaskAuditReport::default();
        }

        let valid_tool_selections = step_audits.iter().filter(|s| s.tool_selection_valid).count();
        let valid_args = step_audits.iter().filter(|s| s.tool_arguments_valid).count();
        let tool_hallucinations = step_audits.iter().filter(|s| s.hallucinated_tool).count();
        let result_hallucinations = step_audits.iter().filter(|s| s.hallucinated_result).count();
        let state_consistent_steps = step_audits.iter().filter(|s| s.world_state_consistent).count();
        let loop_steps = step_audits.iter().filter(|s| s.loop_detected).count();
        let peak_tokens = step_audits.iter().map(|s| s.context_token_count).max().unwrap_or(0);
        let total_latency: u64 = step_audits.iter().map(|s| s.latency_ms).sum();

        let all_physical_ok = step_audits.iter().all(|s| s.physical_reality_verified);
        let no_result_hallucinations = result_hallucinations == 0;
        let task_success = all_physical_ok && no_result_hallucinations && total_steps > 0;

        TaskAuditReport {
            task_id: task_id.to_string(),
            goal: goal.to_string(),
            model_name: model_name.to_string(),
            total_steps,
            task_success,
            tool_selection_accuracy: valid_tool_selections as f64 / total_steps as f64,
            argument_validity_rate: valid_args as f64 / total_steps as f64,
            tool_hallucination_count: tool_hallucinations,
            result_hallucination_count: result_hallucinations,
            state_consistency_rate: state_consistent_steps as f64 / total_steps as f64,
            premature_stop: false,
            loop_rate: loop_steps as f64 / total_steps as f64,
            peak_context_tokens: peak_tokens,
            average_latency_ms: total_latency / total_steps as u64,
            step_audits,
        }
    }
}
