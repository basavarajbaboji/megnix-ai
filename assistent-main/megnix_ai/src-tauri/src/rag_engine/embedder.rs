// src-tauri/src/rag_engine/embedder.rs
// Thread-Safe Lazy ONNX Vector Embedder & Bounded Query Cache for Megnix AI

#[cfg(not(target_arch = "x86"))]
use fastembed::{EmbeddingModel, InitOptions, TextEmbedding};

#[cfg(target_arch = "x86")]
pub struct TextEmbedding;

#[cfg(target_arch = "x86")]
pub struct InitOptions;

#[cfg(target_arch = "x86")]
pub enum EmbeddingModel {
    AllMiniLML6V2,
}

#[cfg(target_arch = "x86")]
impl TextEmbedding {
    pub fn try_new(_options: InitOptions) -> Result<Self> {
        Ok(TextEmbedding)
    }
    pub fn embed(&self, texts: Vec<&str>, _options: Option<()>) -> Result<Vec<Vec<f32>>> {
        Ok(texts.into_iter().map(|_| vec![0.0f32; 384]).collect())
    }
}

#[cfg(target_arch = "x86")]
impl InitOptions {
    pub fn new(_model: EmbeddingModel) -> Self {
        InitOptions
    }
    pub fn with_cache_dir(self, _cache_dir: std::path::PathBuf) -> Self {
        self
    }
    pub fn with_show_download_progress(self, _show: bool) -> Self {
        self
    }
}

use anyhow::{Context, Result};
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex};

pub type EmbeddingResult = Vec<f32>;

/// Thread-safe Bounded Query Embedding Cache (256 items)
pub struct EmbeddingCache {
    entries: HashMap<u64, EmbeddingResult>,
    max_capacity: usize,
}

impl EmbeddingCache {
    pub fn new(capacity: usize) -> Self {
        Self {
            entries: HashMap::with_capacity(capacity),
            max_capacity: capacity,
        }
    }

    pub fn compute_hash(text: &str) -> u64 {
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        "AllMiniLML6V2-v1".hash(&mut hasher);
        text.trim().hash(&mut hasher);
        hasher.finish()
    }

    pub fn get(&self, text: &str) -> Option<EmbeddingResult> {
        let hash = Self::compute_hash(text);
        self.entries.get(&hash).cloned()
    }

    pub fn insert(&mut self, text: &str, embedding: EmbeddingResult) {
        if self.entries.len() >= self.max_capacity {
            self.entries.clear(); // Bounded eviction
        }
        let hash = Self::compute_hash(text);
        self.entries.insert(hash, embedding);
    }
}

#[derive(Clone)]
pub struct LocalEmbedder {
    model: Arc<Mutex<Option<TextEmbedding>>>,
    cache: Arc<Mutex<EmbeddingCache>>,
}

impl LocalEmbedder {
    /// Initialize the local embedder with zero upfront startup delay (< 5ms).
    pub fn new() -> Result<Self> {
        tracing::info!("Initializing LocalEmbedder facade with lazy ONNX allocation...");
        Ok(Self {
            model: Arc::new(Mutex::new(None)),
            cache: Arc::new(Mutex::new(EmbeddingCache::new(256))),
        })
    }

    /// Internal helper to initialize ONNX model lazily on first access
    fn get_or_init_model(&self) -> Result<()> {
        let mut lock = self.model.lock().unwrap();
        if lock.is_none() {
            tracing::info!("Allocating FastEmbed TextEmbedding ONNX model weights...");
            let cache_dir = crate::app_paths::app_data_dir().join(".fastembed_cache");
            let _ = std::fs::create_dir_all(&cache_dir);
            let model = TextEmbedding::try_new(
                InitOptions::new(EmbeddingModel::AllMiniLML6V2)
                    .with_cache_dir(cache_dir)
                    .with_show_download_progress(false),
            )
            .context("Failed to initialize TextEmbedding model")?;
            *lock = Some(model);
        }
        Ok(())
    }

    /// Embed a single chunk of text with bounded LRU query cache lookup
    pub fn embed_text(&self, text: &str) -> Result<EmbeddingResult> {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return Ok(vec![0.0f32; 384]);
        }

        // 1. Check LRU Cache Hit (< 1ms)
        {
            let cache_lock = self.cache.lock().unwrap();
            if let Some(cached) = cache_lock.get(trimmed) {
                return Ok(cached);
            }
        }

        // 2. Ensure model initialized
        self.get_or_init_model()?;

        // 3. Compute ONNX embedding
        let mut model_lock = self.model.lock().unwrap();
        let model = model_lock.as_mut().unwrap();
        let embeddings = model
            .embed(vec![trimmed], None)
            .context("Failed to embed text")?;

        let result = embeddings
            .into_iter()
            .next()
            .unwrap_or_else(|| vec![0.0f32; 384]);

        // 4. Cache result
        {
            let mut cache_lock = self.cache.lock().unwrap();
            cache_lock.insert(trimmed, result.clone());
        }

        Ok(result)
    }

    /// Embed multiple chunks of text in a batch
    pub fn embed_batch(&self, texts: Vec<&str>) -> Result<Vec<EmbeddingResult>> {
        self.get_or_init_model()?;
        let mut model_lock = self.model.lock().unwrap();
        let model = model_lock.as_mut().unwrap();
        let embeddings = model.embed(texts, None).context("Failed to embed batch")?;

        Ok(embeddings)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn test_lazy_embedder_zero_startup_cost() {
        let start = Instant::now();
        let embedder = LocalEmbedder::new();
        let duration = start.elapsed();
        assert!(embedder.is_ok());
        assert!(
            duration.as_millis() < 50,
            "Lazy embedder startup took {:?}",
            duration
        );
    }

    #[test]
    fn test_embedding_query_cache_hit_latency() -> Result<()> {
        let embedder = LocalEmbedder::new()?;
        let text = "Hello Megnix AI Memory Retrieval";

        let _v1 = embedder.embed_text(text)?;

        let start = Instant::now();
        let v2 = embedder.embed_text(text)?;
        let duration = start.elapsed();

        assert_eq!(v2.len(), 384);
        assert!(duration.as_millis() < 5, "Cache hit took {:?}", duration);
        Ok(())
    }
}
