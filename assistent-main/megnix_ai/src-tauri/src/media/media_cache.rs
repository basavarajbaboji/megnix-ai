// src-tauri/src/media/media_cache.rs

use crate::media::media_context::MediaContext;
use once_cell::sync::Lazy;
use rusqlite::{params, Connection};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

static CACHE_CONN: Lazy<Mutex<Option<Connection>>> = Lazy::new(|| Mutex::new(None));

pub struct MediaCache;

impl MediaCache {
    /// Get path to the media cache database
    fn db_path() -> PathBuf {
        let core_db = crate::database::get_db_path();
        if let Some(parent) = core_db.parent() {
            parent.join("media_cache.db")
        } else {
            PathBuf::from("media_cache.db")
        }
    }

    /// Initialize SQLite connection for caching
    pub fn init() -> anyhow::Result<()> {
        let mut lock = CACHE_CONN.lock().unwrap();
        if lock.is_none() {
            let path = Self::db_path();
            let conn = Connection::open(&path)?;

            // Create media_cache table
            conn.execute_batch(
                "CREATE TABLE IF NOT EXISTS media_cache (
                    key TEXT PRIMARY KEY,
                    metadata TEXT NOT NULL,
                    markdown TEXT NOT NULL,
                    timeline TEXT,
                    images TEXT NOT NULL,
                    warnings TEXT NOT NULL,
                    confidence REAL NOT NULL,
                    estimated_tokens INTEGER NOT NULL,
                    processing_time_ms INTEGER NOT NULL,
                    source TEXT NOT NULL,
                    created_at TEXT NOT NULL
                );",
            )?;
            *lock = Some(conn);
        }
        Ok(())
    }

    /// Retrieve from cache
    pub fn get(key: &str) -> anyhow::Result<Option<MediaContext>> {
        Self::init()?;
        let lock = CACHE_CONN.lock().unwrap();
        let conn = lock.as_ref().unwrap();

        let mut stmt = conn.prepare(
            "SELECT metadata, markdown, timeline, images, warnings, confidence, estimated_tokens, processing_time_ms, source FROM media_cache WHERE key = ?1"
        )?;

        let mut rows = stmt.query(params![key])?;
        if let Some(row) = rows.next()? {
            let metadata_str: String = row.get(0)?;
            let markdown: String = row.get(1)?;
            let timeline: Option<String> = row.get(2)?;
            let images_str: String = row.get(3)?;
            let warnings_str: String = row.get(4)?;
            let confidence: f64 = row.get(5)?;
            let estimated_tokens: i64 = row.get(6)?;
            let processing_time_ms: i64 = row.get(7)?;
            let source: String = row.get(8)?;

            let metadata: HashMap<String, String> =
                serde_json::from_str(&metadata_str).unwrap_or_default();
            let images: Vec<String> = serde_json::from_str(&images_str).unwrap_or_default();
            let warnings: Vec<String> = serde_json::from_str(&warnings_str).unwrap_or_default();

            let context = MediaContext {
                metadata,
                markdown,
                timeline,
                images,
                warnings,
                confidence: confidence as f32,
                estimated_tokens: estimated_tokens as usize,
                processing_time: std::time::Duration::from_millis(processing_time_ms as u64),
                cache_key: key.to_string(),
                source,
            };

            // Invalidate empty/failed/placeholder cached results so that they get re-processed
            let trimmed_md = context.markdown.trim();
            // Markdown is empty if it's actually empty or only contains the default "### [Audio Transcript]" header with no content.
            let has_no_markdown = trimmed_md.is_empty() || trimmed_md == "### [Audio Transcript]";

            let mut has_no_timeline = true;
            if let Some(ref timeline) = context.timeline {
                let trimmed = timeline.trim();
                // If it has actual OCR entries (- **) or actual speech text:
                if trimmed.contains("- **")
                    || (trimmed.contains("🎙️ Speech Transcript")
                        && !trimmed.contains("*No speech detected or transcribed.*"))
                {
                    has_no_timeline = false;
                }
            }

            if has_no_markdown && has_no_timeline {
                Ok(None)
            } else {
                Ok(Some(context))
            }
        } else {
            Ok(None)
        }
    }

    /// Store result in cache
    pub fn set(key: &str, ctx: &MediaContext) -> anyhow::Result<()> {
        Self::init()?;
        let lock = CACHE_CONN.lock().unwrap();
        let conn = lock.as_ref().unwrap();

        let metadata_str = serde_json::to_string(&ctx.metadata)?;
        let images_str = serde_json::to_string(&ctx.images)?;
        let warnings_str = serde_json::to_string(&ctx.warnings)?;
        let created_at = chrono::Utc::now().to_rfc3339();

        conn.execute(
            "INSERT OR REPLACE INTO media_cache (
                key, metadata, markdown, timeline, images, warnings, confidence, estimated_tokens, processing_time_ms, source, created_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                key,
                metadata_str,
                ctx.markdown,
                ctx.timeline,
                images_str,
                warnings_str,
                ctx.confidence as f64,
                ctx.estimated_tokens as i64,
                ctx.processing_time.as_millis() as i64,
                ctx.source,
                created_at
            ],
        )?;

        Ok(())
    }

    /// Generate SHA256 file hash
    pub fn generate_sha256(path: &Path) -> anyhow::Result<String> {
        let mut file = File::open(path)?;
        let mut hasher = Sha256::new();
        let mut buffer = [0; 65536]; // 64K buffer
        loop {
            let bytes_read = file.read(&mut buffer)?;
            if bytes_read == 0 {
                break;
            }
            hasher.update(&buffer[..bytes_read]);
        }
        Ok(format!("{:x}", hasher.finalize()))
    }
}
