// src-tauri/src/executor.rs
// Pure Execution Layer for Unified Dispatch Pipeline

use crate::actions::{Action, ActionCall, ActionResult};
use crate::agent::AgentProcessor;
use crate::command_router::CommandRouter;
use crate::input_simulator;

use crate::world_model::{
    EnrolledSession, EventPayload, JobInfo, JobStatus, SemanticEvent, TrustLevel, WorldModel,
};
use chrono::Utc;
use std::process::Stdio;
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, BufReader};

use tauri::{Emitter, Manager};
use windows::Win32::Foundation::{BOOL, HWND, LPARAM};
use windows::Win32::System::Console::{
    AttachConsole, FreeConsole, GetConsoleScreenBufferInfo, GetStdHandle,
    ReadConsoleOutputCharacterW, WriteConsoleInputW, CONSOLE_SCREEN_BUFFER_INFO, INPUT_RECORD,
    INPUT_RECORD_0, KEY_EVENT_RECORD, STD_OUTPUT_HANDLE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible, SetForegroundWindow,
};

use crate::actions::{
    FileOp, FileScope, HardwareTarget, ProcessOpType, SystemInfoTarget, SystemRepairType,
};
use crate::web_ai::{HttpFetcher, Reranker, WebSearcher};

pub mod browser;
pub mod command_interceptor;
pub mod rollback;
pub mod sandbox_policy;
pub mod sandboxed_launcher;
pub mod terminal;
pub mod uia;
use terminal::run_ps;
pub(crate) use terminal::{run_console_reader_internal, run_console_writer_internal};

use once_cell::sync::Lazy;
use parking_lot::{Mutex, RwLock};
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

static REPAIR_TIMERS: Lazy<RwLock<HashMap<SystemRepairType, Instant>>> =
    Lazy::new(|| RwLock::new(HashMap::new()));
static SERVICE_GUARD: Lazy<Mutex<Option<Instant>>> = Lazy::new(|| Mutex::new(None));

pub fn workspace_root() -> PathBuf {
    dirs::download_dir()
        .unwrap_or_else(|| dirs::home_dir().unwrap_or_else(|| PathBuf::from("C:\\")))
}

/// HELPER: Resolve FileScope to an absolute root path.
pub(crate) fn resolve_scope(scope: &FileScope) -> PathBuf {
    match scope {
        FileScope::Workspace => {
            let root = workspace_root();
            if !root.exists() {
                let _ = std::fs::create_dir_all(&root);
            }
            root
        }
        FileScope::Documents => {
            dirs::document_dir().unwrap_or_else(|| PathBuf::from("C:\\Users\\Public\\Documents"))
        }
        FileScope::Downloads => {
            dirs::download_dir().unwrap_or_else(|| PathBuf::from("C:\\Users\\Public\\Downloads"))
        }
        FileScope::Home => dirs::home_dir().unwrap_or_else(|| PathBuf::from("C:\\Users\\Public")),
        FileScope::Desktop => {
            dirs::desktop_dir().unwrap_or_else(|| PathBuf::from("C:\\Users\\Public\\Desktop"))
        }
        FileScope::Scratch => {
            if let Some(workspace) = crate::workspace::get_current_workspace() {
                workspace.scratch_root
            } else {
                workspace_root()
            }
        }
        FileScope::Unknown => workspace_root(),
    }
}

/// HELPER: Normalize and verify path within scope.
/// NEW: Strict Path Contract. Absolute paths from LLM are stripped of their roots/disks
/// and anchored to the determined root to prevent traversal/hallucination.
pub(crate) fn secure_join(
    workspace: &crate::workspace::Workspace,
    _scope: &FileScope,
    path: &str,
) -> Result<PathBuf, String> {
    let context = crate::path::PathContext::with_workspace(workspace);
    let resolved = crate::path::PathResolver::resolve(path, &context).map_err(|e| e.to_string())?;

    if resolved.trust_level == crate::path::TrustLevel::Restricted {
        return Err(format!(
            "Security: Access to restricted system path '{}' is denied.",
            path
        ));
    }

    Ok(resolved.utf8_path.into_std_path_buf())
}

/// HELPER: Resolve standard Windows environment variables in paths.
pub(crate) fn expand_env(path: &str) -> String {
    let mut clean_target = path.trim().to_string();

    if clean_target.starts_with('~') {
        if let Some(home) = dirs::home_dir() {
            clean_target = clean_target.replacen('~', &home.to_string_lossy(), 1);
        } else if let Ok(profile) = std::env::var("USERPROFILE") {
            clean_target = clean_target.replacen('~', &profile, 1);
        }
    }

    // Expand Windows environment variables: %VAR%
    if clean_target.contains('%') {
        let mut result = String::new();
        let mut last_idx = 0;
        let mut in_var = false;
        let chars: Vec<char> = clean_target.chars().collect();
        let mut i = 0;
        while i < chars.len() {
            if chars[i] == '%' {
                if in_var {
                    let var_name: String = chars[last_idx + 1..i].iter().collect();
                    if let Ok(val) = std::env::var(&var_name) {
                        result.push_str(&val);
                    } else if let Ok(val) = std::env::var(&var_name.to_uppercase()) {
                        result.push_str(&val);
                    } else {
                        result.push('%');
                        result.push_str(&var_name);
                        result.push('%');
                    }
                    in_var = false;
                } else {
                    last_idx = i;
                    in_var = true;
                }
            } else if !in_var {
                result.push(chars[i]);
            }
            i += 1;
        }
        if in_var {
            result.push('%');
            result.push_str(&chars[last_idx + 1..].iter().collect::<String>());
        }
        clean_target = result;
    }

    // Expand Unix/Shell-style environment variables: $VAR or ${VAR}
    if clean_target.contains('$') {
        if let Ok(profile) = std::env::var("USERPROFILE") {
            clean_target = clean_target.replace("$USERPROFILE", &profile);
            clean_target = clean_target.replace("${USERPROFILE}", &profile);
        }
        if let Ok(home) = std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")) {
            clean_target = clean_target.replace("$HOME", &home);
            clean_target = clean_target.replace("${HOME}", &home);
        }
        if let Ok(username) = std::env::var("USERNAME") {
            clean_target = clean_target.replace("$USERNAME", &username);
            clean_target = clean_target.replace("${USERNAME}", &username);
        }
    }

    clean_target
}

pub async fn execute(call: ActionCall, app: tauri::AppHandle) -> ActionResult {
    // Layer 3: Transactional Safety (Checkpoint & Rollback)
    let checkpoint_id = crate::executor::rollback::prepare(&call.action)
        .ok()
        .flatten();

    let app_clone = app.clone();
    let result =
        crate::retry_engine::run_with_recovery(call, |c| execute_internal(c, app_clone.clone()))
            .await;

    if result.success {
        if let Some(cid) = checkpoint_id {
            crate::executor::rollback::commit(&cid);
        }
    }

    result
}

