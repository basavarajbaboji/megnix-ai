// src-tauri/src/media/media_router.rs

use crate::media::media_cache::MediaCache;
use crate::media::media_context::MediaContext;
use crate::media::processor_registry::{initialize_processors, PROCESSOR_REGISTRY};
use crate::media::processor_trait::{MediaOptions, MediaType};
use crate::model_registry::Capability;
use crate::providers::ProviderId;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use tauri::Manager;
use tauri::{AppHandle, Emitter};
use tokio_util::sync::CancellationToken;

/// Detect MediaType of a file path based on magic bytes or file heuristics
pub fn detect_media_type(path: &Path) -> MediaType {
    if path.is_dir() {
        return MediaType::Document;
    }

    // 1. Check file extension first for standard overrides (ensures audio-only containers like .m4a aren't misidentified as video by infer)
    let ext = path
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string()
        .to_lowercase();
    if ext == "zip" || ext == "rar" || ext == "7z" || ext == "tar" || ext == "gz" {
        return MediaType::Archive;
    }
    if ext == "mp3" || ext == "wav" || ext == "m4a" || ext == "flac" || ext == "ogg" || ext == "aac"
    {
        return MediaType::Audio;
    }
    if ext == "mp4"
        || ext == "mkv"
        || ext == "avi"
        || ext == "mov"
        || ext == "wmv"
        || ext == "webm"
        || ext == "flv"
    {
        return MediaType::Video;
    }
    if ext == "png" || ext == "jpg" || ext == "jpeg" || ext == "webp" || ext == "gif" {
        return MediaType::Image;
    }

    // 2. Fallback to binary magic bytes inference
    if let Ok(Some(kind)) = infer::get_from_path(path) {
        let mime = kind.mime_type();
        if mime.starts_with("image/") {
            return MediaType::Image;
        } else if mime.starts_with("audio/") {
            return MediaType::Audio;
        } else if mime.starts_with("video/") {
            return MediaType::Video;
        } else if mime == "application/zip" || mime == "application/x-tar" {
            return MediaType::Archive;
        }
    }

    // Default everything else (text, PDF, DOCX, CSV) to Document
    MediaType::Document
}

/// Map MediaType to the matching model registry Capability
fn get_matching_capability(media_type: MediaType) -> Option<Capability> {
    match media_type {
        MediaType::Image => Some(Capability::Images),
        MediaType::Audio => Some(Capability::Audio),
        MediaType::Video => Some(Capability::Video),
        MediaType::Document => Some(Capability::Documents),
        MediaType::Archive => None, // Archives must always be extracted/parsed
    }
}

pub fn model_supports_native_media(
    media_type: MediaType,
    file_extension: Option<&str>,
    capabilities: &HashSet<Capability>,
) -> bool {
    let Some(cap) = get_matching_capability(media_type) else {
        return false;
    };

    let has_legacy = capabilities.contains(&cap);
    let has_input = match cap {
        Capability::Images => capabilities.contains(&Capability::ImageInput),
        Capability::Audio => capabilities.contains(&Capability::AudioInput),
        Capability::Video => capabilities.contains(&Capability::VideoInput),
        Capability::Documents => capabilities.contains(&Capability::DocumentInput),
        _ => false,
    };
    let supported = has_legacy || has_input;

    if cap == Capability::Documents {
        return file_extension
            .map(|ext| ext.eq_ignore_ascii_case("pdf"))
            .unwrap_or(false)
            && supported;
    }

    supported
}

