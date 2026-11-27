// src-tauri/src/media/document_processor/text_code.rs

use crate::media::media_context::MediaContext;
use crate::media::processor_trait::MediaOptions;
use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use tauri::AppHandle;
use tokio_util::sync::CancellationToken;

pub struct TextCodeParser;

impl TextCodeParser {
    pub fn parse(
        path: &Path,
        cache_key: &str,
        _options: &MediaOptions,
        _token: &CancellationToken,
        _app: &AppHandle,
    ) -> anyhow::Result<MediaContext> {
        let mut warnings = Vec::new();
        let metadata_len = std::fs::metadata(path)?.len();

        let (text_content, truncated) = if metadata_len > 5_000_000 {
            // Streaming chunk reader for files > 5MB
            tracing::warn!(
                "[TextCodeParser] Large file detected ({} bytes). Reading Head/Tail chunks.",
                metadata_len
            );
            warnings.push(format!(
                "File size is very large ({:.2} MB). Truncating middle segment to fit LLM context limits.",
                metadata_len as f64 / 1_000_000.0
            ));

            let mut file = File::open(path)?;

            // Read first 1MB
            let mut head_bytes = vec![0; 1_000_000];
            file.read_exact(&mut head_bytes)?;
            let head_str = Self::decode_bytes(&head_bytes);

            // Read last 1MB
            let mut tail_bytes = vec![0; 1_000_000];
            file.seek(SeekFrom::End(-1_000_000))?;
            file.read_exact(&mut tail_bytes)?;
            let tail_str = Self::decode_bytes(&tail_bytes);

            let compiled = format!(
                "{}\n\n... * [TRUNCATED - {:.2} MB REMOVED FROM MIDDLE TO SAVE CONTEXT BUDGET] * ...\n\n{}",
                head_str,
                (metadata_len as f64 - 2_000_000.0) / 1_000_000.0,
                tail_str
            );
            (compiled, true)
        } else {
            // Read whole file
            let mut file = File::open(path)?;
            let mut bytes = Vec::new();
            file.read_to_end(&mut bytes)?;
            (Self::decode_bytes(&bytes), false)
        };

        // Determine language syntax block name from extension
        let ext = path
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string()
            .to_lowercase();
        let syntax_block = match ext.as_str() {
            "rs" => "rust",
            "py" => "python",
            "js" => "javascript",
            "ts" => "typescript",
            "tsx" => "tsx",
            "jsx" => "jsx",
            "html" => "html",
            "css" => "css",
            "json" => "json",
            "yaml" | "yml" => "yaml",
            "md" => "markdown",
            "sh" | "bash" => "bash",
            "ps1" => "powershell",
            "toml" => "toml",
            "sql" => "sql",
            _ => "",
        };

        let formatted_content = if !syntax_block.is_empty() {
            format!("```{}\n{}\n```", syntax_block, text_content)
        } else {
            text_content
        };

        let file_name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        let final_markdown = format!("### [File Content: {}]\n\n{}", file_name, formatted_content);

        let estimated_tokens =
            crate::media::token_manager::TokenManager::estimate_tokens(&final_markdown);

        let mut meta_map = HashMap::new();
        meta_map.insert("file_size_bytes".to_string(), metadata_len.to_string());
        meta_map.insert("is_truncated".to_string(), truncated.to_string());

        Ok(MediaContext {
            metadata: meta_map,
            markdown: final_markdown,
            timeline: None,
            images: Vec::new(),
            warnings,
            confidence: 1.0,
            estimated_tokens,
            processing_time: std::time::Duration::from_secs(0),
            cache_key: cache_key.to_string(),
            source: file_name,
        })
    }

    /// Decode raw bytes using BOM rules or fallback to UTF-8 / Windows-1252
    fn decode_bytes(bytes: &[u8]) -> String {
        // UTF-16 LE BOM check
        if bytes.starts_with(&[0xFF, 0xFE]) && bytes.len() >= 2 {
            let u16_chars: Vec<u16> = bytes[2..]
                .chunks_exact(2)
                .map(|chunk| u16::from_le_bytes([chunk[0], chunk[1]]))
                .collect();
            if let Ok(s) = String::from_utf16(&u16_chars) {
                return s;
            }
        }

        // UTF-16 BE BOM check
        if bytes.starts_with(&[0xFE, 0xFF]) && bytes.len() >= 2 {
            let u16_chars: Vec<u16> = bytes[2..]
                .chunks_exact(2)
                .map(|chunk| u16::from_be_bytes([chunk[0], chunk[1]]))
                .collect();
            if let Ok(s) = String::from_utf16(&u16_chars) {
                return s;
            }
        }

        // Try standard UTF-8 decoding
        if let Ok(s) = String::from_utf8(bytes.to_vec()) {
            return s;
        }

        // Fallback: Windows-1252 (Latin-1 fallback) to ensure safe readable chars
        let (decoded, _, _) = encoding_rs::WINDOWS_1252.decode(bytes);
        decoded.into_owned()
    }
}
