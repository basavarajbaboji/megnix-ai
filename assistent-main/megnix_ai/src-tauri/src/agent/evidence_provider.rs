// src-tauri/src/agent/evidence_provider.rs
// Megnix AI — Unified EvidenceProvider Trait & Shared Evidence Types

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SupersededReason {
    Fixed,       // Resolved by a successful action (e.g. compiler error fixed)
    Invalidated, // Invalidated by subsequent code refactoring
    Replaced,    // Replaced by a more precise observation
    Duplicate,   // Deduplicated by StateAwareDuplicateGuard
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum EvidenceStatus {
    Active,
    Superseded(SupersededReason),
    Historical,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum DiversityPolicy {
    PerFile(usize),
    PerTopic(usize),
    PerDecision(usize),
    None,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EvidenceQuery {
    pub topic: String,
    pub target_path: Option<String>,
    pub max_results: usize,
    pub diversity_policy: DiversityPolicy,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EvidenceItem {
    pub id: String,
    pub content: String,
    pub status: EvidenceStatus,
    pub created_step: u64,
    pub source_tool: Option<String>,
    pub metadata: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EvidenceResult {
    pub items: Vec<EvidenceItem>,
    pub relevance_score: f32,
    pub provider_id: String,
    pub latency_ms: u64,
}

/// Generic EvidenceProvider trait implemented across all storage engines
/// (KnowledgeStore, VerificationLedger, DecisionGraph, ArtifactStore)
pub trait EvidenceProvider: Send + Sync {
    fn search(&self, query: &EvidenceQuery) -> EvidenceResult;
}
