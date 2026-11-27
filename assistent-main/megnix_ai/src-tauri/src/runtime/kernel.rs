// src-tauri/src/runtime/kernel.rs
// Runtime Kernel — lives for the application's lifetime.
// Coordinates session management, resource allocation, and policy enforcement.

use crate::runtime::artifact_store::ArtifactStore;
use crate::runtime::capability_scope::CapabilityNode;
use crate::runtime::event_bus::EventBus;
use crate::runtime::policy_engine::PolicyEngine;
use crate::runtime::state_db::StateDB;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, RwLock};

#[derive(Debug, Clone)]
pub struct TaskGraph;

impl TaskGraph {
    pub fn new() -> Self {
        Self
    }
}

pub trait RuntimeResource: Send + Sync {
    fn resource_id(&self) -> &str;
    fn resource_type(&self) -> &str;
    fn release(&mut self) -> Result<(), String>;
}

pub struct ResourceManager {
    allocated_resources: HashMap<String, Box<dyn RuntimeResource>>,
}

impl ResourceManager {
    pub fn new() -> Self {
        Self {
            allocated_resources: HashMap::new(),
        }
    }

    pub fn acquire<T: RuntimeResource + 'static>(&mut self, resource: T) -> Result<(), String> {
        let id = resource.resource_id().to_string();
        self.allocated_resources.insert(id, Box::new(resource));
        Ok(())
    }

    pub fn release(&mut self, resource_id: &str) -> Result<(), String> {
        if let Some(mut resource) = self.allocated_resources.remove(resource_id) {
            resource.release()
        } else {
            Err("Resource not found".to_string())
        }
    }
}

pub struct AgentSession {
    pub session_id: String,
    pub task_graph: Arc<Mutex<TaskGraph>>,
    pub state_db: Arc<RwLock<StateDB>>,
    pub capabilities: Vec<CapabilityNode>,
}

impl AgentSession {
    pub fn new(session_id: &str) -> Self {
        Self {
            session_id: session_id.to_string(),
            task_graph: Arc::new(Mutex::new(TaskGraph::new())),
            state_db: Arc::new(RwLock::new(StateDB::new())),
            capabilities: Vec::new(),
        }
    }
}

pub struct SessionManager {
    active_sessions: HashMap<String, Arc<AgentSession>>,
}

impl SessionManager {
    pub fn new() -> Self {
        Self {
            active_sessions: HashMap::new(),
        }
    }

    pub fn create_session(&mut self, session_id: &str) -> Arc<AgentSession> {
        let session = Arc::new(AgentSession::new(session_id));
        self.active_sessions
            .insert(session_id.to_string(), session.clone());
        session
    }

    pub fn get_session(&self, session_id: &str) -> Option<Arc<AgentSession>> {
        self.active_sessions.get(session_id).cloned()
    }

    pub fn terminate_session(&mut self, session_id: &str) -> bool {
        self.active_sessions.remove(session_id).is_some()
    }
}

pub struct RuntimeKernel {
    pub session_manager: Arc<Mutex<SessionManager>>,
    pub resource_manager: Arc<Mutex<ResourceManager>>,
    pub global_artifact_store: Arc<Mutex<ArtifactStore>>,
    pub global_event_bus: EventBus,
    pub policy_engine: PolicyEngine,
    pub semantic_memory: Arc<crate::runtime::semantic_memory::SemanticMemoryService>,
}

impl RuntimeKernel {
    pub fn new(base_artifact_dir: std::path::PathBuf) -> Self {
        Self {
            session_manager: Arc::new(Mutex::new(SessionManager::new())),
            resource_manager: Arc::new(Mutex::new(ResourceManager::new())),
            global_artifact_store: Arc::new(Mutex::new(ArtifactStore::new(
                base_artifact_dir.clone(),
            ))),
            global_event_bus: EventBus::default(),
            policy_engine: PolicyEngine::default(),
            semantic_memory: Arc::new(crate::runtime::semantic_memory::SemanticMemoryService::new(
                base_artifact_dir,
            )),
        }
    }
}
