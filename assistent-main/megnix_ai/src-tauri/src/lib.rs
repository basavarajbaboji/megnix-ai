#![allow(dead_code)]
#![allow(unused_imports)]
#![allow(unused_variables)]

// Asset repack sync: 2026-09-17 fix chat stream rendering and stop button reset
use crate::connectors::Connector;
use crate::media::processor_trait::MediaProcessor;
use chrono::{Datelike, Utc};
use futures::StreamExt;
use std::sync::Arc;
use std::thread;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::Mutex;
use uuid::Uuid;

#[derive(Debug, Clone, serde::Deserialize)]
pub struct TerminalTargetRef {
    kind: String,
    id: String,
    label: String,
    #[serde(default)]
    meta: String,
}

pub mod constants;
pub use constants::*;

/// Truncates a string slice to at most `max_bytes` without splitting multi-byte UTF-8 code points.
pub fn safe_truncate_str(s: &str, max_bytes: usize) -> &str {
    if s.len() <= max_bytes {
        return s;
    }
    let mut boundary = max_bytes;
    while boundary > 0 && !s.is_char_boundary(boundary) {
        boundary -= 1;
    }
    &s[..boundary]
}

/// Takes a tail slice of a string containing at most `max_bytes` without splitting multi-byte UTF-8 code points.
pub fn safe_tail_str(s: &str, max_bytes: usize) -> &str {
    if s.len() <= max_bytes {
        return s;
    }
    let mut boundary = s.len() - max_bytes;
    while boundary < s.len() && !s.is_char_boundary(boundary) {
        boundary += 1;
    }
    &s[boundary..]
}

pub mod assistant_state;
pub mod memory;
pub mod operation_context;
pub mod path;
pub mod project_context;
pub mod security;
pub mod voice;
pub mod workspace;

pub mod actions;
pub mod agent;
pub mod arbiter;
mod audio;
pub mod backend;
pub mod browser;
mod character_db;
pub mod config;
pub mod context;
pub mod capability_preflight;
pub mod task_directives;
pub mod dynamic_tool_exposer;
mod database;
pub mod input_simulator;
pub mod llm_service;
mod persistence;
pub mod persona_engine;
pub mod persona_roster;
mod piper_support;
pub mod planner;
pub mod provider_sync;
pub mod provider_trait;
pub mod retrieval_engine;
pub mod runtime;
pub mod schema;
pub mod streaming;
pub mod tools;
pub mod tool_formatter;
pub mod tools_db;

pub mod tts_prosody;

mod vad;
mod voice_events;

mod voice_state;

// Interruptible live mode modules

mod audio_worker;
pub mod commands;
mod worker_commands;
pub use commands::browser::*;
pub use commands::chat::*;
pub use commands::discord::*;
pub use commands::files::*;
pub use commands::instagram::*;
pub use commands::settings::*;
pub use commands::slack::*;
pub use commands::system::*;
pub use commands::telegram::*;
pub use commands::voice::*;
pub use commands::whatsapp::*;

mod live_orchestrator;

mod app_registry;
pub mod audio_resampler;
mod credentials;
pub mod event_bus;
mod file_index;
mod file_manager;
pub mod infrastructure;

mod process_supervisor;
mod safety_rules;
mod smart_live;
// mod text_filter; // Removed in favor of AEC-first duplex logic
mod voice_constants;
mod voice_telemetry;
mod wake_word;
mod workflows;

// Multi-provider architecture
pub mod app_resolver;
pub mod capability_router;
pub mod connectors;
pub mod dynamic_orchestrator;
pub mod executor_registry;
pub mod discord;
pub mod google;
pub mod instagram;
pub mod media;
pub mod microsoft;
pub mod slack;
pub mod telegram;
pub mod whatsapp;
pub mod model_registry;
pub use model_registry::Capability;
mod multi_send;
pub mod oauth;
pub mod session;
pub mod provider_adapters;
pub mod provider_discovery;
pub mod providers;
mod secrets;
pub mod swarm_job;
pub mod task_graph;
pub mod worker;

// Security & Reliability
mod atomic_storage;
mod capabilities;
mod circuit_breaker;
// mod command_policy; // [REMOVED] Legacy v5
mod ipc_gateway; // IPC security gateway with rate limiting and auth
                 // mod ipc_guard; // [REMOVED] Legacy v5
pub mod app_paths;
mod llm_output_filter; // LLM output sanitization and command filtering

mod process_lock;
mod prompt_loader;
pub mod provider_resilience;

pub mod mcp;
pub mod skill_registry; // Native Model Context Protocol (MCP) Host Engine
                        // mod sandbox; // [REMOVED] Legacy v5

pub mod backpressure;
pub mod cache_residency;
pub mod conflict_detection;
pub mod governors;

pub mod optimization;
pub mod prewarming;
pub mod telemetry;
pub mod world_model;
// mod security_pipeline; // [REMOVED] Legacy v5
mod voice_privacy;
// #[cfg(windows)]
// pub mod windows_secure_path; // [REMOVED] Legacy

mod command_router; // Phase 1: Core Command Router
#[cfg(windows)]
pub mod handle_ops; // Handle-first TOCTOU-safe file operations
pub mod health; // System health and healing tracking
pub mod image_pipeline;
mod media_downloader; // Universal Content Downloader (yt-dlp integration)
pub mod network_policy;
pub mod process_capability;
pub mod scheduler;
pub mod win32_sandbox;

// Diagnostic & Recovery (Production Ready Self-Healing megnix Pipeline)
pub mod error_classifier;
pub mod recovery_planner;
pub mod retry_engine;

// Unified Dispatch Pipeline (v7: 6-Layer Secure Dispatch)
pub mod audit;
pub mod execution_context; // ID hierarchy: chat → session → trace → action

pub mod policy;
pub mod trust;
// mod rate_guard;    // [REMOVED] Legacy
pub mod dispatch;
pub mod executor;

pub mod rag_engine;
pub mod state_domains;
pub mod tool_registry;
pub mod transcript;
pub mod web_ai;
use crate::backend::{Backend, Message};
use crate::database::{build_context_prompt, Database};
use crate::voice::voice_orchestrator::VoiceOrchestrator;

// Interruptible live mode
use crate::audio_resampler::AudioResampler;
use crate::audio_worker::AudioOutputWorker;
use crate::live_orchestrator::{LiveOrchestrator, LiveVoiceEvent};
use crate::voice::aec::EchoCanceller;
use crate::worker_commands::{LlmCommand, TtsCommand};
use parking_lot::RwLock;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

pub static NEXT_SEQUENCE_ID: AtomicU64 = AtomicU64::new(1);

// [REMOVED] AppContext and background watcher code
pub struct AppState {
    pub backend: Backend,
    pub db: Database,
    pub tools_db: tools_db::ToolsDatabase,
    pub active_session_id: String,
    pub active_turn_id: Option<String>,
    pub voice: Arc<VoiceOrchestrator>,
    pub native_tts: Option<Arc<voice::tts_native::NativeTts>>,
    pub character_db: character_db::CharacterDatabase,
    // Interruptible live mode
    live_orch: Arc<RwLock<Option<LiveOrchestrator>>>,
    live_interrupt_flag: Arc<AtomicBool>,
    live_session_id: Arc<AtomicU64>,
    // Acoustic Echo Cancellation
    echo_canceller: Arc<std::sync::Mutex<voice::aec::EchoCanceller>>,
    // Fast file index (code editor speed)
    pub file_index: file_index::SharedFileIndex,
    // Multi-provider model registry (cached)
    model_registry: model_registry::SharedModelRegistry,
    // Authoritative process supervisor (Phase 3)
    process_supervisor: Arc<process_supervisor::ProcessSupervisor>,
    // Command Router (Phase 1)
    command_router: Arc<command_router::CommandRouter>,
    // Smart Live Mode handle (for stopping)
    smart_live_mode: Option<smart_live::SmartLiveMode>,
    // V4 Telemetry: Saturating counters + memory metrics
    voice_telemetry: Arc<voice_telemetry::VoiceTelemetry>,
    // Google Ecosystem (Phase 1)
    google_manager: Arc<google::GoogleManager>,
    // Microsoft Ecosystem
    microsoft_manager: Arc<microsoft::MicrosoftManager>,
    // Telegram Ecosystem (MTProto)
    telegram_manager: Arc<telegram::TelegramManager>,
    // WhatsApp Ecosystem (Multi-Device)
    pub whatsapp_manager: Arc<whatsapp::WhatsAppManager>,
    // Instagram Ecosystem (Embedded Session)
    pub instagram_manager: Arc<instagram::InstagramManager>,
    // Discord Ecosystem
    pub discord_manager: Arc<discord::DiscordManager>,
    // Slack Ecosystem
    pub slack_manager: Arc<slack::SlackManager>,
    connector_registry: connectors::SharedRegistry,
    world_model: Arc<Mutex<world_model::WorldModel>>,
    pub active_workspace: Arc<std::sync::RwLock<crate::workspace::Workspace>>,
    pub mcp_registry: Arc<crate::mcp::mcp_registry::McpRegistry>,
    pub runtime_state: runtime::RuntimeState,
    pub active_query_sessions: std::collections::HashMap<String, String>,
    pub trust_store: Arc<megnix_desktop::store::TrustStore>,
    pub pairing_portal: megnix_desktop::pairing::PairingPortal,
    pub pairing_session: Arc<parking_lot::Mutex<Option<ActivePairingSession>>>,
    pub pairing_port: Arc<parking_lot::Mutex<Option<u16>>>,
    pub renderer_service: Option<serde_json::Value>,
    // State-driven architecture: Event Bus + Context Registry + Service Registry
    pub event_bus: runtime::event_bus::EventBus,
    pub context_registry: crate::workspace::ContextRegistry,
    pub service_registry: runtime::service_registry::ServiceRegistry,
    pub kernel: std::sync::Arc<runtime::kernel::RuntimeKernel>,
    pub telemetry_logger: std::sync::Arc<crate::agent::TelemetryLogger>,
    pub transcript_engine: std::sync::Arc<crate::transcript::TranscriptEngine>,
    pub dispatch_step_counter: std::sync::Arc<std::sync::atomic::AtomicU64>,
    pub circuit_breaker: Arc<crate::circuit_breaker::CircuitBreakerManager>,
}

#[derive(serde::Serialize, Clone, Copy, Debug, PartialEq)]
pub enum PairingStatus {
    Stopped,
    Listening,
    WaitingForVerification,
    Paired,
}

#[derive(Clone)]
pub struct ActivePairingSession {
    pub pairing_session_id: String,
    pub challenge_token: String,
    pub expires_at: u64,
    pub initial_peer_count: usize,
    pub status_visited: Arc<std::sync::atomic::AtomicBool>,
    pub expires_at_atomic: Arc<std::sync::atomic::AtomicU64>,
}

fn stop_all_tts(state: &AppState, session_id: u64) {
    crate::audio::NEXT_PLAY_SEQ.store(1, std::sync::atomic::Ordering::SeqCst);
    let _ = state.voice.stop_tts(session_id);
    state.voice.interrupt_audio();
    if let Some(native_tts) = state.native_tts.as_ref() {
        let _ = native_tts.stop(session_id);
    }
}

pub(crate) async fn get_preferred_document_generation_model(
    state: &Mutex<AppState>,
) -> Result<(String, String), String> {
    let state_guard = state.lock().await;
    let models = state_guard.model_registry.get_models();

    let selected = select_best_detected_model(&models)
        .map(|m| (m.id.clone(), m.provider.as_str().to_string()));

    selected.ok_or_else(|| "No LLM model available. Please configure a provider.".to_string())
}

fn select_best_detected_model(
    models: &[crate::model_registry::ModelInfo],
) -> Option<&crate::model_registry::ModelInfo> {
    models.iter().max_by_key(|model| {
        let local_bonus = if model.provider == crate::providers::ProviderId::Ollama {
            8
        } else {
            0
        };
        let reasoning_bonus = if model
            .capabilities
            .contains(&crate::model_registry::Capability::Reasoning)
        {
            6
        } else {
            0
        };
        local_bonus
            + reasoning_bonus
            + model.latency_score as i32
            + model.max_parallel as i32
            + (model.context.min(200_000) / 20_000) as i32
            - model.cost_score as i32
    })
}

#[derive(serde::Serialize)]
pub struct SessionInfo {
    id: String,
    title: String,
    active: bool,
}