/// Core execution logic (internal attempt).
pub async fn execute_internal(call: ActionCall, app: tauri::AppHandle) -> ActionResult {
    let id = call.id;
    let mut action = call.action;
    let router = CommandRouter::global();

    if matches!(
        &action,
        Action::WaitUntilProcessExists { .. }
            | Action::WaitUntilWindowExists { .. }
            | Action::WaitUntilFileExists { .. }
    ) {
        return execute_control_flow_waits(id, &action).await;
    }

    match &mut action {
        // --- The 6 Hubs (Hierarchical Meta-Tools) ---
        Action::SystemInfo { targets } => execute_system_info(id, targets.clone()).await,
        Action::SystemRepair { repair } => execute_system_repair(id, repair.clone()).await,
        Action::McpOp {
            server,
            tool,
            arguments,
            params,
        } => {
            let args_val = arguments
                .clone()
                .or(params.clone())
                .unwrap_or(serde_json::Value::Object(serde_json::Map::new()));

            let scoped = if tool.starts_with("mcp__") {
                tool.clone()
            } else if let Some(ref s) = server {
                format!("mcp__{}__{}", s, tool)
            } else {
                tool.clone()
            };

            let app_state = app.state::<tokio::sync::Mutex<crate::AppState>>();
            let guard = app_state.lock().await;

            let res = if let Some(route) = guard.mcp_registry.get_tool_route(&scoped) {
                guard
                    .mcp_registry
                    .call_mcp_tool_by_route(&route, args_val)
                    .await
            } else {
                guard.mcp_registry.call_mcp_tool(&scoped, args_val).await
            };

            match res {
                Ok(output) => ActionResult::success(id.clone(), output, None),
                Err(e) => {
                    let err_msg = format!("MCP Tool Execution Error: {}", e);
                    ActionResult::error(id.clone(), err_msg.clone(), Some(err_msg))
                }
            }
        }
        Action::SearchMcpTools { query } => {
            let app_state = app.state::<tokio::sync::Mutex<crate::AppState>>();
            let guard = app_state.lock().await;
            let matching_tools = guard.mcp_registry.filter_relevant_mcp_tools(&query).await;

            if matching_tools.is_empty() {
                ActionResult::success(
                    id.clone(),
                    format!("No MCP tools found matching query: '{}'", query),
                    None,
                )
            } else {
                let mut output_parts = Vec::new();
                output_parts.push(format!(
                    "[DISCOVERED MCP TOOL CONTRACTS (Query: '{}')]",
                    query
                ));
                for (scoped_name, tool) in matching_tools {
                    let desc = tool.description.as_deref().unwrap_or("No description");
                    let schema_str = serde_json::to_string(&tool.input_schema).unwrap_or_default();
                    output_parts.push(format!(
                        "- Scoped Tool ID: {}\n  Tool Name: {}\n  Description: {}\n  Input Schema: {}",
                        scoped_name, tool.name, desc, schema_str
                    ));
                }
                ActionResult::success(id.clone(), output_parts.join("\n\n"), None)
            }
        }
        Action::FileSystemOp {
            op,
            path,
            target_path,
            content,
            scope,
            start_line,
            end_line,
            target_content,
            replacement_content,
        } => {
            let state = app.state::<tokio::sync::Mutex<crate::AppState>>();
            let workspace = {
                let state_guard = state.lock().await;
                let ws = state_guard.active_workspace.read().unwrap().clone();
                ws
            };
            execute_filesystem_op(
                &workspace,
                id,
                op,
                path,
                target_path.clone(),
                content.clone(),
                scope.as_ref().unwrap_or(&FileScope::Workspace),
                *start_line,
                *end_line,
                target_content.clone(),
                replacement_content.clone(),
            )
            .await
        }
        Action::FileSystemCustomOp {
            op,
            path,
            target_path,
            content,
            scope,
        } => {
            let state = app.state::<tokio::sync::Mutex<crate::AppState>>();
            let workspace = {
                let state_guard = state.lock().await;
                let ws = state_guard.active_workspace.read().unwrap().clone();
                ws
            };
            execute_filesystem_custom_op(
                &workspace,
                id,
                op,
                path,
                target_path.clone(),
                content.clone(),
                scope.as_ref().unwrap_or(&FileScope::Workspace),
            )
            .await
        }
        Action::WriteMultipleFiles { files, scope } => {
            let state = app.state::<tokio::sync::Mutex<crate::AppState>>();
            let workspace = {
                let state_guard = state.lock().await;
                let ws = state_guard.active_workspace.read().unwrap().clone();
                ws
            };
            execute_write_multiple_files(
                &workspace,
                id,
                files.clone(),
                scope.as_ref().unwrap_or(&FileScope::Workspace),
            )
            .await
        }
        Action::ReplaceMultipleFiles { files, scope } => {
            let state = app.state::<tokio::sync::Mutex<crate::AppState>>();
            let workspace = {
                let state_guard = state.lock().await;
                let ws = state_guard.active_workspace.read().unwrap().clone();
                ws
            };
            execute_replace_multiple_files(
                &workspace,
                id,
                files.clone(),
                scope.as_ref().unwrap_or(&FileScope::Workspace),
            )
            .await
        }
        Action::AutoOrganizeDirectory { path, categories } => {
            execute_auto_organize(id, path.clone(), categories.clone()).await
        }
        Action::ProcessOp {
            op,
            name,
            pid,
            path,
            args,
        } => execute_process_op(id, op, name, pid, path, args).await,
        Action::ProcessCustomOp {
            op,
            name,
            pid,
            path,
            args,
        } => {
            execute_process_custom_op(
                id,
                op.clone(),
                name.clone(),
                *pid,
                path.clone(),
                args.clone(),
            )
            .await
        }
        Action::TerminalOp {
            op,
            command,
            tab_id,
            press_enter,
        } => {
            execute_terminal_op(
                id,
                op.clone(),
                command.clone(),
                tab_id.clone(),
                *press_enter,
                &app,
            )
            .await
        }
        Action::HardwareControl {
            target,
            value,
            enabled,
        } => execute_hardware_control(id, target, value, enabled).await,
        Action::BrowserControl {
            cmd,
            selector,
            value,
            params,
        } => execute_browser_control(id, cmd, selector, value, params).await,
        Action::ListTerminals => execute_list_terminals(&id, &app).await,
        Action::EnrollTerminal { pid } => {
            let world_model_arc = app.state::<Arc<tokio::sync::Mutex<WorldModel>>>();
            let mut world_model = world_model_arc.lock().await;
            world_model.enrolled_sessions.insert(
                *pid,
                EnrolledSession {
                    pid: *pid,
                    shell_type: "Auto-Discovered".into(),
                    trust_level: TrustLevel::Enrolled,
                    enrolled_at: Utc::now().timestamp(),
                    human_name: format!("Terminal PID {}", pid),
                    origin: "manual_enroll".into(),
                    parent_pid: None,
                    window_title: String::new(),
                    command_line: String::new(),
                    cwd: String::new(),
                    last_seen: Utc::now().timestamp(),
                    last_used: None,
                    last_buffer_tail: String::new(),
                    active: true,
                    working_score: 0,
                    command_history: Vec::new(),
                },
            );
            ActionResult::success(id, format!("Enrolled terminal PID {}", pid), None)
        }
        Action::CreateTerminalTab { shell, title } => {
            let _ = app.emit(
                "create-terminal-tab",
                serde_json::json!({
                    "shell": shell,
                    "title": title
                }),
            );
            ActionResult::success(id, "Requested new terminal tab creation".into(), None)
        }
        Action::TypeIntoTerminal {
            pid,
            text,
            press_enter,
        } => {
            let pid_str = pid.map(|p| p.to_string());
            if let Some(resolved_pid) = resolve_terminal_pid(pid_str.as_deref(), &app).await {
                execute_type_into_terminal(&id, resolved_pid, text.clone(), *press_enter, &app)
                    .await
            } else {
                ActionResult::error(id, "Could not resolve active terminal PID. Please start a terminal first or specify a PID explicitly.".into(), None)
            }
        }
        Action::TriageTerminals => execute_triage_terminals(&id, &app).await,
        Action::ReadTerminalBuffer { pid, lines, grep } => {
            let pid_str = pid.map(|p| p.to_string());
            if let Some(resolved_pid) = resolve_terminal_pid(pid_str.as_deref(), &app).await {
                execute_read_terminal_buffer(
                    &id,
                    resolved_pid,
                    lines.clone(),
                    grep.clone(),
                    Some(&app),
                )
                .await
            } else {
                ActionResult::error(id, "Could not resolve active terminal PID. Please start a terminal first or specify a PID explicitly.".into(), None)
            }
        }
        Action::CloseTerminal { pid, uuid } => {
            if let Some(ref u) = uuid {
                execute_kill_managed_process(&id, u.clone(), &app).await
            } else {
                let pid_str = pid.map(|p| p.to_string());
                if let Some(resolved_pid) = resolve_terminal_pid(pid_str.as_deref(), &app).await {
                    // Check if this resolved_pid belongs to a managed process
                    let supervisor = {
                        let state = app.state::<tokio::sync::Mutex<crate::AppState>>();
                        let state = state.lock().await;
                        state.process_supervisor.clone()
                    };
                    let snapshot = supervisor.snapshot().await;
                    let managed_uuid = snapshot
                        .iter()
                        .find(|p| p.pid == Some(resolved_pid))
                        .map(|p| p.uuid.clone());

                    if let Some(m_uuid) = managed_uuid {
                        execute_kill_managed_process(&id, m_uuid, &app).await
                    } else {
                        // Physical process kill
                        let router = CommandRouter::global();
                        match router.process.kill(resolved_pid) {
                            Ok(v) => ActionResult::success(
                                id.to_string(),
                                format!(
                                    "Successfully terminated physical terminal session (PID {})",
                                    resolved_pid
                                ),
                                Some(v),
                            ),
                            Err(err) => ActionResult::error(
                                id.to_string(),
                                format!(
                                    "Failed to terminate physical terminal (PID {}): {:?}",
                                    resolved_pid, err
                                ),
                                None,
                            ),
                        }
                    }
                } else {
                    ActionResult::error(
                    id,
                    "Could not resolve terminal session to close. Please specify a PID or UUID."
                        .into(),
                    None,
                )
                }
            }
        }
        Action::MemoryOp { op, key, value } => {
            let state = app.state::<tokio::sync::Mutex<crate::AppState>>();
            let db = {
                let st = state.lock().await;
                st.db.clone()
            };
            execute_memory_op(id, op, key.as_deref(), value.as_deref(), &db).await
        }
        Action::ScheduleTask {
            op,
            id: task_id,
            title,
            description,
            time,
            priority,
            situation,
            recurrence,
            new_time,
            reason,
        } => {
            execute_schedule_task(
                id,
                op,
                task_id.as_deref(),
                title.as_deref(),
                description.as_deref(),
                time.as_deref(),
                priority.as_deref(),
                situation.as_deref(),
                recurrence.as_deref(),
                new_time.as_deref(),
                reason.as_deref(),
                &app,
            )
            .await
        }
        Action::ValidateCommand { cmd_str, args, cwd } => {
            execute_validate_command(&id, &cmd_str, &args, cwd.as_deref()).await
        }
        Action::WorkspaceOp {
            op,
            path,
            snapshot_id,
        } => execute_workspace_op(&id, &op, &path, snapshot_id.as_deref()).await,
        Action::SpawnManagedProcess { cmd_str, args, cwd } => {
            execute_spawn_managed_process(&id, cmd_str.clone(), args.clone(), cwd.clone(), &app)
                .await
        }
        Action::WriteManagedProcessStdin {
            uuid,
            text,
            press_enter,
        } => {
            execute_write_managed_process_stdin(&id, uuid.clone(), text.clone(), *press_enter, &app)
                .await
        }
        Action::PauseManagedProcess { uuid } => {
            execute_pause_managed_process(&id, uuid.clone(), &app).await
        }
        Action::ResumeManagedProcess { uuid } => {
            execute_resume_managed_process(&id, uuid.clone(), &app).await
        }
        Action::KillManagedProcess { uuid } => {
            execute_kill_managed_process(&id, uuid.clone(), &app).await
        }
        Action::ListManagedProcesses => execute_list_managed_processes(&id, &app).await,

        // --- Core Agent & Communication ---
        Action::LlmQuery { .. }
        | Action::Chat { .. }
        | Action::StreamResponse { .. }
        | Action::Speak { .. } => execute_agent(id, &action, &app).await,

        Action::GenerateImage { .. } | Action::TakeScreenshot | Action::ToggleScreenRecording => {
            execute_agent(id, &action, &app).await
        }

        // --- Web & Network ---
        Action::WebSearch { .. } => execute_web_ai(id, &action, &app).await,
        Action::LocalRagSearch { .. } => execute_local_rag(id, &action).await,
        Action::CurrentSessionSearch { .. } => {
            execute_current_session_search(id, &action, &app).await
        }
        Action::SessionContentSearch { .. } => {
            execute_session_content_search(id, &action, &app).await
        }
        Action::ToolHistorySearch { .. } => execute_tool_history_search(id, &action, &app).await,
        Action::IndexWorkspace { .. } => execute_index_workspace(id, &action).await,

        // --- Dynamic Discovery (Small Prompt Architecture) ---
        Action::DiscoverTools { category } => execute_discover_tools(id, category.clone()).await,
        Action::GetToolSchema { tool_name } => execute_get_tool_schema(id, tool_name.clone()).await,
        Action::LoadSkillDocument { name } => execute_load_skill_document(id, name.clone()).await,
        Action::LoadAppTools { provider, app } => {
            execute_load_app_tools(id, provider.clone(), app.clone()).await
        }
        Action::SkillOp { op, name, content } => {
            execute_skill_op(id, op.clone(), name.clone(), content.clone()).await
        }

        // --- Execution & Automation Hub ---
        Action::ExecutePowerShell { .. }
        | Action::ExecuteBash { .. }
        | Action::ExecuteRustBinary { .. }
        | Action::RunWorkflow { .. }
        | Action::RunScript { .. }
        | Action::RunAsAdmin { .. }
        | Action::ModifyAndRun { .. } => execute_automation(id, &action, &app).await,

        // --- Dynamic Orchestration ---
        Action::SpawnWorkerTask(..) => execute_swarm(id, &action, &app).await,
        Action::SpawnWorkers { .. } => {
            ActionResult::success(id, "Swarm execution intercepted by lib.rs".into(), None)
        }

        // --- Pure In-Memory Canonical State Update ---
        Action::TaskStateUpdate {
            current_objective,
            completed_milestone,
            discovered_fact,
        } => {
            let mut parts = Vec::new();
            if let Some(ref obj) = current_objective {
                parts.push(format!("Objective: {}", obj));
            }
            if let Some(ref ms) = completed_milestone {
                parts.push(format!("Completed: {}", ms));
            }
            if let Some(ref f) = discovered_fact {
                parts.push(format!("Fact: {}", f));
            }
            let msg = if parts.is_empty() {
                "Task state updated".to_string()
            } else {
                parts.join(" | ")
            };
            ActionResult::success(id, msg, None)
        }

        // --- External App Connectors (v7) ---
        Action::ConnectorOp {
            connector_id,
            op,
            params,
        } => {
            let state = app.state::<tokio::sync::Mutex<crate::AppState>>();
            let state_lock = state.lock().await;
            let registry = state_lock.connector_registry.clone();

            let clean_op = op.trim();

            match registry
                .execute(connector_id, clean_op, params.clone())
                .await
            {
                Ok(data) => {
                    let output_text = if let Some(s) = data.as_str() {
                        s.to_string()
                    } else if data.is_null() {
                        "Connector action completed successfully with no output.".to_string()
                    } else {
                        serde_json::to_string_pretty(&data).unwrap_or_else(|_| "Connector action executed".into())
                    };
                    ActionResult::success(id, output_text, Some(data))
                }
                Err(e) => ActionResult::error(id, format!("Connector error: {}", e), None),
            }
        }
        Action::ConnectConnector { connector_id } => {
            let state = app.state::<tokio::sync::Mutex<crate::AppState>>();
            let registry = {
                let state_lock = state.lock().await;
                state_lock.connector_registry.clone()
            };

            match registry.connect(connector_id, app.clone()).await {
                Ok(_) => ActionResult::success(id, "Connection flow initiated".into(), None),
                Err(e) => {
                    ActionResult::error(id, format!("Connection initiation error: {}", e), None)
                }
            }
        }
        Action::GetMorningBrief => {
            let state = app.state::<tokio::sync::Mutex<crate::AppState>>();
            let registry = {
                let state_lock = state.lock().await;
                state_lock.connector_registry.clone()
            };

            match crate::workflows::get_morning_brief(registry).await {
                Ok(brief) => ActionResult::success(
                    id,
                    "Morning brief generated".into(),
                    Some(serde_json::to_value(brief).unwrap_or_default()),
                ),
                Err(e) => ActionResult::error(id, format!("Workflow error: {}", e), None),
            }
        }
        Action::ListConnectors => {
            let state = app.state::<tokio::sync::Mutex<crate::AppState>>();
            let state_lock = state.lock().await;
            let registry = state_lock.connector_registry.clone();
            let metadata = registry.list_metadata().await;
            ActionResult::success(
                id,
                "Successfully listed connector status".into(),
                Some(serde_json::to_value(metadata).unwrap_or_default()),
            )
        }
        Action::ListSkills => {
            let skills = crate::skill_registry::SkillRegistry::list();
            ActionResult::success(
                id,
                "Successfully listed available skills".into(),
                Some(serde_json::to_value(skills).unwrap_or_default()),
            )
        }

        Action::SaveUserMemory { content } => {
            let mut config = match crate::config::load_config() {
                Ok(c) => c,
                Err(e) => {
                    return ActionResult::error(
                        id,
                        format!("Failed to load config: {}", e),
                        Some(e.to_string()),
                    )
                }
            };
            let entry_id = uuid::Uuid::new_v4().to_string();
            let entry = crate::config::SystemNoteEntry {
                id: entry_id.clone(),
                content: content.clone(),
                created_at: chrono::Utc::now().to_rfc3339(),
            };
            config.settings.system_notes.push(entry);
            match crate::config::save_config(&config) {
                Ok(_) => ActionResult::success(
                    id,
                    format!("Saved memory entry successfully (ID: {}).", entry_id),
                    Some(serde_json::json!({ "id": entry_id, "content": content })),
                ),
                Err(e) => ActionResult::error(
                    id,
                    format!("Failed to save memory config: {}", e),
                    Some(e.to_string()),
                ),
            }
        }
        Action::UpdateUserMemory {
            id: entry_id,
            content,
        } => {
            let mut config = match crate::config::load_config() {
                Ok(c) => c,
                Err(e) => {
                    return ActionResult::error(
                        id,
                        format!("Failed to load config: {}", e),
                        Some(e.to_string()),
                    )
                }
            };
            let mut found = false;
            for note in &mut config.settings.system_notes {
                if note.id == *entry_id {
                    note.content = content.clone();
                    found = true;
                    break;
                }
            }
            if !found {
                return ActionResult::error(
                    id,
                    format!("Memory entry ID {} not found.", entry_id),
                    None,
                );
            }
            match crate::config::save_config(&config) {
                Ok(_) => ActionResult::success(
                    id,
                    format!("Updated memory entry (ID: {}) successfully.", entry_id),
                    Some(serde_json::json!({ "id": entry_id, "content": content })),
                ),
                Err(e) => ActionResult::error(
                    id,
                    format!("Failed to save memory config: {}", e),
                    Some(e.to_string()),
                ),
            }
        }
        Action::DeleteUserMemory { id: entry_id } => {
            let mut config = match crate::config::load_config() {
                Ok(c) => c,
                Err(e) => {
                    return ActionResult::error(
                        id,
                        format!("Failed to load config: {}", e),
                        Some(e.to_string()),
                    )
                }
            };
            let initial_len = config.settings.system_notes.len();
            config.settings.system_notes.retain(|n| n.id != *entry_id);
            if config.settings.system_notes.len() == initial_len {
                return ActionResult::error(
                    id,
                    format!("Memory entry ID {} not found.", entry_id),
                    None,
                );
            }
            match crate::config::save_config(&config) {
                Ok(_) => ActionResult::success(
                    id,
                    format!("Deleted memory entry (ID: {}) successfully.", entry_id),
                    Some(serde_json::json!({ "id": entry_id })),
                ),
                Err(e) => ActionResult::error(
                    id,
                    format!("Failed to save memory config: {}", e),
                    Some(e.to_string()),
                ),
            }
        }

        // --- Discord Actions ---
        Action::DiscordGetMe => {
            let discord = crate::discord::DiscordManager::new();
            match discord.get_me().await {
                Ok(data) => ActionResult::success(id, "Discord user profile retrieved".into(), Some(data)),
                Err(e) => ActionResult::error(id, format!("Discord get_me error: {}", e), Some(e)),
            }
        }
        Action::DiscordListGuilds => {
            let discord = crate::discord::DiscordManager::new();
            match discord.list_guilds().await {
                Ok(data) => ActionResult::success(id, "Discord guilds retrieved".into(), Some(data)),
                Err(e) => ActionResult::error(id, format!("Discord list_guilds error: {}", e), Some(e)),
            }
        }
        Action::DiscordListChannels { guild_id } => {
            let discord = crate::discord::DiscordManager::new();
            match discord.list_channels(guild_id).await {
                Ok(data) => ActionResult::success(id, "Discord channels retrieved".into(), Some(data)),
                Err(e) => ActionResult::error(id, format!("Discord list_channels error: {}", e), Some(e)),
            }
        }
        Action::DiscordReadMessages { channel_id, limit } => {
            let discord = crate::discord::DiscordManager::new();
            match discord.read_messages(channel_id, *limit).await {
                Ok(data) => ActionResult::success(id, "Discord messages retrieved".into(), Some(data)),
                Err(e) => ActionResult::error(id, format!("Discord read_messages error: {}", e), Some(e)),
            }
        }
        Action::DiscordSendMessage { channel_id, content, reply_to } => {
            let discord = crate::discord::DiscordManager::new();
            match discord.send_message(channel_id, content, reply_to.as_deref()).await {
                Ok(data) => ActionResult::success(id, "Discord message sent successfully".into(), Some(data)),
                Err(e) => ActionResult::error(id, format!("Discord send_message error: {}", e), Some(e)),
            }
        }
        Action::DiscordDeleteMessage { channel_id, message_id } => {
            let discord = crate::discord::DiscordManager::new();
            match discord.delete_message(channel_id, message_id).await {
                Ok(data) => ActionResult::success(id, "Discord message deleted successfully".into(), Some(data)),
                Err(e) => ActionResult::error(id, format!("Discord delete_message error: {}", e), Some(e)),
            }
        }
        Action::DiscordAddReaction { channel_id, message_id, emoji } => {
            let discord = crate::discord::DiscordManager::new();
            match discord.add_reaction(channel_id, message_id, emoji).await {
                Ok(data) => ActionResult::success(id, "Discord reaction added successfully".into(), Some(data)),
                Err(e) => ActionResult::error(id, format!("Discord add_reaction error: {}", e), Some(e)),
            }
        }
        Action::DiscordGetUserConnections => {
            let discord = crate::discord::DiscordManager::new();
            match discord.get_user_connections().await {
                Ok(data) => ActionResult::success(id, "Discord user connections retrieved".into(), Some(data)),
                Err(e) => ActionResult::error(id, format!("Discord get_user_connections error: {}", e), Some(e)),
            }
        }
        Action::DiscordGetUserProfile { user_id } => {
            let discord = crate::discord::DiscordManager::new();
            match discord.get_user_profile(user_id).await {
                Ok(data) => ActionResult::success(id, "Discord user profile retrieved".into(), Some(data)),
                Err(e) => ActionResult::error(id, format!("Discord get_user_profile error: {}", e), Some(e)),
            }
        }
        Action::DiscordGetChannelInfo { channel_id } => {
            let discord = crate::discord::DiscordManager::new();
            match discord.get_channel_info(channel_id).await {
                Ok(data) => ActionResult::success(id, "Discord channel info retrieved".into(), Some(data)),
                Err(e) => ActionResult::error(id, format!("Discord get_channel_info error: {}", e), Some(e)),
            }
        }
        Action::DiscordCreateDm { recipient_id } => {
            let discord = crate::discord::DiscordManager::new();
            match discord.create_dm(recipient_id).await {
                Ok(data) => ActionResult::success(id, "Discord DM conversation created".into(), Some(data)),
                Err(e) => ActionResult::error(id, format!("Discord create_dm error: {}", e), Some(e)),
            }
        }

        // --- Slack Actions ---
        Action::SlackSendMessage { channel_id, text, thread_ts } => {
            let slack = crate::slack::SlackManager::new();
            match slack.post_message(channel_id, text, thread_ts.as_deref()).await {
                Ok(data) => ActionResult::success(id, "Slack message posted successfully".into(), Some(data)),
                Err(e) => ActionResult::error(id, format!("Slack post_message error: {}", e), Some(e)),
            }
        }
        Action::SlackReadMessages { channel_id, limit } => {
            let slack = crate::slack::SlackManager::new();
            match slack.read_messages(channel_id, *limit).await {
                Ok(data) => ActionResult::success(id, "Slack messages retrieved".into(), Some(data)),
                Err(e) => ActionResult::error(id, format!("Slack read_messages error: {}", e), Some(e)),
            }
        }
        Action::SlackListChannels { types } => {
            let slack = crate::slack::SlackManager::new();
            match slack.list_channels(types.as_deref()).await {
                Ok(data) => ActionResult::success(id, "Slack channels retrieved".into(), Some(data)),
                Err(e) => ActionResult::error(id, format!("Slack list_channels error: {}", e), Some(e)),
            }
        }
        Action::SlackUploadFile { channels, file_path, title } => {
            let slack = crate::slack::SlackManager::new();
            match slack.upload_file(channels, file_path, title.as_deref()).await {
                Ok(data) => ActionResult::success(id, "Slack file uploaded successfully".into(), Some(data)),
                Err(e) => ActionResult::error(id, format!("Slack upload_file error: {}", e), Some(e)),
            }
        }


        _ => ActionResult {
            id,
            success: false,
            message: "Action not yet implemented in Meta-Tool architecture".into(),
            ..Default::default()
        },
    }
}

