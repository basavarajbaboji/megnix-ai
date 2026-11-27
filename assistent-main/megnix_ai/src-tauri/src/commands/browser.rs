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

// [REMOVED] ask_ai_decision — web search is now handled by the AI via
// the web_search tool action in the normal chat flow. No separate LLM call needed.

#[tauri::command]
pub async fn run_scraper_benchmark(
    _app: tauri::AppHandle,
    url: String,
) -> Result<serde_json::Value, String> {
    println!("[BENCHMARK] Scraper benchmark initiated for: {}", url);
    let fetcher = crate::web_ai::HttpFetcher::fast();
    match fetcher.fetch(&url).await {
        Ok(html) => Ok(serde_json::json!({
            "url": url,
            "html_length": html.html.len(),
            "status": "success"
        })),
        Err(e) => Err(format!("Scrape failed: {}", e)),
    }
}

// ============== Web AI Commands (Perplexity-style) ==============

/// Web search with grounded answer generation
/// Uses real-time web search, content extraction, and RAG
#[tauri::command]
pub async fn web_search_answer(
    app: AppHandle,
    _state: tauri::State<'_, Mutex<AppState>>,
    query: String,
    _use_embeddings: Option<bool>,
    deep_search: Option<bool>,
) -> Result<serde_json::Value, String> {
    crate::security::license_manager::require_active_license()?;

    println!("[WEB_AI] Starting search for: {}", query);

    let query_clone = query.clone();

    let dispatch_result = crate::dispatch::dispatch_action(
        crate::actions::ActionCall {
            id: uuid::Uuid::new_v4().to_string(),
            category: crate::actions::ActionCategory::Browser,
            action: crate::actions::Action::WebSearch {
                query: query_clone.clone(),
                deep_search: deep_search.unwrap_or(false),
                research_mode: false,
            },
            timestamp: chrono::Utc::now().timestamp(),
            retry: None,
            auto_approve: true,
            recovery_attempt: false,
            is_confirmed: true,
        },
        crate::process_capability::CommandSource::User,
        app.clone(),
    )
    .await
    .map_err(|e| format!("Dispatch failed: {}", e))?;

    if !dispatch_result.success {
        return Ok(serde_json::json!({
            "success": false,
            "error": dispatch_result.message,
            "answer": "I couldn't find information about this in the search results.",
            "sources": [],
            "grounded": false
        }));
    }

    let data = dispatch_result.data.unwrap_or_default();
    let sources = data.get("sources").cloned().unwrap_or_default();

    Ok(serde_json::json!({
        "success": true,
        "answer": dispatch_result.message,
        "sources": sources,
        "query": query,
        "grounded": true,
    }))
}
