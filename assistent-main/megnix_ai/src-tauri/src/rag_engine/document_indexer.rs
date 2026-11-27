use crate::rag_engine::embedder::LocalEmbedder;
use crate::rag_engine::vector_store::{DocumentRecord, VectorStore};
use anyhow::{Context, Result};
use ignore::WalkBuilder;
use std::fs;
use std::path::{Path, PathBuf};
use uuid::Uuid;

pub struct DocumentIndexer {
    embedder: LocalEmbedder,
    vector_store: std::sync::Arc<VectorStore>,
}

impl DocumentIndexer {
    pub fn new(embedder: LocalEmbedder, vector_store: std::sync::Arc<VectorStore>) -> Self {
        Self {
            embedder,
            vector_store,
        }
    }

    /// Indexes a specific file, removing its old chunks and inserting new ones
    pub fn index_file(&self, path: &Path) -> Result<usize> {
        if !path.is_file() {
            return Ok(0);
        }

        let source_id = path.to_string_lossy().to_string();

        // Remove old records for this file
        self.vector_store.delete_source(&source_id)?;

        let text = match fs::read_to_string(path) {
            Ok(t) => t,
            Err(_) => return Ok(0), // Skip binary or unreadable files silently
        };

        let chunks = self.chunk_text(&text, 1000, 200);
        let mut count = 0;

        for chunk in chunks {
            if chunk.trim().is_empty() {
                continue;
            }

            // Generate embedding
            if let Ok(embedding) = self.embedder.embed_text(&chunk) {
                let record = DocumentRecord {
                    id: Uuid::new_v4().to_string(),
                    source_id: source_id.clone(),
                    text: chunk.clone(),
                    metadata: serde_json::json!({
                        "file_path": source_id,
                        "type": "local_file"
                    })
                    .to_string(),
                    embedding,
                };

                if self.vector_store.upsert(&record).is_ok() {
                    count += 1;
                }
            }
        }

        Ok(count)
    }

    /// Crawls a directory and indexes all readable files
    pub fn index_directory(&self, dir_path: &Path) -> Result<usize> {
        let mut total_chunks = 0;

        let walker = WalkBuilder::new(dir_path)
            .hidden(true)
            .git_ignore(true)
            .build();

        for result in walker {
            if let Ok(entry) = result {
                if entry.file_type().map(|ft| ft.is_file()).unwrap_or(false) {
                    // Only index reasonable file extensions to avoid binary blobs
                    let ext = entry
                        .path()
                        .extension()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_lowercase();
                    let valid_exts = [
                        "rs", "js", "ts", "json", "md", "txt", "csv", "html", "css", "toml", "yml",
                        "yaml", "py", "c", "cpp", "h", "hpp", "java", "go", "cs", "rb", "php",
                        "sh", "bat", "ps1",
                    ];

                    if valid_exts.contains(&ext.as_str()) {
                        tracing::debug!("Indexing file: {:?}", entry.path());
                        match self.index_file(entry.path()) {
                            Ok(c) => total_chunks += c,
                            Err(e) => tracing::warn!("Failed to index {:?}: {}", entry.path(), e),
                        }
                    }
                }
            }
        }

        Ok(total_chunks)
    }

    /// Simple sliding window chunker
    fn chunk_text(&self, text: &str, max_chars: usize, overlap: usize) -> Vec<String> {
        let mut chunks = Vec::new();
        let mut current_chunk = String::new();
        let lines: Vec<&str> = text.lines().collect();

        let mut i = 0;
        while i < lines.len() {
            let line = lines[i];

            if current_chunk.len() + line.len() > max_chars && !current_chunk.is_empty() {
                chunks.push(current_chunk.clone());

                // Backtrack to create overlap
                let backtrack_lines = (overlap / 50).max(1); // Rough estimate of lines to overlap
                i = i.saturating_sub(backtrack_lines);
                current_chunk.clear();
            } else {
                current_chunk.push_str(line);
                current_chunk.push('\n');
                i += 1;
            }
        }

        if !current_chunk.trim().is_empty() {
            chunks.push(current_chunk);
        }

        chunks
    }
}