pub(crate) fn action_from_legacy_target(
    target: &str,
    args: &serde_json::Value,
) -> Result<crate::actions::Action, String> {
    use crate::actions::{Action, FileOp, ProcessOpType};

    // Deep unwrapper to extract string values even if nested inside "params", "arguments", "args", etc., or passed directly
    fn get_deep_str(val: &serde_json::Value, keys: &[&str]) -> Option<String> {
        if let Some(s) = val.as_str() {
            if !s.trim().is_empty() {
                return Some(s.trim().to_string());
            }
        }
        if let Some(obj) = val.as_object() {
            for key in keys {
                if let Some(v) = obj.get(*key) {
                    if let Some(s) = v.as_str() {
                        if !s.trim().is_empty() {
                            return Some(s.trim().to_string());
                        }
                    }
                }
            }
            // Check inside nested containers ("params", "arguments", "args", "input", "options", "payload")
            for sub_key in &["params", "arguments", "args", "input", "options", "payload"] {
                if let Some(sub_val) = obj.get(*sub_key) {
                    if let Some(res) = get_deep_str(sub_val, keys) {
                        return Some(res);
                    }
                }
            }
        }
        if let Some(arr) = val.as_array() {
            for item in arr {
                if let Some(res) = get_deep_str(item, keys) {
                    return Some(res);
                }
            }
        }
        None
    }

    let extract_path = |args: &serde_json::Value| -> String {
        let keys = &[
            "path",
            "file",
            "filepath",
            "file_path",
            "target",
            "filename",
            "target_path",
            "uri",
            "url",
            "name",
            "query",
            "q",
        ];
        if let Some(res) = get_deep_str(args, keys) {
            res
        } else if let Some(obj) = args.as_object() {
            // Fallback scan: if any string property looks like a path (contains dot, slash, or backslash)
            for (_k, v) in obj {
                if let Some(s) = v.as_str() {
                    let s_trim = s.trim();
                    if (s_trim.contains('.') || s_trim.contains('/') || s_trim.contains('\\'))
                        && !s_trim.contains(' ')
                    {
                        return s_trim.to_string();
                    }
                }
            }
            "".to_string()
        } else {
            "".to_string()
        }
    };

    let extract_dest = |args: &serde_json::Value| -> Option<String> {
        let keys = &["destination", "dest", "target_path", "to"];
        get_deep_str(args, keys)
    };

    let extract_content = |args: &serde_json::Value| -> Option<String> {
        let keys = &["content", "text", "body", "data", "code", "query", "q"];
        get_deep_str(args, keys)
    };

    let extract_op_name = |args: &serde_json::Value| -> Option<String> {
        let keys = &["op", "operation", "sub_command"];
        get_deep_str(args, keys).map(|s| s.to_lowercase())
    };

    let extract_target_content = |args: &serde_json::Value| -> Option<String> {
        let keys = &[
            "target_content",
            "target",
            "old_content",
            "old_str",
            "search_block",
            "original",
        ];
        get_deep_str(args, keys)
    };

    let extract_replacement_content = |args: &serde_json::Value| -> Option<String> {
        let keys = &[
            "replacement_content",
            "replacement",
            "new_content",
            "new_str",
            "replace_block",
        ];
        get_deep_str(args, keys)
    };

    let extract_line_num = |args: &serde_json::Value, keys: &[&str]| -> Option<usize> {
        for k in keys {
            if let Some(v) = args.get(k) {
                if let Some(n) = v.as_u64() {
                    return Some(n as usize);
                } else if let Some(s) = v.as_str() {
                    if let Ok(n) = s.parse::<usize>() {
                        return Some(n);
                    }
                }
            }
        }
        None
    };

    let build_file_op =
        |op: FileOp, path: String, target_path: Option<String>, content: Option<String>| {
            Action::FileSystemOp {
                op,
                path,
                target_path,
                content,
                scope: None,
                start_line: None,
                end_line: None,
                target_content: None,
                replacement_content: None,
            }
        };

    let t_lower = target.to_lowercase();
    let norm = t_lower.trim();

    // 1. Meta-Tool style targets: "file_system_op", "file_op", "filesystemop", or "file.*"
    if norm == "file_system_op"
        || norm == "file_op"
        || norm == "filesystemop"
        || norm == "file"
        || norm.starts_with("file.")
    {
        let op_name = extract_op_name(args).unwrap_or_else(|| {
            if norm.starts_with("file.") {
                let sub = norm.strip_prefix("file.").unwrap_or("").trim();
                if !sub.is_empty() {
                    return sub.to_string();
                }
            }
            if extract_content(args).is_some() {
                "write".to_string()
            } else if extract_dest(args).is_some() {
                "move".to_string()
            } else {
                "read".to_string()
            }
        });

        let file_op = match op_name.as_str() {
            "write" | "save" | "create" => FileOp::Write,
            "replace" | "replace_content" | "replace_file_content" | "edit" | "patch" => {
                FileOp::Replace
            }
            "delete" | "remove" | "rm" => FileOp::Delete,
            "move" | "rename" | "mv" => FileOp::Move,
            "copy" | "cp" => FileOp::Copy,
            "list" | "ls" | "dir" => FileOp::List,
            "search" | "find" | "grep" => FileOp::Search,
            "info" | "stat" | "metadata" => FileOp::Metadata,
            "tree" => FileOp::Tree,
            "summarize" => FileOp::Summarize,
            _ => FileOp::Read,
        };

        return Ok(Action::FileSystemOp {
            op: file_op,
            path: extract_path(args),
            target_path: extract_dest(args),
            content: extract_content(args),
            scope: None,
            start_line: extract_line_num(args, &["start_line", "start", "from_line", "offset"]),
            end_line: extract_line_num(args, &["end_line", "end", "to_line", "limit"]),
            target_content: extract_target_content(args),
            replacement_content: extract_replacement_content(args),
        });
    }

    // 2. Direct File Read Tool Names (e.g. read_text_file, read_file, view_file, cat)
    if matches!(
        norm,
        "read_text_file"
            | "read_file"
            | "file_read"
            | "read_file_content"
            | "get_file_content"
            | "read_text"
            | "view_file"
            | "cat_file"
            | "read"
            | "cat"
            | "view"
            | "read_file_lines"
    ) {
        return Ok(Action::FileSystemOp {
            op: FileOp::Read,
            path: extract_path(args),
            target_path: extract_dest(args),
            content: extract_content(args),
            scope: None,
            start_line: extract_line_num(args, &["start_line", "start", "from_line", "offset"]),
            end_line: extract_line_num(args, &["end_line", "end", "to_line", "limit"]),
            target_content: None,
            replacement_content: None,
        });
    }

    // 2b. Direct Surgical Replace Tool Names (e.g. replace_file_content, replace_content, edit_file)
    if matches!(
        norm,
        "replace_file_content"
            | "replace_content"
            | "edit_file"
            | "patch_file"
            | "replace_text"
            | "replace"
    ) {
        return Ok(Action::FileSystemOp {
            op: FileOp::Replace,
            path: extract_path(args),
            target_path: extract_dest(args),
            content: extract_content(args),
            scope: None,
            start_line: extract_line_num(args, &["start_line", "start", "from_line"]),
            end_line: extract_line_num(args, &["end_line", "end", "to_line"]),
            target_content: extract_target_content(args),
            replacement_content: extract_replacement_content(args).or_else(|| extract_content(args)),
        });
    }

    // 2c. Direct Batch Multi-File Replace Tool Names
    if matches!(
        norm,
        "replace_multiple_files" | "multi_replace_file_content" | "batch_replace"
    ) {
        let edits_val = args.get("files").or_else(|| args.get("edits"));
        if let Some(edits_arr) = edits_val.and_then(|v| v.as_array()) {
            let mut entries = Vec::new();
            for e in edits_arr {
                let p = extract_path(e);
                let target = extract_target_content(e).unwrap_or_default();
                let replacement = extract_replacement_content(e)
                    .or_else(|| extract_content(e))
                    .unwrap_or_default();
                let s = extract_line_num(e, &["start_line", "start"]);
                let end = extract_line_num(e, &["end_line", "end"]);
                if !p.is_empty() {
                    entries.push(crate::actions::FileReplaceEntry {
                        path: p,
                        target,
                        replacement,
                        start_line: s,
                        end_line: end,
                    });
                }
            }
            return Ok(Action::ReplaceMultipleFiles {
                files: entries,
                scope: None,
            });
        }
    }

    // 3. Direct File Write Tool Names (e.g. write_text_file, write_file, save_file)
    if matches!(
        norm,
        "write_text_file"
            | "write_file"
            | "file_write"
            | "write_file_content"
            | "save_file"
            | "create_file"
            | "write_text"
            | "write"
            | "save"
            | "create"
    ) {
        return Ok(Action::FileSystemOp {
            op: FileOp::Write,
            path: extract_path(args),
            target_path: extract_dest(args),
            content: extract_content(args),
            scope: None,
            start_line: None,
            end_line: None,
            target_content: None,
            replacement_content: None,
        });
    }

    // 4. Direct File List Tool Names (e.g. list_files, list_dir, dir_list, ls)
    if matches!(
        norm,
        "list_files"
            | "list_dir"
            | "list_directory"
            | "dir_list"
            | "get_files"
            | "ls"
            | "dir"
            | "list"
    ) {
        return Ok(build_file_op(
            FileOp::List,
            extract_path(args),
            extract_dest(args),
            extract_content(args),
        ));
    }

    // 5. Direct File Delete Tool Names
    if matches!(
        norm,
        "delete_file" | "remove_file" | "file_delete" | "unlink" | "rm" | "delete" | "remove"
    ) {
        return Ok(build_file_op(
            FileOp::Delete,
            extract_path(args),
            extract_dest(args),
            extract_content(args),
        ));
    }

    // 6. Direct File Move/Rename Tool Names
    if matches!(
        norm,
        "move_file" | "rename_file" | "file_move" | "file_rename" | "mv" | "move" | "rename"
    ) {
        return Ok(build_file_op(
            FileOp::Move,
            extract_path(args),
            extract_dest(args),
            extract_content(args),
        ));
    }

    // 7. Direct File Copy Tool Names
    if matches!(norm, "copy_file" | "file_copy" | "cp" | "copy") {
        return Ok(build_file_op(
            FileOp::Copy,
            extract_path(args),
            extract_dest(args),
            extract_content(args),
        ));
    }

    // 8. Direct File Search / Grep Tool Names
    if matches!(
        norm,
        "search_files" | "grep_search" | "find_files" | "file_search" | "grep" | "find" | "search"
    ) {
        return Ok(build_file_op(
            FileOp::Search,
            extract_path(args),
            extract_dest(args),
            extract_content(args),
        ));
    }

    // 9. ProcessOp Meta-Tool & Sub-commands
    if norm == "process_op"
        || norm == "processop"
        || norm == "process"
        || norm.starts_with("app.")
        || norm.starts_with("process.")
    {
        let op_name = extract_op_name(args)
            .unwrap_or_else(|| norm.split('.').last().unwrap_or("launch").to_string());
        let proc_op = match op_name.as_str() {
            "kill" | "stop" | "terminate" => ProcessOpType::Kill,
            "list" | "ps" => ProcessOpType::List,
            "info" => ProcessOpType::Info,
            _ => ProcessOpType::Launch,
        };
        return Ok(Action::ProcessOp {
            op: proc_op,
            name: args
                .get("name")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string()),
            pid: args.get("pid").and_then(|v| v.as_u64().map(|u| u as u32)),
            path: args
                .get("path")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string()),
            args: args.get("args").and_then(|v| v.as_array()).map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(|s| s.to_string()))
                    .collect()
            }),
        });
    }

    // 10. Web Search
    if matches!(
        norm,
        "web_search" | "search_web" | "search.web" | "google" | "bing"
    ) {
        return Ok(Action::WebSearch {
            query: args
                .get("query")
                .or_else(|| args.get("q"))
                .or_else(|| args.get("text"))
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string(),
            deep_search: args
                .get("deep_search")
                .or_else(|| args.get("deepSearch"))
                .and_then(|v| v.as_bool())
                .unwrap_or(false),
            research_mode: args
                .get("research_mode")
                .or_else(|| args.get("researchMode"))
                .and_then(|v| v.as_bool())
                .unwrap_or(false),
        });
    }

    // 10.5. MCP Tool Names & Commands (intercept before terminal fallback)
    let check_cmd_str = args
        .get("command")
        .or_else(|| args.get("cmd"))
        .or_else(|| args.get("tool"))
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string();

    // skill_op — AI self-modification: list skills or update a user skill
    if norm == "skill_op" || norm == "skillop" || norm == "skill_update" || norm == "update_skill" {
        let op = args
            .get("op")
            .and_then(|v| v.as_str())
            .unwrap_or("list")
            .to_string();
        let name = args
            .get("name")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let content = args
            .get("content")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        return Ok(Action::SkillOp { op, name, content });
    }

    if norm.starts_with("mcp")
        || target.starts_with("mcp")
        || check_cmd_str.trim().to_lowercase().starts_with("mcp")
    {
        let actual_tool = if !check_cmd_str.is_empty()
            && check_cmd_str.trim().to_lowercase().starts_with("mcp")
        {
            check_cmd_str
        } else {
            target.to_string()
        };

        let parts: Vec<&str> = actual_tool.split("__").collect();
        let (server_name, tool_name) = if parts.len() >= 3 && parts[0].eq_ignore_ascii_case("mcp") {
            (Some(parts[1].to_string()), parts[2..].join("__"))
        } else {
            (None, actual_tool)
        };

        return Ok(Action::McpOp {
            server: server_name,
            tool: tool_name,
            arguments: Some(args.clone()),
            params: None,
        });
    }

    // 11. Terminal Execution Tool Names
    if matches!(
        norm,
        "run_command"
            | "execute_command"
            | "exec_command"
            | "run_cmd"
            | "terminal_op"
            | "terminal.execute"
            | "terminal.run"
    ) {
        let cmd_str = args
            .get("command")
            .or_else(|| args.get("cmd"))
            .or_else(|| args.get("script"))
            .or_else(|| args.get("text"))
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string();

        if cmd_str.trim().to_lowercase().starts_with("mcp") {
            let parts: Vec<&str> = cmd_str.split("__").collect();
            let (server_name, tool_name) =
                if parts.len() >= 3 && parts[0].eq_ignore_ascii_case("mcp") {
                    (Some(parts[1].to_string()), parts[2..].join("__"))
                } else {
                    (None, cmd_str.clone())
                };
            return Ok(Action::McpOp {
                server: server_name,
                tool: tool_name,
                arguments: Some(args.clone()),
                params: None,
            });
        }

        return Ok(Action::TerminalOp {
            op: "execute".to_string(),
            command: Some(cmd_str),
            tab_id: None,
            press_enter: true,
        });
    }

    // 12. Smart Safety Fallback for ANY unknown target name:
    // If the target or args heavily imply a file operation (e.g. target contains "read", "file", "write", "list" AND has a file-like arg),
    // convert it to FileSystemOp rather than running a bogus PowerShell command!
    let path_val = extract_path(args);
    if !path_val.is_empty() {
        if norm.contains("read")
            || norm.contains("view")
            || norm.contains("cat")
            || norm.contains("get")
        {
            return Ok(build_file_op(
                FileOp::Read,
                path_val,
                extract_dest(args),
                extract_content(args),
            ));
        }
        if norm.contains("write") || norm.contains("save") || norm.contains("create") {
            return Ok(build_file_op(
                FileOp::Write,
                path_val,
                extract_dest(args),
                extract_content(args),
            ));
        }
        if norm.contains("list") || norm.contains("dir") {
            return Ok(build_file_op(
                FileOp::List,
                path_val,
                extract_dest(args),
                extract_content(args),
            ));
        }
    }

    // 13. Ultimate Fallback for actual shell commands
    let args_str = match args {
        serde_json::Value::Object(map) => map
            .iter()
            .map(|(k, v)| format!("-{} {}", k, v.as_str().unwrap_or(&v.to_string())))
            .collect::<Vec<_>>()
            .join(" "),
        other_val => other_val.as_str().unwrap_or_default().to_string(),
    };
    let full_command = format!("{} {}", target, args_str).trim().to_string();
    Ok(Action::TerminalOp {
        op: "execute".to_string(),
        command: Some(full_command),
        tab_id: None,
        press_enter: true,
    })
}

async fn load_history_with_tools(
    state: &AppState,
    session_id: &str,
) -> Result<Vec<crate::backend::UIMessage>, String> {
    let messages_with_ids = state
        .db
        .get_session_messages_with_ids(session_id)
        .map_err(|e| e.to_string())?;
    let tools = state
        .tools_db
        .get_session_tools(session_id)
        .unwrap_or_default();

    let mut ui_messages = Vec::new();
    for (msg_id, msg, completion_status) in messages_with_ids {
        let mut ui_msg = crate::backend::UIMessage {
            id: Some(msg_id),
            role: msg.role,
            content: msg.content,
            images: msg.images,
            tools: None,
            completion_status,
        };
        if ui_msg.role == "assistant" {
            let msg_tools: Vec<_> = tools
                .iter()
                .filter(|t| t.message_id == Some(msg_id))
                .cloned()
                .collect();
            if !msg_tools.is_empty() {
                ui_msg.tools = Some(msg_tools);
            }
        }
        ui_messages.push(ui_msg);
    }
    Ok(ui_messages)
}

pub(crate) fn debug_log(_msg: &str) {
    // No-op to prevent creating/writing to debug_delete.txt
}

// ============== Web Search Pipeline Helper ==============

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct WebSource {
    pub index: usize,
    pub url: String,
    pub title: String,
    pub snippet: String,
}

/// Web search context result for injection into chat
struct WebSearchContext {
    text: String,
    sources: Vec<WebSource>,
    graph_text: String,
}

/// Run web search pipeline and return context for chat
pub(crate) async fn run_web_search_pipeline(
    app: &tauri::AppHandle,
    query: &str,
    _session_id: &str,
    deep_search: bool,
) -> Result<WebSearchContext, String> {
    let query = query.to_string();
    let app = app.clone();

    let result = tokio::spawn(async move {
        let _ = app.emit("web-search-step", "Searching web...");

        let searcher = crate::web_ai::WebSearcher::new();
        let max_results = if deep_search { 10 } else { 5 };

        let search_res = if deep_search {
            searcher.search_deep(&query, max_results, Some(&app)).await
        } else {
            searcher.search(&query, max_results).await
        };

        match search_res {
            Ok(results) => {
                let formatted_text = crate::web_ai::search_provider::format_search_results(&results, &query);
                let sources = results
                    .iter()
                    .enumerate()
                    .map(|(idx, r)| WebSource {
                        index: idx + 1,
                        title: r.title.clone(),
                        url: r.url.clone(),
                        snippet: r.snippet.clone().unwrap_or_default(),
                    })
                    .collect();

                Ok(WebSearchContext {
                    text: formatted_text,
                    sources,
                    graph_text: String::new(),
                })
            }
            Err(e) => Err(format!("Web Search Error: {}", e)),
        }
    })
    .await
    .map_err(|e| format!("Task join error: {}", e))?;

    result
}

