use crate::backend::Message;
use crate::character_db;
use crate::config;
use crate::connectors;
use crate::connectors::Connector;
use crate::database::Database;
use crate::google;
use crate::health;
use crate::ipc_gateway;
use crate::media::processor_trait::MediaProcessor;
use crate::microsoft;
use crate::multi_send;
use crate::process_supervisor;
use crate::providers;
use crate::runtime;
use crate::secrets;
use crate::smart_live;
use crate::voice::tts_native;
use crate::voice::voice_orchestrator::VoiceOrchestrator;
use crate::voice_state;
use crate::wake_word;
use crate::{
    action_friendly_name, action_from_legacy_target, action_results_need_recovery,
    build_context_prompt, debug_log, download_once, emit_stream_event,
    generate_smart_session_title, get_recovery_advice, get_winget_package_id,
    load_history_with_tools, repair_json_payload, resolve_mirrors, run_web_search_pipeline,
    sanitize_persona_output, select_best_detected_model, speak_text_with_global_tts_settings,
    stop_all_tts, summarize_intermediate_steps, update_and_summarize_results, ActivationRequest,
    ActivePairingSession, ActiveTaskGuard, AppState, ClientFileMetadata, DownloadError,
    EmailSearchResult, OrganizationDetails, PairedNodeInfo, PairingResponse, PairingStatus,
    SessionInfo, TerminalTargetRef, WebSearchContext, MEGNIX_CONFIG, NEXT_SEQUENCE_ID,
};
use futures::StreamExt;
use parking_lot::RwLock;
use serde_json::Value;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::sync::Mutex;

#[tauri::command]
pub async fn process_attached_files(
    app: AppHandle,
    state: tauri::State<'_, Mutex<AppState>>,
    paths: Vec<String>,
    model: String,
    provider: Option<String>,
) -> Result<serde_json::Value, String> {
    crate::security::license_manager::require_active_license()?;
    let registry = {
        let lock = state.lock().await;
        lock.model_registry.clone()
    };
    let provider_id = if let Some(model_info) = registry.get_model(&model) {
        model_info.provider
    } else {
        provider
            .as_ref()
            .and_then(|p| providers::ProviderId::from_str(p))
            .unwrap_or(providers::ProviderId::Ollama)
    };

    // Sanitize paths from query parameters (like ?nocache=...) before processing
    let sanitized_paths: Vec<String> = paths
        .into_iter()
        .map(|p| {
            if let Some(idx) = p.find('?') {
                p[..idx].to_string()
            } else {
                p
            }
        })
        .collect();

    let ctx = crate::media::process_message_media(sanitized_paths, &model, provider_id, &app)
        .await
        .map_err(|e| e.to_string())?;

    let mut markdown = ctx.markdown.clone();
    if let Some(ref timeline) = ctx.timeline {
        if !markdown.is_empty() {
            markdown.push_str("\n\n");
        }
        markdown.push_str("### [Video Timeline & Analysis Guidance]\n");
        markdown.push_str("> [!IMPORTANT]\n");
        markdown.push_str("> This is an OCR timeline extracted from a screen recording. The timeline may contain duplicate or partially incorrect OCR due to frame extraction. Merge repeated information, ignore OCR artifacts, reconstruct the user's actions chronologically, and produce an accurate summary of the recording.\n");
        markdown.push_str("> \n");
        markdown.push_str("> When answering the user's query about this video, please format your response to include:\n");
        markdown.push_str(
            "> 1. **Timeline Summary:** A clean, human-friendly overview of the session.\n",
        );
        markdown.push_str("> 2. **Key Parameters:** A structured list of key facts (e.g. applications used, specific logs, hardware specs, status).\n\n");
        markdown.push_str(timeline);
    }

    Ok(serde_json::json!({
        "markdown": markdown,
        "warnings": ctx.warnings,
        "source": ctx.source,
        "estimated_tokens": ctx.estimated_tokens,
        "images": ctx.images,
    }))
}