/// Process a single media file: checks capabilities, reads cache, or runs preprocessor
pub async fn process_single_file(
    path_str: &str,
    model_id: &str,
    provider: ProviderId,
    options: &MediaOptions,
    token: &CancellationToken,
    app: &AppHandle,
) -> anyhow::Result<MediaContext> {
    let path = PathBuf::from(path_str);
    if !path.exists() {
        anyhow::bail!("File not found at path: {}", path_str);
    }

    let media_type = detect_media_type(&path);
    let file_name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string();

    // 1. Check if model has native support for this media type
    let registry = if let Some(state) = app.try_state::<tokio::sync::Mutex<crate::AppState>>() {
        if let Ok(lock) = state.try_lock() {
            lock.model_registry.clone()
        } else {
            std::sync::Arc::new(crate::model_registry::ModelRegistry::new())
        }
    } else {
        std::sync::Arc::new(crate::model_registry::ModelRegistry::new())
    };
    let capabilities = registry.resolve_model_capabilities(model_id, provider);
    let extension = path.extension().and_then(|ext| ext.to_str());
    let model_supports_natively = model_supports_native_media(media_type, extension, &capabilities);

    if model_supports_natively {
        tracing::info!(
            "[MediaRouter] Model '{}' natively supports {:?}. Uploading original asset: {}",
            model_id,
            media_type,
            file_name
        );

        let mut base64_media = Vec::new();

        if provider == ProviderId::Gemini {
            let api_key = crate::secrets::get_api_key(provider).unwrap_or_default();
            if !api_key.is_empty() {
                match upload_to_gemini_files_api(&path, &file_name, &api_key, app).await {
                    Ok((mime, uri)) => {
                        base64_media.push(format!("gemini-file:{}:{}", mime, uri));
                    }
                    Err(e) => {
                        tracing::error!("[MediaRouter] Gemini Files API upload failed: {}. Falling back to inline base64.", e);
                    }
                }
            } else {
                tracing::warn!(
                    "[MediaRouter] Gemini API key not configured. Falling back to inline base64."
                );
            }
        }

        if base64_media.is_empty() {
            // Convert the media into base64 payload format for native upload
            if media_type == MediaType::Image
                || media_type == MediaType::Document
                || media_type == MediaType::Audio
                || media_type == MediaType::Video
            {
                if let Ok(bytes) = std::fs::read(&path) {
                    let encoded = base64::Engine::encode(&base64::prelude::BASE64_STANDARD, &bytes);
                    let mime = infer::get_from_path(&path)
                        .ok()
                        .flatten()
                        .map(|k| k.mime_type())
                        .unwrap_or_else(|| {
                            let ext = path
                                .extension()
                                .unwrap_or_default()
                                .to_string_lossy()
                                .to_lowercase();
                            match ext.as_str() {
                                "pdf" => "application/pdf",
                                "txt" => "text/plain",
                                "mp3" => "audio/mp3",
                                "wav" => "audio/wav",
                                "mp4" => "video/mp4",
                                _ => "application/octet-stream",
                            }
                        });
                    base64_media.push(format!("data:{};base64,{}", mime, encoded));
                }
            }
        }

        // Return empty preprocessed text content, delegating raw upload
        return Ok(MediaContext {
            metadata: std::collections::HashMap::new(),
            markdown: String::new(),
            timeline: None,
            images: base64_media,
            warnings: Vec::new(),
            confidence: 1.0,
            estimated_tokens: 0,
            processing_time: std::time::Duration::from_secs(0),
            cache_key: String::new(),
            source: file_name,
        });
    }

    // 2. Resolve cache key (SHA256 of file + processor versions)
    // For directories, we can skip cache or hash directory paths recursively. For simplicity, skip caching directories.
    let cache_key = if path.is_file() {
        if let Ok(sha) = MediaCache::generate_sha256(&path) {
            // Compound key: hash + version signature (incremented to v1.2.0 to invalidate empty audio transcripts)
            format!("{}_v1.2.0", sha)
        } else {
            String::new()
        }
    } else {
        String::new()
    };

    if !cache_key.is_empty() {
        if let Ok(Some(cached_ctx)) = MediaCache::get(&cache_key) {
            tracing::info!(
                "[MediaRouter] Cache hit for file: {} (key: {})",
                file_name,
                cache_key
            );
            return Ok(cached_ctx);
        }
    }

    // 3. Fallback: Run registered processor
    let reg = &*PROCESSOR_REGISTRY;

    // We execute the processor in blocking threadpool
    let path_clone = path.clone();
    let cache_key_clone = cache_key.clone();
    let options_clone = options.clone();
    let token_clone = token.clone();
    let app_clone = app.clone();

    let processed_ctx = tokio::task::spawn_blocking(move || {
        reg.process(
            media_type,
            &path_clone,
            &cache_key_clone,
            &options_clone,
            &token_clone,
            &app_clone,
        )
    })
    .await??;

    // Cache the result if caching is active
    if !cache_key.is_empty() {
        let _ = MediaCache::set(&cache_key, &processed_ctx);
    }

    Ok(processed_ctx)
}