pub(crate) struct ActiveTaskGuard {
    pub(crate) app_handle: AppHandle,
    pub(crate) task_id: String,
    pub(crate) session_id: String,
    pub(crate) query_session_id: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ActiveStreamSnapshot {
    pub session_id: String,
    pub query_session_id: String,
    pub response_text: String,
    pub thinking_text: String,
    pub in_thinking: bool,
    pub status: String,
    pub is_active: bool,
    pub updated_at: u64,
}

fn query_to_session_map() -> &'static std::sync::Mutex<std::collections::HashMap<String, String>> {
    static MAP: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String, String>>> = std::sync::OnceLock::new();
    MAP.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

fn active_streams_map() -> &'static std::sync::Mutex<std::collections::HashMap<String, ActiveStreamSnapshot>> {
    static MAP: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String, ActiveStreamSnapshot>>> = std::sync::OnceLock::new();
    MAP.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

pub fn register_query_session(query_session_id: &str, session_id: &str) {
    if !query_session_id.is_empty() && !session_id.is_empty() {
        if let Ok(mut map) = query_to_session_map().lock() {
            map.insert(query_session_id.to_string(), session_id.to_string());
        }
        if let Ok(mut streams) = active_streams_map().lock() {
            let now = chrono::Utc::now().timestamp_millis() as u64;
            streams.insert(
                session_id.to_string(),
                ActiveStreamSnapshot {
                    session_id: session_id.to_string(),
                    query_session_id: query_session_id.to_string(),
                    response_text: String::new(),
                    thinking_text: String::new(),
                    in_thinking: true,
                    status: "Thinking".to_string(),
                    is_active: true,
                    updated_at: now,
                },
            );
        }
    }
}

pub fn unregister_query_session(query_session_id: &str, session_id: &str) {
    if let Ok(mut map) = query_to_session_map().lock() {
        map.remove(query_session_id);
    }
    if let Ok(mut streams) = active_streams_map().lock() {
        streams.remove(session_id);
    }
}

pub fn lookup_session_by_query(query_session_id: &str) -> Option<String> {
    query_to_session_map().lock().ok().and_then(|m| m.get(query_session_id).cloned())
}

impl Drop for ActiveTaskGuard {
    fn drop(&mut self) {
        let app = self.app_handle.clone();
        let task_id = self.task_id.clone();
        let session_id = self.session_id.clone();
        let qid_clone = self.query_session_id.clone();
        tauri::async_runtime::spawn(async move {
            let state = app.state::<Mutex<AppState>>();
            let mut state_guard = state.lock().await;
            if let Some(ref current_task) = state_guard.runtime_state.active_task {
                if current_task.id == task_id {
                    state_guard.runtime_state.active_task = None;
                    println!(
                        "[CHAT] Drop guard: cleared active_task owned by {}",
                        task_id
                    );
                }
            }
            if let Some(ref current_char_task) = state_guard.runtime_state.character_active_task {
                if current_char_task.id == task_id {
                    state_guard.runtime_state.character_active_task = None;
                    println!(
                        "[CHAR_AI] Drop guard: cleared character_active_task owned by {}",
                        task_id
                    );
                }
            }
            state_guard.active_query_sessions.remove(&session_id);

            // Emit chat-done WITH the known session_id BEFORE unregistering
            emit_stream_event_with_session(&app, "chat-done", (), &qid_clone, Some(&session_id));

            if let Some(ref qid) = qid_clone {
                unregister_query_session(qid, &session_id);
            }
            if let Ok(mut streams) = active_streams_map().lock() {
                streams.remove(&session_id);
            }
        });
    }
}

pub fn emit_stream_event_with_session<S: serde::Serialize + std::clone::Clone>(
    app: &tauri::AppHandle,
    event: &str,
    payload: S,
    query_session_id: &Option<String>,
    explicit_session_id: Option<&str>,
) {
    let qid_opt = query_session_id.as_deref();
    let session_id = explicit_session_id
        .map(|s| s.to_string())
        .or_else(|| qid_opt.and_then(lookup_session_by_query));

    // Update in-memory stream buffer if this is streaming text or status
    if let Some(ref sid) = session_id {
        if event == "chat-done" {
            if let Ok(mut streams) = active_streams_map().lock() {
                streams.remove(sid);
            }
        } else if let Ok(serialized) = serde_json::to_value(&payload) {
            if let Ok(mut streams) = active_streams_map().lock() {
                if let Some(stream) = streams.get_mut(sid) {
                    if let Some(text) = serialized.get("Text").and_then(|t| t.as_str()) {
                        stream.response_text.push_str(text);
                        stream.in_thinking = false;
                    } else if let Some(status) = serialized.get("Status").and_then(|s| s.as_str()) {
                        stream.status = status.to_string();
                    }
                    stream.updated_at = chrono::Utc::now().timestamp_millis() as u64;
                }
            }
        }
    }

    if qid_opt.is_some() || session_id.is_some() {
        let wrapped = serde_json::json!({
            "session_id": session_id,
            "query_session_id": qid_opt,
            "payload": payload
        });
        let _ = app.emit(event, wrapped);
    } else {
        let _ = app.emit(event, payload);
    }
}

pub fn emit_stream_event<S: serde::Serialize + std::clone::Clone>(
    app: &tauri::AppHandle,
    event: &str,
    payload: S,
    query_session_id: &Option<String>,
) {
    emit_stream_event_with_session(app, event, payload, query_session_id, None);
}

#[cfg(target_os = "windows")]
fn run_ocr_on_base64(base64_data: &str) -> Result<String, Box<dyn std::error::Error>> {
    use base64::{engine::general_purpose, Engine as _};
    use windows::Globalization::Language;
    use windows::Graphics::Imaging::{
        BitmapAlphaMode, BitmapDecoder, BitmapInterpolationMode, BitmapPixelFormat,
        BitmapTransform, ColorManagementMode, ExifOrientationMode, SoftwareBitmap,
    };
    use windows::Media::Ocr::OcrEngine;
    use windows::Storage::Streams::{DataWriter, InMemoryRandomAccessStream};

    let clean_base64 = if let Some(pos) = base64_data.find(";base64,") {
        &base64_data[pos + 8..]
    } else {
        base64_data
    };
    let clean_base64_stripped: String = clean_base64
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();

    let bytes = general_purpose::STANDARD.decode(&clean_base64_stripped)?;

    let stream = InMemoryRandomAccessStream::new()?;
    let writer = DataWriter::CreateDataWriter(&stream)?;
    writer.WriteBytes(&bytes)?;
    writer.StoreAsync()?.get()?;
    writer.FlushAsync()?.get()?;
    stream.Seek(0)?;

    let decoder = BitmapDecoder::CreateAsync(&stream)?.get()?;
    let width = decoder.PixelWidth()?;
    let height = decoder.PixelHeight()?;

    // Dynamic resolution scaling to optimize OCR recognition quality.
    // If the image width is small, scale it up to ensure text size is sufficiently large for OcrEngine.
    // We target a minimum width of around 2000px, up to a maximum 3x scale factor to prevent lag.
    let scale_factor = if width < 1000 {
        3
    } else if width < 1600 {
        2
    } else {
        1
    };

    let bitmap = if scale_factor > 1 {
        let transform = BitmapTransform::new()?;
        transform.SetScaledWidth(width * scale_factor)?;
        transform.SetScaledHeight(height * scale_factor)?;
        transform.SetInterpolationMode(BitmapInterpolationMode::Fant)?;

        decoder
            .GetSoftwareBitmapTransformedAsync(
                BitmapPixelFormat::Bgra8,
                BitmapAlphaMode::Premultiplied,
                &transform,
                ExifOrientationMode::IgnoreExifOrientation,
                ColorManagementMode::DoNotColorManage,
            )?
            .get()?
    } else {
        let raw_bitmap = decoder.GetSoftwareBitmapAsync()?.get()?;
        if raw_bitmap.BitmapPixelFormat()? != BitmapPixelFormat::Bgra8
            || raw_bitmap.BitmapAlphaMode()? != BitmapAlphaMode::Premultiplied
        {
            SoftwareBitmap::ConvertWithAlpha(
                &raw_bitmap,
                BitmapPixelFormat::Bgra8,
                BitmapAlphaMode::Premultiplied,
            )?
        } else {
            raw_bitmap
        }
    };

    // Prioritize English (en-US) OCR Engine directly, fallback to user profile languages
    let lang = Language::CreateLanguage(&windows::core::HSTRING::from("en-US"))?;
    let engine = if OcrEngine::IsLanguageSupported(&lang)? {
        OcrEngine::TryCreateFromLanguage(&lang)?
    } else {
        OcrEngine::TryCreateFromUserProfileLanguages()?
    };

    let result = engine.RecognizeAsync(&bitmap)?.get()?;
    let text = result.Text()?.to_string();

    Ok(text)
}

#[cfg(not(target_os = "windows"))]
fn run_ocr_on_base64(_base64_data: &str) -> Result<String, Box<dyn std::error::Error>> {
    Ok(String::new())
}

struct ChatTurn {
    user: String,
    assistant: String,
    original_index: usize,
}

fn compress_history_rag(history: &[Message], query: &str) -> Vec<Message> {
    if history.is_empty() {
        return Vec::new();
    }

    // 1. Strip <cmd> blocks from assistant messages
    let mut clean_history = history.to_vec();
    for msg in &mut clean_history {
        if msg.role == "assistant" {
            msg.content = crate::tools_db::strip_commands(&msg.content);
        }
    }

    // 2. Group history into User/Assistant turns
    let mut turns = Vec::new();
    let mut current_turn: Option<ChatTurn> = None;
    let mut turn_counter = 0;

    for msg in clean_history {
        if msg.role == "user" {
            if let Some(turn) = current_turn.take() {
                turns.push(turn);
            }
            current_turn = Some(ChatTurn {
                user: msg.content.clone(),
                assistant: String::new(),
                original_index: turn_counter,
            });
            turn_counter += 1;
        } else if msg.role == "assistant" {
            if let Some(ref mut turn) = current_turn {
                if !turn.assistant.is_empty() {
                    turn.assistant.push_str("\n");
                }
                turn.assistant.push_str(&msg.content);
            } else {
                turns.push(ChatTurn {
                    user: String::new(),
                    assistant: msg.content.clone(),
                    original_index: turn_counter,
                });
                turn_counter += 1;
            }
        }
    }
    if let Some(turn) = current_turn {
        turns.push(turn);
    }

    if turns.is_empty() {
        return Vec::new();
    }

    // 3. Compute similarity scores
    let mut scored_turns = Vec::new();

    let embedder = if let Ok(guard) = crate::rag_engine::RAG_ENGINE.lock() {
        guard.as_ref().map(|engine| engine.embedder.clone())
    } else {
        None
    };

    if let Some(embedder) = embedder {
        if let Ok(query_emb) = embedder.embed_text(query) {
            let turn_texts: Vec<String> = turns
                .iter()
                .map(|t| format!("User: {}\nAssistant: {}", t.user, t.assistant))
                .collect();
            let turn_refs: Vec<&str> = turn_texts.iter().map(|s| s.as_str()).collect();

            if let Ok(embeddings) = embedder.embed_batch(turn_refs) {
                for (i, turn) in turns.into_iter().enumerate() {
                    if let Some(turn_emb) = embeddings.get(i) {
                        let score =
                            crate::memory::memory_retriever::MemoryRetriever::cosine_similarity(
                                &query_emb, turn_emb,
                            );
                        scored_turns.push((score, turn));
                    } else {
                        scored_turns.push((0.0, turn));
                    }
                }
            } else {
                for turn in turns {
                    scored_turns.push((0.0, turn));
                }
            }
        } else {
            for turn in turns {
                scored_turns.push((0.0, turn));
            }
        }
    } else {
        for turn in turns {
            scored_turns.push((0.0, turn));
        }
    }

    // 4. Sort: score descending (higher relevance first).
    // If scores are equal, sort by original_index descending (recency fallback).
    scored_turns.sort_by(|a, b| {
        if (a.0 - b.0).abs() > 1e-5 {
            b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal)
        } else {
            b.1.original_index.cmp(&a.1.original_index)
        }
    });

    // 5. Select within 1000 tokens limit.
    // Token count estimate: word_count * 1.3
    let mut selected_turns = Vec::new();
    let mut current_tokens = 0;
    let token_limit = 1000;

    for (_score, turn) in scored_turns {
        let turn_text = format!("User: {}\nAssistant: {}\n", turn.user, turn.assistant);
        let tokens = (turn_text.split_whitespace().count() as f64 * 1.3).ceil() as usize;
        if current_tokens + tokens <= token_limit {
            current_tokens += tokens;
            selected_turns.push(turn);
        } else {
            if selected_turns.is_empty() {
                break;
            }
        }
    }

    // 6. Sort selected turns back to chronological order (original_index ascending)
    selected_turns.sort_by_key(|t| t.original_index);

    // 7. Format final messages
    let mut result_messages = Vec::new();
    for turn in selected_turns {
        if !turn.user.is_empty() {
            result_messages.push(Message {
                role: "user".to_string(),
                content: turn.user,
                images: None,
            });
        }
        if !turn.assistant.is_empty() {
            result_messages.push(Message {
                role: "assistant".to_string(),
                content: turn.assistant,
                images: None,
            });
        }
    }

    result_messages
}

#[derive(serde::Serialize)]
pub struct ClientFileMetadata {
    name: String,
    size: u64,
    path: String,
}

pub(crate) fn repair_json_payload(s: &str) -> String {
    let mut s = s.trim().to_string();
    let mut in_string = false;
    let mut repaired = String::new();
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '"' {
            let mut bs_count = 0;
            for ch in repaired.chars().rev() {
                if ch == '\\' {
                    bs_count += 1;
                } else {
                    break;
                }
            }
            let is_quote_escaped = bs_count % 2 != 0;
            if !is_quote_escaped {
                in_string = !in_string;
            }
            repaired.push(c);
            i += 1;
        } else if c == '\\' && in_string {
            if i + 1 < chars.len() {
                let next_c = chars[i + 1];
                if next_c == '\\' {
                    repaired.push_str("\\\\");
                    i += 2;
                } else if next_c == '"' || next_c == '/' {
                    repaired.push('\\');
                    repaired.push(next_c);
                    i += 2;
                } else if next_c == 'n'
                    || next_c == 'r'
                    || next_c == 't'
                    || next_c == 'b'
                    || next_c == 'f'
                {
                    let is_drive_path = if i > 0 { chars[i - 1] == ':' } else { false };
                    if is_drive_path {
                        repaired.push_str("\\\\");
                        repaired.push(next_c);
                    } else {
                        repaired.push('\\');
                        repaired.push(next_c);
                    }
                    i += 2;
                } else if next_c == 'u' {
                    let mut is_unicode = true;
                    for offset in 2..6 {
                        if i + offset < chars.len() {
                            if !chars[i + offset].is_ascii_hexdigit() {
                                is_unicode = false;
                                break;
                            }
                        } else {
                            is_unicode = false;
                            break;
                        }
                    }
                    if is_unicode {
                        repaired.push('\\');
                        repaired.push('u');
                        i += 2;
                    } else {
                        repaired.push_str("\\\\");
                        repaired.push('u');
                        i += 2;
                    }
                } else {
                    repaired.push_str("\\\\");
                    repaired.push(next_c);
                    i += 2;
                }
            } else {
                repaired.push_str("\\\\");
                i += 1;
            }
        } else {
            repaired.push(c);
            i += 1;
        }
    }
    s = repaired;

    let mut brace_count = 0;
    let mut bracket_count = 0;
    let mut in_string = false;
    let mut escaped = false;
    for c in s.chars() {
        if c == '"' && !escaped {
            in_string = !in_string;
        } else if c == '\\' && in_string {
            escaped = !escaped;
        } else if !in_string {
            if c == '{' {
                brace_count += 1;
            } else if c == '}' {
                brace_count -= 1;
            } else if c == '[' {
                bracket_count += 1;
            } else if c == ']' {
                bracket_count -= 1;
            }
            escaped = false;
        } else {
            escaped = false;
        }
    }
    if in_string {
        s.push('"');
    }
    while brace_count > 0 {
        s.push('}');
        brace_count -= 1;
    }
    while bracket_count > 0 {
        s.push(']');
        bracket_count -= 1;
    }
    s
}

fn get_git_branch(workspace: &std::path::Path) -> Option<String> {
    let mut cmd = std::process::Command::new("git");
    cmd.args(["rev-parse", "--abbrev-ref", "HEAD"]);
    cmd.current_dir(workspace);
    if let Ok(output) = cmd.output() {
        if output.status.success() {
            let branch = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if !branch.is_empty() {
                return Some(branch);
            }
        }
    }
    None
}

async fn build_terminal_and_process_summary(state: &tauri::State<'_, Mutex<AppState>>) -> String {
    let supervisor = {
        let st = state.lock().await;
        st.process_supervisor.clone()
    };
    let lock = supervisor.processes.lock().await;
    if lock.is_empty() {
        return "No active terminal tabs or background processes running.".to_string();
    }
    let mut summary = String::new();
    summary.push_str("| Tab/Session UUID | PID | Command / Title | Status | Session Type |\n");
    summary.push_str("|---|---|---|---|---|\n");
    for (uuid, proc) in lock.iter() {
        summary.push_str(&format!(
            "| `{}` | {} | `{}` | `{:?}` | `{:?}` |\n",
            uuid,
            proc.pid
                .map(|p| p.to_string())
                .unwrap_or_else(|| "N/A".to_string()),
            proc.cmd_str,
            proc.status,
            proc.session_type
        ));
    }
    summary
}