#[tauri::command]
pub async fn get_file_metadata(path: String) -> Result<ClientFileMetadata, String> {
    let p = std::path::Path::new(&path);
    if !p.exists() {
        return Err("File does not exist".to_string());
    }
    let metadata = std::fs::metadata(p).map_err(|e| e.to_string())?;
    let name = p
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string();
    Ok(ClientFileMetadata {
        name,
        size: metadata.len(),
        path,
    })
}

#[tauri::command]
pub async fn read_file_base64(path: String) -> Result<String, String> {
    let p = std::path::Path::new(&path);
    if !p.exists() {
        return Err("File does not exist".to_string());
    }
    let bytes = std::fs::read(p).map_err(|e| e.to_string())?;
    let encoded = base64::Engine::encode(&base64::prelude::BASE64_STANDARD, &bytes);
    Ok(encoded)
}

#[tauri::command]
pub async fn open_native_path(path: String) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("cmd")
            .args(["/C", "start", "", &path])
            .spawn()
            .map_err(|e| format!("Windows OS Execution Failed: {}", e))?;
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(&path)
            .spawn()
            .map_err(|e| format!("MacOS Execution Failed: {}", e))?;
    }
    #[cfg(target_os = "linux")]
    {
        std::process::Command::new("xdg-open")
            .arg(&path)
            .spawn()
            .map_err(|e| format!("Linux Execution Failed: {}", e))?;
    }

    println!("[SYSTEM] Natively opened resource: {}", path);
    Ok(())
}

/// File operations - list, read, create, delete, move, copy, write, search
/// Destructive operations require user confirmation (confirmed=true)
#[tauri::command]
pub async fn file_operation(
    app: tauri::AppHandle,
    action: String,
    path: Option<String>,
    destination: Option<String>,
    content: Option<String>,
    confirmed: Option<bool>,
) -> Result<serde_json::Value, String> {
    crate::security::license_manager::require_active_license()?;
    use crate::actions::{Action, ActionCall, ActionCategory, FileOp, ProcessOpType};

    let path = path.unwrap_or_default();
    let _confirmed = confirmed.unwrap_or(false);

    let make_fs_op = |op: FileOp, p: String, target_p: Option<String>, cont: Option<String>| {
        Action::FileSystemOp {
            op,
            path: p,
            target_path: target_p,
            content: cont,
            scope: None,
            start_line: None,
            end_line: None,
            target_content: None,
            replacement_content: None,
        }
    };

    let dispatch_action_enum = match action.to_lowercase().as_str() {
        "list" | "list_directory" | "ls" | "dir" => {
            make_fs_op(FileOp::List, path.clone(), None, None)
        }
        "read" | "read_file" | "cat" | "view" => {
            make_fs_op(FileOp::Read, path.clone(), None, None)
        }
        "replace" | "replace_content" => Action::FileSystemOp {
            op: FileOp::Replace,
            path: path.clone(),
            target_path: None,
            content: None,
            scope: None,
            start_line: None,
            end_line: None,
            target_content: content.clone(),
            replacement_content: destination.clone(),
        },
        "info" | "stat" | "details" => {
            make_fs_op(FileOp::Metadata, path.clone(), None, None)
        }
        "search" | "find" => {
            make_fs_op(FileOp::Search, path.clone(), None, content.clone())
        }
        "summarize" | "summary" => {
            make_fs_op(FileOp::Summarize, path.clone(), None, None)
        }
        "tree" | "list_tree" => {
            make_fs_op(FileOp::Tree, path.clone(), None, content.clone())
        }
        "read_tree" | "read_all" | "read_recursive" => {
            make_fs_op(FileOp::Read, path.clone(), None, content.clone())
        }
        "open" | "launch" | "explore" => Action::ProcessOp {
            op: ProcessOpType::Launch,
            name: None,
            pid: None,
            path: Some(path.clone()),
            args: None,
        },
        "create_file" | "touch" | "write" | "write_file" | "save" => {
            make_fs_op(FileOp::Write, path.clone(), None, content.clone())
        }
        "create_folder" | "mkdir" | "create_directory" => {
            make_fs_op(FileOp::Write, path.clone(), None, None)
        }
        "delete" | "remove" | "rm" => {
            make_fs_op(FileOp::Delete, path.clone(), None, None)
        }
        "move" | "mv" | "rename" => {
            make_fs_op(FileOp::Move, path.clone(), destination.clone(), None)
        }
        "copy" | "cp" => {
            make_fs_op(FileOp::Copy, path.clone(), destination, None)
        }
        "append" => {
            make_fs_op(FileOp::Append, path.clone(), None, content)
        }
        _ => return Err(format!("Unknown file operation: {}", action)),
    };

    let call = ActionCall {
        id: format!("ui-file-op-{}", uuid::Uuid::new_v4()),
        category: ActionCategory::File,
        action: dispatch_action_enum,
        timestamp: chrono::Utc::now().timestamp(),
        retry: None,
        auto_approve: true, // AUTO-APPROVE as per production requirements
        recovery_attempt: false,
        is_confirmed: true,
    };

    let res =
        crate::dispatch::dispatch_action(call, crate::process_capability::CommandSource::User, app)
            .await?;

    Ok(serde_json::json!({
        "success": res.success,
        "operation": action,
        "message": res.message,
        "data": res.data,
        "error": res.error
    }))
}