#[derive(Debug)]
pub(crate) enum PsCommand {
    Static(&'static str),
    Json { cmd: String, field: String },
}

async fn execute_agent(id: String, action: &Action, app: &tauri::AppHandle) -> ActionResult {
    match action {
        Action::Speak { text } => {
            if let Err(e) =
                crate::speak_text_with_global_tts_settings_from_app(app, text.clone(), None).await
            {
                return ActionResult::error(id, "TTS failed".into(), Some(e));
            }
            ActionResult::success(id, "Vocalized response".into(), None)
        }
        Action::GenerateImage {
            prompt,
            negative_prompt,
            width,
            height,
            steps,
            guidance,
            model,
        } => {
            let mut args = serde_json::json!({ "prompt": prompt });
            if let Some(np) = negative_prompt {
                args["negative_prompt"] = serde_json::json!(np);
            }
            if let Some(w) = width {
                args["width"] = serde_json::json!(w);
            }
            if let Some(h) = height {
                args["height"] = serde_json::json!(h);
            }
            if let Some(s) = steps {
                args["steps"] = serde_json::json!(s);
            }
            if let Some(g) = guidance {
                args["guidance"] = serde_json::json!(g);
            }
            if let Some(m) = model {
                args["model"] = serde_json::json!(m);
            }

            let res = crate::command_router::CommandRouter::global()
                .execute_command(app.clone(), "image.generate".into(), args)
                .await;

            match res {
                Ok(data) => ActionResult::success(id, "Image generated".into(), Some(data)),
                Err(e) => ActionResult::error(id, format!("Image generation failed: {}", e), None),
            }
        }
        Action::TakeScreenshot => {
            let script = r#"Add-Type -AssemblyName System.Windows.Forms; [System.Windows.Forms.Screen]::PrimaryScreen.Bounds.Size; $bitmap = New-Object System.Drawing.Bitmap([System.Windows.Forms.Screen]::PrimaryScreen.Bounds.Width, [System.Windows.Forms.Screen]::PrimaryScreen.Bounds.Height); $graphics = [System.Drawing.Graphics]::FromImage($bitmap); $graphics.CopyFromScreen(0,0,0,0, $bitmap.Size); $bitmap.Save("screenshot.png")"#;
            let res = run_ps(PsCommand::Static(script)).await;
            to_action_result(id, res)
        }
        _ => ActionResult::error(
            id,
            "Core agent action not fully migrated".into(),
            Some("Not Implemented".into()),
        ),
    }
}

// ============================================================================
// THE 6 HUB EXECUTORS
// ============================================================================

async fn execute_system_info(id: String, targets: Vec<SystemInfoTarget>) -> ActionResult {
    let mut results = HashMap::new();
    let mut errors = Vec::new();

    for target in targets {
        let res = match target {
            SystemInfoTarget::Cpu => tokio::task::spawn_blocking(|| CommandRouter::global().system_info.cpu()).await.unwrap_or(Err(crate::command_router::CommandError::ExecutionFailed("Spawn failed".into()))),
            SystemInfoTarget::Memory => tokio::task::spawn_blocking(|| CommandRouter::global().system_info.memory()).await.unwrap_or(Err(crate::command_router::CommandError::ExecutionFailed("Spawn failed".into()))),
            SystemInfoTarget::Disk => tokio::task::spawn_blocking(|| CommandRouter::global().system_info.disk()).await.unwrap_or(Err(crate::command_router::CommandError::ExecutionFailed("Spawn failed".into()))),
            SystemInfoTarget::Network => tokio::task::spawn_blocking(|| CommandRouter::global().system_info.uptime()).await.unwrap_or(Err(crate::command_router::CommandError::ExecutionFailed("Spawn failed".into()))),
            SystemInfoTarget::Uptime => tokio::task::spawn_blocking(|| CommandRouter::global().system_info.uptime()).await.unwrap_or(Err(crate::command_router::CommandError::ExecutionFailed("Spawn failed".into()))),
            SystemInfoTarget::Battery => tokio::task::spawn_blocking(|| CommandRouter::global().system_info.battery()).await.unwrap_or(Err(crate::command_router::CommandError::ExecutionFailed("Spawn failed".into()))),
            SystemInfoTarget::OsVersion => tokio::task::spawn_blocking(|| CommandRouter::global().system_info.os_version()).await.unwrap_or(Err(crate::command_router::CommandError::ExecutionFailed("Spawn failed".into()))),
            SystemInfoTarget::Hostname => tokio::task::spawn_blocking(|| CommandRouter::global().system_info.hostname()).await.unwrap_or(Err(crate::command_router::CommandError::ExecutionFailed("Spawn failed".into()))),
            SystemInfoTarget::Locale => run_ps(PsCommand::Json { cmd: "Get-Culture | Select-Object Name, DisplayName | ConvertTo-Json".into(), field: "locale".into() }).await,
            SystemInfoTarget::FreeSpace => run_ps(PsCommand::Json { cmd: "Get-CimInstance Win32_LogicalDisk | Select-Object DeviceID, FreeSpace, Size | ConvertTo-Json".into(), field: "drives".into() }).await,
            SystemInfoTarget::Health => run_ps(PsCommand::Json { cmd: "Get-PhysicalDisk | Select-Object DeviceID, FriendlyName, OperationalStatus, HealthStatus | ConvertTo-Json".into(), field: "disks".into() }).await,
            SystemInfoTarget::ProcessInfo => run_ps(PsCommand::Json { cmd: "Get-Process | Select-Object Id, ProcessName, CPU, WorkingSet | ConvertTo-Json".into(), field: "process".into() }).await,
            SystemInfoTarget::Gpu => run_ps(PsCommand::Json { cmd: "Get-CimInstance Win32_VideoController | Select-Object Name, AdapterRAM, DriverVersion | ConvertTo-Json".into(), field: "gpu".into() }).await,
            SystemInfoTarget::User => tokio::task::spawn_blocking(|| CommandRouter::global().system_info.user()).await.unwrap_or(Err(crate::command_router::CommandError::ExecutionFailed("Spawn failed".into()))),
            SystemInfoTarget::Unknown => continue,
            _ => run_ps(PsCommand::Json { cmd: "(Get-CimInstance Win32_Processor).LoadPercentage".into(), field: "load".into() }).await,
        };

        match res {
            Ok(val) => {
                results.insert(format!("{:?}", target), val);
            }
            Err(e) => {
                errors.push(format!("{:?}: {}", target, e));
            }
        }
    }

    let is_success = errors.is_empty() && !results.is_empty();
    let data_val = serde_json::to_value(&results).unwrap_or_default();
    let raw_log =
        serde_json::to_string_pretty(&data_val).unwrap_or_else(|_| format!("{:?}", results));

    ActionResult {
        id,
        success: is_success,
        message: if errors.is_empty() {
            raw_log
        } else {
            format!(
                "System info partial failure:\n{}\n\nErrors: {}",
                raw_log,
                errors.join(", ")
            )
        },
        data: Some(data_val),
        error: if !is_success {
            Some(if results.is_empty() {
                "All targets failed".into()
            } else {
                format!("Failed targets: {}", errors.join("; "))
            })
        } else {
            None
        },
        ..Default::default()
    }
}

async fn execute_system_repair(id: String, repair: SystemRepairType) -> ActionResult {
    // SECURITY: Per-Type Debouncing (Selective Rate-Limiting)
    {
        let mut timers = REPAIR_TIMERS.write();
        if let Some(last) = timers.get(&repair) {
            if last.elapsed() < Duration::from_secs(10) {
                return ActionResult {
                    id,
                    success: false,
                    message: format!("Repair {:?} rate limited (cooldown: 10s)", repair),
                    error: Some("RateLimit".into()),
                    retryable: true,
                    ..Default::default()
                };
            }
        }
        timers.insert(repair.clone(), Instant::now());
    }

    // SECURITY: Static Commands Only (Hardened against Injection)
    let cmd = match repair {
        SystemRepairType::FlushDns => "ipconfig /flushdns",
        SystemRepairType::RenewIp => "ipconfig /renew",
        SystemRepairType::RestartNetworkService => "net stop 'Netman'; net start 'Netman'",
        SystemRepairType::RestartAudioService => "Restart-Service 'Audiosrv' -Force",
        SystemRepairType::ResetBrightnessAuto => "(Get-WmiObject -Namespace root/WMI -ClassName WmiMonitorBrightnessMethods).WmiSetBrightness(1, 50)",
        _ => "echo 'No static command defined for this repair'",
    };

    let res = run_ps(PsCommand::Static(cmd)).await;
    to_action_result(id, res)
}

async fn execute_filesystem_op(
    workspace: &crate::workspace::Workspace,
    id: String,
    op: &FileOp,
    path: &str,
    target_path: Option<String>,
    content: Option<String>,
    scope: &FileScope,
    start_line: Option<usize>,
    end_line: Option<usize>,
    target_content: Option<String>,
    replacement_content: Option<String>,
) -> ActionResult {
    let resolved_scope = scope.clone();
    let path_str = path.to_string();
    let target_path_clone = target_path.clone();
    let content_clone = content.clone();
    let target_content_clone = target_content.clone();
    let replacement_content_clone = replacement_content.clone();
    let op_clone = op.clone();

    let workspace_clone = workspace.clone();
    let res = tokio::task::spawn_blocking(move || {
        let router = CommandRouter::global();
        let final_path = match secure_join(&workspace_clone, &resolved_scope, &path_str) {
            Ok(p) => p,
            Err(e) => return Err(crate::command_router::CommandError::ExecutionFailed(e)),
        };
        let final_path_str = final_path.to_string_lossy();

        match op_clone {
            FileOp::Read => {
                if start_line.is_some() || end_line.is_some() {
                    router.files.read_lines(&final_path_str, start_line, end_line)
                } else {
                    router.files.read_string(&final_path_str)
                }
            }
            FileOp::Write => router.files.write_string(
                &final_path_str,
                content_clone.as_deref().unwrap_or_default(),
            ),
            FileOp::Replace => {
                let target = target_content_clone
                    .as_deref()
                    .or(content_clone.as_deref())
                    .unwrap_or_default();
                let replacement = replacement_content_clone
                    .as_deref()
                    .unwrap_or_default();
                router.files.replace_content(
                    &final_path_str,
                    target,
                    replacement,
                    start_line,
                    end_line,
                )
            }
            FileOp::Append => router.files.append_string(
                &final_path_str,
                content_clone.as_deref().unwrap_or_default(),
            ),
            FileOp::List => router.files.list_dir(&final_path_str),
            FileOp::Delete => router.files.delete(&final_path_str),
            FileOp::Metadata => router.files.get_metadata(&final_path_str),
            FileOp::Tree => router.files.list_tree(&final_path_str, Some(3)),
            FileOp::Create => router.files.create(&final_path_str),
            FileOp::CreateDirectory => router.files.create_dir(&final_path_str),
            FileOp::Exists => router.files.exists(&final_path_str),
            FileOp::Touch => router.files.touch(&final_path_str),
            FileOp::CalculateHash => router.files.calculate_hash(&final_path_str),
            FileOp::Archive => {
                if let Some(ref target) = target_path_clone {
                    let final_target = match secure_join(&workspace_clone, &resolved_scope, target)
                    {
                        Ok(p) => p,
                        Err(e) => {
                            return Err(crate::command_router::CommandError::ExecutionFailed(e))
                        }
                    };
                    router
                        .files
                        .archive(&final_path_str, &final_target.to_string_lossy())
                } else {
                    Err(crate::command_router::CommandError::ExecutionFailed(
                        "Missing target_path for Archive".into(),
                    ))
                }
            }
            FileOp::Extract => {
                if let Some(ref target) = target_path_clone {
                    let final_target = match secure_join(&workspace_clone, &resolved_scope, target)
                    {
                        Ok(p) => p,
                        Err(e) => {
                            return Err(crate::command_router::CommandError::ExecutionFailed(e))
                        }
                    };
                    router
                        .files
                        .extract(&final_path_str, &final_target.to_string_lossy())
                } else {
                    Err(crate::command_router::CommandError::ExecutionFailed(
                        "Missing target_path for Extract".into(),
                    ))
                }
            }
            FileOp::GetPermissions => router.files.get_permissions(&final_path_str),
            FileOp::DiskSpace => router.files.disk_space(&final_path_str),
            FileOp::Search | FileOp::FindRegex => {
                let query = content_clone.as_deref().unwrap_or("*");
                if query == "*" || query.is_empty() {
                    router.files.search(query, &final_path_str)
                } else {
                    let p = std::path::Path::new(&*final_path_str);
                    if p.is_dir() {
                        router.files.code_search(&final_path_str, query, None, true, 50)
                    } else {
                        router.files.search(query, &final_path_str)
                    }
                }
            }

            FileOp::Move | FileOp::Copy | FileOp::Rename => {
                if let Some(ref target) = target_path_clone {
                    let final_target = match secure_join(&workspace_clone, &resolved_scope, target)
                    {
                        Ok(p) => p,
                        Err(e) => {
                            return Err(crate::command_router::CommandError::ExecutionFailed(e))
                        }
                    };
                    let target_str = final_target.to_string_lossy();
                    match op_clone {
                        FileOp::Move | FileOp::Rename => {
                            router.files.move_file(&final_path_str, &target_str)
                        }
                        FileOp::Copy => router.files.copy_file(&final_path_str, &target_str),
                        _ => unreachable!(),
                    }
                } else {
                    Err(crate::command_router::CommandError::ExecutionFailed(
                        "Missing target_path for Move/Copy".into(),
                    ))
                }
            }
            _ => Err(crate::command_router::CommandError::ExecutionFailed(
                "Operation not implemented".into(),
            )),
        }
    })
    .await
    .map_err(|e| crate::command_router::CommandError::ExecutionFailed(e.to_string()))
    .flatten();

    to_action_result(id, res)
}

async fn execute_filesystem_custom_op(
    workspace: &crate::workspace::Workspace,
    id: String,
    op: &str,
    path: &str,
    target_path: Option<String>,
    content: Option<String>,
    scope: &FileScope,
) -> ActionResult {
    let resolved_scope = scope.clone();
    let path_str = path.to_string();
    let op_str = op.to_string();

    let workspace_clone = workspace.clone();
    let res = tokio::task::spawn_blocking(move || {
        let final_path = match secure_join(&workspace_clone, &resolved_scope, &path_str) {
            Ok(p) => p,
            Err(e) => return Err(crate::command_router::CommandError::ExecutionFailed(e)),
        };
        let workspace_path = workspace_clone.resolve_path(&resolved_scope);
        let ps_command = format!("{} -Path '{}'", op_str, final_path.to_string_lossy());
        let mut cmd = std::process::Command::new("powershell.exe");
        cmd.args(["-NoProfile", "-NonInteractive", "-Command", &ps_command]);
        cmd.current_dir(&workspace_path);
        match cmd.output() {
            Ok(output) => {
                let success = output.status.success();
                let stdout = String::from_utf8_lossy(&output.stdout).to_string();
                let stderr = String::from_utf8_lossy(&output.stderr).to_string();
                if success {
                    Ok(serde_json::json!({ "stdout": stdout }))
                } else {
                    Err(crate::command_router::CommandError::ExecutionFailed(
                        format!("Custom file op failed: {}\nStderr: {}", stdout, stderr),
                    ))
                }
            }
            Err(e) => Err(crate::command_router::CommandError::ExecutionFailed(
                format!("Failed to spawn custom file op process: {}", e),
            )),
        }
    })
    .await
    .map_err(|e| crate::command_router::CommandError::ExecutionFailed(e.to_string()))
    .flatten();

    to_action_result(id, res)
}

async fn execute_process_op(
    id: String,
    op: &ProcessOpType,
    name: &Option<String>,
    pid: &Option<u32>,
    path: &Option<String>,
    args: &Option<Vec<String>>,
) -> ActionResult {
    let op_clone = op.clone();
    let name_clone = name.clone();
    let pid_clone = pid.clone();
    let path_clone = path.as_ref().map(|p| expand_env(p));
    let args_clone = args
        .as_ref()
        .map(|list| list.iter().map(|arg| expand_env(arg)).collect::<Vec<_>>());

    let res = tokio::task::spawn_blocking(move || {
        let router = CommandRouter::global();
        match op_clone {
            ProcessOpType::List => router.process.list(),
            ProcessOpType::ListServices => router.services.list(),
            ProcessOpType::Launch => {
                if let Some(p) = path_clone {
                    router
                        .app
                        .launch(&p, args_clone.as_ref().map(|a| a.join(" ")).as_deref())
                } else {
                    Err(crate::command_router::CommandError::ExecutionFailed(
                        "Missing path for launch".into(),
                    ))
                }
            }
            ProcessOpType::Kill => {
                if let Some(p) = pid_clone {
                    router.process.kill(p)
                } else if let Some(n) = name_clone {
                    router.process.kill_by_name(&n)
                } else {
                    Err(crate::command_router::CommandError::ExecutionFailed(
                        "Missing PID or Name for Kill".into(),
                    ))
                }
            }
            ProcessOpType::StartService => {
                if let Some(n) = name_clone {
                    router.services.start(&n)
                } else {
                    Err(crate::command_router::CommandError::ExecutionFailed(
                        "Missing service name".into(),
                    ))
                }
            }
            ProcessOpType::StopService => {
                if let Some(n) = name_clone {
                    router.services.stop(&n)
                } else {
                    Err(crate::command_router::CommandError::ExecutionFailed(
                        "Missing service name".into(),
                    ))
                }
            }
            _ => Err(crate::command_router::CommandError::ExecutionFailed(
                "Operation not implemented".into(),
            )),
        }
    })
    .await
    .map_err(|e| crate::command_router::CommandError::ExecutionFailed(e.to_string()))
    .flatten();

    to_action_result(id, res)
}

async fn execute_process_custom_op(
    id: String,
    op: String,
    name: Option<String>,
    pid: Option<u32>,
    path: Option<String>,
    args: Option<Vec<String>>,
) -> ActionResult {
    let op_str = op.clone();
    let name_clone = name.clone();
    let pid_clone = pid.clone();
    let path_clone = path.as_ref().map(|p| expand_env(p));
    let args_clone = args
        .as_ref()
        .map(|list| list.iter().map(|arg| expand_env(arg)).collect::<Vec<_>>());

    let res = tokio::task::spawn_blocking(move || {
        let router = CommandRouter::global();
        match op_str.to_lowercase().as_str() {
            "status" => {
                // Return generic running status inside process supervisor
                if let Some(p) = pid_clone {
                    router.process.get_process_info(p)
                } else {
                    Err(crate::command_router::CommandError::ExecutionFailed(
                        "Missing PID for status query".into(),
                    ))
                }
            }
            "launch_admin" | "admin" => {
                if let Some(p) = path_clone {
                    router
                        .app
                        .launch_admin(&p, args_clone.as_ref().map(|a| a.join(" ")).as_deref())
                } else {
                    Err(crate::command_router::CommandError::ExecutionFailed(
                        "Missing path for admin launch".into(),
                    ))
                }
            }
            "open" => {
                if let Some(p) = path_clone.or(name_clone) {
                    router.app.open(&p)
                } else {
                    Err(crate::command_router::CommandError::ExecutionFailed(
                        "Missing target path for open".into(),
                    ))
                }
            }
            "read_clipboard" | "clipboard_read" => {
                Ok(serde_json::json!({ "clipboard": router.app.read_clipboard() }))
            }
            "write_clipboard" | "clipboard_write" => {
                let txt = path_clone
                    .or(name_clone)
                    .or_else(|| args_clone.as_ref().map(|a| a.join(" ")));
                if let Some(t) = txt {
                    router.app.write_clipboard(&t)
                } else {
                    Err(crate::command_router::CommandError::ExecutionFailed(
                        "Missing text for write_clipboard".into(),
                    ))
                }
            }
            other => Err(crate::command_router::CommandError::ExecutionFailed(
                format!(
                    "Custom process action '{}' is not supported on this host.",
                    other
                ),
            )),
        }
    })
    .await
    .map_err(|e| crate::command_router::CommandError::ExecutionFailed(e.to_string()))
    .flatten();

    to_action_result(id, res)
}

async fn execute_hardware_control(
    id: String,
    target: &HardwareTarget,
    value: &Option<i32>,
    enabled: &Option<bool>,
) -> ActionResult {
    let target_clone = target.clone();
    let value_clone = value.clone();
    let enabled_clone = enabled.clone();

    let res = tokio::task::spawn_blocking(move || {
        let router = CommandRouter::global();
        match target_clone {
            HardwareTarget::Volume => {
                if let Some(v) = value_clone {
                    router.set_volume(v as f32)
                } else {
                    Err(crate::command_router::CommandError::MissingArg(
                        "volume value".into(),
                    ))
                }
            }
            HardwareTarget::Mute => router.toggle_mute(),
            HardwareTarget::Brightness => {
                if let Some(v) = value_clone {
                    router.set_brightness(v as u8)
                } else {
                    Err(crate::command_router::CommandError::MissingArg(
                        "brightness value".into(),
                    ))
                }
            }
            HardwareTarget::Wifi => router.toggle_wifi(enabled_clone.unwrap_or(true)),
            HardwareTarget::Bluetooth => router.toggle_bluetooth(enabled_clone.unwrap_or(true)),
            _ => Err(crate::command_router::CommandError::ExecutionFailed(
                "Hardware target not implemented".into(),
            )),
        }
    })
    .await
    .map_err(|e| crate::command_router::CommandError::ExecutionFailed(e.to_string()))
    .flatten();

    to_action_result(id, res)
}
pub(crate) async fn execute_browser_control(
    id: String,
    cmd: &str,
    selector: &Option<String>,
    value: &Option<String>,
    params: &Option<serde_json::Value>,
) -> ActionResult {
    browser::execute_browser_control(id, cmd, selector, value, params).await
}

async fn execute_control_flow_waits(id: String, action: &Action) -> ActionResult {
    let router = CommandRouter::global();
    match action {
        Action::WaitUntilProcessExists {
            process_name,
            timeout_ms,
        } => {
            let start = Instant::now();
            let mut found = false;
            let process_name_clone = process_name.clone();

            while start.elapsed().as_millis() < *timeout_ms as u128 {
                let name_to_check = process_name_clone.clone();
                let list_res =
                    tokio::task::spawn_blocking(move || CommandRouter::global().process.list())
                        .await
                        .unwrap_or(Err(crate::command_router::CommandError::ExecutionFailed(
                            "Spawn blocking failed".into(),
                        )));

                if list_res
                    .unwrap_or_default()
                    .as_array()
                    .map(|a| a.iter().any(|p| p.as_str() == Some(&name_to_check)))
                    .unwrap_or(false)
                {
                    found = true;
                    break;
                }
                tokio::time::sleep(Duration::from_millis(500)).await;
            }
            ActionResult {
                id,
                success: found,
                message: if found {
                    "Process found".into()
                } else {
                    "Timed out".into()
                },
                ..Default::default()
            }
        }
        Action::WaitUntilWindowExists {
            window_title,
            timeout_ms,
        } => {
            let start = Instant::now();
            let mut found = false;
            let window_title_clone = window_title.clone();

            while start.elapsed().as_millis() < *timeout_ms as u128 {
                if crate::command_router::WindowController::find_window_by_title(
                    &window_title_clone,
                )
                .is_some()
                {
                    found = true;
                    break;
                }
                tokio::time::sleep(Duration::from_millis(500)).await;
            }
            ActionResult {
                id,
                success: found,
                message: if found {
                    "Window found".into()
                } else {
                    "Timed out waiting for window".into()
                },
                ..Default::default()
            }
        }
        Action::WaitUntilFileExists {
            file_path,
            timeout_ms,
        } => {
            let start = Instant::now();
            let mut found = false;
            let expanded_path = expand_env(file_path);

            while start.elapsed().as_millis() < *timeout_ms as u128 {
                if std::path::Path::new(&expanded_path).exists() {
                    found = true;
                    break;
                }
                tokio::time::sleep(Duration::from_millis(500)).await;
            }
            ActionResult {
                id,
                success: found,
                message: if found {
                    "File found".into()
                } else {
                    "Timed out waiting for file".into()
                },
                ..Default::default()
            }
        }
        _ => ActionResult {
            id,
            success: false,
            message: "Wait not implemented".into(),
            ..Default::default()
        },
    }
}
pub(crate) async fn execute_discover_tools(
    id: String,
    category: Option<crate::actions::ActionCategory>,
) -> ActionResult {
    terminal::execute_discover_tools(id, category).await
}
pub(crate) async fn execute_get_tool_schema(id: String, tool_name: String) -> ActionResult {
    terminal::execute_get_tool_schema(id, tool_name).await
}
pub(crate) async fn execute_load_skill_document(id: String, name: String) -> ActionResult {
    terminal::execute_load_skill_document(id, name).await
}
pub(crate) async fn execute_load_app_tools(id: String, provider: String, app: String) -> ActionResult {
    terminal::execute_load_app_tools(id, provider, app).await
}
pub(crate) async fn execute_skill_op(
    id: String,
    op: String,
    name: Option<String>,
    content: Option<String>,
) -> ActionResult {
    terminal::execute_skill_op(id, op, name, content).await
}
pub(crate) async fn execute_automation(
    id: String,
    action: &Action,
    app: &tauri::AppHandle,
) -> ActionResult {
    terminal::execute_automation(id, action, app).await
}
pub(crate) async fn execute_web_ai(
    id: String,
    action: &Action,
    _app: &tauri::AppHandle,
) -> ActionResult {
    browser::execute_web_ai(id, action, _app).await
}

async fn execute_swarm(id: String, action: &Action, _app: &tauri::AppHandle) -> ActionResult {
    // SpawnWorkerTask is handled by the dynamic orchestrator in lib.rs.
    // This executor path is a fallback for direct dispatch (not typical).
    ActionResult::error(
        id,
        "Worker tasks are handled by the dynamic orchestrator, not the executor.".into(),
        Some("Use TaskOrchestrator::run_workers instead".into()),
    )
}

async fn execute_local_rag(id: String, action: &Action) -> ActionResult {
    match action {
        Action::LocalRagSearch { query } => {
            println!("[LOCAL_RAG] Searching for: {}", query);

            let engine_lock = crate::rag_engine::RAG_ENGINE.lock().unwrap();
            let engine = match engine_lock.as_ref() {
                Some(e) => e,
                None => {
                    return ActionResult::error(
                        id,
                        "RAG Engine is not initialized.".to_string(),
                        None,
                    )
                }
            };

            let query_embed = match engine.embedder.embed_text(query) {
                Ok(emb) => emb,
                Err(e) => {
                    return ActionResult::error(id, format!("Failed to embed query: {}", e), None)
                }
            };

            let results = match engine.vector_store.search(&query_embed, 5) {
                Ok(res) => res,
                Err(e) => {
                    return ActionResult::error(
                        id,
                        format!("Failed to search vector store: {}", e),
                        None,
                    )
                }
            };

            if results.is_empty() {
                return ActionResult::error(
                    id,
                    format!(
                        "I searched local files but found no matches for '{}'.",
                        query
                    ),
                    None,
                );
            }

            let mut context_text = String::new();
            for res in results {
                context_text.push_str(&format!(
                    "\n--- Source: {} ---\n{}\n",
                    res.record.source_id, res.record.text
                ));
            }

            ActionResult::success(
                id,
                "Local RAG search successful".to_string(),
                Some(serde_json::json!({ "context": context_text })),
            )
        }
        _ => ActionResult::error(id, "Unsupported Local RAG action".into(), None),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchFocus {
    Last(usize),
    First(usize),
    All,
}

impl SearchFocus {
    pub fn from_str(s: &str) -> Self {
        let clean = s.to_lowercase();

        let count = if let Ok(parsed) = clean
            .chars()
            .filter(|c| c.is_ascii_digit())
            .collect::<String>()
            .parse::<usize>()
        {
            parsed
        } else if clean.contains("session") && !clean.contains("sessions") {
            1
        } else {
            10
        };

        if clean.contains("last") {
            SearchFocus::Last(count)
        } else if clean.contains("first") {
            SearchFocus::First(count)
        } else {
            SearchFocus::All
        }
    }
}

#[derive(serde::Serialize)]
pub struct SessionSearchResult {
    pub session_id: String,
    pub session_name: String,
    pub created_at: String,
    pub score: f32,
    pub chunk: String,
}

async fn execute_current_session_search(
    id: String,
    action: &Action,
    app: &tauri::AppHandle,
) -> ActionResult {
    match action {
        Action::CurrentSessionSearch { query, limit } => {
            println!("[CURRENT_SESSION_SEARCH] Searching for: {}", query);

            use tauri::Manager;
            let state = app.state::<tokio::sync::Mutex<crate::AppState>>();
            let state_guard = state.lock().await;
            let active_session_id = state_guard.active_session_id.clone();

            let engine_lock = crate::rag_engine::RAG_ENGINE.lock().unwrap();
            let engine = match engine_lock.as_ref() {
                Some(e) => e,
                None => {
                    return ActionResult::error(
                        id,
                        "RAG Engine is not initialized.".to_string(),
                        None,
                    )
                }
            };

            let query_embed = match engine.embedder.embed_text(query) {
                Ok(emb) => emb,
                Err(e) => {
                    return ActionResult::error(id, format!("Failed to embed query: {}", e), None)
                }
            };

            let search_limit = limit.unwrap_or(5);
            let target_source = format!("session_{}", active_session_id);
            let results =
                match engine
                    .vector_store
                    .search_filtered(&query_embed, search_limit, |rec| {
                        rec.source_id == target_source
                    }) {
                    Ok(res) => res,
                    Err(e) => {
                        return ActionResult::error(
                            id,
                            format!("Failed to search vector store: {}", e),
                            None,
                        )
                    }
                };

            if results.is_empty() {
                return ActionResult::success(
                    id,
                    "Current session search completed with 0 results".to_string(),
                    Some(serde_json::json!({ "results": Vec::<SessionSearchResult>::new() })),
                );
            }

            // Retrieve session title from standard database
            let session_title = state_guard
                .db
                .get_all_sessions()
                .ok()
                .and_then(|sessions| sessions.into_iter().find(|s| s.id == active_session_id))
                .map(|s| s.title)
                .unwrap_or_else(|| "Current Chat".to_string());

            let mut formatted_results = Vec::new();
            for res in results {
                let created_at = if let Ok(val) =
                    serde_json::from_str::<serde_json::Value>(&res.record.metadata)
                {
                    val["timestamp"].as_str().unwrap_or("Unknown").to_string()
                } else {
                    "Unknown".to_string()
                };

                formatted_results.push(SessionSearchResult {
                    session_id: active_session_id.clone(),
                    session_name: session_title.clone(),
                    created_at,
                    score: res.score,
                    chunk: res.record.text,
                });
            }

            ActionResult::success(
                id,
                "Current session search successful".to_string(),
                Some(serde_json::json!({ "results": formatted_results })),
            )
        }
        _ => ActionResult::error(id, "Unsupported current session search action".into(), None),
    }
}

async fn execute_session_content_search(
    id: String,
    action: &Action,
    app: &tauri::AppHandle,
) -> ActionResult {
    match action {
        Action::SessionContentSearch {
            query,
            focus,
            limit,
        } => {
            println!(
                "[SESSION_CONTENT_SEARCH] Searching for: {} with focus: {:?}",
                query, focus
            );

            use tauri::Manager;
            let state = app.state::<tokio::sync::Mutex<crate::AppState>>();
            let state_guard = state.lock().await;
            let active_session_id = state_guard.active_session_id.clone();
            let db = state_guard.db.clone();

            let engine_lock = crate::rag_engine::RAG_ENGINE.lock().unwrap();
            let engine = match engine_lock.as_ref() {
                Some(e) => e,
                None => {
                    return ActionResult::error(
                        id,
                        "RAG Engine is not initialized.".to_string(),
                        None,
                    )
                }
            };

            // Parse focus
            let focus_str = focus.clone().unwrap_or_else(|| "all".to_string());
            let search_focus = SearchFocus::from_str(&focus_str);

            // Fetch session list from SQLite db (ordered by updated_at DESC)
            let sessions = match db.get_all_sessions() {
                Ok(s) => s,
                Err(e) => {
                    return ActionResult::error(
                        id,
                        format!("Failed to retrieve sessions: {}", e),
                        None,
                    )
                }
            };

            // Exclude current session and apply focus limits / safety cap of 100 sessions
            let mut target_ids = std::collections::HashSet::new();
            match search_focus {
                SearchFocus::Last(n) => {
                    let capped_n = n.min(100);
                    let ids: Vec<String> = sessions
                        .iter()
                        .filter(|s| s.id != active_session_id)
                        .take(capped_n)
                        .map(|s| s.id.clone())
                        .collect();
                    target_ids.extend(ids);
                }
                SearchFocus::First(n) => {
                    let capped_n = n.min(100);
                    let mut sorted = sessions.clone();
                    sorted.sort_by(|a, b| a.created_at.cmp(&b.created_at));
                    let ids: Vec<String> = sorted
                        .iter()
                        .filter(|s| s.id != active_session_id)
                        .take(capped_n)
                        .map(|s| s.id.clone())
                        .collect();
                    target_ids.extend(ids);
                }
                SearchFocus::All => {
                    let ids: Vec<String> = sessions
                        .iter()
                        .filter(|s| s.id != active_session_id)
                        .take(100) // enforce max 100 sessions cap (Refinement)
                        .map(|s| s.id.clone())
                        .collect();
                    target_ids.extend(ids);
                }
            }

            let query_embed = match engine.embedder.embed_text(query) {
                Ok(emb) => emb,
                Err(e) => {
                    return ActionResult::error(id, format!("Failed to embed query: {}", e), None)
                }
            };

            let search_limit = limit.unwrap_or(5);
            let results =
                match engine
                    .vector_store
                    .search_filtered(&query_embed, search_limit, |rec| {
                        if rec.source_id.starts_with("session_") {
                            let sid = &rec.source_id["session_".len()..];
                            target_ids.contains(sid)
                        } else {
                            false
                        }
                    }) {
                    Ok(res) => res,
                    Err(e) => {
                        return ActionResult::error(
                            id,
                            format!("Failed to search vector store: {}", e),
                            None,
                        )
                    }
                };

            let mut formatted_results = Vec::new();
            for res in results {
                let sid = if res.record.source_id.starts_with("session_") {
                    res.record.source_id["session_".len()..].to_string()
                } else {
                    res.record.source_id.clone()
                };

                let session_name = sessions
                    .iter()
                    .find(|s| s.id == sid)
                    .map(|s| s.title.clone())
                    .unwrap_or_else(|| "Past Chat".to_string());

                let created_at = if let Ok(val) =
                    serde_json::from_str::<serde_json::Value>(&res.record.metadata)
                {
                    val["timestamp"].as_str().unwrap_or("Unknown").to_string()
                } else {
                    "Unknown".to_string()
                };

                formatted_results.push(SessionSearchResult {
                    session_id: sid,
                    session_name,
                    created_at,
                    score: res.score,
                    chunk: res.record.text,
                });
            }

            ActionResult::success(
                id,
                format!("Session content search successful (focus: {})", focus_str),
                Some(serde_json::json!({ "results": formatted_results })),
            )
        }
        _ => ActionResult::error(id, "Unsupported session content search action".into(), None),
    }
}

async fn execute_tool_history_search(
    id: String,
    action: &Action,
    app: &tauri::AppHandle,
) -> ActionResult {
    match action {
        Action::ToolHistorySearch {
            query,
            scope,
            limit,
        } => {
            println!(
                "[TOOL_HISTORY_SEARCH] Searching for: {} with scope: {}",
                query, scope
            );

            use tauri::Manager;
            let state = app.state::<tokio::sync::Mutex<crate::AppState>>();
            let state_guard = state.lock().await;
            let active_session_id = state_guard.active_session_id.clone();
            let tools_db = state_guard.tools_db.clone();

            let search_limit = limit.unwrap_or(5);
            let results_res = if scope == "current" {
                tools_db.search_tools(query, Some(&active_session_id), search_limit)
            } else {
                tools_db.search_tools(query, None, search_limit)
            };

            match results_res {
                Ok(results) => ActionResult::success(
                    id,
                    format!(
                        "Tool history search completed with {} results",
                        results.len()
                    ),
                    Some(serde_json::json!({ "results": results })),
                ),
                Err(e) => {
                    ActionResult::error(id, format!("Failed to search tools DB: {}", e), None)
                }
            }
        }
        _ => ActionResult::error(id, "Unsupported tool history search action".into(), None),
    }
}

async fn execute_index_workspace(id: String, action: &Action) -> ActionResult {
    match action {
        Action::IndexWorkspace { path } => {
            let expanded_path = expand_env(path);
            println!("[LOCAL_RAG] Indexing workspace: {}", expanded_path);

            let engine_lock = crate::rag_engine::RAG_ENGINE.lock().unwrap();
            let engine = match engine_lock.as_ref() {
                Some(e) => e,
                None => {
                    return ActionResult::error(
                        id,
                        "RAG Engine is not initialized.".to_string(),
                        None,
                    )
                }
            };

            let index_path = std::path::Path::new(&expanded_path);
            if !index_path.exists() {
                return ActionResult::error(id, "Path does not exist.".to_string(), None);
            }

            let chunks_indexed = match engine.document_indexer.index_directory(index_path) {
                Ok(c) => c,
                Err(e) => return ActionResult::error(id, format!("Indexing failed: {}", e), None),
            };

            ActionResult::success(
                id,
                format!(
                    "Successfully indexed workspace {} ({} chunks embedded).",
                    expanded_path, chunks_indexed
                ),
                None,
            )
        }
        _ => ActionResult::error(id, "Unsupported Index Workspace action".into(), None),
    }
}

pub(crate) fn to_action_result(
    id: String,
    res: crate::command_router::CommandResult,
) -> ActionResult {
    match res {
        Ok(val) => {
            let formatted_msg = match &val {
                serde_json::Value::String(s) => s.clone(),
                serde_json::Value::Null => "Action completed successfully".to_string(),
                serde_json::Value::Array(arr) => {
                    if arr.is_empty() {
                        "No items or matches found".to_string()
                    } else {
                        serde_json::to_string_pretty(&val).unwrap_or_else(|_| format!("{:?}", val))
                    }
                }
                _ => serde_json::to_string_pretty(&val).unwrap_or_else(|_| format!("{:?}", val)),
            };
            ActionResult::success(id, formatted_msg, Some(val))
        }
        Err(e) => {
            let err_str = e.to_string();
            let mut ar = ActionResult::error(
                id,
                format!("Execution failed:\n{}", err_str),
                Some(err_str.clone()),
            );
            ar.error_type = classify_error(&err_str);
            ar
        }
    }
}

/// Resilience 6.1: Universal Error Classification Layer
pub(crate) fn classify_error(stderr: &str) -> Option<String> {
    let lower = stderr.to_lowercase();
    if lower.contains("modulenotfounderror")
        || lower.contains("import_error")
        || lower.contains("no module named")
    {
        Some("ModuleNotFoundError".into())
    } else if lower.contains("commandnotfound")
        || lower.contains("is not recognized as an internal or external command")
    {
        Some("CommandNotFound".into())
    } else if lower.contains("permissiondenied")
        || lower.contains("access is denied")
        || lower.contains("not permitted")
    {
        Some("PermissionDenied".into())
    } else if lower.contains("filenotfound")
        || lower.contains("the system cannot find the file specified")
    {
        Some("FileNotFound".into())
    } else if lower.contains("syntaxerror") || lower.contains("invalid syntax") {
        Some("SyntaxError".into())
    } else if lower.contains("timeout") || lower.contains("timed out") {
        Some("Timeout".into())
    } else if lower.contains("traceback") || lower.contains("exception") {
        Some("RuntimeError".into())
    } else {
        None
    }
}

/// Resilience 6.1: stderr Truncation Strategy (Head/Tail capture)
pub(crate) fn truncate_stderr(stderr: &str) -> (Option<String>, Option<String>, bool) {
    if stderr.is_empty() {
        return (None, None, false);
    }
    if stderr.len() <= 600 {
        return (Some(stderr.to_string()), None, false);
    }

    let head = stderr.chars().take(300).collect();
    let tail = stderr
        .chars()
        .rev()
        .take(300)
        .collect::<String>()
        .chars()
        .rev()
        .collect();
    (Some(head), Some(tail), true)
}
pub(crate) async fn execute_type_into_terminal(
    id: &str,
    pid: u32,
    text: String,
    press_enter: bool,
    app: &tauri::AppHandle,
) -> ActionResult {
    terminal::execute_type_into_terminal(id, pid, text, press_enter, app).await
}
pub(crate) async fn execute_validate_command(
    id: &str,
    cmd_str: &str,
    args: &[String],
    cwd: Option<&str>,
) -> ActionResult {
    terminal::execute_validate_command(id, cmd_str, args, cwd).await
}
pub(crate) async fn execute_workspace_op(
    id: &str,
    op: &str,
    path: &str,
    snapshot_id: Option<&str>,
) -> ActionResult {
    rollback::execute_workspace_op(id, op, path, snapshot_id).await
}
pub(crate) async fn execute_spawn_managed_process(
    id: &str,
    cmd_str: String,
    args: Vec<String>,
    cwd: Option<String>,
    app: &tauri::AppHandle,
) -> ActionResult {
    terminal::execute_spawn_managed_process(id, cmd_str, args, cwd, app).await
}
pub(crate) async fn execute_write_managed_process_stdin(
    id: &str,
    uuid: String,
    text: String,
    press_enter: bool,
    app: &tauri::AppHandle,
) -> ActionResult {
    terminal::execute_write_managed_process_stdin(id, uuid, text, press_enter, app).await
}
pub(crate) async fn execute_pause_managed_process(
    id: &str,
    uuid: String,
    app: &tauri::AppHandle,
) -> ActionResult {
    terminal::execute_pause_managed_process(id, uuid, app).await
}
pub(crate) async fn execute_resume_managed_process(
    id: &str,
    uuid: String,
    app: &tauri::AppHandle,
) -> ActionResult {
    terminal::execute_resume_managed_process(id, uuid, app).await
}
pub(crate) async fn execute_kill_managed_process(
    id: &str,
    uuid: String,
    app: &tauri::AppHandle,
) -> ActionResult {
    terminal::execute_kill_managed_process(id, uuid, app).await
}
pub(crate) async fn execute_list_managed_processes(
    id: &str,
    app: &tauri::AppHandle,
) -> ActionResult {
    terminal::execute_list_managed_processes(id, app).await
}
pub(crate) async fn execute_list_terminals(id: &str, app: &tauri::AppHandle) -> ActionResult {
    terminal::execute_list_terminals(id, app).await
}
pub(crate) async fn execute_triage_terminals(id: &str, app: &tauri::AppHandle) -> ActionResult {
    terminal::execute_triage_terminals(id, app).await
}
pub(crate) async fn execute_read_terminal_buffer(
    id: &str,
    pid: u32,
    lines: Option<String>,
    grep: Option<String>,
    app: Option<&tauri::AppHandle>,
) -> ActionResult {
    terminal::execute_read_terminal_buffer(id, pid, lines, grep, app).await
}
pub(crate) async fn resolve_terminal_pid(
    pid_str: Option<&str>,
    app: &tauri::AppHandle,
) -> Option<u32> {
    terminal::resolve_terminal_pid(pid_str, app).await
}
pub(crate) async fn execute_auto_organize(
    id: String,
    path: String,
    categories: Vec<String>,
) -> ActionResult {
    terminal::execute_auto_organize(id, path, categories).await
}
pub(crate) async fn execute_write_multiple_files(
    workspace: &crate::workspace::Workspace,
    id: String,
    files: Vec<crate::actions::FileEntry>,
    scope: &FileScope,
) -> ActionResult {
    terminal::execute_write_multiple_files(workspace, id, files, scope).await
}
pub(crate) async fn execute_replace_multiple_files(
    workspace: &crate::workspace::Workspace,
    id: String,
    files: Vec<crate::actions::FileReplaceEntry>,
    scope: &FileScope,
) -> ActionResult {
    terminal::execute_replace_multiple_files(workspace, id, files, scope).await
}
pub(crate) async fn execute_terminal_op(
    id: String,
    op: String,
    command: Option<String>,
    tab_id: Option<String>,
    press_enter: bool,
    app: &tauri::AppHandle,
) -> ActionResult {
    terminal::execute_terminal_op(id, op, command, tab_id, press_enter, app).await
}

pub(crate) async fn execute_memory_op(
    id: String,
    op: &str,
    key: Option<&str>,
    value: Option<&str>,
    db: &crate::database::Database,
) -> ActionResult {
    match op.to_lowercase().as_str() {
        "save" | "write" | "set" => {
            let Some(k) = key else {
                return ActionResult::error(id, "Memory save operation requires 'key'".to_string(), None);
            };
            let Some(v) = value else {
                return ActionResult::error(id, "Memory save operation requires 'value'".to_string(), None);
            };
            match db.memory_save(k, v) {
                Ok(_) => ActionResult::success(
                    id,
                    format!("Saved memory: '{}' = '{}'", k, v),
                    Some(serde_json::json!({ "key": k, "value": v, "status": "saved" })),
                ),
                Err(e) => ActionResult::error(id, format!("Failed to save memory: {}", e), None),
            }
        }
        "recall" | "read" | "get" => {
            let Some(k) = key else {
                return ActionResult::error(id, "Memory recall operation requires 'key'".to_string(), None);
            };
            match db.memory_recall(k) {
                Ok(Some(v)) => ActionResult::success(
                    id,
                    format!("Recalled memory for '{}': {}", k, v),
                    Some(serde_json::json!({ "key": k, "value": v, "found": true })),
                ),
                Ok(None) => ActionResult::success(
                    id,
                    format!("Memory key '{}' not found.", k),
                    Some(serde_json::json!({ "key": k, "found": false })),
                ),
                Err(e) => ActionResult::error(id, format!("Failed to recall memory: {}", e), None),
            }
        }
        "clear" | "delete" | "remove" => {
            match db.memory_clear(key) {
                Ok(count) => ActionResult::success(
                    id,
                    format!("Cleared {} memory record(s).", count),
                    Some(serde_json::json!({ "cleared_count": count })),
                ),
                Err(e) => ActionResult::error(id, format!("Failed to clear memory: {}", e), None),
            }
        }
        "list" | "all" => {
            match db.memory_list() {
                Ok(list) => {
                    let mut lines = Vec::new();
                    let mut data_list = Vec::new();
                    for (k, v) in list {
                        lines.push(format!("- {}: {}", k, v));
                        data_list.push(serde_json::json!({ "key": k, "value": v }));
                    }
                    let msg = if lines.is_empty() {
                        "No saved memories found.".to_string()
                    } else {
                        format!("Saved Memories:\n{}", lines.join("\n"))
                    };
                    ActionResult::success(id, msg, Some(serde_json::json!({ "memories": data_list })))
                }
                Err(e) => ActionResult::error(id, format!("Failed to list memories: {}", e), None),
            }
        }
        _ => ActionResult::error(
            id,
            format!("Unknown memory operation '{}'. Supported: save, recall, clear, list", op),
            None,
        ),
    }
}

pub(crate) async fn execute_schedule_task(
    id: String,
    op: &str,
    task_id: Option<&str>,
    title: Option<&str>,
    description: Option<&str>,
    time: Option<&str>,
    priority: Option<&str>,
    situation: Option<&str>,
    recurrence: Option<&str>,
    new_time: Option<&str>,
    reason: Option<&str>,
    app: &tauri::AppHandle,
) -> ActionResult {
    let state = app.state::<tokio::sync::Mutex<crate::AppState>>();
    let db = {
        let guard = state.lock().await;
        guard.db.clone()
    };

    match op.to_lowercase().as_str() {
        "create" | "add" | "set" | "new" => {
            let Some(t) = title else {
                return ActionResult::error(id, "Scheduled task requires 'title'".to_string(), None);
            };
            let scheduled_time = match time {
                Some(raw_time) => raw_time.to_string(),
                None => {
                    let future = chrono::Utc::now() + chrono::Duration::hours(1);
                    future.to_rfc3339()
                }
            };

            let new_id = task_id
                .map(|s| s.to_string())
                .unwrap_or_else(|| format!("task-{}", uuid::Uuid::new_v4()));

            let task = crate::database::ScheduledTask {
                id: new_id,
                title: t.to_string(),
                description: description.map(|s| s.to_string()),
                scheduled_time: scheduled_time.clone(),
                priority: priority.unwrap_or("medium").to_string(),
                situation: situation.map(|s| s.to_string()),
                status: "pending".to_string(),
                created_by: "ai".to_string(),
                created_at: chrono::Utc::now().to_rfc3339(),
                triggered_at: None,
                recurrence: recurrence.unwrap_or("none").to_string(),
                original_time: None,
                rescheduled_count: 0,
                last_run_at: None,
            };

            match db.create_scheduled_task(&task) {
                Ok(created) => {
                    let _ = app.emit("scheduled-tasks-updated", &created);
                    ActionResult::success(
                        id,
                        format!(
                            "Scheduled task created successfully: '{}' for {} (Priority: {}, Recurrence: {})",
                            created.title, created.scheduled_time, created.priority, created.recurrence
                        ),
                        Some(serde_json::to_value(&created).unwrap_or_default()),
                    )
                }
                Err(e) => ActionResult::error(id, format!("Failed to create scheduled task: {}", e), None),
            }
        }
        "list" | "all" | "get" => {
            match db.list_scheduled_tasks(None) {
                Ok(tasks) => {
                    let mut lines = Vec::new();
                    for t in &tasks {
                        let rec_str = if t.recurrence != "none" {
                            format!(" [Continuous: {}]", t.recurrence)
                        } else {
                            String::new()
                        };
                        lines.push(format!(
                            "- [{}] '{}' at {}{} (Priority: {}, Status: {}, Created by: {})",
                            t.id, t.title, t.scheduled_time, rec_str, t.priority, t.status, t.created_by
                        ));
                    }
                    let msg = if lines.is_empty() {
                        "No scheduled tasks found.".to_string()
                    } else {
                        format!("Scheduled Tasks:\n{}", lines.join("\n"))
                    };
                    ActionResult::success(id, msg, Some(serde_json::json!({ "tasks": tasks })))
                }
                Err(e) => ActionResult::error(id, format!("Failed to list scheduled tasks: {}", e), None),
            }
        }
        "postpone" | "snooze" | "prepone" | "reschedule" => {
            let Some(tid) = task_id else {
                return ActionResult::error(id, "Reschedule task requires 'id'".to_string(), None);
            };
            let Some(nt) = new_time.or(time) else {
                return ActionResult::error(id, "Reschedule task requires 'new_time' or 'time'".to_string(), None);
            };
            let kind = if op.to_lowercase().contains("prepone") { "preponed" } else { "postponed" };
            match db.reschedule_task(tid, nt, kind, reason) {
                Ok(updated) => {
                    let _ = app.emit("scheduled-tasks-updated", &updated);
                    ActionResult::success(
                        id,
                        format!("Task '{}' rescheduled ({}) to {}.", updated.title, kind, nt),
                        Some(serde_json::to_value(&updated).unwrap_or_default()),
                    )
                }
                Err(e) => ActionResult::error(id, format!("Failed to reschedule task: {}", e), None),
            }
        }
        "history" | "logs" | "reports" => {
            match db.get_task_history(task_id, 20) {
                Ok(history) => {
                    let mut lines = Vec::new();
                    for h in &history {
                        lines.push(format!(
                            "- [{}] '{}' at {} ({}) — Report: {}",
                            h.id, h.task_title, h.run_at, h.status, h.report.as_deref().unwrap_or("None")
                        ));
                    }
                    let msg = if lines.is_empty() {
                        "No execution history found.".to_string()
                    } else {
                        format!("Scheduled Task History:\n{}", lines.join("\n"))
                    };
                    ActionResult::success(id, msg, Some(serde_json::json!({ "history": history })))
                }
                Err(e) => ActionResult::error(id, format!("Failed to get history: {}", e), None),
            }
        }
        "cancel" | "delete" | "remove" => {
            let Some(tid) = task_id else {
                return ActionResult::error(id, "Cancel scheduled task requires 'id'".to_string(), None);
            };
            match db.delete_scheduled_task(tid) {
                Ok(_) => {
                    let _ = app.emit("scheduled-tasks-updated", serde_json::json!({ "id": tid, "deleted": true }));
                    ActionResult::success(
                        id,
                        format!("Cancelled and removed scheduled task '{}'", tid),
                        Some(serde_json::json!({ "id": tid, "status": "deleted" })),
                    )
                }
                Err(e) => ActionResult::error(id, format!("Failed to delete task: {}", e), None),
            }
        }
        "complete" | "done" => {
            let Some(tid) = task_id else {
                return ActionResult::error(id, "Complete scheduled task requires 'id'".to_string(), None);
            };
            match db.update_scheduled_task_status(tid, "completed") {
                Ok(_) => {
                    let _ = app.emit("scheduled-tasks-updated", serde_json::json!({ "id": tid, "status": "completed" }));
                    ActionResult::success(
                        id,
                        format!("Marked scheduled task '{}' as completed.", tid),
                        Some(serde_json::json!({ "id": tid, "status": "completed" })),
                    )
                }
                Err(e) => ActionResult::error(id, format!("Failed to complete task: {}", e), None),
            }
        }
        _ => ActionResult::error(
            id,
            format!("Unknown schedule_task operation '{}'. Valid ops: create, list, cancel, complete, postpone, prepone, history", op),
            None,
        ),
    }
}