async fn update_and_summarize_results(
    results: &[crate::actions::ActionResult],
    _world_model: &Arc<tokio::sync::Mutex<crate::world_model::WorldModel>>,
) -> String {
    if results.is_empty() {
        return "No action result was returned.".to_string();
    }

    results
        .iter()
        .map(|result| {
            let label = user_facing_action_label(result);
            if result.success {
                // Many side-effecting actions (launching an app, changing a setting,
                // sending input) succeed without returning structured data. That is a
                // valid completion, not an execution failure or a reason to retry.
                let is_empty = match &result.data {
                    Some(serde_json::Value::Array(a)) => a.is_empty(),
                    Some(serde_json::Value::Object(o)) => o.is_empty(),
                    Some(serde_json::Value::Null) => true,
                    Some(serde_json::Value::String(s)) => s.trim().is_empty(),
                    None => true,
                    _ => false,
                };

                if is_empty {
                    let message = result.message.trim();
                    if message.is_empty() {
                        format!("{}: completed successfully without structured output.", label)
                    } else {
                        format!("{}: completed successfully. {}", label, message)
                    }
                } else {
                    let summary_body = summarize_result_data_for_model(result.data.as_ref());
                    if summary_body.trim().is_empty() {
                        format!("{}: {}", label, result.message)
                    } else {
                        format!("{}: {}", label, summary_body)
                    }
                }
            } else {
                let error = result
                    .error
                    .as_deref()
                    .or_else(|| {
                        if result.message.trim().is_empty() {
                            None
                        } else {
                            Some(result.message.as_str())
                        }
                    })
                    .unwrap_or("The action did not complete.");
                format!("{}: execution failed. BLOCKER: {}", label, sanitize_user_error(error))
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// A permission decision is terminal for the current action. It must not be
/// mistaken for a technical error and fed to the model as a request to find a
/// different command or another way around the user's decision.
pub(crate) fn action_result_is_authorization_terminal(
    result: &crate::actions::ActionResult,
) -> bool {
    if result.success {
        return false;
    }

    let details = format!(
        "{}\n{}\n{}\n{}",
        result.message,
        result.error.as_deref().unwrap_or_default(),
        result.classification.as_deref().unwrap_or_default(),
        result.error_type.as_deref().unwrap_or_default(),
    )
    .to_ascii_lowercase();

    result.needs_confirmation
        || details.contains("permission denied")
        || details.contains("permission timeout")
        || details.contains("authorization timed out")
        || details.contains("explicitly rejected by user")
        || details.contains("awaiting confirmation")
}

pub(crate) fn action_results_need_recovery(results: &[crate::actions::ActionResult]) -> bool {
    results
        .iter()
        .any(|result| !result.success && !action_result_is_authorization_terminal(result))
}

#[cfg(test)]
mod action_result_recovery_tests {
    use super::*;

    #[test]
    fn successful_action_without_data_does_not_trigger_recovery() {
        let completed = crate::actions::ActionResult::success(
            "launch-1".to_string(),
            "Opened the requested application".to_string(),
            None,
        );

        assert!(!action_results_need_recovery(&[completed]));
    }

    #[test]
    fn authorization_rejection_does_not_trigger_recovery() {
        let rejected = crate::actions::ActionResult::error(
            "action-1".to_string(),
            "Action explicitly rejected by user".to_string(),
            Some("Permission Denied".to_string()),
        );

        assert!(action_result_is_authorization_terminal(&rejected));
        assert!(!action_results_need_recovery(&[rejected]));
    }

    #[test]
    fn technical_failure_still_triggers_recovery() {
        let failed = crate::actions::ActionResult::error(
            "action-1".to_string(),
            "Process could not be started".to_string(),
            Some("Executable not found".to_string()),
        );

        assert!(!action_result_is_authorization_terminal(&failed));
        assert!(action_results_need_recovery(&[failed]));
    }
}

fn format_terminal_buffer_for_llm(value: &str) -> String {
    const MAX_LINES: usize = 40;
    let lines: Vec<&str> = value.lines().collect();
    if lines.len() <= MAX_LINES {
        value.to_string()
    } else {
        let start = lines.len() - MAX_LINES;
        let truncated = lines[start..].join("\n");
        format!("...[truncated {} older lines]...\n{}", start, truncated)
    }
}

async fn build_terminal_target_context(
    targets: &[TerminalTargetRef],
    world_model: &Arc<tokio::sync::Mutex<crate::world_model::WorldModel>>,
    supervisor: &Arc<crate::process_supervisor::ProcessSupervisor>,
    app: &tauri::AppHandle,
) -> String {
    if targets.is_empty() {
        return String::new();
    }

    // 1. Perform fresh, live buffer reads for any targeted visible terminals BEFORE locking the world model context
    for target in targets {
        if target.kind == "visible_terminal" {
            if let Ok(pid) = target.id.parse::<u32>() {
                let read_id = format!("live-mentions-{}", uuid::Uuid::new_v4());
                let _ = crate::executor::execute_read_terminal_buffer(
                    &read_id,
                    pid,
                    None,
                    None,
                    Some(app),
                )
                .await;
            }
        }
    }

    // 2. Lock the world model context and extract cached/updated information safely (no deadlock!)
    let managed = supervisor.snapshot().await;
    let wm = world_model.lock().await;
    let mut lines = Vec::new();

    for target in targets {
        match target.kind.as_str() {
            "visible_terminal" => {
                if let Ok(pid) = target.id.parse::<u32>() {
                    if let Some(session) = wm.enrolled_sessions.get(&pid) {
                        lines.push(format!(
                            "- visible pid={} label={:?} shell={:?} cwd={:?} title={:?}\n[LIVE CONSOLE BUFFER START]\n{}\n[LIVE CONSOLE BUFFER END]",
                            pid,
                            target.label,
                            session.shell_type,
                            session.cwd,
                            session.window_title,
                            format_terminal_buffer_for_llm(&session.last_buffer_tail)
                        ));
                    } else {
                        lines.push(format!(
                            "- visible pid={} label={:?} metadata unavailable",
                            pid, target.label
                        ));
                    }
                }
            }
            "headless_terminal" => {
                if let Some(process) = managed.iter().find(|process| process.uuid == target.id) {
                    lines.push(format!(
                        "- headless uuid={} label={:?} command={:?} cwd={:?} status={:?}\n[HEADLESS OUTPUT START]\n{}\n[HEADLESS OUTPUT END]",
                        process.uuid,
                        target.label,
                        process.cmd_str,
                        process.cwd,
                        process.status,
                        format_terminal_buffer_for_llm(&process.output_tail)
                    ));
                } else {
                    lines.push(format!(
                        "- headless uuid={} label={:?} process not currently found",
                        target.id, target.label
                    ));
                }
            }
            _ => {}
        }
    }

    if lines.is_empty() {
        String::new()
    } else {
        format!(
            "\n\n[USER-TARGETED TERMINALS]\nThe user explicitly referenced these terminals. Prefer them for context and execution unless the request clearly says otherwise.\n{}\n",
            lines.join("\n")
        )
    }
}

async fn build_terminal_task_ranking_context(
    user_message: &str,
    world_model: &Arc<tokio::sync::Mutex<crate::world_model::WorldModel>>,
    supervisor: &Arc<crate::process_supervisor::ProcessSupervisor>,
) -> String {
    let tokens = terminal_relevance_tokens(user_message);
    let managed = supervisor.snapshot().await;
    let wm = world_model.lock().await;

    let mut candidates: Vec<(i32, String)> = Vec::new();

    for session in wm.enrolled_sessions.values() {
        if !session.active {
            continue;
        }
        let mut score = 0;
        let evidence = format!(
            "{} {} {} {} {} {}",
            session.human_name,
            session.shell_type,
            session.cwd,
            session.window_title,
            session.command_line,
            session.last_buffer_tail
        )
        .to_lowercase();

        score += token_match_score(&tokens, &evidence);
        if session.last_used.is_some() {
            score += 12;
        }
        score += (session.working_score.min(60) / 4) as i32;
        if session.origin == "assistant_created" || session.origin == "used_by_assistant" {
            score += 8;
        }
        if session
            .window_title
            .to_lowercase()
            .contains("visual studio code")
            || session.window_title.to_lowercase().contains("vscode")
            || session.origin == "app_started"
        {
            score += token_match_score(&tokens, "code vscode project workspace ide");
        }

        candidates.push((
            score,
            format!(
                "- visible pid={} score={} name={:?} shell={:?} cwd={:?} title={:?} last_tail={:?}",
                session.pid,
                score,
                session.human_name,
                session.shell_type,
                session.cwd,
                session.window_title,
                compact_model_excerpt(&session.last_buffer_tail)
            ),
        ));
    }

    for process in managed {
        let mut score = 0;
        let evidence = format!(
            "{} {} {:?} {}",
            process.title, process.cmd_str, process.cwd, process.output_tail
        )
        .to_lowercase();
        score += token_match_score(&tokens, &evidence);
        match process.status {
            crate::process_supervisor::ManagedProcessStatus::Running => score += 20,
            crate::process_supervisor::ManagedProcessStatus::Starting => score += 12,
            crate::process_supervisor::ManagedProcessStatus::Paused => score += 4,
            crate::process_supervisor::ManagedProcessStatus::Exited => score -= 20,
        }

        candidates.push((
            score,
            format!(
                "- headless uuid={} score={} title={:?} command={:?} cwd={:?} status={:?} tail={:?}",
                process.uuid,
                score,
                process.title,
                process.cmd_str,
                process.cwd,
                process.status,
                compact_model_excerpt(&process.output_tail)
            ),
        ));
    }

    candidates.sort_by(|a, b| b.0.cmp(&a.0));
    let useful = candidates
        .into_iter()
        .filter(|(score, _)| *score > 0)
        .take(5)
        .map(|(_, line)| line)
        .collect::<Vec<_>>();

    if useful.is_empty() {
        "\n\n[TERMINAL TASK RANKING]\nNo strong terminal match is currently known. If terminal execution is needed, inspect inventory first; for non-interactive work prefer a new headless process.\n".to_string()
    } else {
        format!(
            "\n\n[TERMINAL TASK RANKING]\nMost relevant known terminals for the user's current task. Prefer the highest ranked compatible target; do not duplicate commands across lower-ranked terminals.\n{}\n",
            useful.join("\n")
        )
    }
}

fn terminal_relevance_tokens(input: &str) -> Vec<String> {
    let lower = input.to_lowercase();
    lower
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '-' && c != '.')
        .filter(|token| token.len() >= 3)
        .filter(|token| {
            !matches!(
                *token,
                "the"
                    | "and"
                    | "for"
                    | "you"
                    | "that"
                    | "this"
                    | "with"
                    | "from"
                    | "into"
                    | "need"
                    | "want"
                    | "please"
                    | "terminal"
                    | "terminals"
                    | "run"
                    | "use"
            )
        })
        .map(|token| token.to_string())
        .collect()
}

fn token_match_score(tokens: &[String], evidence: &str) -> i32 {
    tokens
        .iter()
        .map(|token| if evidence.contains(token) { 10 } else { 0 })
        .sum()
}

fn summarize_result_data_for_model(data: Option<&serde_json::Value>) -> String {
    let Some(data) = data else {
        return String::new();
    };

    // WebSearch returns its useful evidence in structured data (sources array).
    if let Some(source_values) = data.get("sources").and_then(|value| value.as_array()) {
        let mut source_entries = Vec::new();
        for (idx, item) in source_values.iter().enumerate() {
            let url = item.get("url").and_then(|v| v.as_str()).unwrap_or("");
            let title = item.get("title").and_then(|v| v.as_str()).unwrap_or("Untitled");
            let snippet = item.get("snippet").and_then(|v| v.as_str()).unwrap_or("");
            if !snippet.is_empty() {
                source_entries.push(format!("[{}] {}\n  URL: {}\n  Content: {}", idx + 1, title, url, snippet));
            } else {
                source_entries.push(format!("[{}] {}\n  URL: {}", idx + 1, title, url));
            }
        }
        if !source_entries.is_empty() {
            return format!(
                "[VERIFIED WEB EVIDENCE — USE THESE TO ANSWER THE USER DIRECTLY]\n\n{}\n\nSynthesize your complete response based on the evidence above. Cite inline as [1], [2].",
                source_entries.join("\n\n")
            );
        }
    }

    if let Some(context) = data.get("context") {
        let context_text = context
            .get("context_text")
            .and_then(|value| value.as_str())
            .unwrap_or_default();
        let source_values = data
            .get("sources")
            .and_then(|value| value.as_array())
            .or_else(|| context.get("sources").and_then(|value| value.as_array()));
        let sources = source_values
            .map(|items| {
                items
                    .iter()
                    .filter_map(|item| {
                        let url = item.get("url").and_then(|value| value.as_str())?;
                        let title = item
                            .get("title")
                            .and_then(|value| value.as_str())
                            .unwrap_or("Untitled");
                        Some(format!("- {} | {}", title, url))
                    })
                    .collect::<Vec<_>>()
                    .join("\n")
            })
            .unwrap_or_default();
        let evidence = if context_text.chars().count() > 6_000 {
            let prefix = context_text.chars().take(6_000).collect::<String>();
            format!("{}...[truncated]", prefix)
        } else {
            context_text.to_string()
        };

        return format!(
            "[VERIFIED WEB SEARCH RESULTS — USE THESE NOW]\n{}\n\n[VERIFIED SOURCE URLS]\n{}\n\nDo not search again unless these results are empty or irrelevant.",
            evidence, sources
        );
    }

    if data.get("type").and_then(|v| v.as_str()) == Some("terminal_write_verification") {
        let pid = data.get("pid").and_then(|v| v.as_u64()).unwrap_or_default();
        let typed_text = data
            .get("typed_text")
            .and_then(|v| v.as_str())
            .unwrap_or_default();
        let readback_success = data
            .get("readback_success")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let observed = data
            .get("readback")
            .and_then(|v| v.get("buffer"))
            .and_then(|v| v.as_str())
            .map(compact_model_excerpt)
            .unwrap_or_else(|| "No terminal buffer text was captured.".to_string());
        let observed_state = data
            .get("readback")
            .and_then(|v| v.get("buffer"))
            .and_then(|v| v.as_str())
            .map(classify_terminal_observation)
            .unwrap_or("unknown");

        return format!(
            "Terminal verification report: PID {}, typed {:?}, readback_success={}, observed_state={}, observed_buffer={:?}.",
            pid, typed_text, readback_success, observed_state, observed
        );
    }

    if data.get("type").and_then(|v| v.as_str()) == Some("headless_process_verification") {
        let uuid = data
            .get("uuid")
            .and_then(|v| v.as_str())
            .unwrap_or_default();
        let command = data
            .get("cmd_str")
            .and_then(|v| v.as_str())
            .unwrap_or_default();
        let observed_state = data
            .get("observation_after_5s")
            .and_then(|v| v.as_str())
            .unwrap_or("unknown");
        let observed = data
            .get("process")
            .and_then(|v| v.get("output_tail"))
            .and_then(|v| v.as_str())
            .map(compact_model_excerpt)
            .unwrap_or_else(|| "No output captured yet.".to_string());

        return format!(
            "Headless process verification report: uuid={}, command={:?}, observed_state_after_5s={}, output_tail={:?}.",
            uuid, command, observed_state, observed
        );
    }

    if let Some(buffer) = data.get("buffer").and_then(|v| v.as_str()) {
        return format!(
            "Observed terminal buffer state={}, content={:?}.",
            classify_terminal_observation(buffer),
            compact_model_excerpt(buffer)
        );
    }

    String::new()
}

fn classify_terminal_observation(buffer: &str) -> &'static str {
    let lower = buffer.to_lowercase();
    if (lower.contains('%') && (lower.contains(" eta ") || lower.contains("eta ")))
        || lower.contains("downloading")
        || lower.contains("installing")
        || lower.contains("compiling")
        || lower.contains("building")
        || lower.contains("resolving")
        || lower.contains("processing")
    {
        "running"
    } else if lower.contains("download complete")
        || lower.contains("100%")
        || lower.contains("finished")
    {
        "completed"
    } else if lower.contains("error:") || lower.contains("fatal:") || lower.contains("traceback") {
        "failed"
    } else {
        "unknown"
    }
}

fn compact_model_excerpt(value: &str) -> String {
    const MAX_CHARS: usize = 600;
    let compact = value.split_whitespace().collect::<Vec<_>>().join(" ");
    if compact.chars().count() <= MAX_CHARS {
        compact
    } else {
        let prefix: String = compact.chars().take(MAX_CHARS).collect();
        format!("{}...[truncated]", prefix)
    }
}

pub(crate) fn get_recovery_advice(results: &[crate::actions::ActionResult]) -> String {
    let mut advice = Vec::new();

    for result in results {
        if result.success {
            // Check for "Empty Success" (The most common cause of AI looping)
            let is_empty = match &result.data {
                Some(serde_json::Value::Array(a)) => a.is_empty(),
                Some(serde_json::Value::Object(o)) => o.is_empty(),
                Some(serde_json::Value::Null) => true,
                Some(serde_json::Value::String(s)) => s.trim().is_empty(),
                None => true,
                _ => false,
            };

            if is_empty {
                if let Some(cmd) = &result.command {
                    if cmd.contains("Thermal") || cmd.contains("Temperature") {
                        advice.push("- HARDWARE SENSOR EMPTY: WMI/CIM returned success but no data. This is common on modern Windows. Architectural Pivot: Try Performance Counters (Win32_PerfRawData_Counters_ThermalZoneInformation) or the Registry (HKLM:\\HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0).");
                    }
                    if cmd.contains("Win32_Process") || cmd.contains("Get-Process") {
                        advice.push("- PROCESS LIST EMPTY: The current security context may be blocking process enumeration. Architectural Pivot: Try using 'tasklist' via ExecuteBash or search for specific PID info in the registry.");
                    }
                }
            }
        } else {
            // Check for Permission/Access Denied
            if let Some(err) = &result.error {
                if err.contains("AccessDenied")
                    || err.contains("PermissionDenied")
                    || err.contains("Unauthorized")
                {
                    advice.push("- ACCESS DENIED: The current user level is insufficient for this specific API. Architectural Pivot: Try a Priority 1 (Non-Admin) method like Performance Counters or Registry. ONLY use 'run_as_admin' as a final escalation step.");
                }
            }
        }
    }

    advice.join("\n")
}

fn user_facing_action_label(result: &crate::actions::ActionResult) -> String {
    let data = result.data.as_ref();
    let candidates = [
        data.and_then(|v| v.get("display_name"))
            .and_then(|v| v.as_str()),
        data.and_then(|v| v.get("title")).and_then(|v| v.as_str()),
        data.and_then(|v| v.get("name")).and_then(|v| v.as_str()),
        data.and_then(|v| v.get("url")).and_then(|v| v.as_str()),
        data.and_then(|v| v.get("path")).and_then(|v| v.as_str()),
        if is_internal_result_id(&result.id) {
            None
        } else {
            Some(result.id.as_str())
        },
    ];

    for candidate in candidates.into_iter().flatten() {
        if !candidate.trim().is_empty() {
            return humanize_action_label(candidate);
        }
    }

    "Requested action".to_string()
}

fn is_internal_result_id(value: &str) -> bool {
    let trimmed = value.trim();
    trimmed.is_empty()
        || trimmed == "unified_dispatch"
        || trimmed == "dispatch_error"
        || uuid::Uuid::parse_str(trimmed).is_ok()
}

fn humanize_action_label(value: &str) -> String {
    let trimmed = value.trim();

    if let Ok(parsed) = url::Url::parse(trimmed) {
        if let Some(host) = parsed.host_str() {
            return title_case_label(
                host.trim_start_matches("www.")
                    .split('.')
                    .next()
                    .unwrap_or(host),
            );
        }
    }

    let file_or_url_tail = trimmed
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(trimmed)
        .trim_end_matches(".exe");

    let normalized = file_or_url_tail
        .trim_start_matches("system.")
        .replace(['_', '-'], " ");

    title_case_label(&normalized)
}

fn title_case_label(value: &str) -> String {
    let words: Vec<String> = value
        .split_whitespace()
        .filter(|w| !w.is_empty())
        .map(|word| {
            let mut chars = word.chars();
            match chars.next() {
                Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
                None => String::new(),
            }
        })
        .collect();

    if words.is_empty() {
        "Requested action".to_string()
    } else {
        words.join(" ")
    }
}

pub fn action_friendly_name(action: &crate::actions::Action) -> String {
    match action {
        crate::actions::Action::SpawnWorkers { .. } => {
            "Delegating tasks to Swarm Agents".to_string()
        }
        crate::actions::Action::LocalRagSearch { .. } => "Local Workspace Search".to_string(),
        crate::actions::Action::CurrentSessionSearch { .. } => "Current Session Search".to_string(),
        crate::actions::Action::SessionContentSearch { .. } => "Past Sessions Search".to_string(),
        crate::actions::Action::IndexWorkspace { .. } => "Indexing Local Workspace".to_string(),
        crate::actions::Action::SystemInfo { targets } => {
            if let Some(first) = targets.first() {
                format!("System Info: {:?}", first)
            } else {
                "System Info".to_string()
            }
        }
        crate::actions::Action::SystemRepair { repair } => format!("System Repair: {:?}", repair),
        crate::actions::Action::FileSystemOp { op, path, .. } => {
            if path.trim().is_empty() {
                format!("File System: {:?}", op)
            } else {
                format!("File System: {:?} ({})", op, path)
            }
        }
        crate::actions::Action::AutoOrganizeDirectory { path, categories } => {
            format!("Auto Organize Directory: {} into {:?}", path, categories)
        }
        crate::actions::Action::ProcessOp { op, name, pid, .. } => {
            if let Some(n) = name {
                format!("Process: {:?} ({})", op, n)
            } else if let Some(p) = pid {
                format!("Process: {:?} (PID {})", op, p)
            } else {
                format!("Process: {:?}", op)
            }
        }
        crate::actions::Action::HardwareControl { target, .. } => {
            format!("Hardware Control: {:?}", target)
        }
        crate::actions::Action::BrowserControl { cmd, .. } => format!("Browser: {}", cmd),
        crate::actions::Action::LlmQuery { .. } => "LLM Query".to_string(),
        crate::actions::Action::Chat { .. } => "Chat".to_string(),
        crate::actions::Action::StreamResponse { .. } => "Stream Response".to_string(),
        crate::actions::Action::Speak { .. } => "Speak".to_string(),
        crate::actions::Action::GenerateImage { .. } => "Generate Image".to_string(),
        crate::actions::Action::TakeScreenshot => "Take Screenshot".to_string(),
        crate::actions::Action::ToggleScreenRecording => "Toggle Screen Recording".to_string(),
        crate::actions::Action::WaitMilliseconds { ms } => format!("Wait {}ms", ms),
        crate::actions::Action::TimeoutExecution { .. } => "Timeout Execution".to_string(),
        crate::actions::Action::RetryCommand { .. } => "Retry Command".to_string(),
        crate::actions::Action::LoopExecution { .. } => "Loop Execution".to_string(),
        crate::actions::Action::WaitUntilProcessExists { process_name, .. } => {
            format!("Wait for Process: {}", process_name)
        }
        crate::actions::Action::WaitUntilWindowExists { window_title, .. } => {
            format!("Wait for Window: {}", window_title)
        }
        crate::actions::Action::WaitUntilFileExists { file_path, .. } => {
            format!("Wait for File: {}", file_path)
        }
        crate::actions::Action::SpawnWorkerTask(wt) => format!("Worker Task: {}", wt.task_id),
        crate::actions::Action::WebSearch {
            query,
            deep_search,
            research_mode,
        } => {
            if *research_mode {
                format!("Deep Research Engine: {}", query)
            } else if *deep_search {
                format!("Deep Web Search: {}", query)
            } else {
                format!("Web Search: {}", query)
            }
        }
        crate::actions::Action::ExecutePowerShell { command, .. } => {
            let first_line = command.lines().next().unwrap_or("PowerShell Script").trim();
            let mut prefix = first_line.to_string();
            if prefix.len() > 50 {
                prefix.truncate(47);
                prefix.push_str("...");
            }
            prefix
        }
        crate::actions::Action::ExecuteBash { .. } => "Bash Script".to_string(),
        crate::actions::Action::ExecuteRustBinary { path, .. } => {
            format!("Execute Rust Binary: {}", path)
        }
        crate::actions::Action::RunWorkflow { path } => format!("Run Workflow: {}", path),
        crate::actions::Action::RunScript { path, lang } => {
            format!("Run Script: {} ({})", path, lang)
        }
        crate::actions::Action::RunAsAdmin { command, .. } => format!("Run as Admin: {}", command),
        crate::actions::Action::ModifyAndRun { path, .. } => format!("Modify and Run: {}", path),
        crate::actions::Action::TaskStateUpdate { current_objective, .. } => {
            if let Some(ref obj) = current_objective {
                format!("Plan: {}", obj)
            } else {
                "Updating Task Plan".to_string()
            }
        }
        crate::actions::Action::DiscoverTools { .. } => "Discover Tools".to_string(),
        crate::actions::Action::GetToolSchema { tool_name } => {
            format!("Get Tool Schema: {}", tool_name)
        }
        crate::actions::Action::LoadSkillDocument { name } => format!("Load Skill: {}", name),
        crate::actions::Action::LoadAppTools { provider, app } => {
            format!("Load App Tools: {}/{}", provider, app)
        },
        crate::actions::Action::SkillOp { op, name, .. } => format!("Skill Op: {} {:?}", op, name),
        crate::actions::Action::ConnectorOp {
            connector_id, op, ..
        } => format!("Connector: {} ({})", connector_id, op),
        crate::actions::Action::ConnectConnector { connector_id } => {
            format!("Connect: {}", connector_id)
        }
        crate::actions::Action::GetMorningBrief => "Get Morning Brief".to_string(),
        crate::actions::Action::ListTerminals => "List Terminals".to_string(),
        crate::actions::Action::EnrollTerminal { pid } => format!("Enroll Terminal (PID {})", pid),
        crate::actions::Action::CreateTerminalTab { .. } => "Create Terminal Tab".to_string(),
        crate::actions::Action::TypeIntoTerminal { text, .. } => text.clone(),
        crate::actions::Action::TriageTerminals => "Triage Terminals".to_string(),
        crate::actions::Action::ReadTerminalBuffer { .. } => "Read Terminal Buffer".to_string(),
        crate::actions::Action::CloseTerminal { .. } => "Close Terminal".to_string(),
        crate::actions::Action::SpawnManagedProcess { cmd_str, .. } => cmd_str.clone(),
        crate::actions::Action::WriteManagedProcessStdin { uuid, text, .. } => {
            format!("Write Process Stdin (UUID {}): {}", uuid, text)
        }
        crate::actions::Action::PauseManagedProcess { uuid } => format!("Pause Process: {}", uuid),
        crate::actions::Action::ResumeManagedProcess { uuid } => {
            format!("Resume Process: {}", uuid)
        }
        crate::actions::Action::KillManagedProcess { uuid } => format!("Kill Process: {}", uuid),
        crate::actions::Action::ListManagedProcesses => "List Managed Processes".to_string(),
        crate::actions::Action::ValidateCommand { .. } => "Validate Command".to_string(),
        crate::actions::Action::WorkspaceOp { op, .. } => {
            if op == "workspace.snapshot" {
                "Take Workspace Snapshot".to_string()
            } else {
                "Rollback Workspace Snapshot".to_string()
            }
        }
        crate::actions::Action::ListConnectors => "List Connectors".to_string(),
        crate::actions::Action::ListSkills => "List Skills".to_string(),
        crate::actions::Action::ToolHistorySearch { query, .. } => {
            format!("Search Tool Execution Logs for '{}'", query)
        }
        crate::actions::Action::SaveUserMemory { content } => {
            format!("Save User Memory: {}", content)
        }
        crate::actions::Action::UpdateUserMemory { id, content } => {
            format!("Update User Memory (ID {}): {}", id, content)
        }
        crate::actions::Action::DeleteUserMemory { id } => {
            format!("Delete User Memory (ID {})", id)
        }
        crate::actions::Action::FileSystemCustomOp { op, path, .. } => {
            format!("File Custom Op ({}) on {}", op, path)
        }
        crate::actions::Action::WriteMultipleFiles { files, .. } => {
            format!("Write {} files", files.len())
        }
        crate::actions::Action::ReplaceMultipleFiles { files, .. } => {
            format!("Replace Content in {} file(s)", files.len())
        }
        crate::actions::Action::ProcessCustomOp { op, .. } => format!("Process Custom Op ({})", op),
        crate::actions::Action::TerminalOp { op, command, .. } => {
            if let Some(cmd) = command {
                if !cmd.trim().is_empty() {
                    return format!("Terminal: {}", cmd);
                }
            }
            format!("Terminal: {}", op)
        }
        crate::actions::Action::McpOp { tool, server, .. } => {
            format!("MCP Tool ({:?}): {}", server, tool)
        }
        crate::actions::Action::SearchMcpTools { query } => {
            format!("Search MCP Tools ({})", query)
        }
        crate::actions::Action::MemoryOp { op, key, .. } => {
            if let Some(k) = key {
                format!("Memory Store: {} ({})", op, k)
            } else {
                format!("Memory Store: {}", op)
            }
        }
        crate::actions::Action::ScheduleTask { op, title, time, .. } => {
            if let Some(t) = title {
                format!("Schedule Task: {} '{}' ({:?})", op, t, time)
            } else {
                format!("Schedule Task: {}", op)
            }
        }
        crate::actions::Action::DiscordGetMe => "Discord: Get User Profile".to_string(),
        crate::actions::Action::DiscordListGuilds => "Discord: List Servers".to_string(),
        crate::actions::Action::DiscordListChannels { guild_id } => {
            format!("Discord: List Channels in Server {}", guild_id)
        }
        crate::actions::Action::DiscordReadMessages { channel_id, .. } => {
            format!("Discord: Read Messages in Channel {}", channel_id)
        }
        crate::actions::Action::DiscordSendMessage { channel_id, .. } => {
            format!("Discord: Send Message to Channel {}", channel_id)
        }
        crate::actions::Action::DiscordDeleteMessage { channel_id, message_id } => {
            format!("Discord: Delete Message {} in Channel {}", message_id, channel_id)
        }
        crate::actions::Action::DiscordAddReaction { channel_id, message_id, emoji } => {
            format!("Discord: Add Reaction {} to Message {} in Channel {}", emoji, message_id, channel_id)
        }
        crate::actions::Action::DiscordGetUserConnections => "Discord: Get Linked Accounts".to_string(),
        crate::actions::Action::DiscordGetUserProfile { user_id } => {
            format!("Discord: Get Profile for User {}", user_id)
        }
        crate::actions::Action::DiscordGetChannelInfo { channel_id } => {
            format!("Discord: Get Channel Info for {}", channel_id)
        }
        crate::actions::Action::DiscordCreateDm { recipient_id } => {
            format!("Discord: Create Direct Message with User {}", recipient_id)
        }
        crate::actions::Action::SlackSendMessage { channel_id, .. } => {
            format!("Slack: Send Message to Channel {}", channel_id)
        }
        crate::actions::Action::SlackReadMessages { channel_id, .. } => {
            format!("Slack: Read Messages in Channel {}", channel_id)
        }
        crate::actions::Action::SlackListChannels { .. } => "Slack: List Channels".to_string(),
        crate::actions::Action::SlackUploadFile { channels, file_path, .. } => {
            format!("Slack: Upload File '{}' to {}", file_path, channels)
        }
    }
}


fn sanitize_user_error(error: &str) -> String {
    let mut cleaned = error.to_string();
    for marker in [
        "method:",
        "path:",
        "status:",
        "exit code",
        "shell",
        "telemetry",
        "verification",
    ] {
        cleaned = cleaned.replace(marker, "");
    }
    cleaned.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub(crate) async fn speak_text_with_global_tts_settings(
    _app: &tauri::AppHandle,
    state: tauri::State<'_, Mutex<AppState>>,
    text: String,
    engine: Option<String>,
    phonemes: Option<Vec<i64>>,
    sequence_id: Option<u64>,
) -> Result<(), String> {
    let orch = {
        let state = state.lock().await;
        state.voice.clone()
    };

    tokio::task::spawn_blocking(move || {
        if let Some(seq) = sequence_id {
            crate::audio::SEQUENCE_ID.with(|id| id.set(Some(seq)));
        }
        
        let result = orch.speak_unified(&text, engine, phonemes)
            .map_err(|e| e.to_string());
            
        if let Some(seq) = sequence_id {
            // Unblock the next pipelined sequence, regardless of success, failure, or cancellation
            crate::audio::NEXT_PLAY_SEQ.store(seq + 1, std::sync::atomic::Ordering::SeqCst);
            crate::audio::SEQUENCE_ID.with(|id| id.set(None));
        }
        
        result
    })
    .await
    .map_err(|e| format!("Blocking task join error: {}", e))?
}

pub(crate) async fn speak_text_with_global_tts_settings_from_app(
    app: &tauri::AppHandle,
    text: String,
    engine: Option<String>,
) -> Result<(), String> {
    let state = app.state::<Mutex<AppState>>();
    speak_text_with_global_tts_settings(app, state, text, engine, None, None).await
}

/// Custom error types for the download flow
#[derive(Debug)]
pub(crate) enum DownloadError {
    HtmlReturned,
    TooSmall(u64),
    InvalidExecutable,
    Network(String),
    Io(String),
}

impl std::fmt::Display for DownloadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DownloadError::HtmlReturned => write!(f, "Download rejected: Received HTML instead of a binary file. This usually means the URL points to a landing page or mirror selector."),
            DownloadError::TooSmall(size) => write!(f, "Download rejected: Content too small ({} bytes) to be a valid installer.", size),
            DownloadError::InvalidExecutable => write!(f, "Invalid Windows executable: Missing MZ header. This is not a valid binary."),
            DownloadError::Network(err) => write!(f, "Network error: {}", err),
            DownloadError::Io(err) => write!(f, "IO error: {}", err),
        }
    }
}

