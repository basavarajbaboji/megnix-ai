#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub enum RuntimeEventPayload {
    IntentResolved {
        mode: String,
        skill: Option<String>,
        fingerprint: String,
    },
    ToolStarted {
        name: String,
    },
    ToolFinished {
        name: String,
        success: bool,
    },
    SkillChanged {
        from: Option<String>,
        to: Option<String>,
    },
    PlanCreated {
        plan_id: String,
        step_count: usize,
    },
    PlanStepStarted {
        plan_id: String,
        step_id: String,
        description: String,
    },
    PlanStepFinished {
        plan_id: String,
        step_id: String,
        success: bool,
        summary: String,
    },
    PlanCompleted {
        plan_id: String,
        success: bool,
    },
    TransactionCheckpoint {
        tx_id: String,
        plan_id: String,
    },
    TaskCancelled {
        task_id: String,
        reason: String,
    },
    DegradedModeEntered {
        reason: String,
    },
    DegradedModeExited,
    TimingMetric {
        name: String,
        value_ms: u64,
    },
    // Dynamic Orchestration Events
    OrchestrationDecision {
        mode: String,
        reason: String,
        planned_workers: usize,
        depth: usize,
        estimated_complexity: String,
    },
    WorkerStarted {
        worker_index: usize,
        total_workers: usize,
        description: String,
    },
    WorkerCompleted {
        worker_index: usize,
        total_workers: usize,
        description: String,
        success: bool,
    },
    OrchestrationFallback {
        reason: String,
    },
    OrchestrationAdvisory {
        message: String,
        elapsed_seconds: u64,
    },
    LargePlanDetected {
        planned_workers: usize,
        depth: usize,
        complexity: String,
    },
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct RuntimeEvent {
    pub event_id: String,
    pub sequence_id: u64, // Fix 16: Monotonically increasing sequence ID for event ordering guarantees
    pub session_id: String,
    pub timestamp: u64,
    pub origin: String,
    pub payload: RuntimeEventPayload,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub enum StreamChunk {
    Text(String),
    Status(String),
    Event(RuntimeEvent),
    Error(String),
}

impl StreamChunk {
    pub fn to_json_event(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }
}

pub mod stream_coordinator;
