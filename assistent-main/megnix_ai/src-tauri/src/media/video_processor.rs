// src-tauri/src/media/video_processor.rs

use crate::media::audio_processor::AudioProcessor;
use crate::media::ffmpeg::Ffmpeg;
use crate::media::media_context::MediaContext;
use crate::media::processor_trait::{MediaOptions, MediaProcessor, MediaType, ProcessorMetadata};
use crate::media::temp_manager::TempManager;
use crate::media::timeline_builder::TimelineBuilder;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Emitter};
use tokio_util::sync::CancellationToken;

#[derive(Debug, Clone, serde::Serialize)]
struct ProgressPayload {
    source: String,
    stage: String,
    percent: u32,
}

pub struct VideoProcessor;

impl VideoProcessor {
    pub fn new() -> Self {
        Self
    }

    fn emit_progress(&self, app: &AppHandle, source: &str, stage: &str, percent: u32) {
        let _ = app.emit(
            "media-progress",
            ProgressPayload {
                source: source.to_string(),
                stage: stage.to_string(),
                percent,
            },
        );
    }
}

impl MediaProcessor for VideoProcessor {
    fn supports(&self, kind: MediaType) -> bool {
        kind == MediaType::Video
    }

    fn metadata(&self) -> ProcessorMetadata {
        ProcessorMetadata {
            priority: 100,
            version: "1.0.0",
            name: "Parallel Video Understanding Processor",
        }
    }

    fn process(
        &self,
        path: &Path,
        cache_key: &str,
        options: &MediaOptions,
        token: &CancellationToken,
        app: &AppHandle,
    ) -> anyhow::Result<MediaContext> {
        let start_time = std::time::Instant::now();
        let source_name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        let mut warnings = Vec::new();

        if token.is_cancelled() {
            anyhow::bail!("Video processing task cancelled");
        }

        self.emit_progress(app, &source_name, "Initializing extraction", 5);

        // Create a unique temp folder and audio file path
        let temp_dir = TempManager::new_temp_dir()?;
        let temp_audio = TempManager::new_temp_file("wav")?;

        // Parallel stage 1: Metadata, Keyframe cuts, Audio extraction
        self.emit_progress(app, &source_name, "Running parallel FFmpeg tasks", 20);

        let path_buf = path.to_path_buf();
        let temp_dir_clone = temp_dir.clone();
        let temp_audio_clone = temp_audio.clone();
        let app_clone = app.clone();

        let path_1 = path_buf.clone();
        let app_1 = app_clone.clone();
        let handle1 = std::thread::spawn(move || Ffmpeg::get_video_metadata(&path_1, &app_1));

        let path_2 = path_buf.clone();
        let app_2 = app_clone.clone();
        let fps = options.video_fps;
        let handle2 = std::thread::spawn(move || {
            Ffmpeg::extract_keyframes(&path_2, &temp_dir_clone, fps, &app_2)
        });

        let path_3 = path_buf.clone();
        let app_3 = app_clone.clone();
        let temp_audio_clone = temp_audio.clone();
        let handle3 =
            std::thread::spawn(move || Ffmpeg::extract_audio(&path_3, &temp_audio_clone, &app_3));

        let metadata_res = handle1
            .join()
            .map_err(|_| anyhow::anyhow!("Metadata thread panicked"))?;
        let keyframes_res = handle2
            .join()
            .map_err(|_| anyhow::anyhow!("Keyframes thread panicked"))?;
        let audio_res = handle3
            .join()
            .map_err(|_| anyhow::anyhow!("Audio thread panicked"))?;

        // Check cancellation
        if token.is_cancelled() {
            TempManager::cleanup(&temp_dir);
            TempManager::cleanup(&temp_audio);
            anyhow::bail!("Video processing task cancelled");
        }

        let metadata = metadata_res?;
        let keyframes = keyframes_res?;
        let _audio_extracted = audio_res?;

        self.emit_progress(app, &source_name, "Transcribing video audio", 50);

        // Load and transcribe audio WAV file
        let audio_proc = AudioProcessor::new();
        let samples = audio_proc.read_wav_samples(&temp_audio)?;

        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;

        let audio_transcription = match rt.block_on(audio_proc.transcribe_samples(&samples)) {
            Ok(t) => t,
            Err(e) => {
                tracing::warn!("[VideoProcessor] Speech transcription failed: {}", e);
                warnings.push(format!("Audio transcription failed: {}", e));
                String::new()
            }
        };

        // Check cancellation
        if token.is_cancelled() {
            TempManager::cleanup(&temp_dir);
            TempManager::cleanup(&temp_audio);
            anyhow::bail!("Video processing task cancelled");
        }

        self.emit_progress(app, &source_name, "Running keyframe OCR", 70);

        // Run OCR on keyframes in parallel using standard OS threads
        let mut ocr_handles = Vec::new();
        for (frame_path, timestamp) in keyframes {
            let app_ocr_clone = app.clone();
            let opt_clone = options.clone();
            let tok_clone = token.clone();
            let cache_key_clone = cache_key.to_string();
            let ts = timestamp;

            ocr_handles.push(std::thread::spawn(move || {
                if tok_clone.is_cancelled() {
                    return Err(anyhow::anyhow!("Cancelled"));
                }
                let img_proc = crate::media::image_processor::ImageProcessor::new();
                let ctx = img_proc.process(
                    &frame_path,
                    &cache_key_clone,
                    &opt_clone,
                    &tok_clone,
                    &app_ocr_clone,
                )?;

                // Extract raw text from markdown heading
                let raw_text = ctx
                    .markdown
                    .strip_prefix("### [Image Text Extracted]\n\n")
                    .unwrap_or(&ctx.markdown)
                    .to_string();
                Ok((ts, raw_text))
            }));
        }

        // Wait for all OCR threads to finish
        let mut ocr_cues = Vec::new();
        for handle in ocr_handles {
            if let Ok(Ok((ts, text))) = handle.join() {
                ocr_cues.push((ts, text));
            }
        }

        // Sort by timestamp
        ocr_cues.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());

