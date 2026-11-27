// src-tauri/src/runtime/query_layer.rs
// Context Query Engine — constraint-based caching.

use crate::runtime::state_db::StateDB;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QueryPriority {
    High,
    Medium,
    Low,
}

#[derive(Debug, Clone)]
pub struct ContextRequest {
    pub domains: Vec<String>,
    pub token_budget: usize,
    pub freshness_secs: u64,
    pub priority: QueryPriority,
}

#[derive(Debug, Clone)]
pub struct SymbolRequest {
    pub symbol_name: String,
    pub token_budget: usize,
}

pub struct ContextQueryEngine;

impl ContextQueryEngine {
    pub fn satisfy_request(state_db: &StateDB, request: ContextRequest) -> serde_json::Value {
        let mut snapshot = serde_json::Map::new();
        for domain in request.domains {
            let query_args = serde_json::json!({
                "budget": request.token_budget,
                "freshness": request.freshness_secs,
                "priority": format!("{:?}", request.priority)
            });
            if let Some(state) = state_db.query(&domain, query_args) {
                snapshot.insert(domain, state);
            }
        }
        serde_json::Value::Object(snapshot)
    }

    pub fn satisfy_symbol_request(
        workspace_graph: &crate::runtime::workspace_graph::WorkspaceGraph,
        request: SymbolRequest,
    ) -> serde_json::Value {
        if let Some(symbol_summary) = workspace_graph.get_symbol_summary(&request.symbol_name) {
            symbol_summary
        } else {
            serde_json::json!({
                "error": format!("Symbol '{}' not found in workspace graph", request.symbol_name)
            })
        }
    }
}
