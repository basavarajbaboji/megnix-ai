// src-tauri/src/media/document_processor/pdf.rs

use crate::media::image_processor::ImageProcessor;
use crate::media::media_context::MediaContext;
use crate::media::processor_trait::{MediaOptions, MediaProcessor};
use crate::media::temp_manager::TempManager;
use lopdf::Document;
use std::path::{Path, PathBuf};
use tauri::AppHandle;
use tokio_util::sync::CancellationToken;

pub struct PdfParser;

impl PdfParser {
    pub fn parse(
        path: &Path,
        cache_key: &str,
        options: &MediaOptions,
        token: &CancellationToken,
        app: &AppHandle,
    ) -> anyhow::Result<MediaContext> {
        let mut warnings = Vec::new();

        // 1. Extract selectable text using pdf-extract
        let mut text = match pdf_extract::extract_text(path) {
            Ok(t) => t,
            Err(e) => {
                tracing::warn!(
                    "[PdfParser] pdf-extract failed for {}: {}",
                    path.display(),
                    e
                );
                warnings.push(format!("pdf-extract error: {}", e));
                String::new()
            }
        };

        let mut ocr_texts = Vec::new();

        // 2. If OCR is enabled and the text length is very low (e.g. scanned PDF), extract and OCR embedded images
        if options.run_ocr && (text.trim().len() < 100) {
            tracing::info!(
                "[PdfParser] Low selectable text. Attempting embedded image OCR on {}",
                path.display()
            );
            let temp_dir = TempManager::new_temp_dir()?;

            if let Ok(image_paths) = Self::extract_embedded_images(path, &temp_dir) {
                let img_proc = ImageProcessor::new();
                for img_path in image_paths {
                    if token.is_cancelled() {
                        TempManager::cleanup(&temp_dir);
                        anyhow::bail!("PDF parse task cancelled");
                    }
                    if let Ok(ctx) = img_proc.process(&img_path, cache_key, options, token, app) {
                        let raw_text = ctx
                            .markdown
                            .strip_prefix("### [Image Text Extracted]\n\n")
                            .unwrap_or(&ctx.markdown)
                            .to_string();
                        if !raw_text.trim().is_empty() {
                            ocr_texts.push(raw_text);
                        }
                    }
                }
            }

            TempManager::cleanup(&temp_dir);
        }

        if !ocr_texts.is_empty() {
            if !text.is_empty() {
                text.push_str("\n\n--- OCR Extracted PDF Content ---\n");
            }
            text.push_str(&ocr_texts.join("\n"));
        }

        let estimated_tokens = crate::media::token_manager::TokenManager::estimate_tokens(&text);

        Ok(MediaContext {
            metadata: HashMap::from([("file_type".to_string(), "PDF".to_string())]),
            markdown: format!(
                "### [PDF Document Content: {}]\n\n{}",
                path.file_name().unwrap_or_default().to_string_lossy(),
                text
            ),
            timeline: None,
            images: Vec::new(),
            warnings,
            confidence: 1.0,
            estimated_tokens,
            processing_time: std::time::Duration::from_secs(0), // Populated by caller
            cache_key: cache_key.to_string(),
            source: path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string(),
        })
    }

    /// Extract DCTDecode (JPEG) embedded images natively from the PDF document objects
    fn extract_embedded_images(pdf_path: &Path, output_dir: &Path) -> anyhow::Result<Vec<PathBuf>> {
        let doc = Document::load(pdf_path)?;
        let mut image_paths = Vec::new();
        let mut img_count = 0;

        for (id, object) in &doc.objects {
            if let Ok(dict) = object.as_dict() {
                if let Ok(subtype_obj) = dict.get(b"Subtype") {
                    if subtype_obj
                        .as_name()
                        .map(|n| n == b"Image")
                        .unwrap_or(false)
                    {
                        if let Ok(stream_obj) = doc.get_object(*id) {
                            if let Ok(stream) = stream_obj.as_stream() {
                                let data = &stream.content;
                                if let Ok(filter_obj) = dict.get(b"Filter") {
                                    if filter_obj
                                        .as_name()
                                        .map(|n| n == b"DCTDecode")
                                        .unwrap_or(false)
                                    {
                                        img_count += 1;
                                        let img_path = output_dir
                                            .join(format!("embedded_img_{}.jpg", img_count));
                                        std::fs::write(&img_path, data)?;
                                        image_paths.push(img_path);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        Ok(image_paths)
    }
}

use std::collections::HashMap;