/// Resolves alternative mirror URLs for known mirror-reliant projects
pub(crate) fn resolve_mirrors(url: &str) -> Option<Vec<String>> {
    if url.contains("videolan.org") {
        // Whitelisted VLC mirrors
        Some(vec![
            url.replace(
                "https://get.videolan.org/",
                "https://ftp.osuosl.org/pub/videolan/",
            ),
            url.replace(
                "https://get.videolan.org/",
                "https://mirror.csclub.uwaterloo.ca/videolan/",
            ),
        ])
    } else {
        None
    }
}

/// Helper to perform a single download attempt with all guardrails
pub(crate) async fn download_once(
    app: &AppHandle,
    url: &str,
    filename: &str,
    target_path: &std::path::Path,
) -> Result<u64, DownloadError> {
    use futures::StreamExt;
    use tokio::fs::File;
    use tokio::io::AsyncWriteExt;

    let tmp_path = target_path.with_extension("part");

    // RESUME SUPPORT: Check for existing partial file
    let resume_from = if tmp_path.exists() {
        match std::fs::metadata(&tmp_path) {
            Ok(meta) => meta.len(),
            Err(_) => 0,
        }
    } else {
        0
    };

    if resume_from > 0 {
        let _ = app.emit(
            "terminal-out",
            format!(
                "[Downloader] Found partial file: {:.2} MB downloaded. Attempting resume...",
                resume_from as f64 / 1_000_000.0
            ),
        );
    }

    // TRANSPORT FIX: Disable auto-decompression + force HTTP/1.1 for reliable large binary downloads
    let download_client = reqwest::Client::builder()
        .connect_timeout(std::time::Duration::from_secs(10)) // Max 10s to establish connection
        // No total timeout - allow long downloads
        .redirect(reqwest::redirect::Policy::limited(10))
        // CRITICAL: Disable automatic decompression to prevent stream decode errors
        .no_gzip()
        .no_brotli()
        .no_deflate()
        // CRITICAL: Force HTTP/1.1 to avoid HTTP/2 + TLS edge bugs on Windows
        .http1_only()
        .build()
        .map_err(|e| DownloadError::Network(format!("Failed to create client: {}", e)))?;

    let _ = app.emit(
        "terminal-out",
        format!("[Downloader] Connecting to: {}", url),
    );
    println!("[Downloader] Connecting to: {}", url);

    // RESUME: Add Range header if resuming
    let mut request = download_client.get(url).header(
        "User-Agent",
        "Mozilla/5.0 (Windows NT 10.0; Win64; x64) MegnixAgent/1.0",
    );

    if resume_from > 0 {
        request = request.header(reqwest::header::RANGE, format!("bytes={}-", resume_from));
    }

    let response = request.send().await.map_err(|e| {
        let _ = app.emit(
            "terminal-out",
            format!("[Downloader] Connection failed: {}", e),
        );
        DownloadError::Network(e.to_string())
    })?;

    // Handle resume status codes
    let actual_resume = if resume_from > 0 {
        match response.status().as_u16() {
            206 => {
                let _ = app.emit(
                    "terminal-out",
                    format!(
                        "[Downloader] Resume accepted! Continuing from {:.2} MB",
                        resume_from as f64 / 1_000_000.0
                    ),
                );
                true
            }
            200 => {
                let _ = app.emit(
                    "terminal-out",
                    "[Downloader] Server doesn't support resume. Starting fresh.".to_string(),
                );
                // Delete partial file and start over
                let _ = std::fs::remove_file(&tmp_path);
                false
            }
            416 => {
                // Range not satisfiable - file might be complete
                let _ = app.emit(
                    "terminal-out",
                    "[Downloader] File may already be complete. Verifying...".to_string(),
                );
                if tmp_path.exists() {
                    tokio::fs::rename(&tmp_path, &target_path)
                        .await
                        .map_err(|e| {
                            DownloadError::Io(format!("Failed to rename complete file: {}", e))
                        })?;
                    return Ok(resume_from);
                }
                false
            }
            _ => false,
        }
    } else {
        false
    };

    // LOG: Header received (connection successful)
    let _ = app.emit(
        "terminal-out",
        format!(
            "[Downloader] Server responded: {} ({})",
            response.status(),
            response
                .headers()
                .get("content-type")
                .and_then(|v| v.to_str().ok())
                .unwrap_or("unknown")
        ),
    );
    println!("[Downloader] Status: {} URL: {}", response.status(), url);

    if !response.status().is_success() && response.status().as_u16() != 206 {
        return Err(DownloadError::Network(format!(
            "Status: {} for URL: {}",
            response.status(),
            url
        )));
    }

    // GUARDRAIL 1: Content-Type Validation (Reject HTML)
    let content_type = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");

    if content_type.contains("text/html") {
        return Err(DownloadError::HtmlReturned);
    }

    // GUARDRAIL 2: Initial Content-Length Check (if available)
    let content_length = response.content_length();
    let total_size = if actual_resume {
        // For resumed downloads, total = resume_from + remaining
        content_length.map(|len| resume_from + len)
    } else {
        content_length
    };

    if let Some(len) = total_size {
        let _ = app.emit(
            "terminal-out",
            format!(
                "[Downloader] Total file size: {} bytes ({:.2} MB)",
                len,
                len as f64 / 1_000_000.0
            ),
        );
        if len < 1_000_000
            && (filename.ends_with(".exe")
                || filename.ends_with(".msi")
                || filename.ends_with(".dmg"))
        {
            return Err(DownloadError::TooSmall(len));
        }
    }

    // RESUME: Open file in append mode if resuming, create mode otherwise
    let mut file = if actual_resume {
        tokio::fs::OpenOptions::new()
            .append(true)
            .open(&tmp_path)
            .await
            .map_err(|e| DownloadError::Io(format!("Failed to open file for append: {}", e)))?
    } else {
        File::create(&tmp_path)
            .await
            .map_err(|e| DownloadError::Io(format!("Failed to create temp file: {}", e)))?
    };

    let mut stream = response.bytes_stream();
    let mut total_bytes: usize = if actual_resume {
        resume_from as usize
    } else {
        0
    };
    let mut header_buf: Vec<u8> = Vec::new();
    let mut got_first_chunk = false;
    let mut last_progress: usize = 0;

    while let Some(chunk_result) = stream.next().await {
        let chunk = chunk_result.map_err(|e| {
            let _ = std::fs::remove_file(&tmp_path);
            DownloadError::Network(format!("Stream error: {}", e))
        })?;

        // FIRST-BYTE WATCHDOG: Log when data starts arriving
        if !got_first_chunk {
            let _ = app.emit("terminal-out", "[Downloader] Receiving data...".to_string());
            got_first_chunk = true;
        }

        total_bytes += chunk.len();

        // Progress logging every 5MB
        if total_bytes - last_progress >= 5_000_000 {
            if let Some(len) = content_length {
                let percent = (total_bytes as f64 / len as f64 * 100.0) as u32;
                let _ = app.emit(
                    "terminal-out",
                    format!(
                        "[Downloader] Progress: {}% ({:.2} MB)",
                        percent,
                        total_bytes as f64 / 1_000_000.0
                    ),
                );
            } else {
                let _ = app.emit(
                    "terminal-out",
                    format!(
                        "[Downloader] Downloaded: {:.2} MB",
                        total_bytes as f64 / 1_000_000.0
                    ),
                );
            }
            last_progress = total_bytes;
        }

        if header_buf.len() < 8 {
            let space = 8 - header_buf.len();
            let take = std::cmp::min(space, chunk.len());
            header_buf.extend_from_slice(&chunk[..take]);
        }

        file.write_all(&chunk).await.map_err(|e| {
            let _ = std::fs::remove_file(&tmp_path);
            DownloadError::Io(format!("Write error: {}", e))
        })?;
    }

    file.sync_all().await.map_err(|e| {
        let _ = std::fs::remove_file(&tmp_path);
        DownloadError::Io(format!("Sync error: {}", e))
    })?;

    // GUARDRAIL 3: Magic Bytes Validation (Windows)
    if filename.ends_with(".exe") || filename.ends_with(".msi") {
        if header_buf.len() < 2 || &header_buf[0..2] != b"MZ" {
            let _ = tokio::fs::remove_file(&tmp_path).await;
            return Err(DownloadError::InvalidExecutable);
        }
    }

    // GUARDRAIL 4: Final Size Validation
    if total_bytes < 1_000_000
        && (filename.ends_with(".exe") || filename.ends_with(".msi") || filename.ends_with(".dmg"))
    {
        let _ = tokio::fs::remove_file(&tmp_path).await;
        return Err(DownloadError::TooSmall(total_bytes as u64));
    }

    // GUARDRAIL 5: Atomic Finalization
    tokio::fs::rename(&tmp_path, &target_path)
        .await
        .map_err(|e| {
            let _ = std::fs::remove_file(&tmp_path);
            DownloadError::Io(format!("Finalize error: {}", e))
        })?;

    Ok(total_bytes as u64)
}

/// Winget package ID mapping for common apps
pub(crate) fn get_winget_package_id(app_name: &str) -> Option<&'static str> {
    let name_lower = app_name.to_lowercase();
    match name_lower.as_str() {
        "vlc" | "vlc media player" | "vlc player" => Some("VideoLAN.VLC"),
        "python" | "python3" => Some("Python.Python.3.12"),
        "node" | "nodejs" | "node.js" => Some("OpenJS.NodeJS"),
        "git" => Some("Git.Git"),
        "vscode" | "visual studio code" | "code" => Some("Microsoft.VisualStudioCode"),
        "chrome" | "google chrome" => Some("Google.Chrome"),
        "firefox" | "mozilla firefox" => Some("Mozilla.Firefox"),
        "7zip" | "7-zip" => Some("7zip.7zip"),
        "notepad++" | "notepadplusplus" => Some("Notepad++.Notepad++"),
        "docker" | "docker desktop" => Some("Docker.DockerDesktop"),
        "obs" | "obs studio" => Some("OBSProject.OBSStudio"),
        "discord" => Some("Discord.Discord"),
        "spotify" | "spotify client" => Some("Spotify.Spotify"),
        "steam" => Some("Valve.Steam"),
        "zoom" => Some("Zoom.Zoom"),
        "slack" => Some("SlackTechnologies.Slack"),
        "powershell" | "pwsh" => Some("Microsoft.PowerShell"),
        "gimp" => Some("GIMP.GIMP"),
        "audacity" => Some("Audacity.Audacity"),
        "blender" => Some("BlenderFoundation.Blender"),
        _ => None,
    }
}