        self.emit_progress(app, &source_name, "Compiling timeline results", 95);

        // Build the timeline markdown content
        let mut timeline_markdown = format!(
            "### [Video Metadata]\n* **Duration:** {:.2} seconds\n* **Resolution:** {}x{}\n* **Frame Rate:** {:.2} FPS\n* **Codec:** {}\n\n",
            metadata.duration_secs, metadata.width, metadata.height, metadata.fps, metadata.codec
        );
        let content = TimelineBuilder::build_timeline(&ocr_cues, &audio_transcription);
        timeline_markdown.push_str(&content);

        // Cleanup temporary files and directory
        TempManager::cleanup(&temp_dir);
        TempManager::cleanup(&temp_audio);

        let mut meta_map = HashMap::new();
        meta_map.insert(
            "duration_secs".to_string(),
            metadata.duration_secs.to_string(),
        );
        meta_map.insert("width".to_string(), metadata.width.to_string());
        meta_map.insert("height".to_string(), metadata.height.to_string());
        meta_map.insert("fps".to_string(), metadata.fps.to_string());
        meta_map.insert("codec".to_string(), metadata.codec.clone());

        let estimated_tokens =
            crate::media::token_manager::TokenManager::estimate_tokens(&timeline_markdown);

        self.emit_progress(app, &source_name, "Complete", 100);

        Ok(MediaContext {
            metadata: meta_map,
            markdown: String::new(), // Video content goes fully into the structured timeline field
            timeline: Some(timeline_markdown),
            images: Vec::new(),
            warnings,
            confidence: 1.0,
            estimated_tokens,
            processing_time: start_time.elapsed(),
            cache_key: cache_key.to_string(),
            source: source_name,
        })
    }
}
