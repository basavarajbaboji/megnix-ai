// src-tauri/src/media/image_processor.rs

use crate::media::media_context::MediaContext;
use crate::media::processor_trait::{MediaOptions, MediaProcessor, MediaType, ProcessorMetadata};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use tauri::AppHandle;
use tauri::Manager;
use tokio_util::sync::CancellationToken;

pub struct ImageProcessor;

impl ImageProcessor {
    pub fn new() -> Self {
        Self
    }

    /// Run Windows native OCR
    #[cfg(target_os = "windows")]
    fn run_windows_ocr(&self, path: &Path) -> anyhow::Result<(String, f32)> {
        use windows::Globalization::Language;
        use windows::Graphics::Imaging::{
            BitmapAlphaMode, BitmapDecoder, BitmapInterpolationMode, BitmapPixelFormat,
            BitmapTransform, ColorManagementMode, ExifOrientationMode, SoftwareBitmap,
        };
        use windows::Media::Ocr::OcrEngine;
        use windows::Storage::Streams::{DataWriter, InMemoryRandomAccessStream};

        let bytes = std::fs::read(path)?;
        let stream = InMemoryRandomAccessStream::new()?;
        let writer = DataWriter::CreateDataWriter(&stream)?;
        writer.WriteBytes(&bytes)?;
        writer.StoreAsync()?.get()?;
        writer.FlushAsync()?.get()?;
        stream.Seek(0)?;

        let decoder = BitmapDecoder::CreateAsync(&stream)?.get()?;
        let width = decoder.PixelWidth()?;
        let height = decoder.PixelHeight()?;

        // Dynamic scale factor for quality
        let scale_factor = if width < 1000 {
            3
        } else if width < 1600 {
            2
        } else {
            1
        };

        let bitmap = if scale_factor > 1 {
            let transform = BitmapTransform::new()?;
            transform.SetScaledWidth(width * scale_factor)?;
            transform.SetScaledHeight(height * scale_factor)?;
            transform.SetInterpolationMode(BitmapInterpolationMode::Fant)?;

            decoder
                .GetSoftwareBitmapTransformedAsync(
                    BitmapPixelFormat::Bgra8,
                    BitmapAlphaMode::Premultiplied,
                    &transform,
                    ExifOrientationMode::IgnoreExifOrientation,
                    ColorManagementMode::DoNotColorManage,
                )?
                .get()?
        } else {
            let raw_bitmap = decoder.GetSoftwareBitmapAsync()?.get()?;
            if raw_bitmap.BitmapPixelFormat()? != BitmapPixelFormat::Bgra8
                || raw_bitmap.BitmapAlphaMode()? != BitmapAlphaMode::Premultiplied
            {
                SoftwareBitmap::ConvertWithAlpha(
                    &raw_bitmap,
                    BitmapPixelFormat::Bgra8,
                    BitmapAlphaMode::Premultiplied,
                )?
            } else {
                raw_bitmap
            }
        };

        let lang = Language::CreateLanguage(&windows::core::HSTRING::from("en-US"))?;
        let engine = if OcrEngine::IsLanguageSupported(&lang)? {
            OcrEngine::TryCreateFromLanguage(&lang)?
        } else {
            OcrEngine::TryCreateFromUserProfileLanguages()?
        };

        let result = engine.RecognizeAsync(&bitmap)?.get()?;
        let text = result.Text()?.to_string();

        Ok((text, 1.0))
    }

    #[cfg(not(target_os = "windows"))]
    fn run_windows_ocr(&self, _path: &Path) -> anyhow::Result<(String, f32)> {
        anyhow::bail!("Windows Native OCR is only supported on Windows hosts")
    }
}

impl MediaProcessor for ImageProcessor {
    fn supports(&self, kind: MediaType) -> bool {
        kind == MediaType::Image
    }

    fn metadata(&self) -> ProcessorMetadata {
        ProcessorMetadata {
            priority: 100,
            version: "1.0.0",
            name: "Windows Native OCR Engine",
        }
    }

    fn process(
        &self,
        path: &Path,
        cache_key: &str,
        options: &MediaOptions,
        token: &CancellationToken,
        _app: &AppHandle,
    ) -> anyhow::Result<MediaContext> {
        let start_time = std::time::Instant::now();
        let warnings = Vec::new();

        if token.is_cancelled() {
            anyhow::bail!("OCR task cancelled");
        }

        // Run Windows native OCR directly
        let (ocr_text, confidence) = self.run_windows_ocr(path)?;

        let mut metadata = HashMap::new();
        metadata.insert("width".to_string(), "".to_string()); // Can populate if needed
        metadata.insert("height".to_string(), "".to_string());

        let estimated_tokens =
            crate::media::token_manager::TokenManager::estimate_tokens(&ocr_text);

        Ok(MediaContext {
            metadata,
            markdown: format!("### [Image Text Extracted]\n\n{}", ocr_text),
            timeline: None,
            images: Vec::new(),
            warnings,
            confidence,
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
