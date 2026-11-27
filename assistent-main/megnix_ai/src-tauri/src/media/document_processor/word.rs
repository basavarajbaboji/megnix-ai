// src-tauri/src/media/document_processor/word.rs

use crate::media::image_processor::ImageProcessor;
use crate::media::media_context::MediaContext;
use crate::media::processor_trait::{MediaOptions, MediaProcessor};
use crate::media::temp_manager::TempManager;
use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::path::Path;
use tauri::AppHandle;
use tokio_util::sync::CancellationToken;
use zip::ZipArchive;

pub struct WordParser;

impl WordParser {
    pub fn parse(
        path: &Path,
        cache_key: &str,
        options: &MediaOptions,
        token: &CancellationToken,
        app: &AppHandle,
    ) -> anyhow::Result<MediaContext> {
        let mut warnings = Vec::new();
        let file = File::open(path)?;
        let mut archive = ZipArchive::new(file)?;

        // 1. Extract raw text from word/document.xml
        let mut main_text = String::new();
        if let Ok(mut doc_file) = archive.by_name("word/document.xml") {
            let mut xml_content = String::new();
            doc_file.read_to_string(&mut xml_content)?;
            main_text = Self::extract_xml_text(&xml_content);
        } else {
            warnings.push("Could not find word/document.xml in DOCX archive".to_string());
        }

        let mut ocr_texts = Vec::new();

        // 2. Extract and OCR embedded images in word/media/
        if options.run_ocr {
            let mut image_entries = Vec::new();
            for i in 0..archive.len() {
                if let Ok(file) = archive.by_index(i) {
                    let name = file.name();
                    if name.starts_with("word/media/")
                        && (name.ends_with(".png")
                            || name.ends_with(".jpg")
                            || name.ends_with(".jpeg"))
                    {
                        image_entries.push(name.to_string());
                    }
                }
            }

            if !image_entries.is_empty() {
                let temp_dir = TempManager::new_temp_dir()?;
                let img_proc = ImageProcessor::new();

                for name in image_entries {
                    if token.is_cancelled() {
                        TempManager::cleanup(&temp_dir);
                        anyhow::bail!("Word parse task cancelled");
                    }

                    if let Ok(mut img_file) = archive.by_name(&name) {
                        let mut img_bytes = Vec::new();
                        img_file.read_to_end(&mut img_bytes)?;

                        let file_name = Path::new(&name)
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .to_string();
                        let temp_path = temp_dir.join(file_name);
                        std::fs::write(&temp_path, &img_bytes)?;

                        if let Ok(ctx) =
                            img_proc.process(&temp_path, cache_key, options, token, app)
                        {
                            let raw_text = ctx
                                .markdown
                                .strip_prefix("### [Image Text Extracted]\n\n")
                                .unwrap_or(&ctx.markdown)
                                .to_string();
                            if !raw_text.trim().is_empty() {
                                ocr_texts
                                    .push(format!("[Embedded Image: {}] OCR:\n{}", name, raw_text));
                            }
                        }
                    }
                }
                TempManager::cleanup(&temp_dir);
            }
        }

        if !ocr_texts.is_empty() {
            main_text.push_str("\n\n--- OCR Extracted Image Content in Word Document ---\n");
            main_text.push_str(&ocr_texts.join("\n\n"));
        }

        let estimated_tokens =
            crate::media::token_manager::TokenManager::estimate_tokens(&main_text);

        Ok(MediaContext {
            metadata: HashMap::from([("file_type".to_string(), "DOCX".to_string())]),
            markdown: format!(
                "### [Word Document Content: {}]\n\n{}",
                path.file_name().unwrap_or_default().to_string_lossy(),
                main_text
            ),
            timeline: None,
            images: Vec::new(),
            warnings,
            confidence: 1.0,
            estimated_tokens,
            processing_time: std::time::Duration::from_secs(0),
            cache_key: cache_key.to_string(),
            source: path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string(),
        })
    }

    /// Extract text content inside <w:t> tags
    fn extract_xml_text(xml: &str) -> String {
        let mut text = String::new();
        let mut in_tag = false;
        let mut current_tag = String::new();
        let mut is_wt = false;

        let chars: Vec<char> = xml.chars().collect();
        let mut i = 0;
        while i < chars.len() {
            let ch = chars[i];
            if ch == '<' {
                in_tag = true;
                current_tag.clear();
            } else if ch == '>' {
                in_tag = false;
                // Match <w:t> or <w:t xml:space="preserve">
                is_wt = current_tag.starts_with("w:t");
                if current_tag == "/w:p" {
                    text.push('\n'); // Add newline on paragraph boundaries
                }
            } else if in_tag {
                current_tag.push(ch);
            } else if is_wt {
                text.push(ch);
            }
            i += 1;
        }
        text
    }
}