/// Entry point: process multiple uploaded file paths, budget tokens, and merge results
pub async fn process_message_media(
    paths: Vec<String>,
    model_id: &str,
    provider: ProviderId,
    app: &AppHandle,
) -> anyhow::Result<MediaContext> {
    // Statically trigger registry initialization once
    static INIT: std::sync::Once = std::sync::Once::new();
    INIT.call_once(|| {
        initialize_processors();
    });

    let token = CancellationToken::new();
    let options = MediaOptions::default();

    let mut contexts = Vec::new();
    for path_str in paths {
        match process_single_file(&path_str, model_id, provider, &options, &token, app).await {
            Ok(ctx) => contexts.push(ctx),
            Err(e) => {
                tracing::error!("[MediaRouter] Error processing {}: {}", path_str, e);
                // Return fallback empty context with warning
                contexts.push(MediaContext {
                    metadata: std::collections::HashMap::new(),
                    markdown: format!(
                        "\n* [ERROR: Failed to process document file '{}': {}] *\n",
                        path_str, e
                    ),
                    timeline: None,
                    images: Vec::new(),
                    warnings: vec![format!("Failed to parse '{}': {}", path_str, e)],
                    confidence: 0.0,
                    estimated_tokens: 0,
                    processing_time: std::time::Duration::from_secs(0),
                    cache_key: String::new(),
                    source: path_str,
                });
            }
        }
    }

    // Merge individual file contexts
    let merged = MediaContext::merge(&contexts);
    Ok(merged)
}

async fn upload_to_gemini_files_api(
    path: &Path,
    file_name: &str,
    api_key: &str,
    app: &AppHandle,
) -> anyhow::Result<(String, String)> {
    let mime_type = infer::get_from_path(path)
        .ok()
        .flatten()
        .map(|k| k.mime_type())
        .unwrap_or_else(|| {
            let ext = path
                .extension()
                .unwrap_or_default()
                .to_string_lossy()
                .to_lowercase();
            match ext.as_str() {
                "pdf" => "application/pdf",
                "txt" => "text/plain",
                "mp3" => "audio/mp3",
                "wav" => "audio/wav",
                "mp4" => "video/mp4",
                _ => "application/octet-stream",
            }
        })
        .to_string();

    let file_size = std::fs::metadata(path)?.len();

    let client = reqwest::Client::new();
    let init_url = format!(
        "https://generativelanguage.googleapis.com/upload/v1beta/files?key={}",
        api_key
    );

    let init_resp = client
        .post(&init_url)
        .header("X-Goog-Upload-Protocol", "resumable")
        .header("X-Goog-Upload-Command", "start")
        .header("X-Goog-Upload-Header-Content-Length", file_size.to_string())
        .header("X-Goog-Upload-Header-Content-Type", &mime_type)
        .json(&serde_json::json!({
            "file": {
                "display_name": file_name
            }
        }))
        .send()
        .await?;

    if !init_resp.status().is_success() {
        let err_body = init_resp.text().await.unwrap_or_default();
        anyhow::bail!("Gemini Files API upload initiation failed: {}", err_body);
    }

    let upload_url = init_resp
        .headers()
        .get("Location")
        .ok_or_else(|| anyhow::anyhow!("Missing Location header in upload initiation"))?
        .to_str()?
        .to_string();

    use futures::StreamExt;
    use tokio_util::io::ReaderStream;

    let file = tokio::fs::File::open(path).await?;
    let stream = ReaderStream::new(file);

    let app_clone = app.clone();
    let source_clone = file_name.to_string();
    let mut bytes_sent = 0usize;
    let total_bytes = file_size as usize;

    let _ = app_clone.emit(
        "media-progress",
        serde_json::json!({
            "source": source_clone.clone(),
            "stage": "Uploading to Gemini",
            "percent": 0
        }),
    );

    let progress_stream = stream.map(move |chunk_result| match chunk_result {
        Ok(bytes) => {
            bytes_sent += bytes.len();
            let percent = if total_bytes > 0 {
                ((bytes_sent as f64 / total_bytes as f64) * 100.0) as u32
            } else {
                100
            };
            let _ = app_clone.emit(
                "media-progress",
                serde_json::json!({
                    "source": source_clone.clone(),
                    "stage": "Uploading to Gemini",
                    "percent": percent
                }),
            );
            Ok::<_, std::io::Error>(bytes)
        }
        Err(e) => Err(e),
    });

    let body = reqwest::Body::wrap_stream(progress_stream);

    let upload_resp = client
        .put(&upload_url)
        .header("X-Goog-Upload-Offset", "0")
        .header("X-Goog-Upload-Command", "upload, finalize")
        .body(body)
        .send()
        .await?;

    if !upload_resp.status().is_success() {
        let err_body = upload_resp.text().await.unwrap_or_default();
        anyhow::bail!("Gemini Files API upload failed: {}", err_body);
    }

    #[derive(serde::Deserialize)]
    struct GeminiFileResponse {
        file: GeminiFileMetadata,
    }
    #[derive(serde::Deserialize)]
    struct GeminiFileMetadata {
        uri: String,
    }

    let file_meta: GeminiFileResponse = upload_resp.json().await?;
    Ok((mime_type, file_meta.file.uri))
}

#[cfg(test)]
#[path = "capability_routing_tests.rs"]
mod capability_routing_tests;
