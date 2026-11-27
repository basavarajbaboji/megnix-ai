// src-tauri/src/runtime/workspace_graph.rs
// Workspace Graph — tracks static structures, imports, and relationships.

use crate::runtime::lsp_client::Location;
use std::collections::HashMap;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct SymbolSnapshot {
    pub name: String,
    pub kind: String, // e.g. "struct", "class", "function", "method"
    pub methods: Vec<String>,
    pub dependencies: Vec<String>,
    pub location: Option<Location>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct FileSemanticSnapshot {
    pub file_path: String,
    pub hash: String,
    pub version: u64,
    pub symbols: Vec<SymbolSnapshot>,
    pub imports: Vec<String>,
    pub summary: String,
}

pub struct WorkspaceGraph {
    pub file_snapshots: HashMap<String, FileSemanticSnapshot>,
}

impl WorkspaceGraph {
    pub fn new() -> Self {
        Self {
            file_snapshots: HashMap::new(),
        }
    }

    pub fn insert_file_snapshot(&mut self, snapshot: FileSemanticSnapshot) {
        self.file_snapshots
            .insert(snapshot.file_path.clone(), snapshot);
    }

    pub fn get_symbol_summary(&self, symbol_name: &str) -> Option<serde_json::Value> {
        for file in self.file_snapshots.values() {
            for symbol in &file.symbols {
                if symbol.name == symbol_name {
                    return Some(serde_json::json!({
                        "name": symbol.name,
                        "kind": symbol.kind,
                        "methods": symbol.methods,
                        "dependencies": symbol.dependencies,
                        "defined_in": file.file_path,
                        "file_summary": file.summary,
                    }));
                }
            }
        }
        None
    }
}
