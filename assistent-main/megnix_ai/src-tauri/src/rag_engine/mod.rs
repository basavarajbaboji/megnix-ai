pub mod document_indexer;
pub mod embedder;
pub mod memory;
pub mod vector_store;

pub use document_indexer::DocumentIndexer;
pub use embedder::{EmbeddingResult, LocalEmbedder};
pub use memory::MemoryStore;
pub use vector_store::{DocumentRecord, VectorStore};

use anyhow::Result;
use once_cell::sync::Lazy;
use std::sync::{Arc, Mutex};

pub struct RagEngine {
    pub embedder: LocalEmbedder,
    pub vector_store: Arc<VectorStore>,
    pub document_indexer: DocumentIndexer,
    pub memory: MemoryStore,
}

impl RagEngine {
    pub fn new(db_path: std::path::PathBuf) -> Result<Self> {
        let embedder = LocalEmbedder::new()?;
        let vector_store = Arc::new(VectorStore::new(db_path)?);

        let document_indexer = DocumentIndexer::new(embedder.clone(), vector_store.clone());
        let memory = MemoryStore::new(embedder.clone(), vector_store.clone());

        Ok(Self {
            embedder,
            vector_store,
            document_indexer,
            memory,
        })
    }
}

pub static RAG_ENGINE: Lazy<Mutex<Option<RagEngine>>> = Lazy::new(|| {
    let db_path = dirs::data_dir()
        .unwrap_or_else(|| std::path::PathBuf::from("."))
        .join("assistent_vector_store.db");

    match RagEngine::new(db_path) {
        Ok(engine) => Mutex::new(Some(engine)),
        Err(e) => {
            tracing::error!("Failed to initialize RagEngine: {}", e);
            Mutex::new(None)
        }
    }
});
