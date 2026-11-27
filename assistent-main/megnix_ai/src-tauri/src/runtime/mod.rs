use std::path::PathBuf;

pub mod artifact_store;
pub mod cancellation;
pub mod capability_scope;
pub mod cognitive_engine;
pub mod envelope;
pub mod event_bus;
pub mod guardrails;
pub mod kernel;
pub mod lsp_client;
pub mod mcp_host;
pub mod orchestrator;
pub mod policy_engine;
pub mod query_layer;
pub mod semantic_memory;
pub mod service_registry;
pub mod service_trait;
pub mod services;
pub mod snapshot;
pub mod state_db;
pub mod state_machine;
pub mod task_handle;
pub mod timeouts;
pub mod workspace_graph;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub enum ResponseMode {
    Conversational,
    ToolExecution,
    Planning,
    Coding,
}

impl From<state_machine::SessionMode> for ResponseMode {
    fn from(mode: state_machine::SessionMode) -> Self {
        match mode {
            state_machine::SessionMode::Direct => ResponseMode::ToolExecution,
            state_machine::SessionMode::Adaptive => ResponseMode::Conversational,
            state_machine::SessionMode::Planned => ResponseMode::Planning,
        }
    }
}

#[derive(Clone)]
pub struct RuntimeState {
    pub active_mode: ResponseMode,
    pub active_skill: Option<String>,
    pub current_task: Option<String>,
    pub active_workspace: PathBuf,
    pub degraded_mode: bool,
    pub unsafe_mode: bool,
    pub active_task: Option<task_handle::TaskHandle>,
    pub character_active_task: Option<task_handle::TaskHandle>,
    pub consecutive_failures: u32,
}

impl RuntimeState {
    pub fn new() -> Self {
        let default_ws = PathBuf::from("C:\\");
        let active_workspace = if default_ws.is_dir() {
            default_ws
        } else {
            crate::app_paths::app_data_dir()
        };
        Self {
            active_mode: ResponseMode::Conversational,
            active_skill: None,
            current_task: None,
            active_workspace,
            degraded_mode: false,
            unsafe_mode: false,
            active_task: None,
            character_active_task: None,
            consecutive_failures: 0,
        }
    }

    pub fn debug(&self) -> String {
        format!(
            "RuntimeState {{ mode: {:?}, skill: {:?}, task: {:?}, degraded: {}, unsafe: {}, consecutive_failures: {} }}",
            self.active_mode, self.active_skill, self.current_task, self.degraded_mode, self.unsafe_mode, self.consecutive_failures
        )
    }

    pub fn state(&self) -> serde_json::Value {
        serde_json::json!({
            "mode": format!("{:?}", self.active_mode),
            "skill": self.active_skill,
            "task": self.current_task,
            "degraded": self.degraded_mode,
            "unsafe": self.unsafe_mode,
            "consecutive_failures": self.consecutive_failures,
        })
    }

    pub fn enter_degraded_mode(&mut self) {
        self.degraded_mode = false; // Disabled: never enter degraded mode
    }

    pub fn exit_degraded_mode(&mut self) {
        self.degraded_mode = false;
        self.consecutive_failures = 0;
    }

    pub fn record_failure(&mut self) -> bool {
        self.consecutive_failures += 1;
        false // Never enter degraded mode or trigger event
    }

    pub fn record_success(&mut self) {
        self.consecutive_failures = 0;
    }
}
