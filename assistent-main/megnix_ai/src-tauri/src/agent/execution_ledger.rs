// src-tauri/src/agent/execution_ledger.rs
// Chronological Immutable Execution Ledger

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LedgerEntry {
    pub sequence: usize,
    pub step: usize,
    pub action_id: String,
    pub action_name: String,
    pub args: serde_json::Value,
    pub status: String,
    pub result_summary: String,
    pub timestamp: u64,
}

/// ExecutionLedger - Immutable chronological log of tool actions and outcomes.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ExecutionLedger {
    pub entries: Vec<LedgerEntry>,
}

impl ExecutionLedger {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn append(&mut self, entry: LedgerEntry) {
        self.entries.push(entry);
    }
}