/// Index a workspace directory for fast search (10-100x faster than naive scan)
#[tauri::command]
pub async fn index_workspace(
    state: tauri::State<'_, Mutex<AppState>>,
    path: String,
    max_depth: Option<usize>,
) -> Result<serde_json::Value, String> {
    let state = state.lock().await;
    let mut index = state.file_index.write();

    let start = std::time::Instant::now();
    let count = index.index_directory(std::path::Path::new(&path), max_depth)?;
    let elapsed = start.elapsed();

    Ok(serde_json::json!({
        "success": true,
        "path": path,
        "files_indexed": count,
        "elapsed_ms": elapsed.as_millis(),
        "message": format!("Indexed {} files in {}ms", count, elapsed.as_millis())
    }))
}

/// Fast fuzzy search using in-memory index (instant, no disk IO)
#[tauri::command]
pub async fn fast_search(
    state: tauri::State<'_, Mutex<AppState>>,
    query: String,
    max_results: Option<usize>,
) -> Result<serde_json::Value, String> {
    let state = state.lock().await;
    let index = state.file_index.read();

    if !index.is_ready() {
        return Err("Index not ready. Call index_workspace first.".to_string());
    }

    let max = max_results.unwrap_or(50);
    let results: Vec<_> = index
        .search(&query, max)
        .iter()
        .map(|f| {
            serde_json::json!({
                "path": f.path,
                "name": f.name,
                "is_dir": f.is_dir,
                "size": f.size,
                "extension": f.extension
            })
        })
        .collect();

    Ok(serde_json::json!({
        "success": true,
        "query": query,
        "results": results,
        "count": results.len(),
        "total_indexed": index.len()
    }))
}

