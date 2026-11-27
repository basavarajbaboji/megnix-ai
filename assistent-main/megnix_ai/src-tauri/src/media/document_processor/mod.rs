// src-tauri/src/media/document_processor/mod.rs

pub mod excel;
pub mod pdf;
pub mod ppt;
pub mod text_code;
pub mod word;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use tauri::AppHandle;
use tokio_util::sync::CancellationToken;
use walkdir::WalkDir;

use crate::media::media_cache::MediaCache;
use crate::media::media_context::MediaContext;
use crate::media::processor_trait::{MediaOptions, MediaProcessor, MediaType, ProcessorMetadata};

pub struct DocumentProcessor;

impl DocumentProcessor {
    pub fn new() -> Self {
        Self
    }

    /// Recursively parse a directory, mapping layout and walking files
    fn process_directory(
        &self,
        dir_path: &Path,
        cache_key: &str,
        options: &MediaOptions,
        token: &CancellationToken,
        app: &AppHandle,
    ) -> anyhow::Result<MediaContext> {
        let mut warnings = Vec::new();
        let mut file_contexts = Vec::new();
        let mut tree_lines = Vec::new();

        let dir_name = dir_path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        tree_lines.push(format!("Folder: {}/", dir_name));

        let mut processed_files = 0;
        let max_files = 500; // safety ceiling

        // We use WalkDir to recursively traverse files
        for entry in WalkDir::new(dir_path).min_depth(1) {
            if token.is_cancelled() {
                anyhow::bail!("Directory walk cancelled");
            }

            let entry = match entry {
                Ok(e) => e,
                Err(_) => continue,
            };

            let path = entry.path();
            let relative_path = path.strip_prefix(dir_path).unwrap_or(path);
            let depth = relative_path.components().count();

            // Skip common ignore patterns
            let path_str = path.to_string_lossy();
            if path_str.contains("node_modules")
                || path_str.contains(".git")
                || path_str.contains("target")
                || path_str.contains("build")
                || path_str.contains(".idea")
                || path_str.contains(".vscode")
                || path_str.contains("dist")
            {
                continue;
            }

            let indent = "  ".repeat(depth);
            let file_name = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string();

            if path.is_dir() {
                tree_lines.push(format!("{}{}/", indent, file_name));
            } else {
                tree_lines.push(format!("{}{}", indent, file_name));

                if processed_files >= max_files {
                    warnings.push(format!(
                        "Exceeded folder file limit ({} files). Sliced parsing.",
                        max_files
                    ));
                    continue;
                }

                // Process individual file using our standard document routing
                if let Ok(file_ctx) = self.process_file(path, cache_key, options, token, app) {
                    file_contexts.push(file_ctx);
                    processed_files += 1;
                }
            }
        }

        // Merge all file contexts
        let mut merged = MediaContext::merge(&file_contexts);

        // Prepend the directory tree mapping at the start of the final content
        let tree_str = format!("```\nDirectory Tree:\n{}\n```\n\n", tree_lines.join("\n"));
        merged.markdown = format!("{}{}", tree_str, merged.markdown);
        merged.warnings.extend(warnings);
        merged.source = dir_name;

        Ok(merged)
    }

    /// Main router for singular files to their matching parser
    fn process_file(
        &self,
        path: &Path,
        cache_key: &str,
        options: &MediaOptions,
        token: &CancellationToken,
        app: &AppHandle,
    ) -> anyhow::Result<MediaContext> {
        let ext = path
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string()
            .to_lowercase();

        match ext.as_str() {
            "pdf" => pdf::PdfParser::parse(path, cache_key, options, token, app),
            "docx" => word::WordParser::parse(path, cache_key, options, token, app),
            "pptx" => ppt::PptParser::parse(path, cache_key, options, token, app),
            "xlsx" | "xls" | "ods" => {
                excel::ExcelParser::parse(path, cache_key, options, token, app)
            }
            // Default to plain text reader for source files, markdown, and plain logs
            _ => text_code::TextCodeParser::parse(path, cache_key, options, token, app),
        }
    }
}

impl MediaProcessor for DocumentProcessor {
    fn supports(&self, kind: MediaType) -> bool {
        kind == MediaType::Document
    }

    fn metadata(&self) -> ProcessorMetadata {
        ProcessorMetadata {
            priority: 100,
            version: "1.0.0",
            name: "Recursive Directory Ingestion & Document Processor",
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
        let mut ctx = if path.is_dir() {
            self.process_directory(path, cache_key, options, token, app)?
        } else {
            self.process_file(path, cache_key, options, token, app)?
        };
        ctx.processing_time = start_time.elapsed();
        Ok(ctx)
    }
}
