use crate::actions::{ActionCall, ActionResult};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum PlanStatus {
    Pending,
    Executing,
    Completed,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum StepStatus {
    Pending,
    Running,
    Succeeded,
    Failed,
    Skipped,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlanStep {
    pub id: String,
    pub description: String,
    pub action: ActionCall,
    pub status: StepStatus,
    pub result: Option<ActionResult>,
    pub depends_on: Vec<String>,
    #[serde(default)]
    pub service: String,
    #[serde(default)]
    pub operation: String,
    #[serde(default)]
    pub args: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlanIR {
    pub id: String,
    pub steps: Vec<PlanStep>,
    pub status: PlanStatus,
    pub created_at: u64,
}

impl PlanIR {
    pub fn new(id: String, steps: Vec<PlanStep>) -> Self {
        Self {
            id,
            steps,
            status: PlanStatus::Pending,
            created_at: chrono::Utc::now().timestamp_millis() as u64,
        }
    }
}
