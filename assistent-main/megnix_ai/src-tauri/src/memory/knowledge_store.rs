// src-tauri/src/memory/knowledge_store.rs
// Deterministic Observation & Knowledge Storage

use serde::{Deserialize, Serialize};

/// Deterministic observation captured during tool execution.
/// Phase 1: Bounded, concrete outputs from tools (file reads, search results, CLI output).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Observation {
    pub source_step: usize,
    pub action_id: String,
    pub kind: String, // e.g., "file_read", "file_write", "terminal", "web_search", "system_info"
    pub source: String,
    pub content: String, // Bounded relevant output content
    pub affected_resources: Vec<String>,
    pub timestamp: u64,
}

/// KnowledgeStore - Canonical store for deterministic observations and tracked artifacts.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct KnowledgeStore {
    pub observations: Vec<Observation>,
    pub affected_artifacts: Vec<String>,
}

impl KnowledgeStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// Add a deterministic observation to the store
    pub fn add_observation(&mut self, obs: Observation) {
        self.observations.push(obs);
    }

    /// Record an affected artifact path
    pub fn track_artifact(&mut self, resource: &str) {
        if !self.affected_artifacts.contains(&resource.to_string()) {
            self.affected_artifacts.push(resource.to_string());
        }
    }
}
