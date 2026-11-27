use super::{
    classify_error, expand_env, resolve_scope, secure_join, to_action_result, truncate_stderr,
    workspace_root, PsCommand,
};
use crate::actions::{
    Action, ActionCall, ActionResult, FileOp, FileScope, ProcessOpType, SystemInfoTarget,
    SystemRepairType,
};
use crate::command_router::CommandRouter;
use crate::input_simulator;
use crate::world_model::{
    EnrolledSession, EventPayload, JobInfo, JobStatus, SemanticEvent, TrustLevel, WorldModel,
};
use chrono::Utc;
use once_cell::sync::Lazy;
use parking_lot::{Mutex, RwLock};
use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};
use tokio::io::{AsyncBufReadExt, BufReader};
use windows::Win32::Foundation::{BOOL, HWND, LPARAM};
use windows::Win32::System::Console::{
    AttachConsole, FreeConsole, GetConsoleScreenBufferInfo, GetStdHandle,
    ReadConsoleOutputCharacterW, WriteConsoleInputW, CONSOLE_SCREEN_BUFFER_INFO, INPUT_RECORD,
    INPUT_RECORD_0, KEY_EVENT_RECORD, STD_OUTPUT_HANDLE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible, SetForegroundWindow,
};

pub(crate) async fn execute_browser_control(
    id: String,
    _cmd: &str,
    _selector: &Option<String>,
    _value: &Option<String>,
    _params: &Option<serde_json::Value>,
) -> ActionResult {
    ActionResult::error(
        id,
        "Browser control (PinchTab) has been removed from this build.".into(),
        None,
    )
}

// execute_browser removed — all browser ops now route through execute_browser_control via the BrowserControl hub

pub(crate) async fn execute_web_ai(
    id: String,
    action: &Action,
    _app: &tauri::AppHandle,
) -> ActionResult {
    match action {
        Action::WebSearch {
            query,
            deep_search,
            research_mode,
        } => {
            println!(
                "[WEB_SEARCH] Searching for: {} (deep_search={}, research_mode={})",
                query, deep_search, research_mode
            );

            let max_results = if *research_mode {
                60
            } else if *deep_search {
                20
            } else {
                5
            };

            let search_res = crate::web_ai::search_provider::search_multi_query(
                &[query.clone()],
                max_results,
                *deep_search,
                *research_mode,
                Some(_app),
            )
            .await;

            match search_res {
                Ok(results) => {
                    if results.is_empty() {
                        return ActionResult::success(
                            id,
                            "Web search returned 0 results.".to_string(),
                            None,
                        );
                    }

                    let message = crate::web_ai::search_provider::format_search_results(&results, query);
                    let sources: Vec<_> = results
                        .iter()
                        .map(|r| {
                            serde_json::json!({
                                "title": r.title,
                                "url": r.url,
                                "snippet": r.snippet.as_deref().unwrap_or_default()
                            })
                        })
                        .collect();

                    ActionResult {
                        id,
                        success: true,
                        message,
                        data: Some(serde_json::json!({
                            "query": query,
                            "results_count": results.len(),
                            "sources": sources,
                        })),
                        ..Default::default()
                    }
                }
                Err(e) => {
                    tracing::error!("Web Search failed: {}", e);
                    ActionResult::error(
                        id,
                        format!("Web Search failed: {}", e),
                        Some(e.to_string()),
                    )
                }
            }
        }
        _ => ActionResult::error(id, "Unsupported web action".into(), None),
    }
}