pub(crate) fn sanitize_persona_output(text: &str) -> String {
    let mut result = String::new();
    let mut parts = text.split("<cmd>");
    if let Some(first) = parts.next() {
        result.push_str(first);
    }
    for part in parts {
        if let Some(end_idx) = part.find("</cmd>") {
            result.push_str(&part[end_idx + 6..]);
        }
    }
    result.trim().to_string()
}

#[derive(Clone, serde::Serialize)]
struct EmailSearchResult {
    request_id: u32,
    kind: String, // "account" or "email"
    provider: String,
    id: String,
    label: String,
    meta: String,
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
// Helper for smart session titling
pub(crate) async fn generate_smart_session_title(
    app: AppHandle,
    session_id: String,
    user_msg: String,
    assistant_msg: String,
    model: String,
    provider_id: crate::providers::ProviderId,
) {
    println!(
        "[SESSION] Generating smart title for {} using {:?}...",
        session_id, provider_id
    );

    // Clean inputs (truncate to avoid massive prompts)
    let clean_user = if user_msg.len() > 300 {
        user_msg.chars().take(300).collect::<String>()
    } else {
        user_msg
    };
    let clean_assistant = if assistant_msg.len() > 300 {
        assistant_msg.chars().take(300).collect::<String>()
    } else {
        assistant_msg
    };

    let prompt = format!(
        "Generate a very short (3-5 words) descriptive session title based on this exchange. 
        User: \"{}\"
        Agent: \"{}\"
        Reply ONLY with the title text.",
        clean_user, clean_assistant
    );

    let messages = vec![
        crate::backend::Message {
            role: "system".into(),
            content: "You are a concise titling tool.".into(),
            images: None,
        },
        crate::backend::Message {
            role: "user".into(),
            content: prompt,
            images: None,
        },
    ];

    let client = reqwest::Client::new();
    let mut stream = crate::multi_send::send_with_provider(client, model, provider_id, messages);

    let mut title = String::new();
    while let Some(chunk) = stream.next().await {
        if let Ok(text) = chunk {
            if text
                .strip_prefix(crate::provider_adapters::THINKING_STREAM_PREFIX)
                .is_some()
            {
                continue;
            }
            title.push_str(&text);
        }
    }

    let clean_title = title
        .trim()
        .replace("\"", "")
        .replace("Title:", "")
        .trim()
        .to_string();
    if !clean_title.is_empty() && clean_title.len() > 2 {
        let state_mutex = app.state::<Mutex<AppState>>();
        let state = state_mutex.lock().await;
        if let Err(e) = state.db.update_session_title(&session_id, &clean_title) {
            eprintln!("[SESSION] Smart title update failed: {}", e);
        } else {
            println!("[SESSION] Updated smart title: {}", clean_title);
            let _ = app.emit("session-updated", ());
        }
    }
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
pub struct OrganizationDetails {
    pub organization_name: String,
    pub workspace_id: String,
    pub owner_id: String,
    pub license_tier: String,
    pub active_nodes: usize,
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
pub struct PairedNodeInfo {
    pub device_id: String,
    pub node_type: String,
    pub role: String,
    pub trust_level: String,
    pub last_seen: u64,
    pub status: String,
    pub last_seen_str: String,
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
pub struct PairingResponse {
    pub pairing_session_id: String,
    pub challenge_token: String,
    pub expires_at: u64,
    pub pairing_port: u16,
    pub svg: String,
}

pub struct MegnixConfig {
    pub api_url: &'static str,
    pub public_key: &'static str,
    pub client_identifier: &'static str,
}

pub static MEGNIX_CONFIG: MegnixConfig = MegnixConfig {
    api_url: "http://127.0.0.1:8787",
    public_key: "8a88e3dd7409f195fd52db2d3cba5d72ca6709bf1d94121bf3748801b40f6f5c",
    client_identifier: "desktop",
};

impl MegnixConfig {
    /// Resolve license server URL from runtime env, compile-time env, or local dev default.
    pub fn license_api_url(&self) -> String {
        if let Ok(val) = std::env::var("MEGNIX_LICENSE_API_URL") {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                return trimmed.trim_end_matches('/').to_string();
            }
        }
        if let Some(val) = option_env!("MEGNIX_LICENSE_API_URL") {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                return trimmed.trim_end_matches('/').to_string();
            }
        }
        self.api_url.to_string()
    }

    /// Resolve Ed25519 verifying key hex from runtime env, compile-time env, or dev default.
    pub fn license_public_key(&self) -> String {
        if let Ok(val) = std::env::var("MEGNIX_LICENSE_PUBLIC_KEY") {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                return trimmed.to_string();
            }
        }
        if let Some(val) = option_env!("MEGNIX_LICENSE_PUBLIC_KEY") {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                return trimmed.to_string();
            }
        }
        self.public_key.to_string()
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
pub(crate) struct ActivationRequest {
    license_key: String,
    device_id: String,
    nickname: String,
    app_version: String,
}

pub fn run() {
    #[cfg(target_os = "windows")]
    {
        let browser_args = [
            "--disable-backgrounding-occluded-windows",
            "--disable-renderer-backgrounding",
            "--disable-background-timer-throttling",
            "--enable-gpu-rasterization",
            "--enable-zero-copy",
            "--ignore-gpu-blocklist",
            "--num-raster-threads=4",
        ].join(" ");

        let current = std::env::var("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS").unwrap_or_default();
        if !current.contains("--disable-backgrounding-occluded-windows") {
            let combined = if current.trim().is_empty() {
                browser_args
            } else {
                format!("{} {}", current.trim(), browser_args)
            };
            std::env::set_var("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS", combined);
        }
    }

    // Check if we are running as the console reader child process
    let args: Vec<String> = std::env::args().collect();
    if args.len() >= 3 && args[1] == "--read-console-buffer-internal" {
        if let Ok(pid) = args[2].parse::<u32>() {
            crate::executor::run_console_reader_internal(pid);
        }
    }
    if args.len() >= 4 && args[1] == "--write-console-input-internal" {
        if let Ok(pid) = args[2].parse::<u32>() {
            let press_enter = args[3] == "true";
            crate::executor::run_console_writer_internal(pid, press_enter);
        }
    }

    // Load env files dynamically from multiple candidate locations (dev workspace, production exe dir, and app data).
    let mut env_candidates = Vec::new();
    env_candidates.push(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(".env"));
    if let Ok(cwd) = std::env::current_dir() {
        env_candidates.push(cwd.join(".env"));
        env_candidates.push(cwd.join("src-tauri").join(".env"));
        if let Some(parent) = cwd.parent() {
            env_candidates.push(parent.join(".env"));
            env_candidates.push(parent.join("src-tauri").join(".env"));
        }
    }
    if let Ok(exe_path) = std::env::current_exe() {
        if let Some(exe_dir) = exe_path.parent() {
            env_candidates.push(exe_dir.join(".env"));
        }
    }
    env_candidates.push(crate::app_paths::app_data_dir().join(".env"));

    for env_path in &env_candidates {
        if env_path.is_file() {
            let _ = dotenvy::from_path_override(env_path);
            if let Ok(contents) = std::fs::read_to_string(env_path) {
                for line in contents.lines() {
                    let trimmed = line.trim();
                    if trimmed.is_empty() || trimmed.starts_with('#') {
                        continue;
                    }
                    if let Some((key, val)) = trimmed.split_once('=') {
                        let key = key.trim();
                        let cleaned_val = val.trim().trim_matches('"').trim_matches('\'').trim();
                        unsafe {
                            if cleaned_val.is_empty() {
                                std::env::remove_var(key);
                            } else {
                                std::env::set_var(key, cleaned_val);
                            }
                        }
                    }
                }
            }
        }
    }

    println!(
        "[GOOGLE] GOOGLE_CLIENT_ID loaded: {}",
        std::env::var("GOOGLE_CLIENT_ID")
            .map(|value| !value.trim().is_empty())
            .unwrap_or(false)
    );
    println!(
        "[MICROSOFT] MICROSOFT_CLIENT_ID loaded: {}",
        std::env::var("MICROSOFT_CLIENT_ID")
            .map(|value| !value.trim().is_empty())
            .unwrap_or(false)
    );
    println!(
        "[MICROSOFT] MICROSOFT_CLIENT_SECRET loaded: {}",
        std::env::var("MICROSOFT_CLIENT_SECRET")
            .map(|value| !value.trim().is_empty())
            .unwrap_or(false)
    );
    println!(
        "[TELEGRAM] MEGNIX_TELEGRAM_API_ID loaded: {}",
        std::env::var("MEGNIX_TELEGRAM_API_ID")
            .map(|value| !value.trim().is_empty())
            .unwrap_or(false)
    );

    // Initialize pluggable provider adapters
    crate::provider_adapters::init_provider_manager();

    // Install process-level default CryptoProvider for Rustls 0.23+ (reqwest, msedge_tts, tungstenite)
    let _ = rustls::crypto::ring::default_provider().install_default();

    // Run C-AMP temporary files cleanup sweep
    crate::media::temp_manager::TempManager::gc_temp_files();

    // Initialize core state dependencies synchronously BEFORE Builder runs to eliminate startup race conditions
    let config = config::load_config().unwrap_or_default();
    crate::voice::stt_engine::sync_from_config(&config);
    let db = Database::open_or_fallback();
    let tools_db = tools_db::ToolsDatabase::open_or_fallback();
    let char_db = character_db::CharacterDatabase::open_or_fallback();

    // Get or create active session
    let sessions = db.get_all_sessions().unwrap_or_default();
    let active_session_id = if let Some(first) = sessions.first() {
        first.id.clone()
    } else {
        let id = uuid::Uuid::new_v4().to_string();
        let _ = db.create_session(&id, "New Chat");
        id
    };

    let live_session_id = Arc::new(AtomicU64::new(0));
    let model_registry = Arc::new(model_registry::ModelRegistry::new());
    let world_model = Arc::new(Mutex::new(world_model::WorldModel::new()));

    // Initialize voice orchestrator and native TTS
    let voice = match VoiceOrchestrator::new(None, live_session_id.clone()) {
        Ok(v) => Arc::new(v),
        Err(e) => {
            eprintln!("[ORCHESTRATOR] Failed to start: {}", e);
            Arc::new(VoiceOrchestrator::default())
        }
    };
    let native_tts = voice::tts_native::NativeTts::new(None)
        .map(Arc::new)
        .map_err(|e| {
            eprintln!("[TTS] Windows SAPI init failed: {}", e);
            e
        })
        .ok();

    if let Some(ref native) = native_tts {
        voice.set_native_tts(Some(native.clone()));
    }

    // Initialize megnix Connect local components
    let db_path = crate::database::get_db_path();
    let trust_store = Arc::new(megnix_desktop::store::TrustStore::open_at_path(&db_path)
        .unwrap_or_else(|e| {
            eprintln!("[TRUST_STORE_WARN] TrustStore open error: {}, falling back to in-memory store", e);
            let conn = rusqlite::Connection::open_in_memory().expect("In-memory trust_store failed");
            megnix_desktop::store::TrustStore::new(conn).expect("TrustStore::new failed")
        }));
    let challenge_token = Arc::new(std::sync::RwLock::new(None));
    let status_visited = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let expires_at_atomic = Arc::new(std::sync::atomic::AtomicU64::new(0));
    let apk_path = Arc::new(std::sync::RwLock::new(Some(
        std::path::PathBuf::from("../megnix_mobile/build/app/outputs/flutter-apk/app-release.apk")
    )));
    let pairing_portal = megnix_desktop::pairing::PairingPortal {
        challenge_token,
        trust_store: trust_store.clone(),
        status_visited,
        expires_at: expires_at_atomic,
        apk_path,
    };

    let scratch_root = workspace::get_session_scratch_dir(&active_session_id);
    let initial_project_root = db.get_session_workspace_path(&active_session_id)
        .ok()
        .flatten()
        .map(std::path::PathBuf::from);

    let initial_workspace = workspace::Workspace::new(
        uuid::Uuid::new_v4().to_string(),
        initial_project_root,
        scratch_root.clone(),
    );
    let active_workspace = Arc::new(std::sync::RwLock::new(initial_workspace.clone()));
    crate::workspace::set_current_workspace(initial_workspace);

    let echo_canceller = Arc::new(std::sync::Mutex::new(
        voice::aec::EchoCanceller::new()
    ));
    let google_manager = Arc::new(google::GoogleManager::new());
    let microsoft_manager = Arc::new(microsoft::MicrosoftManager::new());
    let telegram_manager = Arc::new(telegram::TelegramManager::new());
    let whatsapp_manager = Arc::new(whatsapp::WhatsAppManager::new());
    let instagram_manager = Arc::new(instagram::InstagramManager::new());
    let discord_manager = Arc::new(discord::DiscordManager::new());
    let slack_manager = Arc::new(slack::SlackManager::new());
    let connector_registry = Arc::new(connectors::ConnectorRegistry::new());

    let app_state = AppState {
        backend: Backend::new(
            config.secrets.openai_api_key.clone(),
            config.settings.custom_endpoint.clone(),
            config.settings.secure_routes.clone()
        ),
        db: db.clone(),
        tools_db,
        character_db: char_db.clone(),
        active_session_id,
        active_turn_id: None,
        voice: voice.clone(),
        native_tts,
        command_router: Arc::new(command_router::CommandRouter::new()),
        live_orch: Arc::new(RwLock::new(None)),
        live_interrupt_flag: Arc::new(AtomicBool::new(false)),
        live_session_id,
        echo_canceller: echo_canceller.clone(),
        file_index: file_index::create_shared_index(),
        model_registry: model_registry.clone(),
        process_supervisor: Arc::new(process_supervisor::ProcessSupervisor::new()),
        smart_live_mode: None,
        voice_telemetry: Arc::new(voice_telemetry::VoiceTelemetry::new()),
        google_manager: google_manager.clone(),
        microsoft_manager: microsoft_manager.clone(),
        telegram_manager: telegram_manager.clone(),
        whatsapp_manager: whatsapp_manager.clone(),
        instagram_manager: instagram_manager.clone(),
        discord_manager: discord_manager.clone(),
        slack_manager: slack_manager.clone(),
        connector_registry: connector_registry.clone(),
        world_model: world_model.clone(),
        active_workspace,
        mcp_registry: Arc::new(crate::mcp::mcp_registry::McpRegistry::new()),
        runtime_state: runtime::RuntimeState::new(),
        active_query_sessions: std::collections::HashMap::new(),
        trust_store: trust_store.clone(),
        pairing_portal,
        pairing_session: Arc::new(parking_lot::Mutex::new(None)),
        pairing_port: Arc::new(parking_lot::Mutex::new(None)),
        renderer_service: None,
        event_bus: runtime::event_bus::EventBus::default(),
        context_registry: crate::workspace::ContextRegistry::new(),
        service_registry: runtime::services::create_default_registry(),
        kernel: std::sync::Arc::new(runtime::kernel::RuntimeKernel::new(scratch_root.clone())),
        telemetry_logger: std::sync::Arc::new(crate::agent::TelemetryLogger::new(
            scratch_root.join("telemetry"),
            true,
        )),
        transcript_engine: std::sync::Arc::new(crate::transcript::TranscriptEngine::new(
            crate::app_paths::app_data_dir(),
        )),
        dispatch_step_counter: std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0)),
        circuit_breaker: Arc::new(crate::circuit_breaker::CircuitBreakerManager::new()),
    };

    // Prepare references for runtime binding inside .setup()
    let voice_setup = voice.clone();
    let whatsapp_manager_setup = whatsapp_manager.clone();
    let instagram_manager_setup = instagram_manager.clone();
    let trust_store_setup = trust_store.clone();
    let model_registry_setup = model_registry.clone();
    let config_setup = config.clone();
    let echo_canceller_setup = echo_canceller.clone();
    let google_manager_setup = google_manager.clone();
    let microsoft_manager_setup = microsoft_manager.clone();
    let telegram_manager_setup = telegram_manager.clone();
    let connector_registry_setup = connector_registry.clone();

    let config_manager = state_domains::ConfigManager::new(config.clone());