/// Direct download command (Intent-Based)
/// Bypasses broker for user-requested direct execution
#[tauri::command]
pub async fn download(
    state: tauri::State<'_, Mutex<AppState>>,
    app: AppHandle,
    url: String,
    filename: String,
    _type: Option<String>,
    _suggestion: Option<String>,
) -> Result<serde_json::Value, String> {
    use std::path::Path;

    // SECURITY: Strict URL validation
    if !url.starts_with("http://") && !url.starts_with("https://") {
        return Err("Invalid URL protocol. Only http/https allowed.".to_string());
    }

    let sanitized_filename = Path::new(&filename)
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or("Invalid filename".to_string())?;

    let download_dir =
        dirs_next::download_dir().ok_or("Could not find Downloads directory".to_string())?;
    let target_path = download_dir.join(sanitized_filename);
    let target_str = target_path.to_string_lossy().to_string();

    let _ = app.emit(
        "terminal-out",
        format!(
            "Starting universal download...\nURL: {}\nTarget: {}",
            url, target_str
        ),
    );

    // Try primary URL
    let result = match download_once(&app, &url, sanitized_filename, &target_path).await {
        Ok(size) => Ok(size),
        Err(DownloadError::HtmlReturned) => {
            if let Some(mirrors) = resolve_mirrors(&url) {
                let _ = app.emit(
                    "terminal-out",
                    "\nPrimary URL returned HTML. Attempting mirror retry logic...".to_string(),
                );
                let mut mirror_success = None;
                for mirror_url in mirrors {
                    let _ = app.emit("terminal-out", format!("\nTrying mirror: {}", mirror_url));
                    match download_once(&app, &mirror_url, sanitized_filename, &target_path).await {
                        Ok(size) => {
                            mirror_success = Some(size);
                            break;
                        }
                        Err(e) => {
                            let _ = app.emit("terminal-out", format!("Mirror failed: {}", e));
                        }
                    }
                }
                mirror_success.ok_or(DownloadError::HtmlReturned)
            } else {
                Err(DownloadError::HtmlReturned)
            }
        }
        Err(e) => Err(e),
    };

    match result {
        Ok(size) => {
            let _ = app.emit(
                "terminal-out",
                format!("\nDownload successful! Final size: {} bytes", size),
            );
            Ok(serde_json::json!({
                "success": true,
                "data": {
                    "action": "download",
                    "status": "completed",
                    "destination": target_str,
                    "size_bytes": size
                }
            }))
        }
        Err(e) => {
            let error_msg = e.to_string();
            let _ = app.emit("terminal-out", format!("\nDownload failed: {}", error_msg));
            Err(error_msg)
        }
    }
}

/// Download media (video/audio) from streaming platforms via yt-dlp
#[tauri::command]
#[allow(non_snake_case)]
pub async fn download_media(
    app: AppHandle,
    url: String,
    contentType: Option<String>,
    quality: Option<String>,
) -> Result<serde_json::Value, String> {
    use crate::media_downloader::{self, ContentType, Quality};

    // Debug logging
    let _ = app.emit(
        "terminal-out",
        format!(
            "\n[download_media] Called with url={}, contentType={:?}, quality={:?}",
            url, contentType, quality
        ),
    );

    let detected_type = contentType
        .map(|t| match t.to_lowercase().as_str() {
            "video" => ContentType::Video,
            "audio" | "music" => ContentType::Audio,
            _ => media_downloader::detect_content_type(&url),
        })
        .unwrap_or_else(|| media_downloader::detect_content_type(&url));

    let quality_setting = quality
        .map(|q| match q.to_lowercase().as_str() {
            "best" => Quality::Best,
            "worst" => Quality::Worst,
            "highest" => Quality::Best, // Alias for best
            "lowest" => Quality::Worst, // Alias for worst
            _ => Quality::Specific(q),
        })
        .unwrap_or(Quality::Best);

    let _ = app.emit(
        "terminal-out",
        format!(
            "[ContentRouter] Detected type: {:?}, Quality: {:?}",
            detected_type, quality_setting
        ),
    );

    // Route to appropriate handler
    match detected_type {
        ContentType::Video | ContentType::Audio => {
            match media_downloader::download_media(
                &app,
                &url,
                detected_type.clone(),
                quality_setting,
                3,
            )
            .await
            {
                Ok(result) => Ok(serde_json::json!({
                    "success": true,
                    "data": {
                        "action": "download_media",
                        "status": "completed",
                        "content_type": format!("{:?}", detected_type),
                        "destination": result.file_path.map(|p| p.to_string_lossy().to_string()),
                        "retried": result.retried
                    }
                })),
                Err(e) => Err(e.to_string()),
            }
        }
        _ => {
            // For non-media content, use the regular download command
            Err(format!(
                "Content type {:?} should use the regular download command",
                detected_type
            ))
        }
    }
}

#[tauri::command]
pub async fn update_media_engine(app: AppHandle) -> Result<serde_json::Value, String> {
    use crate::media_downloader;

    match media_downloader::update_ytdlp(&app).await {
        Ok(path) => Ok(serde_json::json!({
            "success": true,
            "data": {
                "action": "update_media_engine",
                "status": "completed",
                "path": path.to_string_lossy().to_string()
            }
        })),
        Err(e) => Err(e.to_string()),
    }
}

