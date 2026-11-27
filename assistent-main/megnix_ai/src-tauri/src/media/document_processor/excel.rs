// src-tauri/src/media/document_processor/excel.rs

use crate::media::media_context::MediaContext;
use crate::media::processor_trait::MediaOptions;
use calamine::{open_workbook_auto, Reader};
use std::collections::HashMap;
use std::path::Path;
use tauri::AppHandle;
use tokio_util::sync::CancellationToken;

pub struct ExcelParser;

impl ExcelParser {
    pub fn parse(
        path: &Path,
        cache_key: &str,
        _options: &MediaOptions,
        _token: &CancellationToken,
        _app: &AppHandle,
    ) -> anyhow::Result<MediaContext> {
        let mut warnings = Vec::new();

        let mut excel = match open_workbook_auto(path) {
            Ok(ex) => ex,
            Err(e) => anyhow::bail!("Failed to open Excel workbook: {}", e),
        };

        let mut markdown_content = String::new();
        let sheet_names = excel.sheet_names().to_vec();

        for sheet_name in sheet_names {
            if let Ok(range) = excel.worksheet_range(&sheet_name) {
                markdown_content.push_str(&format!("\n#### Worksheet: {}\n\n", sheet_name));

                let mut is_first_row = true;
                for row in range.rows() {
                    markdown_content.push('|');
                    for cell in row {
                        let val = match cell {
                            calamine::Data::Empty => "".to_string(),
                            calamine::Data::String(s) => s.trim().to_string(),
                            calamine::Data::Float(f) => f.to_string(),
                            calamine::Data::Int(i) => i.to_string(),
                            calamine::Data::Bool(b) => b.to_string(),
                            calamine::Data::Error(e) => format!("Error({:?})", e),
                            _ => "".to_string(),
                        };
                        let clean_val = val.replace('|', "\\|").replace('\n', " ");
                        markdown_content.push_str(&format!(" {} |", clean_val));
                    }
                    markdown_content.push('\n');

                    if is_first_row {
                        // Print markdown table divider
                        markdown_content.push('|');
                        for _ in row {
                            markdown_content.push_str(" --- |");
                        }
                        markdown_content.push('\n');
                        is_first_row = false;
                    }
                }
            } else {
                warnings.push(format!(
                    "Could not read worksheet range for: {}",
                    sheet_name
                ));
            }
        }

        let estimated_tokens =
            crate::media::token_manager::TokenManager::estimate_tokens(&markdown_content);

        Ok(MediaContext {
            metadata: HashMap::from([("file_type".to_string(), "XLSX/Spreadsheet".to_string())]),
            markdown: format!(
                "### [Spreadsheet Data: {}]\n\n{}",
                path.file_name().unwrap_or_default().to_string_lossy(),
                markdown_content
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
}