    tauri::Builder::default()
        .manage(world_model.clone())
        .manage(db.clone())
        .manage(config_manager.clone())
        .manage(Mutex::new(app_state))
        .register_uri_scheme_protocol("megnix-scrape", move |context, request| {
            let app_handle = context.app_handle().clone();

            if request.method() == tauri::http::Method::OPTIONS {
                return tauri::http::Response::builder()
                    .status(200)
                    .header("Access-Control-Allow-Origin", "*")
                    .header("Access-Control-Allow-Methods", "POST, OPTIONS")
                    .header("Access-Control-Allow-Headers", "Content-Type")
                    .body(Vec::new())
                    .unwrap();
            }

            let uri = request.uri();
            let url_str = uri.to_string();

            let mut label = String::new();
            let mut text = String::new();
            if let Ok(parsed_url) = url::Url::parse(&url_str) {
                for (key, value) in parsed_url.query_pairs() {
                    if key == "label" {
                        label = value.into_owned();
                    } else if key == "text" {
                        text = value.into_owned();
                    }
                }
            }

            // Fallback to body parsing if query params are empty (for backward compatibility/POST)
            if label.is_empty() && text.is_empty() {
                let body_bytes = request.body();
                for (key, value) in url::form_urlencoded::parse(body_bytes) {
                    if key == "label" {
                        label = value.into_owned();
                    } else if key == "text" {
                        text = value.into_owned();
                    }
                }
            }

            println!("[CUSTOM_PROTOCOL_MEGNIX_SCRAPE] Decoded label: '{}', text size: {} chars", label, text.len());

            // Construct JSON format that browser_renderer expects
            let payload = serde_json::json!({
                "label": label,
                "text": text
            });
            let body_str = payload.to_string();
            let _ = app_handle.emit("scraped-payload-received", body_str);

            tauri::http::Response::builder()
                .status(200)
                .header("Access-Control-Allow-Origin", "*")
                .body(Vec::new())
                .unwrap()
        })
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().with_handler(|app, shortcut, event| {
            if event.state() == tauri_plugin_global_shortcut::ShortcutState::Pressed {
                let code = shortcut.key;
                let mods = shortcut.mods;
                
                // Alt + Space
                if code == tauri_plugin_global_shortcut::Code::Space && mods.contains(tauri_plugin_global_shortcut::Modifiers::ALT) {
                    if let Some(main_win) = app.get_webview_window("main") {
                        if main_win.is_minimized().unwrap_or(false) {
                            let _ = main_win.show();
                            let _ = main_win.unminimize();
                            let _ = main_win.maximize();
                            let _ = main_win.set_focus();
                            let app_clone = app.clone();
                            tauri::async_runtime::spawn(async move {
                                let _ = crate::assistant_state::set_widget_visible(app_clone, false).await;
                            });
                        } else {
                            let _ = main_win.minimize();
                            let app_clone = app.clone();
                            tauri::async_runtime::spawn(async move {
                                let _ = crate::assistant_state::set_widget_visible(app_clone, true).await;
                            });
                        }
                    }
                }
                // Ctrl + Shift + A
                else if code == tauri_plugin_global_shortcut::Code::KeyA
                    && mods.contains(tauri_plugin_global_shortcut::Modifiers::CONTROL)
                    && mods.contains(tauri_plugin_global_shortcut::Modifiers::SHIFT)
                {
                    let _ = app.emit("trigger-voice-input", ());
                }
                // Ctrl + Alt + R (Safe Mode Recovery)
                else if code == tauri_plugin_global_shortcut::Code::KeyR
                    && mods.contains(tauri_plugin_global_shortcut::Modifiers::CONTROL)
                    && mods.contains(tauri_plugin_global_shortcut::Modifiers::ALT)
                {
                    let app_clone = app.clone();
                    tauri::async_runtime::spawn(async move {
                        let _ = crate::assistant_state::set_widget_visible(app_clone, true).await;
                    });
                }
            }
        }).build())
        .setup(move |app| {
            crate::app_paths::configure(app.handle());
            let _ = crate::secrets::delete_api_key(crate::providers::ProviderId::Ollama);
            crate::provider_adapters::register_all_provider_adapters();
            crate::skill_registry::SkillRegistry::init(app.handle());
            crate::capability_preflight::CapabilityPreflight::init(Some(app.handle()));
            crate::event_bus::EVENT_BUS.start_tauri_bridge(app.handle().clone());
            crate::telemetry::system::start_telemetry_loop(app.handle().clone());

            // Start local Axum HTTP server on port 9867 to receive scraped data
            let app_handle_for_server = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                #[derive(serde::Deserialize, serde::Serialize, Clone)]
                struct ScrapePayload {
                    label: String,
                    text: String,
                }

                #[derive(Clone)]
                struct ServerState {
                    app_handle: tauri::AppHandle,
                }

                async fn handle_scrape_json(
                    axum::extract::State(state): axum::extract::State<ServerState>,
                    axum::Json(payload): axum::Json<ScrapePayload>,
                ) -> &'static str {
                    println!("[AXUM_SERVER] Received JSON scrape: label={}, size={}", payload.label, payload.text.len());
                    let _ = state.app_handle.emit("scraped-payload-received", payload);
                    "OK"
                }

                async fn handle_scrape_form(
                    axum::extract::State(state): axum::extract::State<ServerState>,
                    axum::Form(payload): axum::Form<ScrapePayload>,
                ) -> &'static str {
                    println!("[AXUM_SERVER] Received Form scrape: label={}, size={}", payload.label, payload.text.len());
                    let _ = state.app_handle.emit("scraped-payload-received", payload);
                    "OK"
                }

                let state = ServerState { app_handle: app_handle_for_server };
                let cors = tower_http::cors::CorsLayer::new()
                    .allow_origin(tower_http::cors::Any)
                    .allow_methods(tower_http::cors::Any)
                    .allow_headers(tower_http::cors::Any);
                    
                let router = axum::Router::new()
                    .route("/data", axum::routing::post(handle_scrape_json))
                    .route("/data-form", axum::routing::post(handle_scrape_form))
                    .with_state(state)
                    .layer(cors);

                println!("[AXUM_SERVER] Starting scrape server on 127.0.0.1:9867...");
                match tokio::net::TcpListener::bind("127.0.0.1:9867").await {
                    Ok(listener) => {
                        if let Err(e) = axum::serve(listener, router).await {
                            eprintln!("[AXUM_SERVER] Server error: {}", e);
                        }
                    }
                    Err(e) => {
                        eprintln!("[AXUM_SERVER] Failed to bind to 127.0.0.1:9867: {}", e);
                    }
                }
            });

            // Runtime-bind app handles to voice and communication managers
            voice_setup.set_app_handle(app.handle().clone());
            voice_setup.start_event_loop();
            whatsapp_manager_setup.set_app_handle(app.handle().clone());
            instagram_manager_setup.set_app_handle(app.handle().clone());

            // Spawn the local WebSocket relay coordination server (port 9890)
            tauri::async_runtime::spawn(async move {
                if let Err(e) = megnix_relay::start_relay_server(9890).await {
                    eprintln!("[RELAY] Failed to start relay server: {}", e);
                }
            });

            // Spawn the relay client loop to stream screen frames to paired mobile nodes
            let trust_store_clone = trust_store_setup.clone();
            tauri::async_runtime::spawn(async move {
                megnix_desktop::relay_client::start_relay_client(trust_store_clone).await;
            });

            // Register default connectors in the registry
            let g_manager = google_manager_setup.clone();
            let m_manager = microsoft_manager_setup.clone();
            let t_manager = telegram_manager_setup.clone();
            let c_registry = connector_registry_setup.clone();
            let app_handle_tg = app.handle().clone();

            tauri::async_runtime::spawn(async move {
                c_registry.register(g_manager).await;
                c_registry.register(m_manager).await;
                c_registry.register(t_manager.clone()).await;
                println!("[CONNECTORS] Initialized with Google, Microsoft, and Telegram Connectors.");

                // Non-blocking Telegram session restore at startup
                match t_manager.try_restore_session().await {
                    Ok(true) => {
                        println!("[TELEGRAM] Session restored at startup — starting update loop");
                        t_manager.start_update_loop(app_handle_tg).await;
                    }
                    Ok(false) => {
                        println!("[TELEGRAM] No saved session to restore");
                    }
                    Err(e) => {
                        eprintln!("[TELEGRAM] Session restore failed at startup: {}", e);
                    }
                }
            });

            // Spawn autonomous model registry refresh in background task
            let model_registry_clone = model_registry_setup.clone();
            tauri::async_runtime::spawn(async move {
                model_registry_clone.refresh().await;
            });

            // Spawn autonomous MCP server startup for saved enabled servers (Cold-Start Auto Initialization)
            let app_handle_mcp = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let state = app_handle_mcp.state::<tokio::sync::Mutex<crate::AppState>>();
                let (db_servers, mcp_registry) = {
                    let guard = state.lock().await;
                    match guard.db.get_mcp_servers() {
                        Ok(servers) => (servers, guard.mcp_registry.clone()),
                        Err(e) => {
                            tracing::error!("[MCP STARTUP HYDRATION ERROR] Failed to query MCP servers from database: {}. App starting with empty MCP server list.", e);
                            (Vec::new(), guard.mcp_registry.clone())
                        }
                    }
                };
                for cfg in db_servers {
                    if cfg.enabled {
                        let name = cfg.name.clone();
                        if let Err(e) = mcp_registry.register_server(cfg).await {
                            tracing::error!("[MCP STARTUP AUTO-CONNECT ERROR] Failed to auto-connect saved MCP server '{}': {}", name, e);
                        }
                    }
                }
            });

            // Swarm Completion Scheduler
            let mut swarm_rx = crate::swarm_job::init_swarm_runtime();
            let app_handle_clone = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                while let Some(event) = swarm_rx.recv().await {
                    let st = app_handle_clone.state::<tokio::sync::Mutex<crate::AppState>>();
                    
                    let mut history = vec![];
                    {
                        let l = st.lock().await;
                        // Get history up to the checkpoint to avoid including subsequent user messages or aborted runs
                        if let Ok(msgs) = l.db.get_session_messages_until(&event.session_id, event.checkpoint_message_id) {
                            history = msgs.into_iter().map(|m| crate::Message {
                                role: m.role,
                                content: m.content,
                                images: None,
                            }).collect();
                        }
                    }

                    history.push(crate::Message {
                        role: "system".to_string(),
                        content: event.synthesis_prompt.clone(),
                        images: None,
                    });

                    history.push(crate::Message {
                        role: "user".to_string(),
                        content: "Please finalize the swarm task using the provided worker results. Provide a concise and highly informative summary for the user.".to_string(),
                        images: None,
                    });

                    let provider_id = crate::providers::ProviderId::from_str(&event.provider_id)
                        .unwrap_or(crate::providers::ProviderId::Ollama);
                    let client = reqwest::Client::new();
                    let mut stream = crate::multi_send::send_with_provider(
                        client,
                        event.model,
                        provider_id,
                        history,
                    );

                    use futures::StreamExt;
                    let mut full_response = String::new();
                    let mut in_thinking_tag = false;
                    while let Some(chunk) = stream.next().await {
                        if let Ok(content) = chunk {
                            if let Some(thinking) = content.strip_prefix(crate::provider_adapters::THINKING_STREAM_PREFIX) {
                                if !thinking.is_empty() {
                                    let chunk_to_emit = if !in_thinking_tag {
                                        in_thinking_tag = true;
                                        format!("<think>{}", thinking)
                                    } else {
                                        thinking.to_string()
                                    };
                                    full_response.push_str(&chunk_to_emit);
                                    let stream_chunk = crate::streaming::StreamChunk::Text(chunk_to_emit);
                                    let _ = app_handle_clone.emit("chat-response", stream_chunk.to_json_event());
                                }
                                continue;
                            }

                            if in_thinking_tag {
                                in_thinking_tag = false;
                                let close_tag = "</think>\n\n";
                                full_response.push_str(close_tag);
                                let stream_chunk = crate::streaming::StreamChunk::Text(close_tag.to_string());
                                let _ = app_handle_clone.emit("chat-response", stream_chunk.to_json_event());
                            }

                            full_response.push_str(&content);
                            let stream_chunk = crate::streaming::StreamChunk::Text(content);
                            let _ = app_handle_clone.emit("chat-response", stream_chunk.to_json_event());
                        }
                    }
                    if in_thinking_tag {
                        let close_tag = "</think>\n\n";
                        full_response.push_str(close_tag);
                        let stream_chunk = crate::streaming::StreamChunk::Text(close_tag.to_string());
                        let _ = app_handle_clone.emit("chat-response", stream_chunk.to_json_event());
                    }

                    {
                        let l = st.lock().await;
                        let _ = l.db.add_message(&event.session_id, "assistant", &full_response);
                    }

                    let _ = app_handle_clone.emit("chat-done", ());
                    
                    crate::swarm_job::SWARM_REGISTRY.update_status(&event.swarm_id, crate::swarm_job::SwarmStatus::Completed);
                }
            });


            // Initialize global shortcuts registration
            #[cfg(desktop)]
            {
                use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, Modifiers, Code};
                let alt_space = Shortcut::new(Some(Modifiers::ALT), Code::Space);
                let ctrl_shift_a = Shortcut::new(Some(Modifiers::CONTROL | Modifiers::SHIFT), Code::KeyA);
                let ctrl_alt_r = Shortcut::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::KeyR);
                let _ = app.global_shortcut().register(alt_space);
                let _ = app.global_shortcut().register(ctrl_shift_a);
                let _ = app.global_shortcut().register(ctrl_alt_r);
            }

            // Initialize system tray
            {
                use tauri::tray::TrayIconBuilder;
                use tauri::menu::{Menu, MenuItem};

                if let (Ok(open_dash), Ok(open_widget), Ok(quit_app)) = (
                    MenuItem::with_id(app, "open_dashboard", "Open Dashboard", true, None::<&str>),
                    MenuItem::with_id(app, "open_widget", "Open Floating Bar", true, None::<&str>),
                    MenuItem::with_id(app, "quit", "Quit", true, None::<&str>),
                ) {
                    if let Ok(tray_menu) = Menu::with_items(app, &[&open_dash, &open_widget, &quit_app]) {
                        if let Some(icon) = app.default_window_icon().cloned() {
                            let _ = TrayIconBuilder::new()
                                .icon(icon)
                                .menu(&tray_menu)
                                .on_menu_event(|app, event| {
                                    match event.id.as_ref() {
                                        "open_dashboard" => {
                                            if let Some(window) = app.get_webview_window("main") {
                                                let _ = window.show();
                                                let _ = window.unminimize();
                                                let _ = window.maximize();
                                                let _ = window.set_focus();
                                            }
                                            let app_clone = app.clone();
                                            tauri::async_runtime::spawn(async move {
                                                let _ = crate::assistant_state::set_widget_visible(app_clone, false).await;
                                            });
                                        }
                                        "open_widget" => {
                                            let app_clone = app.clone();
                                            tauri::async_runtime::spawn(async move {
                                                let _ = crate::assistant_state::set_widget_visible(app_clone, true).await;
                                            });
                                        }
                                        "quit" => {
                                            app.exit(0);
                                        }
                                        _ => {}
                                    }
                                })
                                .build(app);
                        }
                    }
                }
            }

            if let Some(window) = app.get_webview_window("main") {
                let _ = window.set_skip_taskbar(false);
                let _ = window.show();
                let _ = window.maximize();
                
                let app_handle = app.handle().clone();
                window.on_window_event(move |event| {
                    match event {
                        tauri::WindowEvent::Focused(focused) => {
                            let app = app_handle.clone();
                            let is_focused = *focused;
                            tauri::async_runtime::spawn(async move {
                                if is_focused {
                                    let _ = crate::assistant_state::set_widget_visible(app.clone(), false).await;
                                    return;
                                }

                                tokio::time::sleep(std::time::Duration::from_millis(150)).await;
                                if let Some(main_win) = app.get_webview_window("main") {
                                    if main_win.is_minimized().unwrap_or(false) {
                                        let _ = crate::assistant_state::set_widget_visible(app.clone(), true).await;
                                    }
                                }
                            });
                        }
                        tauri::WindowEvent::CloseRequested { .. } => {
                            app_handle.exit(0);
                        }
                        _ => {}
                    }
                });
            } else if let Some(window) = app.webview_windows().values().next() {
                let _ = window.maximize();
            }

            let app_startup_restore = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_millis(800)).await;
                if let Some(widget_win) = app_startup_restore.get_webview_window("floating-bar") {
                    let _ = widget_win.hide();
                }
                if let Some(main_win) = app_startup_restore.get_webview_window("main") {
                    let _ = main_win.set_skip_taskbar(false);
                    let _ = main_win.show();
                    let _ = main_win.unminimize();
                    let _ = main_win.maximize();
                    let _ = main_win.set_focus();
                }
                crate::assistant_state::update_state(&app_startup_restore, |s| {
                    s.expected_visible = false;
                });
            });

            crate::security::license_manager::init_licensing(app.handle().clone());
            let current_state = crate::security::license_manager::get_license_state();
            println!("[SECURITY] Licensing initialized. Current state: {:?}", current_state);

            if !matches!(
                current_state,
                crate::security::license_manager::LicenseState::Active
                    | crate::security::license_manager::LicenseState::Missing
                    | crate::security::license_manager::LicenseState::Quarantined
            ) {
                if let Some(main_win) = app.get_webview_window("main") {
                    let _ = main_win.eval("if (window.openSubscriptionSettings) { window.openSubscriptionSettings(); }");
                }
                if let Some(widget_win) = app.get_webview_window("floating-bar") {
                    let _ = widget_win.hide();
                }
            }

            // Initialize World Model (Environment Discovery)
            let world_model_handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let state = world_model_handle.state::<Mutex<AppState>>();
                let state_guard = state.lock().await;
                let world_model_arc = state_guard.world_model.clone();
                drop(state_guard);

                let mut wm = world_model_arc.lock().await;
                // Basic discovery
                wm.machine_info.hostname = hostname::get().map(|h| h.to_string_lossy().to_string()).unwrap_or_default();
                wm.machine_info.os_version = std::env::consts::OS.to_string();
                wm.discover_initial_capabilities();
                println!("[WORLD_MODEL] Initialized for machine: {}", wm.machine_info.hostname);
            });

            // Start autonomous model watcher (polls every 30s, emits `models_changed` on diff)
            model_registry::start_model_watcher(
                model_registry_setup.clone(),
                app.handle().clone(),
            );

            // M5.1: Wire the AEC Reference Bridge (Plug the cable)
            voice_setup.audio_output().set_echo_canceller(echo_canceller_setup.clone());
            println!("[AEC] Reference bridge connected (Industrial Topology)");

            // Start local loopback browser extension bridge (Edge/Chrome/Brave/Opera/Vivaldi)
            browser::bridge::start_server();

            // V4-9: Compile-time vs Runtime feature flag enforcement
            if config_setup.settings.full_duplex_voice {
                if !cfg!(feature = "full_duplex") {
                    tracing::error!("FATAL: Config 'full_duplex_voice' is true but binary was compiled without 'full_duplex' feature.");
                }
            }

            // V4-4: Industrial Watchdog Loop
            // Monitoring thread checks SmartLiveMode pulse every 5s
            // On hang: stops dead thread, invalidates session, auto-restarts
            let app_watchdog = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let state_ptr = app_watchdog.state::<Mutex<AppState>>();
                loop {
                    tokio::time::sleep(Duration::from_secs(5)).await;
                    if let Ok(mut state) = state_ptr.try_lock() {
                        if let Some(ref mut mode) = state.smart_live_mode {
                            let mode: &mut crate::smart_live::SmartLiveMode = mode;
                            if !mode.is_alive() {
                                tracing::warn!("[WATCHDOG] SmartLive thread stale — executing auto-recovery");
                                // 1. Stop dead thread (join handles)
                                mode.stop();
                                // 2. V4-2: Invalidate session context BEFORE restart
                                state.voice.increment_session_id();
                                // 3. Auto-restart with shared resources
                                match smart_live::SmartLiveMode::start(
                                    app_watchdog.clone(),
                                    state.echo_canceller.clone(),
                                    (*state.voice_telemetry).clone(),
                                ).await {
                                    Ok(new_mode) => {
                                        state.smart_live_mode = Some(new_mode);
                                        tracing::info!("[WATCHDOG] Recovery successful");
                                    }
                                    Err(e) => tracing::error!("[WATCHDOG] Recovery failed: {}", e),
                                }
                            }
                        }
                    }
                }
            });

            // Floating Bar Watchdog Loop
            // Monitoring thread checks if the floating window is missing while it should be visible
            let app_floating_watchdog = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                loop {
                    tokio::time::sleep(std::time::Duration::from_secs(5)).await;
                    let expected_visible = {
                        let state = crate::assistant_state::ASSISTANT_STATE.lock().unwrap();
                        state.expected_visible
                    };

                    if expected_visible {
                        if app_floating_watchdog.get_webview_window("floating-bar").is_none() {
                            tracing::warn!("[WATCHDOG] Floating bar window missing while expected visible — recreating...");
                            let _ = tauri::WebviewWindowBuilder::new(
                                &app_floating_watchdog,
                                "floating-bar",
                                tauri::WebviewUrl::App("floating.html".into())
                            )
                            .title("Megnix Widget")
                            .decorations(false)
                            .transparent(true)
                            .shadow(false)
                            .always_on_top(true)
                            .resizable(false)
                            .skip_taskbar(true)
                            .inner_size(580.0, 48.0)
                            .visible(true)
                            .build();
                        }
                    }
                }
            });
            
            // Phase 5: Spawn background Curator worker Tokio loop on application startup
            let app_handle_curator = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let state_handle = app_handle_curator.state::<tokio::sync::Mutex<AppState>>();
                let lock = state_handle.lock().await;
                let store = std::sync::Arc::new(crate::memory::curator::CuratorStore::new(lock.db.conn.clone()));
                let _ = store.initialize_schema();
                drop(lock);
                crate::memory::curator::Curator::spawn_background_worker(app_handle_curator.clone(), store);
            });

            // Phase 6: Spawn background TaskScheduler worker Tokio loop
            crate::scheduler::TaskScheduler::start(app.handle().clone());

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::system::check_crash_report,
            commands::system::clear_crash_report,
            commands::system::check_imagegen_health,
            commands::chat::undo_last_plan,
            commands::chat::rollback_transaction_by_id,
            commands::settings::get_organization_details,
            commands::system::get_paired_mesh_nodes,
            commands::system::set_device_trust,
            commands::system::start_mesh_pairing,
            commands::system::get_pairing_status,
            commands::settings::check_activation_status,
            commands::settings::get_soft_ban_unlock_time,
            commands::settings::activate_license,
            ipc_gateway::ipc_handshake,
            ipc_gateway::ipc_validate,
            commands::system::get_models,
            commands::system::check_network_health,
            commands::system::semantic_search,
            commands::system::refresh_models,
            commands::settings::save_provider_key,
            commands::settings::get_configured_providers,
            commands::settings::delete_provider_key,
            commands::settings::check_ollama_status,
            commands::settings::connect_chatgpt_account,
            commands::settings::disconnect_chatgpt_account,
            commands::settings::get_chatgpt_status,
            commands::settings::get_available_chat_models,
            commands::settings::get_available_tts_models,
            commands::settings::get_available_stt_models,
            commands::settings::get_registry_health,
            commands::settings::get_registry_version,
            commands::files::open_native_path,
            commands::chat::chat,
            commands::chat::export_chat_message,
            commands::chat::continue_chat,
            commands::chat::fork_session,
            executor_registry::cancel_executor,
            executor_registry::get_swarm_stats,
            commands::settings::save_settings,
            commands::settings::get_mcp_servers,
            commands::settings::add_mcp_server,
            commands::settings::delete_mcp_server,
            commands::settings::toggle_mcp_server,
            commands::settings::search_live_mcp_registry,
            commands::settings::sync_live_mcp_registry,
            commands::chat::get_history,
            commands::chat::get_last_message_id,
            commands::chat::clear_history,
            commands::chat::clear_local_chat_history,
            commands::chat::delete_message_pair,
            commands::chat::delete_message_by_id,
            commands::chat::update_message_content,
            commands::chat::get_personal_context,
            commands::chat::save_personal_context,
            commands::chat::get_personalization,
            commands::chat::save_personalization,
            commands::system::get_healing_logs,
            commands::system::get_system_health,
            commands::chat::get_sessions,
            commands::chat::new_chat,
            commands::chat::switch_session,
            get_active_stream_state,
            get_all_active_streams,
            commands::workspace::get_session_metadata,
            commands::workspace::update_session_metadata,
            commands::workspace::get_session_resources,
            commands::workspace::add_session_resource,
            commands::workspace::delete_session_resource,
            commands::workspace::get_session_variables,
            commands::workspace::set_session_variable,
            commands::workspace::delete_session_variable,
            commands::workspace::get_session_timeline,
            commands::workspace::add_session_timeline_event,
            telemetry::system::get_system_telemetry,
            commands::voice::start_live,
            commands::voice::stop_live,
            commands::voice::speak_live,
            commands::voice::interrupt_live,
            commands::system::cancel_character_chat,
            commands::system::stop_stream,
            commands::system::stop_speaking,
            commands::voice::get_live_state,
            commands::voice::speak_tts,
            commands::voice::stop_tts,
            commands::voice::is_tts_speaking,
            crate::voice::onnx_engine::run_onnx_inference,
            commands::voice::save_audio_to_downloads,
            commands::voice::get_available_tts_voices,
            commands::voice::set_tts_voice,
            commands::voice::import_piper_voices,
            commands::voice::get_tts_settings,
            commands::voice::fetch_tts_voices,
            commands::voice::save_whisper_api_key,
            commands::voice::set_stt_engine,
            commands::voice::list_stt_engines,
            commands::voice::get_stt_engine,
            commands::voice::get_voice_mode,
            commands::voice::set_voice_mode,
            commands::voice::set_stt_model_config,
            commands::voice::get_local_stt_models,
            commands::voice::import_stt_model_file,
            commands::voice::set_tts_speed,
            commands::voice::notify_voice_state,
            commands::voice::start_smart_live,
            commands::voice::stop_smart_live,
            commands::system::open_application,
            commands::files::file_operation,
            commands::files::index_workspace,
            commands::files::open_workspace,
            commands::files::get_active_workspace,
            commands::files::fast_search,
            commands::system::run_workflow,
            commands::system::get_workflows,
            commands::system::save_workflow,
            commands::system::delete_workflow,
            commands::voice::start_wake_listener,
            commands::voice::stop_wake_listener,
            commands::voice::set_wake_phrase,
            commands::voice::pause_wake_listener,
            commands::voice::resume_wake_listener,
            commands::system::get_characters,
            commands::system::save_character,
            commands::system::get_persona_versions,
            commands::system::delete_character,
            commands::system::get_character_chat,
            commands::system::get_character_sessions,
            commands::system::create_character_session,
            commands::system::rename_character_session,
            commands::files::download,
            commands::files::download_media,
            commands::files::update_media_engine,
            commands::system::install_package,
            commands::system::update_package,
            commands::system::uninstall_package,
            commands::system::delete_character_session,
            commands::system::delete_character_message_pair,
            commands::system::delete_all_main_sessions,
            commands::system::delete_all_character_sessions,
            commands::chat::chat_with_character,
            commands::chat::generate_roleplay_suggestions,
            commands::chat::generate_persona_from_prompt,
            commands::system::get_app_meta,
            commands::system::set_app_meta,
            commands::system::seed_if_needed,
            commands::system::get_system_notes,
            commands::system::add_system_note,
            commands::system::delete_system_note,
            commands::system::set_bypass_permissions,
            commands::system::get_bypass_permissions,
            commands::system::set_security_mode,
            commands::system::get_security_mode,
            commands::settings::save_credential,
            commands::settings::get_credentials,
            commands::settings::get_credential_password,
            commands::settings::delete_credential,
            commands::system::spawn_process,
            commands::system::kill_process,
            commands::system::pause_process,
            commands::system::resume_process,
            commands::system::write_process_stdin,
            commands::system::list_managed_processes,
            commands::system::list_terminal_inventory,
            commands::system::stream_email_search,
            commands::system::broker_dispatch,
            commands::browser::web_search_answer,
            commands::files::process_attached_files,
            commands::files::get_file_metadata,
            commands::files::read_file_base64,
            llm_service::ask_llm,
            llm_service::ask_llm_raw,
            llm_service::ask_llm_stream,
            llm_service::ask_canvas_edit,
            llm_service::ask_persona_stream,
            llm_service::ping_provider,
            commands::system::permission_response,
            commands::system::get_google_status,
            commands::system::connect_google_account,
            commands::system::disconnect_google_account,
            commands::system::cancel_google_connect,
            commands::system::toggle_google_service,
            commands::system::get_microsoft_status,
            commands::system::connect_microsoft_account,
            commands::system::disconnect_microsoft_account,
            commands::system::cancel_microsoft_connect,
            commands::system::toggle_microsoft_service,
            commands::telegram::get_telegram_status,
            commands::telegram::request_telegram_code,
            commands::telegram::submit_telegram_code,
            commands::telegram::submit_telegram_password,
            commands::telegram::disconnect_telegram_account,
            commands::whatsapp::get_whatsapp_status,
            commands::whatsapp::start_whatsapp_auth,
            commands::whatsapp::request_whatsapp_pairing_code,
            commands::whatsapp::disconnect_whatsapp_account,
            commands::whatsapp::get_whatsapp_chats,
            commands::whatsapp::send_whatsapp_message,
            commands::instagram::get_instagram_status,
            commands::instagram::login_instagram,
            commands::instagram::login_instagram_session,
            commands::instagram::submit_instagram_2fa,
            commands::instagram::submit_instagram_checkpoint,
            commands::instagram::disconnect_instagram_account,
            commands::instagram::get_instagram_inbox,
            commands::instagram::send_instagram_dm,
            commands::discord::get_discord_status,
            commands::discord::connect_discord_bot,
            commands::discord::disconnect_discord_account,
            commands::slack::get_slack_status,
            commands::slack::connect_slack_account,
            commands::slack::disconnect_slack_account,
            commands::system::list_connectors,
            commands::system::connect_connector,
            commands::system::disconnect_connector,
            commands::system::get_morning_brief_cmd,
            commands::system::get_graph_diagnostics,
            commands::system::list_skills,
            commands::system::import_skill,
            commands::system::remove_skill,
            commands::system::get_skill_content,
            commands::system::save_skill,
            commands::system::get_skills_directory,
            commands::system::execute_target,
            commands::system::get_runtime_telemetry,
            commands::system::trigger_runtime_compaction,
            commands::system::trigger_cache_eviction,
            commands::system::set_speculative_decoding,
            assistant_state::get_assistant_state,
            assistant_state::set_widget_visible,
            assistant_state::restore_main_window,
            assistant_state::save_widget_layout,
            assistant_state::load_widget_layout,
            assistant_state::validate_floating_command,
            commands::browser::run_scraper_benchmark,
            commands::tasks::get_scheduled_tasks,
            commands::tasks::create_scheduled_task,
            commands::tasks::update_scheduled_task_status,
            commands::tasks::reschedule_scheduled_task,
            commands::tasks::record_scheduled_task_run,
            commands::tasks::get_scheduled_task_history,
            commands::tasks::delete_scheduled_task
        ])
        // Force frontend asset repack: 2026-09-17T03:22:45
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

