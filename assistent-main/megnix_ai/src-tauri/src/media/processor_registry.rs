// src-tauri/src/media/processor_registry.rs

use crate::media::media_context::MediaContext;
use crate::media::processor_trait::{MediaOptions, MediaProcessor, MediaType};
use once_cell::sync::Lazy;
use std::path::Path;
use std::sync::Mutex;
use tauri::AppHandle;
use tokio_util::sync::CancellationToken;

pub struct ProcessorRegistry {
    processors: Mutex<Vec<Box<dyn MediaProcessor>>>,
}

impl ProcessorRegistry {
    pub fn new() -> Self {
        Self {
            processors: Mutex::new(Vec::new()),
        }
    }

    /// Register a media processor
    pub fn register(&self, processor: Box<dyn MediaProcessor>) {
        if let Ok(mut lock) = self.processors.lock() {
            lock.push(processor);
        }
    }

    /// Process a media file by resolving the registered processor with highest priority
    pub fn process(
        &self,
        kind: MediaType,
        path: &Path,
        cache_key: &str,
        options: &MediaOptions,
        token: &CancellationToken,
        app: &AppHandle,
    ) -> anyhow::Result<MediaContext> {
        let lock = self.processors.lock().unwrap();
        let mut matched: Vec<&Box<dyn MediaProcessor>> =
            lock.iter().filter(|p| p.supports(kind)).collect();

        matched.sort_by_key(|p| std::cmp::Reverse(p.metadata().priority));

        if let Some(processor) = matched.first() {
            tracing::info!(
                "[ProcessorRegistry] Routing to processor: {} (version: {}) for {:?}",
                processor.metadata().name,
                processor.metadata().version,
                kind
            );
            processor.process(path, cache_key, options, token, app)
        } else {
            anyhow::bail!("No processor registered for media type: {:?}", kind)
        }
    }
}

pub static PROCESSOR_REGISTRY: Lazy<ProcessorRegistry> = Lazy::new(|| {
    let registry = ProcessorRegistry::new();

    // Processors will register themselves here during initialization or we can do it statically:
    // registry.register(Box::new(crate::media::image_processor::ImageProcessor::new()));
    // Let's call a register function or push them statically here.

    registry
});

/// Statically register all active processors. Call this in Tauri setup.
pub fn initialize_processors() {
    let reg = &*PROCESSOR_REGISTRY;
    reg.register(Box::new(
        crate::media::image_processor::ImageProcessor::new(),
    ));
    reg.register(Box::new(
        crate::media::audio_processor::AudioProcessor::new(),
    ));
    reg.register(Box::new(
        crate::media::video_processor::VideoProcessor::new(),
    ));
    reg.register(Box::new(
        crate::media::archive_processor::ArchiveProcessor::new(),
    ));
    reg.register(Box::new(
        crate::media::document_processor::DocumentProcessor::new(),
    ));
}
