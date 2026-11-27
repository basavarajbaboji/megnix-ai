// src-tauri/src/media/processor_trait.rs

use crate::media::media_context::MediaContext;
use std::path::Path;
use tauri::AppHandle;
use tokio_util::sync::CancellationToken;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum MediaType {
    Image,
    Audio,
    Video,
    Document,
    Archive,
}

#[derive(Debug, Clone)]
pub struct ProcessorMetadata {
    pub priority: u32,
    pub version: &'static str,
    pub name: &'static str,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct MediaOptions {
    pub max_tokens: usize,
    pub extract_images: bool,
    pub run_ocr: bool,
    pub summarize_large_files: bool,
    pub preserve_tables: bool,
    #[serde(default = "default_video_fps")]
    pub video_fps: f64,
}

fn default_video_fps() -> f64 {
    1.0
}

impl Default for MediaOptions {
    fn default() -> Self {
        Self {
            max_tokens: 100_000,
            extract_images: true,
            run_ocr: true,
            summarize_large_files: true,
            preserve_tables: true,
            video_fps: 1.0,
        }
    }
}

pub trait MediaProcessor: Send + Sync {
    fn supports(&self, kind: MediaType) -> bool;
    fn metadata(&self) -> ProcessorMetadata;
    fn process(
        &self,
        path: &Path,
        cache_key: &str,
        options: &MediaOptions,
        token: &CancellationToken,
        app: &AppHandle,
    ) -> anyhow::Result<MediaContext>;
}
