// src-tauri/src/media/mod.rs

pub mod archive_processor;
pub mod audio_processor;
pub mod document_processor;
pub mod ffmpeg;
pub mod image_processor;
pub mod media_cache;
pub mod media_context;
pub mod media_router;
pub mod processor_registry;
pub mod processor_trait;
pub mod temp_manager;
pub mod timeline_builder;
pub mod token_manager;
pub mod video_processor;

pub use media_context::MediaContext;
pub use media_router::process_message_media;
pub use processor_registry::PROCESSOR_REGISTRY;
pub use processor_trait::{MediaOptions, MediaProcessor, MediaType, ProcessorMetadata};
