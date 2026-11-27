// src-tauri/src/media/audio_processor.rs

use crate::media::ffmpeg::Ffmpeg;
use crate::media::media_context::MediaContext;
use crate::media::processor_trait::{MediaOptions, MediaProcessor, MediaType, ProcessorMetadata};
use crate::media::temp_manager::TempManager;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use tauri::AppHandle;
use tokio_util::sync::CancellationToken;

pub struct AudioProcessor;

impl AudioProcessor {
    pub fn new() -> Self {
        Self
    }

    /// Read a 16kHz mono WAV file and return f32 samples
    pub fn read_wav_samples(&self, wav_path: &Path) -> anyhow::Result<Vec<f32>> {
        let mut reader = hound::WavReader::open(wav_path)?;
        let spec = reader.spec();

        if spec.channels != 1 || spec.sample_rate != 16000 || spec.bits_per_sample != 16 {
            anyhow::bail!("WAV file format is not 16kHz mono 16-bit PCM");
        }

        let mut samples = Vec::new();
        for sample in reader.samples::<i16>() {
            let s = sample? as f32 / 32768.0; // scale i16 PCM to f32 float [-1.0, 1.0]
            samples.push(s);
        }
        Ok(samples)
    }

    /// Transcribe PCM samples using the active STT engine from the registry
    pub async fn transcribe_samples(&self, samples: &[f32]) -> anyhow::Result<String> {
        let mut engine = crate::voice::stt_engine::create_backend_engine();
        tracing::info!(
            "[AudioProcessor] Transcribing using backend STT: {}",
            engine.name()
        );

        engine.start_session().await?;
        let event_opt = engine.process_audio(samples).await?;
        let flush_opt = engine.flush().await?;
        engine.end_session().await?;

        let mut text = String::new();

        if let Some(crate::voice::stt_engine::STTEvent::Final { text: ref t, .. }) = event_opt {
            text.push_str(t);
        }
        if let Some(crate::voice::stt_engine::STTEvent::Final { text: ref t, .. }) = flush_opt {
            if !text.is_empty() {
                text.push(' ');
            }
            text.push_str(t);
        }

        Ok(text.trim().to_string())
    }
}

impl MediaProcessor for AudioProcessor {
    fn supports(&self, kind: MediaType) -> bool {
        kind == MediaType::Audio
    }

    fn metadata(&self) -> ProcessorMetadata {
        ProcessorMetadata {
            priority: 100,
            version: "1.0.0",
            name: "Universal Audio STT Processor",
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
        let mut warnings = Vec::new();

        if token.is_cancelled() {
            anyhow::bail!("Audio processing task cancelled");
        }

        // Convert audio to temp mono 16kHz WAV
        let temp_wav = TempManager::new_temp_file("wav")?;
        Ffmpeg::extract_audio(path, &temp_wav, app)?;

        if token.is_cancelled() {
            TempManager::cleanup(&temp_wav);
            anyhow::bail!("Audio processing task cancelled");
        }

        // Read float samples
        let samples = match self.read_wav_samples(&temp_wav) {
            Ok(s) => s,
            Err(e) => {
                TempManager::cleanup(&temp_wav);
                anyhow::bail!("Failed to read converted WAV samples: {}", e);
            }
        };

        // Run transcription inside a dedicated local current-thread runtime to prevent deadlocking the main executor
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let transcription = match rt.block_on(self.transcribe_samples(&samples)) {
            Ok(t) => t,
            Err(e) => {
                TempManager::cleanup(&temp_wav);
                anyhow::bail!("STT transcription failed: {}", e);
            }
        };

        // Cleanup temporary WAV file
        TempManager::cleanup(&temp_wav);

        let mut metadata = HashMap::new();
        metadata.insert(
            "duration_secs".to_string(),
            (samples.len() as f64 / 16000.0).to_string(),
        );

        let final_transcription = if transcription.trim().is_empty() {
            "*No speech detected or transcribed.*".to_string()
        } else {
            transcription
        };

        let estimated_tokens =
            crate::media::token_manager::TokenManager::estimate_tokens(&final_transcription);

        let engine_name = crate::voice::stt_engine::create_backend_engine()
            .name()
            .to_string();
        warnings.push(format!(
            "STT Engine used: {}, samples: {}, transcription len: {}",
            engine_name,
            samples.len(),
            final_transcription.len()
        ));

        Ok(MediaContext {
            metadata,
            markdown: format!("### [Audio Transcript]\n\n{}", final_transcription),
            timeline: None,
            images: Vec::new(),
            warnings,
            confidence: 1.0,
            estimated_tokens,
            processing_time: start_time.elapsed(),
            cache_key: cache_key.to_string(),
            source: path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string(),
        })
    }
}