pub(crate) fn summarize_intermediate_steps(messages: &[crate::backend::Message]) -> String {
    struct CmdInfo {
        action_name: String,
        target: String,
    }

    fn extract_cmd_details(content: &str) -> Vec<CmdInfo> {
        let mut list = Vec::new();
        let mut start_pos = 0;
        while let Some(c_start) = content[start_pos..].find("<cmd>") {
            let c_start_abs = start_pos + c_start;
            if let Some(c_end) = content[c_start_abs..].find("</cmd>") {
                let c_end_abs = c_start_abs + c_end;
                let cmd_json = &content[c_start_abs + 5..c_end_abs];
                if let Ok(val) = serde_json::from_str::<serde_json::Value>(cmd_json) {
                    if let Some(arr) = val.as_array() {
                        for item in arr {
                            let action = item
                                .get("action")
                                .and_then(|v| v.as_str())
                                .unwrap_or("unknown");
                            let op = item.get("op").and_then(|v| v.as_str()).unwrap_or("");
                            let path = item
                                .get("path")
                                .or_else(|| item.get("params").and_then(|p| p.get("path")))
                                .and_then(|v| v.as_str())
                                .unwrap_or("");
                            list.push(CmdInfo {
                                action_name: if !op.is_empty() {
                                    format!("{}({})", action, op)
                                } else {
                                    action.to_string()
                                },
                                target: path.to_string(),
                            });
                        }
                    } else {
                        let action = val
                            .get("action")
                            .and_then(|v| v.as_str())
                            .unwrap_or("unknown");
                        let path = val
                            .get("path")
                            .or_else(|| val.get("params").and_then(|p| p.get("path")))
                            .and_then(|v| v.as_str())
                            .unwrap_or("");
                        list.push(CmdInfo {
                            action_name: action.to_string(),
                            target: path.to_string(),
                        });
                    }
                }
                start_pos = c_end_abs + 6;
            } else {
                break;
            }
        }
        list
    }

    let mut completed_actions = Vec::new();
    let mut failed_actions = Vec::new();
    let mut fixes_applied = Vec::new();
    let mut discoveries = Vec::new();

    let mut i = 0;
    while i < messages.len() {
        let assistant_msg = &messages[i];
        let user_msg = if i + 1 < messages.len() {
            Some(&messages[i + 1])
        } else {
            None
        };

        let cmd_str = if assistant_msg.role == "assistant" {
            extract_cmd_details(&assistant_msg.content)
        } else {
            Vec::new()
        };

        let (success, feedback) = if let Some(umsg) = user_msg {
            let content = &umsg.content;
            let success = content.contains("System Action Results:\nSuccess")
                || content.contains("\"success\":true");
            let mut summary = String::new();
            if let Some(pos) = content.find("System Action Results:\n") {
                let tail = &content[pos + 23..];
                if let Some(end_line) = tail.find('\n') {
                    summary = tail[..end_line].trim().to_string();
                }
            }
            if summary.is_empty() {
                summary = if success {
                    "succeeded".to_string()
                } else {
                    "failed".to_string()
                };
            }
            (success, summary)
        } else {
            (true, "pending".to_string())
        };

        for cmd in cmd_str {
            let name_lower = cmd.action_name.to_lowercase();
            let action_desc = if !cmd.target.is_empty() {
                format!("{} on {}", cmd.action_name, cmd.target)
            } else {
                cmd.action_name.clone()
            };

            if success {
                if name_lower.contains("install")
                    || name_lower.contains("write")
                    || name_lower.contains("repair")
                {
                    fixes_applied.push(format!("* Succeeded: {}", action_desc));
                } else {
                    completed_actions.push(format!("* Succeeded: {}", action_desc));
                }
            } else {
                failed_actions.push(format!("* Failed: {} due to {}", action_desc, feedback));
            }

            if success
                && (name_lower.contains("read")
                    || name_lower.contains("search")
                    || name_lower.contains("list"))
            {
                discoveries.push(format!("* Discovered path/details via {}", cmd.action_name));
            }
        }

        i += 2;
    }

    let mut state_block = String::new();
    state_block.push_str("Compressed Execution History\n\n");

    state_block.push_str("Completed Actions:\n");
    if completed_actions.is_empty() {
        state_block.push_str("* None\n");
    } else {
        for action in &completed_actions {
            state_block.push_str(&format!("{}\n", action));
        }
    }
    state_block.push_str("\n");

    state_block.push_str("Failed Actions:\n");
    if failed_actions.is_empty() {
        state_block.push_str("* None\n");
    } else {
        for action in &failed_actions {
            state_block.push_str(&format!("{}\n", action));
        }
    }
    state_block.push_str("\n");

    state_block.push_str("Fixes Applied:\n");
    if fixes_applied.is_empty() {
        state_block.push_str("* None\n");
    } else {
        for action in &fixes_applied {
            state_block.push_str(&format!("{}\n", action));
        }
    }
    state_block.push_str("\n");

    state_block.push_str("Current State:\n");
    if !failed_actions.is_empty() {
        state_block.push_str("* Encountered failures, currently attempting recovery steps.\n");
    } else if !completed_actions.is_empty() {
        state_block.push_str("* Previous actions succeeded. Ready to continue execution steps.\n");
    } else {
        state_block.push_str("* Initial request execution active.\n");
    }
    state_block.push_str("\n");

    state_block.push_str("Important Discoveries:\n");
    if discoveries.is_empty() {
        state_block.push_str("* None\n");
    } else {
        for disc in &discoveries {
            state_block.push_str(&format!("{}\n", disc));
        }
    }

    state_block
}

#[cfg(test)]
mod legacy_target_tests {
    use super::*;
    use crate::actions::{Action, FileOp};

    #[test]
    fn test_read_text_file_mapping() {
        let args = serde_json::json!({"path": "Cargo.toml"});
        let action = action_from_legacy_target("read_text_file", &args).unwrap();
        match action {
            Action::FileSystemOp { op, path, .. } => {
                assert_eq!(op, FileOp::Read);
                assert_eq!(path, "Cargo.toml");
            }
            _ => panic!("Expected FileSystemOp::Read"),
        }
    }

    #[test]
    fn test_flexible_file_arg_mapping() {
        let args = serde_json::json!({"file": "src/main.rs"});
        let action = action_from_legacy_target("read_file", &args).unwrap();
        match action {
            Action::FileSystemOp { op, path, .. } => {
                assert_eq!(op, FileOp::Read);
                assert_eq!(path, "src/main.rs");
            }
            _ => panic!("Expected FileSystemOp::Read"),
        }
    }

    #[test]
    fn test_safe_truncate_and_tail_utf8() {
        // Kannada text where each character is 3 bytes: 'ಹ' (0..3), 'ಲ' (3..6), 'ೋ' (6..9)
        let s = "ಹಲೋ";
        assert_eq!(safe_truncate_str(s, 0), "");
        assert_eq!(safe_truncate_str(s, 1), "");
        assert_eq!(safe_truncate_str(s, 2), "");
        assert_eq!(safe_truncate_str(s, 3), "ಹ");
        assert_eq!(safe_truncate_str(s, 5), "ಹ");
        assert_eq!(safe_truncate_str(s, 6), "ಹಲ");
        assert_eq!(safe_truncate_str(s, 9), "ಹಲೋ");
        assert_eq!(safe_truncate_str(s, 20), "ಹಲೋ");

        assert_eq!(safe_tail_str(s, 0), "");
        assert_eq!(safe_tail_str(s, 1), "");
        assert_eq!(safe_tail_str(s, 2), "");
        assert_eq!(safe_tail_str(s, 3), "ೋ");
        assert_eq!(safe_tail_str(s, 5), "ೋ");
        assert_eq!(safe_tail_str(s, 6), "ಲೋ");
        assert_eq!(safe_tail_str(s, 9), "ಹಲೋ");
        assert_eq!(safe_tail_str(s, 20), "ಹಲೋ");

        // 4-byte emoji
        let emoji_str = "abc🚀def";
        assert_eq!(safe_truncate_str(emoji_str, 4), "abc");
        assert_eq!(safe_truncate_str(emoji_str, 7), "abc🚀");
    }
}
