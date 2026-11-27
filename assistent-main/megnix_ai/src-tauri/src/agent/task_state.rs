// src-tauri/src/agent/task_state.rs
// Canonical Task & Step State Tracking

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum StepStatus {
    Pending,
    Active,
    Completed,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskStep {
    pub step_id: String,
    pub objective: String,
    pub status: StepStatus,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum AssumptionStatus {
    Unverified,
    Validated,
    Invalidated { reason: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Assumption {
    pub id: String,
    pub premise: String,
    pub verification_cmd: String,
    pub status: AssumptionStatus,
}

/// TaskState - Tracks high-level goal, step progress, blockers, rationale, assumptions, and 4-part epistemic working memory.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TaskState {
    pub task_id: String,
    pub goal: String,
    pub current_objective: String,
    pub discovered_facts: Vec<String>,
    pub known_failures: Vec<String>,
    pub plan: Vec<TaskStep>,
    pub completed_objectives: Vec<String>,
    pub open_blockers: Vec<String>,
    pub next_action_rationale: String,
    pub assumptions: Vec<Assumption>,
    pub active_transaction_id: Option<String>,
}

impl TaskState {
    pub fn new(task_id: impl Into<String>, goal: impl Into<String>) -> Self {
        Self {
            task_id: task_id.into(),
            goal: goal.into(),
            current_objective: String::new(),
            discovered_facts: Vec::new(),
            known_failures: Vec::new(),
            plan: Vec::new(),
            completed_objectives: Vec::new(),
            open_blockers: Vec::new(),
            next_action_rationale: String::new(),
            assumptions: Vec::new(),
            active_transaction_id: None,
        }
    }
}
