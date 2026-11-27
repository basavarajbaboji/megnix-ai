use serde::{Deserialize, Serialize};

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub enum TaskStatus {
    Running,
    Completed,
    Failed,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TaskMemory {
    pub goal: String,
    pub steps: Vec<serde_json::Value>,
    pub current_step: usize,
    pub last_observation: Vec<String>,
    pub history: Vec<String>,
    pub retries: u8,
    pub status: TaskStatus,
}
