// src-tauri/src/media/archive_processor.rs

use crate::media::document_processor::DocumentProcessor;
use crate::media::media_context::MediaContext;
use crate::media::processor_trait::{MediaOptions, MediaProcessor, MediaType, ProcessorMetadata};
use crate::media::temp_manager::TempManager;
use std::collections::HashMap;
use std::path::Path;
use tauri::AppHandle;
use tokio_util::sync::CancellationToken;
use zip::ZipArchive;

pub struct ArchiveProcessor;

impl ArchiveProcessor {
    pub fn new() -> Self {
        Self
    }

    /// Extract zip contents safely, checking file counts and overall sizes for zip-bomb protection
    fn extract_zip_safely(
        &self,
        archive_path: &Path,
        dest_dir: &Path,
        token: &CancellationToken,
    ) -> anyhow::Result<()> {
        let file = std::fs::File::open(archive_path)?;
        let mut archive = ZipArchive::new(file)?;

        let mut file_count = 0;
        let mut total_size: u64 = 0;
        let max_files = 300;
        let max_size = 100_000_000; // 100MB extract safety limit

        for i in 0..archive.len() {
            if token.is_cancelled() {
                anyhow::bail!("Archive extraction cancelled");
            }

            let mut file = archive.by_index(i)?;
            let outpath = match file.enclosed_name() {
                Some(p) => dest_dir.join(p),
                None => continue,
            };

            // Safeguard against Directory Traversal (Zip Slip) exploits
            if !outpath.starts_with(dest_dir) {
                continue;
            }

            if (*file.name()).ends_with('/') {
                std::fs::create_dir_all(&outpath)?;
            } else {
                if let Some(p) = outpath.parent() {
                    if !p.exists() {
                        std::fs::create_dir_all(p)?;
                    }
                }

                // Size and file count checks
                file_count += 1;
                total_size += file.size();

                if file_count > max_files {
                    anyhow::bail!(
                        "Safety Limit Exceeded: ZIP contains too many files (max: {})",
                        max_files
                    );
                }
                if total_size > max_size {
                    anyhow::bail!(
                        "Safety Limit Exceeded: ZIP expanded size is too large (max: {}MB)",
                        max_size / 1_000_000
                    );
                }

                let mut outfile = std::fs::File::create(&outpath)?;
                std::io::copy(&mut file, &mut outfile)?;
            }
        }
        Ok(())
    }
}

impl MediaProcessor for ArchiveProcessor {
    fn supports(&self, kind: MediaType) -> bool {
        kind == MediaType::Archive
    }

    fn metadata(&self) -> ProcessorMetadata {
        ProcessorMetadata {
            priority: 100,
            version: "1.0.0",
            name: "Secure Sandbox ZIP Archive Processor",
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
        let warnings = Vec::new();

        if token.is_cancelled() {
            anyhow::bail!("Archive processing cancelled");
        }

        let ext = path
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string()
            .to_lowercase();
        if ext != "zip" {
            anyhow::bail!("Only ZIP archives are supported natively in the sandbox currently");
        }

        // Create temporary extraction directory
        let temp_dir = TempManager::new_temp_dir()?;

        // Perform safe extraction
        if let Err(e) = self.extract_zip_safely(path, &temp_dir, token) {
            TempManager::cleanup(&temp_dir);
            anyhow::bail!("ZIP Extraction sandbox error: {}", e);
        }

        if token.is_cancelled() {
            TempManager::cleanup(&temp_dir);
            anyhow::bail!("Archive processing cancelled");
        }

        // Ingest the extracted directory using DocumentProcessor
        let doc_proc = DocumentProcessor::new();
        let mut ctx = match doc_proc.process(&temp_dir, cache_key, options, token, app) {
            Ok(c) => c,
            Err(e) => {
                TempManager::cleanup(&temp_dir);
                anyhow::bail!("Failed to ingest unzipped archive directory: {}", e);
            }
        };

        // Clean up temporary files
        TempManager::cleanup(&temp_dir);

        let file_name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();

        ctx.markdown = format!("### [ZIP Archive File: {}]\n\n{}", file_name, ctx.markdown);
        ctx.source = file_name;
        ctx.processing_time = start_time.elapsed();
        ctx.warnings.extend(warnings);

        Ok(ctx)
    }
}