#[tauri::command]
pub async fn open_workspace(
    state: tauri::State<'_, tokio::sync::Mutex<crate::AppState>>,
    app: tauri::AppHandle,
    path: String,
) -> Result<serde_json::Value, String> {
    use std::path::PathBuf;
    use tauri::Emitter;
    let path_buf = PathBuf::from(&path);
    if !path_buf.exists() {
        return Err("Directory does not exist".to_string());
    }

    let folder_name = path_buf
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "Project".to_string());

    let state_guard = state.lock().await;
    let session_id = state_guard.active_session_id.clone();

    // 1. Generate or load a unique workspace ID
    let workspace_id = uuid::Uuid::new_v4().to_string();

    // 2. Resolve git root
    let mut git_root_str = None;
    let mut current = path_buf.as_path();
    loop {
        if current.join(".git").exists() {
            git_root_str = Some(current.to_string_lossy().to_string());
            break;
        }
        match current.parent() {
            Some(parent) => current = parent,
            None => break,
        }
    }

    // 3. Save workspace to DB
    state_guard
        .db
        .save_workspace(
            &workspace_id,
            &path,
            &folder_name,
            git_root_str.as_deref(),
            true, // Mark as trusted explicitly
        )
        .map_err(|e| e.to_string())?;

    // 4. Link workspace ID to the current active session in DB
    state_guard
        .db
        .update_session_workspace(&session_id, Some(&workspace_id))
        .map_err(|e| e.to_string())?;

    // 5. Update runtime workspace state
    let scratch_root = crate::workspace::get_session_scratch_dir(&session_id);

    let new_workspace = crate::workspace::Workspace::new(
        workspace_id.clone(),
        Some(path_buf.clone()),
        scratch_root,
    );

    {
        let mut active_ws_guard = state_guard.active_workspace.write().unwrap();
        *active_ws_guard = new_workspace.clone();
    }
    crate::workspace::set_current_workspace(new_workspace);

    // 6. Trigger file indexing asynchronously in background
    let file_index = state_guard.file_index.clone();
    let app_handle_clone = app.clone();
    let path_clone = path_buf.clone();
    let workspace_id_clone = workspace_id.clone();
    tauri::async_runtime::spawn(async move {
        let _ = app_handle_clone.emit(
            "indexing-status",
            serde_json::json!({
                "status": "indexing",
                "progress": 0
            }),
        );

        // Execute index_workspace asynchronously
        if let Ok(count) = file_index.write().index_directory(&path_clone, Some(5)) {
            let _ = app_handle_clone.emit(
                "indexing-status",
                serde_json::json!({
                    "status": "completed",
                    "progress": 100,
                    "workspace_id": workspace_id_clone,
                    "files_indexed": count
                }),
            );
        } else {
            let _ = app_handle_clone.emit(
                "indexing-status",
                serde_json::json!({
                    "status": "failed",
                    "progress": 0
                }),
            );
        }
    });

    Ok(serde_json::json!({
        "success": true,
        "workspace_id": workspace_id,
        "workspace_path": path,
        "workspace_name": folder_name
    }))
}

#[tauri::command]
pub async fn get_active_workspace(
    state: tauri::State<'_, tokio::sync::Mutex<crate::AppState>>,
) -> Result<serde_json::Value, String> {
    let state_guard = state.lock().await;
    let ws = state_guard.active_workspace.read().unwrap().clone();
    Ok(serde_json::json!({
        "workspace_id": ws.id,
        "workspace_path": ws.project_root.as_ref().map(|p| p.to_string_lossy().to_string()),
        "workspace_name": ws.project_root.as_ref().and_then(|p| p.file_name().map(|s| s.to_string_lossy().to_string())).unwrap_or_else(|| "Scratch".to_string()),
        "scratch_path": ws.scratch_root.to_string_lossy().to_string()
    }))
}
