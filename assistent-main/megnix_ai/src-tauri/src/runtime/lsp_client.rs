// src-tauri/src/runtime/lsp_client.rs
// LSP Client Integration.

use std::path::{Path, PathBuf};

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Position {
    pub line: usize,
    pub character: usize,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Range {
    pub start: Position,
    pub end: Position,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Location {
    pub uri: String,
    pub range: Range,
}

pub struct LspClient {
    pub workspace_root: PathBuf,
}

impl LspClient {
    pub fn new(workspace_root: PathBuf) -> Self {
        Self { workspace_root }
    }

    pub async fn find_definitions(
        &self,
        _file_path: &Path,
        _line: usize,
        _character: usize,
    ) -> Result<Vec<Location>, String> {
        // Concrete LSP request placeholder. In production, this issues a
        // textDocument/definition request to rust-analyzer or tsserver.
        Ok(Vec::new())
    }

    pub async fn find_references(
        &self,
        _file_path: &Path,
        _line: usize,
        _character: usize,
    ) -> Result<Vec<Location>, String> {
        // Concrete LSP request placeholder. In production, this issues a
        // textDocument/references request.
        Ok(Vec::new())
    }
}
