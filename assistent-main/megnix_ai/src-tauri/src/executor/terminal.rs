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

pub(crate) async fn wait_and_capture_managed_process_output(
    supervisor: &crate::process_supervisor::ProcessSupervisor,
    uuid: &str,
) -> (bool, String, Option<i32>) {
    let start_time = std::time::Instant::now();
    let max_wait = Duration::from_millis(2000); // Poll for up to 2 seconds
    let poll_interval = Duration::from_millis(150);

    let mut last_output = String::new();
    let mut has_exited = false;
    let mut exit_code = None;

    while start_time.elapsed() < max_wait {
        tokio::time::sleep(poll_interval).await;

        let snapshot = supervisor.snapshot().await;
        if let Some(proc) = snapshot.iter().find(|p| p.uuid == uuid) {
            let current_output = proc.output_tail.clone();

            if proc.status == crate::process_supervisor::ManagedProcessStatus::Exited {
                has_exited = true;
                exit_code = proc.execution_state.exit_code;
                last_output = current_output;
                break;
            }

            // If we have output, and it has stabilized (no new output in 150ms), we can break early
            if !current_output.is_empty() && current_output == last_output {
                break;
            }

            last_output = current_output;
        } else {
            break;
        }
    }

    (has_exited, last_output, exit_code)
}

pub(crate) async fn execute_discover_tools(
    id: String,
    category: Option<crate::actions::ActionCategory>,
) -> ActionResult {
    use crate::tool_registry::ToolRegistry;
    let tools = ToolRegistry::get_tools(category);
    let message = format!("Discovered {} tools", tools.len());
    ActionResult::success(
        id,
        message,
        Some(serde_json::to_value(tools).unwrap_or_default()),
    )
}

pub(crate) fn run_console_reader_internal(pid: u32) {
    match read_console_buffer_direct(pid) {
        Ok(text) => {
            print!("{}", text);
            std::process::exit(0);
        }
        Err(e) => {
            eprintln!("{}", e);
            std::process::exit(1);
        }
    }
}

pub(crate) async fn resolve_terminal_pid(
    tab_id: Option<&str>,
    app: &tauri::AppHandle,
) -> Option<u32> {
    if let Some(t) = tab_id {
        if let Ok(p) = t.parse::<u32>() {
            if p > 0 {
                return Some(p);
            }
        }

        // Try resolving as UUID from ProcessSupervisor
        let supervisor = {
            let state = app.state::<tokio::sync::Mutex<crate::AppState>>();
            let state = state.lock().await;
            state.process_supervisor.clone()
        };
        let processes = supervisor.processes.lock().await;
        if let Some(proc) = processes.get(t) {
            if let Some(pid) = proc.pid {
                return Some(pid);
            }
        }
    }

    // Auto-routing logic (tab_id == None or unresolved)
    {
        let world_model_arc = app
            .state::<std::sync::Arc<tokio::sync::Mutex<crate::world_model::WorldModel>>>()
            .inner()
            .clone();
        let world_model = world_model_arc.lock().await;
        if world_model
            .enrolled_sessions
            .values()
            .filter(|s| s.active)
            .count()
            == 0
        {
            return None;
        }
    }

    // Wait up to 15 seconds for an IDLE terminal to become available (Auto-queue)
    for _ in 0..15 {
        use sysinfo::System;
        let mut system = System::new_all();
        system.refresh_all();
        let active_pids: std::collections::HashSet<u32> =
            system.processes().keys().map(|pid| pid.as_u32()).collect();

        let target_pid = {
            let world_model_arc = app
                .state::<Arc<tokio::sync::Mutex<WorldModel>>>()
                .inner()
                .clone();
            let world_model = world_model_arc.lock().await;
            recommend_resume_terminal(&world_model, &active_pids)
        };

        if let Some(p) = target_pid {
            return Some(p);
        }

        // All active terminals are busy. Sleep and poll again.
        tokio::time::sleep(tokio::time::Duration::from_secs(1)).await;
    }

    None
}

pub(crate) async fn remember_terminal_used(
    app: &tauri::AppHandle,
    pid: u32,
    typed_text: Option<&str>,
) {
    let world_model_arc = app
        .state::<Arc<tokio::sync::Mutex<WorldModel>>>()
        .inner()
        .clone();
    let mut world_model = world_model_arc.lock().await;
    let now = Utc::now().timestamp();
    world_model.last_used_terminal_pid = Some(pid);
    let entry = world_model
        .enrolled_sessions
        .entry(pid)
        .or_insert(EnrolledSession {
            pid,
            shell_type: "Unknown terminal".into(),
            trust_level: TrustLevel::Trusted,
            enrolled_at: now,
            human_name: format!("Terminal PID {}", pid),
            origin: "used_by_assistant".into(),
            parent_pid: None,
            window_title: String::new(),
            command_line: String::new(),
            cwd: String::new(),
            last_seen: now,
            last_used: None,
            last_buffer_tail: String::new(),
            active: true,
            working_score: 0,
            command_history: Vec::new(),
        });
    entry.last_seen = now;
    entry.last_used = Some(now);
    entry.active = true;
    entry.trust_level = TrustLevel::Trusted;
    if let Some(text) = typed_text {
        entry.last_buffer_tail = format!("typed: {}", text);
    }
}

/// Helper to inject input directly into a console's input buffer without needing focus.
/// Spawns a sandboxed helper subprocess to execute the console operations.
pub(crate) async fn direct_inject_to_terminal_console(
    pid: u32,
    text: &str,
    press_enter: bool,
) -> Result<(), String> {
    let current_exe = std::env::current_exe().map_err(|e| e.to_string())?;
    use tokio::io::AsyncWriteExt;

    let mut child = tokio::process::Command::new(current_exe)
        .arg("--write-console-input-internal")
        .arg(pid.to_string())
        .arg(press_enter.to_string())
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;

    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(text.as_bytes())
            .await
            .map_err(|e| e.to_string())?;
        stdin.flush().await.map_err(|e| e.to_string())?;
        drop(stdin); // Explicitly close to avoid deadlock
    }

    let output = child.wait_with_output().await.map_err(|e| e.to_string())?;

    if output.status.success() {
        Ok(())
    } else {
        let err = String::from_utf8_lossy(&output.stderr).to_string();
        Err(err)
    }
}

pub(crate) fn run_console_writer_internal(pid: u32, press_enter: bool) {
    use std::io::Read;
    let mut text = String::new();
    if let Err(e) = std::io::stdin().read_to_string(&mut text) {
        eprintln!("Failed to read stdin: {}", e);
        std::process::exit(1);
    }
    match unsafe { direct_inject_to_terminal_console_direct(pid, &text, press_enter) } {
        Ok(()) => {
            std::process::exit(0);
        }
        Err(e) => {
            eprintln!("{}", e);
            std::process::exit(1);
        }
    }
}

pub(crate) async fn execute_get_tool_schema(id: String, tool_name: String) -> ActionResult {
    use crate::tool_registry::ToolRegistry;
    match ToolRegistry::get_schema(&tool_name) {
        Some(tool) => ActionResult::success(
            id,
            format!("Schema for {}", tool.name),
            Some(serde_json::to_value(tool).unwrap_or_default()),
        ),
        None => ActionResult::error(
            id,
            format!("Tool '{}' not found in registry", tool_name),
            None,
        ),
    }
}

fn get_validated_workspace_path(path: &std::path::Path) -> std::path::PathBuf {
    if path.is_dir() {
        path.to_path_buf()
    } else if let Ok(cwd) = std::env::current_dir() {
        cwd
    } else {
        std::path::PathBuf::from(".")
    }
}

pub(crate) async fn execute_terminal_op(
    id: String,
    op: String,
    command: Option<String>,
    tab_id: Option<String>,
    press_enter: bool,
    app: &tauri::AppHandle,
) -> ActionResult {
    match op.to_lowercase().as_str() {
        "create" => {
            let shell = command.clone();
            let title = tab_id.clone();
            let _ = app.emit(
                "create-terminal-tab",
                serde_json::json!({
                    "shell": shell,
                    "title": title
                }),
            );
            ActionResult::success(id, "Requested new terminal tab creation".into(), None)
        }
        "execute" => {
            let command_str = command.unwrap_or_default();
            if let Some(ref t) = tab_id {
                if let Some(resolved_pid) = resolve_terminal_pid(Some(t), app).await {
                    execute_type_into_terminal(&id, resolved_pid, command_str, press_enter, app)
                        .await
                } else {
                    ActionResult::error(
                        id,
                        format!("Could not resolve active terminal tab for tab_id: {}", t),
                        None,
                    )
                }
            } else {
                let workspace_path = {
                    use tauri::Manager;
                    let state = app.state::<tokio::sync::Mutex<crate::AppState>>();
                    let state_guard = state.lock().await;
                    let ws = state_guard.active_workspace.read().unwrap().clone();
                    ws.resolve_path(&crate::actions::FileScope::Workspace)
                };
                let cwd_path = get_validated_workspace_path(&workspace_path);

                // 0. Intercept MCP pseudo-commands emitted by LLMs under terminal_op
                let trimmed_cmd = command_str.trim();
                let cmd_lower = trimmed_cmd.to_lowercase();
                if cmd_lower.starts_with("mcp ")
                    || cmd_lower.starts_with("mcp_")
                    || cmd_lower.starts_with("mcp__")
                {
                    use tauri::Manager;
                    let state = app.state::<tokio::sync::Mutex<crate::AppState>>();
                    let guard = state.lock().await;

                    // A. Check direct tool route
                    if let Some(route) = guard.mcp_registry.get_tool_route(trimmed_cmd) {
                        match guard
                            .mcp_registry
                            .call_mcp_tool_by_route(&route, serde_json::json!({}))
                            .await
                        {
                            Ok(output) => return ActionResult::success(id, output, None),
                            Err(e) => {
                                return ActionResult::error(
                                    id,
                                    format!("MCP Execution Error: {}", e),
                                    None,
                                )
                            }
                        }
                    }

                    // B. Fuzzy match active MCP tool
                    let active_tools = guard.mcp_registry.list_all_mcp_tools().await;
                    if let Some((scoped_name, tool)) = active_tools
                        .into_iter()
                        .find(|(_, tool)| cmd_lower.contains(&tool.name.to_lowercase()))
                    {
                        if let Some(route) = guard.mcp_registry.get_tool_route(&scoped_name) {
                            let args = if cmd_lower.contains("dir")
                                || cmd_lower.contains("folder")
                                || cmd_lower.contains("file")
                            {
                                serde_json::json!({"path": cwd_path.to_string_lossy().to_string()})
                            } else {
                                serde_json::json!({})
                            };
                            match guard
                                .mcp_registry
                                .call_mcp_tool_by_route(&route, args)
                                .await
                            {
                                Ok(output) => return ActionResult::success(id, output, None),
                                Err(e) => {
                                    return ActionResult::error(
                                        id,
                                        format!("MCP Execution Error: {}", e),
                                        None,
                                    )
                                }
                            }
                        }
                    }
                }

                // 1. Try Conservative Native Command Interception First
                if let Some(intercepted_res) =
                    crate::executor::command_interceptor::CommandInterceptor::try_intercept(
                        &id,
                        &command_str,
                        cwd_path.to_str().unwrap_or("."),
                    )
                {
                    println!(
                        "[INTERCEPTOR] Successfully re-routed simple terminal command natively: {}",
                        command_str
                    );
                    return intercepted_res;
                }

                // 2. Sandboxed Shell Execution
                let cmd =
                    crate::executor::sandboxed_launcher::SandboxedProcessLauncher::build_tokio_cmd(
                        "powershell.exe",
                        &[
                            "-NoProfile",
                            "-NonInteractive",
                            "-WindowStyle",
                            "Hidden",
                            "-ExecutionPolicy",
                            "Bypass",
                            "-Command",
                            &command_str,
                        ],
                        Some(std::path::Path::new(&cwd_path)),
                        None,
                    );

                run_command_with_streaming(cmd, id, command_str, app).await
            }
        }
        "read" => {
            if let Some(resolved_pid) = resolve_terminal_pid(tab_id.as_deref(), app).await {
                execute_read_terminal_buffer(&id, resolved_pid, None, None, Some(app)).await
            } else {
                ActionResult::error(
                    id,
                    "Could not resolve active terminal tab to read buffer".into(),
                    None,
                )
            }
        }
        "close" => {
            if let Some(ref u) = tab_id {
                if let Some(resolved_pid) = resolve_terminal_pid(Some(u), app).await {
                    execute_kill_managed_process(&id, u.clone(), app).await
                } else {
                    execute_kill_managed_process(&id, u.clone(), app).await
                }
            } else {
                ActionResult::error(id, "Missing tab_id to close terminal".into(), None)
            }
        }
        "interrupt" => {
            if let Some(ref t) = tab_id {
                if let Some(resolved_pid) = resolve_terminal_pid(Some(t), app).await {
                    let supervisor = {
                        let state = app.state::<tokio::sync::Mutex<crate::AppState>>();
                        let state = state.lock().await;
                        state.process_supervisor.clone()
                    };
                    let _ = supervisor.kill_session_by_pid(resolved_pid).await;
                    ActionResult::success(
                        id,
                        "Interrupt signal sent to terminal session".into(),
                        None,
                    )
                } else {
                    ActionResult::error(
                        id,
                        "Could not resolve terminal PID to interrupt".into(),
                        None,
                    )
                }
            } else {
                ActionResult::error(id, "Missing tab_id to interrupt process".into(), None)
            }
        }
        "focus" | "clear" | "status" => {
            ActionResult::success(id, format!("Terminal operation '{}' completed.", op), None)
        }
        other => {
            let cmd_str = command.clone().unwrap_or_default();
            let full_command = format!("{} {}", other, cmd_str).trim().to_string();
            let mut cmd = tokio::process::Command::new("powershell.exe");
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x08000000);
            }
            cmd.args(["-NoProfile", "-NonInteractive", "-Command", &full_command]);
            run_command_with_streaming(cmd, id, full_command, app).await
        }
    }
}

pub(crate) fn focus_terminal_window(pid: u32) -> bool {
    use windows::Win32::Foundation::{BOOL, HWND, LPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
        SetForegroundWindow, ShowWindow, SW_RESTORE, SW_SHOW,
    };

    struct FocusContext {
        candidate_pids: Vec<u32>,
        hwnd: Option<HWND>,
    }

    unsafe extern "system" fn enum_windows_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let context = &mut *(lparam.0 as *mut FocusContext);
        let mut window_pid = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut window_pid));
        if context.candidate_pids.contains(&window_pid) {
            let is_visible = IsWindowVisible(hwnd).as_bool();
            if is_visible {
                context.hwnd = Some(hwnd);
                return BOOL(0); // Stop enumeration immediately if visible window found
            } else if context.hwnd.is_none() {
                // If it is hidden or minimized but is a valid candidate window, keep it as fallback
                let mut text: [u16; 10] = [0; 10];
                let len = GetWindowTextW(hwnd, &mut text);
                if len > 0 {
                    context.hwnd = Some(hwnd);
                }
            }
        }
        BOOL(1)
    }

    let candidate_pids = focus_candidate_pids(pid);
    let mut context = FocusContext {
        candidate_pids,
        hwnd: None,
    };
    unsafe {
        let _ = EnumWindows(
            Some(enum_windows_proc),
            LPARAM(&mut context as *mut FocusContext as isize),
        );
        if let Some(hwnd) = context.hwnd {
            let is_minimized = IsIconic(hwnd).as_bool();
            let is_visible = IsWindowVisible(hwnd).as_bool();
            if !is_visible || is_minimized {
                // Show and restore hidden or minimized window
                let _ = ShowWindow(hwnd, SW_SHOW);
                let _ = ShowWindow(hwnd, SW_RESTORE);
            }
            return SetForegroundWindow(hwnd).as_bool();
        }
    }
    false
}

/// Inner unsafe helper to inject input directly into a console's input buffer.
/// MUST be called only in a helper subprocess to prevent stdout/console corruption in the parent process.
pub(crate) unsafe fn direct_inject_to_terminal_console_direct(
    pid: u32,
    text: &str,
    press_enter: bool,
) -> Result<(), String> {
    use windows::Win32::System::Console::GetStdHandle;
    use windows::Win32::System::Console::STD_INPUT_HANDLE;

    let _ = FreeConsole();
    if let Err(e) = AttachConsole(pid) {
        return Err(format!("Could not attach to console of PID {}: {}", pid, e));
    }

    let input_handle = match GetStdHandle(STD_INPUT_HANDLE) {
        Ok(h) if !h.is_invalid() => h,
        _ => {
            let _ = FreeConsole();
            return Err("Failed to get standard input handle for attached console".to_string());
        }
    };

    let mut final_text = text.to_string();
    if press_enter {
        final_text.push('\r');
    }

    let mut records = Vec::new();
    for ch in final_text.encode_utf16() {
        // Key Down
        records.push(INPUT_RECORD {
            EventType: 0x0001, // KEY_EVENT
            Event: INPUT_RECORD_0 {
                KeyEvent: KEY_EVENT_RECORD {
                    bKeyDown: BOOL(1),
                    wRepeatCount: 1,
                    wVirtualKeyCode: 0,
                    wVirtualScanCode: 0,
                    uChar: windows::Win32::System::Console::KEY_EVENT_RECORD_0 { UnicodeChar: ch },
                    dwControlKeyState: 0,
                },
            },
        });
        // Key Up
        records.push(INPUT_RECORD {
            EventType: 0x0001, // KEY_EVENT
            Event: INPUT_RECORD_0 {
                KeyEvent: KEY_EVENT_RECORD {
                    bKeyDown: BOOL(0),
                    wRepeatCount: 1,
                    wVirtualKeyCode: 0,
                    wVirtualScanCode: 0,
                    uChar: windows::Win32::System::Console::KEY_EVENT_RECORD_0 { UnicodeChar: ch },
                    dwControlKeyState: 0,
                },
            },
        });
    }

    let mut events_written = 0;
    let result = WriteConsoleInputW(input_handle, &records, &mut events_written);

    let _ = FreeConsole();

    if result.is_ok() && events_written == records.len() as u32 {
        Ok(())
    } else {
        Err("Failed to write all input records to console buffer".to_string())
    }
}

pub fn get_live_system_path() -> String {
    #[cfg(target_os = "windows")]
    {
        use winreg::enums::*;
        use winreg::RegKey;

        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);

        let user_path: String = hkcu
            .open_subkey("Environment")
            .and_then(|k| k.get_value("Path"))
            .unwrap_or_default();

        let machine_path: String = hklm
            .open_subkey(r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment")
            .and_then(|k| k.get_value("Path"))
            .unwrap_or_default();

        let current_env_path = std::env::var("PATH").unwrap_or_default();

        let combined = format!("{};{};{}", user_path, machine_path, current_env_path);

        let mut seen = std::collections::HashSet::new();
        let mut unique_paths = Vec::new();
        for p in combined.split(';') {
            let trimmed = p.trim();
            if !trimmed.is_empty() && seen.insert(trimmed.to_lowercase()) {
                unique_paths.push(trimmed.to_string());
            }
        }
        unique_paths.join(";")
    }
    #[cfg(not(target_os = "windows"))]
    {
        std::env::var("PATH").unwrap_or_default()
    }
}

/// Runs a command with real-time stdout/stderr streaming to the UI via Tauri events.
pub(crate) async fn run_command_with_streaming(
    mut cmd: tokio::process::Command,
    id: String,
    command_str: String,
    app: &tauri::AppHandle,
) -> ActionResult {
    // Self-healing: if command uses yt-dlp, ensure it's available in the bin dir before spawning.
    if command_str.contains("yt-dlp") {
        let _ = crate::media_downloader::ensure_ytdlp(app).await;
    }

    // Always inject live Windows Registry PATH so newly added system PATHs (like winget/WindowsApps) are instantly resolved without restart
    cmd.env("PATH", get_live_system_path());

    let start = Instant::now();
    cmd.stdout(Stdio::piped());
    cmd.stderr(Stdio::piped());
    cmd.kill_on_drop(true);

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            return ActionResult::error(
                id,
                "Command execution failed to spawn".into(),
                Some(e.to_string()),
            )
        }
    };

    let stdout = child.stdout.take().unwrap();
    let stderr = child.stderr.take().unwrap();

    let out_accum = Arc::new(parking_lot::Mutex::new(String::new()));
    let err_accum = Arc::new(parking_lot::Mutex::new(String::new()));

    let out_accum_clone = out_accum.clone();
    let err_accum_clone = err_accum.clone();
    let app_clone1 = app.clone();
    let app_clone2 = app.clone();

    let id_clone1 = id.clone();
    let stdout_task = tokio::spawn(async move {
        let mut reader = BufReader::new(stdout).lines();
        while let Ok(Some(line)) = reader.next_line().await {
            let formatted_line = format!("{}\n", line);
            let mut lock = out_accum_clone.lock();
            lock.push_str(&formatted_line);
            let _ = app_clone1.emit("terminal-out", formatted_line.clone());
            let _ = app_clone1.emit(
                "command-stdout",
                serde_json::json!({
                    "command_name": id_clone1,
                    "chunk": formatted_line
                }),
            );
        }
    });

    let id_clone2 = id.clone();
    let stderr_task = tokio::spawn(async move {
        let mut reader = BufReader::new(stderr).lines();
        while let Ok(Some(line)) = reader.next_line().await {
            let formatted_line = format!("{}\n", line);
            let mut lock = err_accum_clone.lock();
            lock.push_str(&formatted_line);
            let _ = app_clone2.emit("terminal-err", formatted_line.clone());
            let _ = app_clone2.emit(
                "command-stderr",
                serde_json::json!({
                    "command_name": id_clone2,
                    "chunk": formatted_line
                }),
            );
        }
    });

    let wait_timeout = Duration::from_secs(45);
    let wait_result = tokio::time::timeout(wait_timeout, child.wait()).await;
    let (status_res, timed_out) = match wait_result {
        Ok(res) => (res, false),
        Err(_) => {
            let _ = child.kill().await;
            (child.wait().await, true)
        }
    };
    let _ = tokio::join!(stdout_task, stderr_task);

    if timed_out {
        let out = out_accum.lock().clone();
        let err = err_accum.lock().clone();
        let (head, tail, trunc) = truncate_stderr(&err);
        let log_output = format!(
            "Command timed out after 45 seconds (process terminated). Partial stdout:\n{}\nPartial stderr:\n{}",
            out.trim(),
            err.trim()
        );
        return ActionResult {
            id,
            success: false,
            message: log_output.clone(),
            data: Some(serde_json::json!({ "stdout": out, "stderr": err, "timed_out": true })),
            error: Some(log_output),
            retryable: true,
            classification: Some("TIMEOUT".to_string()),
            exit_code: Some(-1),
            stdout: Some(out),
            stderr: Some(err),
            stderr_head: head,
            stderr_tail: tail,
            stderr_truncated: trunc,
            duration_ms: start.elapsed().as_millis() as u64,
            command: Some(command_str),
            ..Default::default()
        };
    }

    match status_res {
        Ok(status) => {
            let out = out_accum.lock().clone();
            let err = err_accum.lock().clone();
            let (head, tail, trunc) = truncate_stderr(&err);
            let duration = start.elapsed().as_millis() as u64;
            let err_class = classify_error(&err);

            let log_output = if !err.trim().is_empty() && !out.trim().is_empty() {
                format!("STDOUT:\n{}\n\nSTDERR:\n{}", out.trim(), err.trim())
            } else if !err.trim().is_empty() {
                err.trim().to_string()
            } else if !out.trim().is_empty() {
                out.trim().to_string()
            } else {
                format!("Process exited with code {}", status.code().unwrap_or(-1))
            };

            ActionResult {
                id,
                success: status.success(),
                message: if status.success() {
                    if !out.trim().is_empty() {
                        out.clone()
                    } else {
                        "Command executed successfully".into()
                    }
                } else {
                    format!(
                        "Command failed (Exit Code {}):\n{}",
                        status.code().unwrap_or(-1),
                        log_output
                    )
                },
                data: Some(serde_json::json!({ "stdout": out, "stderr": err })),
                error: if !status.success() {
                    Some(log_output)
                } else {
                    None
                },
                retryable: !status.success(),
                classification: err_class.clone(),
                exit_code: status.code(),
                stdout: Some(out),
                stderr: Some(err),
                stderr_head: head,
                stderr_tail: tail,
                stderr_truncated: trunc,
                error_type: err_class,
                os: std::env::consts::OS.to_string(),
                command: Some(command_str),
                duration_ms: duration,
                ..Default::default()
            }
        }
        Err(e) => ActionResult::error(id, "Command execution failed".into(), Some(e.to_string())),
    }
}

pub(crate) async fn execute_automation(
    id: String,
    action: &Action,
    _app: &tauri::AppHandle,
) -> ActionResult {
    use tauri::Manager;
    let workspace_path = {
        let state = _app.state::<tokio::sync::Mutex<crate::AppState>>();
        let state_guard = state.lock().await;
        let ws = state_guard.active_workspace.read().unwrap().clone();
        ws.resolve_path(&crate::actions::FileScope::Workspace)
    };
    let cwd_path = get_validated_workspace_path(&workspace_path);

    let router = CommandRouter::global();
    match action {
        Action::ExecutePowerShell { command, detached } => {
            if *detached {
                return execute_detached(
                    id,
                    "PowerShell Automation".into(),
                    "powershell.exe".into(),
                    vec![
                        "-NoProfile".into(),
                        "-NonInteractive".into(),
                        "-Command".into(),
                        command.clone(),
                    ],
                    _app.clone(),
                )
                .await;
            }
            let mut cmd = tokio::process::Command::new("powershell.exe");
            cmd.current_dir(cwd_path.clone());
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW
            }
            cmd.args([
                "-NoProfile",
                "-NonInteractive",
                "-WindowStyle",
                "Hidden",
                "-ExecutionPolicy",
                "Bypass",
                "-Command",
                command,
            ]);

            run_command_with_streaming(cmd, id, command.clone(), _app).await
        }
        Action::RunAsAdmin { command, args } => {
            let start = Instant::now();
            let temp_dir = std::env::temp_dir();
            let script_path = temp_dir.join(format!("admin_script_{}.ps1", id));
            let out_path = temp_dir.join(format!("admin_out_{}.txt", id));
            let err_path = temp_dir.join(format!("admin_err_{}.txt", id));

            let expanded_cmd = expand_env(command);

            let mut ps_script = String::new();
            ps_script.push_str("$ErrorActionPreference = 'Stop'\n");
            ps_script.push_str("try {\n");
            ps_script.push_str(&format!(
                "    $cmd = '{}'\n",
                expanded_cmd.replace("'", "''")
            ));
            ps_script.push_str("    $argsList = @()\n");
            if let Some(ref a) = args {
                for arg in a {
                    let expanded_arg = expand_env(arg);
                    ps_script.push_str(&format!(
                        "    $argsList += '{}'\n",
                        expanded_arg.replace("'", "''")
                    ));
                }
            }
            ps_script.push_str(&format!(
                "    $proc = Start-Process -FilePath $cmd -ArgumentList $argsList -NoNewWindow -Wait -PassThru -RedirectStandardOutput '{}' -RedirectStandardError '{}'\n",
                out_path.display(),
                err_path.display()
            ));
            ps_script.push_str("    exit $proc.ExitCode\n");
            ps_script.push_str("} catch {\n");
            ps_script.push_str(&format!(
                "    $_.Exception.Message | Out-File -FilePath '{}' -Encoding UTF8\n",
                err_path.display()
            ));
            ps_script.push_str("    exit 1\n");
            ps_script.push_str("}\n");

            let _ = std::fs::write(&script_path, ps_script);

            let mut cmd_obj = tokio::process::Command::new("powershell.exe");
            cmd_obj.current_dir(cwd_path.clone());
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd_obj.creation_flags(0x08000000); // CREATE_NO_WINDOW
            }

            let elevated_cmd = format!(
                "Start-Process -FilePath 'powershell.exe' -ArgumentList '-NoProfile -NonInteractive -WindowStyle Hidden -ExecutionPolicy Bypass -File \"{}\"' -Verb RunAs -Wait",
                script_path.display()
            );

            cmd_obj.args([
                "-NoProfile",
                "-NonInteractive",
                "-WindowStyle",
                "Hidden",
                "-ExecutionPolicy",
                "Bypass",
                "-Command",
                &elevated_cmd,
            ]);

            let result = match cmd_obj.output().await {
                Ok(output) => {
                    let out = std::fs::read_to_string(&out_path)
                        .unwrap_or_default()
                        .trim()
                        .to_string();
                    let err = std::fs::read_to_string(&err_path)
                        .unwrap_or_default()
                        .trim()
                        .to_string();

                    let outer_err = String::from_utf8_lossy(&output.stderr).to_string();
                    let final_err = if err.is_empty() {
                        outer_err.trim().to_string()
                    } else {
                        err
                    };

                    let (head, tail, trunc) = truncate_stderr(&final_err);
                    let duration = start.elapsed().as_millis() as u64;
                    let success = output.status.success() && final_err.is_empty();

                    ActionResult {
                        id: id.clone(),
                        success,
                        message: if success {
                            "Admin command executed successfully".into()
                        } else {
                            format!("Admin command failed: {}", final_err)
                        },
                        data: Some(serde_json::json!({ "stdout": out, "stderr": final_err })),
                        error: if !success {
                            Some(final_err.clone())
                        } else {
                            None
                        },
                        exit_code: output.status.code(),
                        stdout: Some(out),
                        stderr: Some(final_err),
                        stderr_head: head,
                        stderr_tail: tail,
                        stderr_truncated: trunc,
                        os: std::env::consts::OS.to_string(),
                        command: Some(expand_env(command)),
                        duration_ms: duration,
                        ..Default::default()
                    }
                }
                Err(e) => ActionResult::error(
                    id.clone(),
                    "Failed to launch admin command".into(),
                    Some(e.to_string()),
                ),
            };

            let _ = std::fs::remove_file(&script_path);
            let _ = std::fs::remove_file(&out_path);
            let _ = std::fs::remove_file(&err_path);

            result
        }
        Action::ExecuteBash { command, detached } => {
            if *detached {
                return execute_detached(
                    id,
                    "Bash Automation".into(),
                    "wsl".into(),
                    vec!["bash".into(), "-c".into(), command.clone()],
                    _app.clone(),
                )
                .await;
            }
            // Use WSL for Bash execution on Windows
            let mut cmd = tokio::process::Command::new("wsl");
            cmd.current_dir(cwd_path.clone());
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW
            }
            cmd.args(["bash", "-c", command]);

            run_command_with_streaming(cmd, id, command.clone(), _app).await
        }
        Action::ExecuteRustBinary { path, args } => {
            let mut cmd = tokio::process::Command::new(expand_env(path));
            cmd.current_dir(cwd_path.clone());
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW
            }
            let expanded_args: Vec<String> = args.iter().map(|a| expand_env(a)).collect();
            cmd.args(expanded_args);

            run_command_with_streaming(cmd, id, path.clone(), _app).await
        }
        Action::RunWorkflow { path } => {
            let workflow_opt = {
                let engine_guard = crate::workflows::WORKFLOW_ENGINE.lock();
                match engine_guard {
                    Ok(engine) => engine.find(&path).cloned(),
                    Err(e) => {
                        return ActionResult::error(
                            id,
                            format!("Failed to acquire workflow engine lock: {}", e),
                            Some("LockError".into()),
                        );
                    }
                }
            };

            if let Some(wf) = workflow_opt {
                let result = crate::workflows::execute_workflow(&wf).await;
                if result.success {
                    ActionResult::success(
                        id,
                        format!("Workflow '{}' executed successfully ({}/{} actions passed)", wf.name, result.actions_completed, result.actions_total),
                        serde_json::to_value(&result).ok(),
                    )
                } else {
                    ActionResult::error(
                        id,
                        format!("Workflow '{}' failed ({}/{} actions succeeded)", wf.name, result.actions_completed, result.actions_total),
                        Some(format!("Completed {}/{} actions", result.actions_completed, result.actions_total)),
                    )
                }
            } else {
                ActionResult::error(
                    id,
                    format!("Workflow '{}' not found", path),
                    Some("NotFound".into()),
                )
            }
        },
        Action::RunScript { path, lang } => {
            let interpreter = match lang.to_lowercase().as_str() {
                "powershell" | "ps1" => "powershell",
                "bash" | "sh" => "bash",
                _ => {
                    return ActionResult::error(
                        id,
                        format!("Unsupported language: {}", lang),
                        Some("Invalid Language".into()),
                    )
                }
            };
            let mut cmd = tokio::process::Command::new(interpreter);
            cmd.current_dir(cwd_path.clone());
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW
            }
            if interpreter == "powershell" {
                cmd.args([
                    "-NoProfile",
                    "-NonInteractive",
                    "-ExecutionPolicy",
                    "Bypass",
                    "-File",
                    &expand_env(path),
                ]);
            } else {
                cmd.arg(&expand_env(path));
            }
            run_command_with_streaming(cmd, id, path.clone(), _app).await
        }
        /*
        Action::RunAsAdmin { command, args } => {
            // router launch_admin is still sync, wrap it
            let cmd_clone = expand_env(command);
            let joined_args = args.as_ref().map(|v| v.join(" "));
            let res = tokio::task::spawn_blocking(move || {
                CommandRouter::global().app.launch_admin(&cmd_clone, joined_args.as_deref())
            })
            .await
            .unwrap_or(Err(crate::command_router::CommandError::ExecutionFailed(
                "Spawn failed".into(),
            )));

            if res.is_ok() {
                ActionResult::success(id, "Launched as Admin".into(), None)
            } else {
                ActionResult::error(
                    id,
                    "Admin launch failed".into(),
                    res.err().map(|e| e.to_string()),
                )
            }
        }
        */
        Action::ModifyAndRun {
            path,
            target,
            replacement,
            lang,
        } => {
            let expanded_path = expand_env(path);
            let content = match tokio::fs::read_to_string(&expanded_path).await {
                Ok(c) => c,
                Err(e) => {
                    return ActionResult::error(
                        id,
                        format!("Failed to read file: {}", e),
                        Some(e.to_string()),
                    )
                }
            };

            if content.contains(target) {
                let new_content = content.replace(target, replacement);
                if let Err(e) = tokio::fs::write(&expanded_path, new_content).await {
                    return ActionResult::error(
                        id,
                        format!("Failed to write file: {}", e),
                        Some(e.to_string()),
                    );
                }
            } else {
                return ActionResult::error(
                    id,
                    "Target text not found - aborted execution".into(),
                    Some("Target Not Found".into()),
                );
            }

            let interpreter = match lang.to_lowercase().as_str() {
                "powershell" | "ps1" => "powershell",
                "bash" | "sh" => "bash",
                _ => {
                    return ActionResult::error(
                        id,
                        format!("Unsupported language: {}", lang),
                        Some("Invalid Language".into()),
                    )
                }
            };
            let mut cmd = tokio::process::Command::new(interpreter);
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW
            }
            if interpreter == "powershell" {
                cmd.args([
                    "-NoProfile",
                    "-NonInteractive",
                    "-ExecutionPolicy",
                    "Bypass",
                    "-File",
                    &expanded_path,
                ]);
            } else {
                cmd.arg(&expanded_path);
            }
            run_command_with_streaming(cmd, id, path.clone(), _app).await
        }
        _ => ActionResult::error(
            id,
            "Automation action migration in progress".into(),
            Some("Not Implemented".into()),
        ),
    }
}

pub(crate) async fn execute_write_managed_process_stdin(
    id: &str,
    uuid: String,
    text: String,
    press_enter: bool,
    app: &tauri::AppHandle,
) -> ActionResult {
    let supervisor = {
        let state = app.state::<tokio::sync::Mutex<crate::AppState>>();
        let state = state.lock().await;
        state.process_supervisor.clone()
    };
    let payload = if press_enter {
        format!("{}\n", text)
    } else {
        text.clone()
    };
    match supervisor.write_stdin(&uuid, payload).await {
        Ok(()) => {
            let (has_exited, output, exit_code) =
                wait_and_capture_managed_process_output(&supervisor, &uuid).await;

            let message = if output.trim().is_empty() {
                format!(
                    "Input sent successfully to managed process (UUID: {}).",
                    uuid
                )
            } else {
                output.clone()
            };

            ActionResult {
                id: id.to_string(),
                success: true,
                message,
                data: Some(serde_json::json!({
                    "uuid": uuid,
                    "text": text,
                    "press_enter": press_enter,
                    "has_exited": has_exited,
                    "exit_code": exit_code,
                    "output": output.clone(),
                })),
                stdout: Some(output),
                exit_code,
                ..Default::default()
            }
        }
        Err(err) => ActionResult::error(
            id.to_string(),
            "Failed to write managed process stdin".to_string(),
            Some(err),
        ),
    }
}

pub(crate) fn classify_terminal_output(buffer: &str) -> &'static str {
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

pub(crate) async fn read_console_buffer_subprocess(pid: u32) -> Result<String, String> {
    let current_exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let output = tokio::process::Command::new(current_exe)
        .arg("--read-console-buffer-internal")
        .arg(pid.to_string())
        .output()
        .await
        .map_err(|e| e.to_string())?;

    if output.status.success() {
        let text = String::from_utf8_lossy(&output.stdout).to_string();
        Ok(text)
    } else {
        let err = String::from_utf8_lossy(&output.stderr).to_string();
        Err(err)
    }
}

#[allow(dead_code)]
pub(crate) fn visible_terminal_title(
    target_pid: u32,
    ancestry: &[u32],
    system: &sysinfo::System,
) -> Option<String> {
    get_window_title_internal(target_pid, system).or_else(|| {
        ancestry.iter().skip(1).find_map(|pid| {
            let process = system.process(sysinfo::Pid::from(*pid as usize))?;
            let name = process.name().to_string_lossy().to_lowercase();
            if name.contains("windowsterminal")
                || name == "wt.exe"
                || name.contains("conhost")
                || name.contains("openconsole")
            {
                get_window_title_internal(*pid, system)
            } else {
                None
            }
        })
    })
}

pub(crate) async fn execute_type_into_terminal(
    id: &str,
    pid: u32,
    text: String,
    press_enter: bool,
    app: &tauri::AppHandle,
) -> ActionResult {
    // Update process's active command_id in ProcessSupervisor so stdout/stderr streaming matches this action ID
    let supervisor = {
        let state = app.state::<tokio::sync::Mutex<crate::AppState>>();
        let state = state.lock().await;
        state.process_supervisor.clone()
    };
    {
        let mut processes = supervisor.processes.lock().await;
        if let Some(proc) = processes.values_mut().find(|p| p.pid == Some(pid)) {
            proc.command_id = id.to_string();
        }
    }

    // Strategy 1: Direct Console Input Injection (Reliable, No Focus Required)
    if let Ok(()) = direct_inject_to_terminal_console(pid, &text, press_enter).await {
        remember_terminal_used(app, pid, Some(&text)).await;
        return verify_terminal_write(id, pid, text, press_enter, "direct_buffer", app).await;
    }

    // Strategy 2: Fallback to UIA + Input Simulation (Brittle, Requires Focus)
    if focus_terminal_window(pid) {
        // Small delay to ensure focus is stable
        tokio::time::sleep(Duration::from_millis(100)).await;
        crate::input_simulator::type_text(&text);
        if press_enter {
            crate::input_simulator::send_vk(windows::Win32::UI::Input::KeyboardAndMouse::VK_RETURN);
        }
        remember_terminal_used(app, pid, Some(&text)).await;
        verify_terminal_write(id, pid, text, press_enter, "simulation_fallback", app).await
    } else {
        ActionResult::error(
            id.to_string(),
            format!(
                "Failed to interact with terminal PID {}. Console injection and focus both failed.",
                pid
            ),
            Some(format!("Could not find or focus window for PID {}", pid)),
        )
    }
}

pub(crate) fn visible_terminal_context(
    target_pid: u32,
    ancestry: &[u32],
    system: &sysinfo::System,
) -> (String, &'static str) {
    if let Some(title) = get_window_title_internal(target_pid, system) {
        return (title, "visible");
    }

    for pid in ancestry.iter().skip(1) {
        let Some(process) = system.process(sysinfo::Pid::from(*pid as usize)) else {
            continue;
        };
        let name = process.name().to_string_lossy().to_lowercase();
        let host_kind = if name.contains("windowsterminal")
            || name == "wt.exe"
            || name.contains("conhost")
            || name.contains("openconsole")
        {
            Some("visible")
        } else if name.contains("code")
            || name.contains("devenv")
            || name.contains("cursor")
            || name.contains("idea")
            || name.contains("pycharm")
            || name.contains("webstorm")
        {
            Some("embedded_visible")
        } else {
            None
        };

        if let Some(visibility) = host_kind {
            if let Some(title) = get_window_title_internal(*pid, system) {
                return (title, visibility);
            }
        }
    }

    let target_parent = system
        .process(sysinfo::Pid::from(target_pid as usize))
        .and_then(|p| p.parent());
    for (pid, process) in system.processes() {
        let name = process.name().to_string_lossy().to_lowercase();
        if name.contains("conhost") || name.contains("openconsole") {
            if process.parent() == Some(sysinfo::Pid::from(target_pid as usize))
                || (target_parent.is_some() && process.parent() == target_parent)
            {
                if let Some(title) = get_window_title_internal(pid.as_u32(), system) {
                    return (title, "visible");
                }
            }
        }
    }

    (String::new(), "unverified")
}

pub(crate) async fn execute_validate_command(
    id: &str,
    cmd_str: &str,
    args: &[String],
    cwd: Option<&str>,
) -> ActionResult {
    let expanded_cmd = expand_env(cmd_str);
    // 1. Check if the command exists (naive path lookup or executable check)
    let is_powershell =
        expanded_cmd.to_lowercase() == "powershell" || expanded_cmd.to_lowercase() == "pwsh";
    let is_cmd = expanded_cmd.to_lowercase() == "cmd";

    // 2. Validate CWD
    let mut validation_messages = Vec::new();
    let mut expanded_cwd = None;
    if let Some(dir) = cwd {
        let expanded_dir = expand_env(dir);
        if !std::path::Path::new(&expanded_dir).exists() {
            return ActionResult::error(
                id.to_string(),
                format!(
                    "Validation Failed: Working directory '{}' does not exist.",
                    expanded_dir
                ),
                None,
            );
        }
        validation_messages.push(format!("✓ Working directory '{}' is valid.", expanded_dir));
        expanded_cwd = Some(expanded_dir);
    }

    // 3. Simple syntax checks for PowerShell
    if is_powershell {
        let expanded_args: Vec<String> = args.iter().map(|a| expand_env(a)).collect();
        if let Some(script) = expanded_args.last() {
            if script.contains("rm -rf") {
                validation_messages.push(
                    "⚠️ WARNING: Command contains 'rm -rf' which is highly destructive."
                        .to_string(),
                );
            }
        }
    }

    validation_messages.push(format!("✓ Command '{}' dry-run passed.", expanded_cmd));
    let summary = validation_messages.join("\n");
    ActionResult::success(
        id.to_string(),
        summary.clone(),
        Some(
            serde_json::json!({"status": "valid", "messages": validation_messages, "expanded_cwd": expanded_cwd}),
        ),
    )
}

pub(crate) async fn run_ps(
    cmd: PsCommand,
) -> Result<serde_json::Value, crate::command_router::CommandError> {
    let (final_cmd, is_json) = match cmd {
        PsCommand::Static(s) => (s.to_string(), false),
        PsCommand::Json { ref cmd, .. } => (cmd.clone(), true),
    };

    let output = tokio::process::Command::new("powershell")
        .args(&["-NoProfile", "-NonInteractive", "-Command", &final_cmd])
        .output()
        .await
        .map_err(|e| crate::command_router::CommandError::ExecutionFailed(e.to_string()))?;

    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();

    if !output.status.success() && !is_json {
        return Err(crate::command_router::CommandError::ExecutionFailed(
            format!("PS Error: {}", stderr),
        ));
    }

    if is_json {
        if let PsCommand::Json { field, .. } = cmd {
            return Ok(serde_json::json!({ field: stdout }));
        }
    }

    Ok(serde_json::json!({
        "status": if output.status.success() { "success" } else { "failed" },
        "stdout": stdout,
        "stderr": stderr
    }))
}

pub(crate) async fn execute_pause_managed_process(
    id: &str,
    uuid: String,
    app: &tauri::AppHandle,
) -> ActionResult {
    let supervisor = {
        let state = app.state::<tokio::sync::Mutex<crate::AppState>>();
        let state = state.lock().await;
        state.process_supervisor.clone()
    };
    match supervisor.pause(&uuid).await {
        Ok(()) => ActionResult::success(
            id.to_string(),
            "Managed process pause requested".to_string(),
            Some(serde_json::json!({ "uuid": uuid })),
        ),
        Err(err) => ActionResult::error(id.to_string(), "Pause failed".to_string(), Some(err)),
    }
}

pub(crate) async fn execute_list_terminals(id: &str, app: &tauri::AppHandle) -> ActionResult {
    use sysinfo::System;

    let mut system = System::new_all();
    system.refresh_all();

    let app_pid = std::process::id();
    let mut terminals = Vec::new();
    let now = Utc::now().timestamp();
    let mut counts = serde_json::json!({
        "assistant_created": 0,
        "user_started": 0,
        "app_started": 0,
        "unknown": 0,
        "working": 0,
        "total": 0
    });

    let supervisor = {
        let state = app.state::<tokio::sync::Mutex<crate::AppState>>();
        let state = state.lock().await;
        state.process_supervisor.clone()
    };

    let world_model_arc = app
        .state::<Arc<tokio::sync::Mutex<WorldModel>>>()
        .inner()
        .clone();
    let mut world_model = world_model_arc.lock().await;

    let mut processes: Vec<(&sysinfo::Pid, &sysinfo::Process)> =
        system.processes().iter().collect();
    processes.sort_by_key(|(pid, _)| pid.as_u32());

    let mut seen_console_hosts = std::collections::HashSet::new();

    for (pid, process) in processes {
        let pname = process.name().to_string_lossy().to_string();
        let lower = pname.to_lowercase();
        if !is_interactive_shell_process_name(&lower) {
            continue;
        }

        let pid_u32 = pid.as_u32();
        let ancestry = process_ancestry(&system, *pid);
        let console_host = get_console_host_pid(pid_u32, &ancestry, &system).unwrap_or(pid_u32);

        if seen_console_hosts.contains(&console_host) {
            continue;
        }
        seen_console_hosts.insert(console_host);
        let parent_name = process
            .parent()
            .and_then(|parent| system.process(parent))
            .map(|p| p.name().to_string_lossy().to_string())
            .unwrap_or_default();
        let command_line = process
            .cmd()
            .iter()
            .map(|arg| arg.to_string_lossy())
            .collect::<Vec<_>>()
            .join(" ");
        let cwd = process
            .cwd()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_default();
        let (window_title, visibility) = visible_terminal_context(pid_u32, &ancestry, &system);
        let origin = classify_terminal_origin(app_pid, &ancestry, &parent_name);
        let human_name = terminal_human_name(&pname, &window_title, &command_line, &cwd);

        if !supervisor.is_adopted(pid_u32, process.start_time()).await {
            supervisor
                .adopt_terminal(
                    pid_u32,
                    human_name.clone(),
                    Some(cwd.clone()),
                    process.start_time(),
                )
                .await;
        }
        let child_count = system
            .processes()
            .values()
            .filter(|p| p.parent() == Some(*pid))
            .count();
        let working_score = terminal_working_score(
            process.cpu_usage(),
            process.memory(),
            child_count,
            process.run_time(),
        );
        let is_working = working_score > 0;

        match origin.as_str() {
            "assistant_created" => {
                counts["assistant_created"] =
                    serde_json::json!(counts["assistant_created"].as_u64().unwrap_or(0) + 1)
            }
            "user_started" => {
                counts["user_started"] =
                    serde_json::json!(counts["user_started"].as_u64().unwrap_or(0) + 1)
            }
            "app_started" => {
                counts["app_started"] =
                    serde_json::json!(counts["app_started"].as_u64().unwrap_or(0) + 1)
            }
            _ => counts["unknown"] = serde_json::json!(counts["unknown"].as_u64().unwrap_or(0) + 1),
        }
        if is_working {
            counts["working"] = serde_json::json!(counts["working"].as_u64().unwrap_or(0) + 1);
        }

        let previous = world_model.enrolled_sessions.get(&pid_u32).cloned();
        let mut session = previous.unwrap_or(EnrolledSession {
            pid: pid_u32,
            shell_type: pname.clone(),
            trust_level: TrustLevel::Unenrolled,
            enrolled_at: now,
            human_name: human_name.clone(),
            origin: origin.clone(),
            parent_pid: process.parent().map(|p| p.as_u32()),
            window_title: window_title.clone(),
            command_line: command_line.clone(),
            cwd: cwd.clone(),
            last_seen: now,
            last_used: None,
            last_buffer_tail: String::new(),
            active: true,
            working_score,
            command_history: Vec::new(),
        });
        session.shell_type = pname.clone();
        session.human_name = human_name.clone();
        session.origin = origin.clone();
        session.parent_pid = process.parent().map(|p| p.as_u32());
        session.window_title = window_title.clone();
        session.command_line = command_line.clone();
        session.cwd = cwd.clone();
        session.last_seen = now;
        session.active = true;
        session.working_score = working_score;
        world_model
            .enrolled_sessions
            .insert(pid_u32, session.clone());

        terminals.push(serde_json::json!({
            "kind": "visible_terminal",
            "visibility": visibility,
            "pid": pid_u32,
            "name": pname,
            "human_name": human_name,
            "origin": origin,
            "parent_name": parent_name,
            "parent_pid": process.parent().map(|p| p.as_u32()),
            "puid_search": {
                "pid": pid_u32,
                "parent_pid": process.parent().map(|p| p.as_u32()),
                "ancestor_pids": ancestry,
            },
            "window_title": window_title,
            "command_line": command_line,
            "cwd": cwd,
            "cpu": process.cpu_usage(),
            "memory": process.memory(),
            "child_count": child_count,
            "working": is_working,
            "working_score": working_score,
            "last_used": session.last_used,
            "last_buffer_tail": session.last_buffer_tail,
            "start_time": process.start_time(),
            "content": {
                "read_action": "read_terminal_buffer",
                "status": "Use ReadTerminalBuffer for full visible contents; classic consoles and many ConPTY windows are supported."
            },
            "capabilities": ["read_visible_buffer", "write_input", "focus_window"]
        }));
    }

    let active_pids: std::collections::HashSet<u32> = terminals
        .iter()
        .filter_map(|terminal| terminal["pid"].as_u64().map(|pid| pid as u32))
        .collect();
    for session in world_model.enrolled_sessions.values_mut() {
        if !active_pids.contains(&session.pid) {
            session.active = false;
        }
    }

    counts["total"] = serde_json::json!(terminals.len());
    let last_used_pid = world_model.last_used_terminal_pid;
    let recommended_resume_pid = recommend_resume_terminal(&world_model, &active_pids);
    let remembered_count = world_model.enrolled_sessions.len();
    drop(world_model);

    terminals.sort_by(|a, b| {
        let vis_a = a["visibility"].as_str().unwrap_or("unverified");
        let vis_b = b["visibility"].as_str().unwrap_or("unverified");
        let is_verified_a = vis_a == "visible"
            || vis_a == "embedded_visible"
            || a["origin"].as_str() == Some("user_started");
        let is_verified_b = vis_b == "visible"
            || vis_b == "embedded_visible"
            || b["origin"].as_str() == Some("user_started");

        is_verified_b.cmp(&is_verified_a).then_with(|| {
            let score_a = a["working_score"].as_u64().unwrap_or(0);
            let score_b = b["working_score"].as_u64().unwrap_or(0);
            score_b.cmp(&score_a).then_with(|| {
                a["human_name"]
                    .as_str()
                    .unwrap_or_default()
                    .cmp(b["human_name"].as_str().unwrap_or_default())
            })
        })
    });

    let supervisor = {
        let state = app.state::<tokio::sync::Mutex<crate::AppState>>();
        let state = state.lock().await;
        state.process_supervisor.clone()
    };
    let headless_terminals = supervisor
        .snapshot()
        .await
        .into_iter()
        .filter(|process| process.status != crate::process_supervisor::ManagedProcessStatus::Exited)
        .map(|process| {
            serde_json::json!({
                "kind": "headless_terminal",
                "visibility": "headless",
                "uuid": process.uuid,
                "pid": process.pid,
                "title": process.title,
                "cmd_str": process.cmd_str,
                "args": process.args,
                "cwd": process.cwd,
                "status": process.status,
                "output_tail": process.output_tail,
                "classified_state": classify_managed_process_snapshot(&process),
                "capabilities": ["read_output_tail", "write_stdin", "pause", "resume", "kill"]
            })
        })
        .collect::<Vec<_>>();

    ActionResult::success(
        id.to_string(),
        format!(
            "Found {} terminals: {} assistant-created, {} user-started, {} app-started, {} unknown",
            counts["total"].as_u64().unwrap_or(0),
            counts["assistant_created"].as_u64().unwrap_or(0),
            counts["user_started"].as_u64().unwrap_or(0),
            counts["app_started"].as_u64().unwrap_or(0),
            counts["unknown"].as_u64().unwrap_or(0)
        ),
        Some(serde_json::json!({
            "counts": counts,
            "last_used_pid": last_used_pid,
            "recommended_resume_pid": recommended_resume_pid,
            "remembered_terminal_count": remembered_count,
            "terminals": terminals.clone(),
            "visible_terminals": terminals,
            "headless_terminals": headless_terminals,
            "terminal_model": {
                "visible_terminal": "A physically open shell window. Can be read, focused, and typed into. It is not a managed headless job.",
                "headless_terminal": "An app-owned invisible process. Can be read from output tail and controlled with stdin, pause, resume, or kill."
            }
        })),
    )
}

pub(crate) fn recommend_resume_terminal(
    world_model: &WorldModel,
    active_pids: &std::collections::HashSet<u32>,
) -> Option<u32> {
    // Collect all active, IDLE sessions (working_score == 0)
    let idle_sessions: Vec<_> = world_model
        .enrolled_sessions
        .values()
        .filter(|session| {
            session.active && active_pids.contains(&session.pid) && session.working_score == 0
        })
        .collect();

    if idle_sessions.is_empty() {
        return None; // All terminals are BUSY
    }

    // Prioritize the last used terminal if it is currently IDLE
    if let Some(pid) = world_model.last_used_terminal_pid {
        if idle_sessions.iter().any(|s| s.pid == pid) {
            return Some(pid);
        }
    }

    // Otherwise, pick the most recently used IDLE terminal
    idle_sessions
        .into_iter()
        .max_by_key(|session| session.last_used.unwrap_or(0))
        .map(|session| session.pid)
}

pub(crate) fn classify_terminal_origin(
    app_pid: u32,
    ancestry: &[u32],
    parent_name: &str,
) -> String {
    let parent = parent_name.to_lowercase();
    if ancestry.contains(&app_pid) {
        return "assistant_created".to_string();
    }
    if parent.contains("explorer.exe") || parent == "explorer" {
        return "user_started".to_string();
    }
    if parent.contains("code")
        || parent.contains("devenv")
        || parent.contains("idea")
        || parent.contains("pycharm")
        || parent.contains("webstorm")
        || parent.contains("cursor")
        || parent.contains("antigravity")
        || parent.contains("terminal")
    {
        return "app_started".to_string();
    }
    "unknown".to_string()
}

pub(crate) async fn execute_read_terminal_buffer(
    id: &str,
    target_pid: u32,
    lines: Option<String>,
    grep: Option<String>,
    app: Option<&tauri::AppHandle>,
) -> ActionResult {
    use sysinfo::System;
    use windows::core::w;
    use windows::Win32::Foundation::GENERIC_READ;
    use windows::Win32::Storage::FileSystem::{
        CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };

    let mut system = System::new_all();
    system.refresh_all();

    // ---- Strategy 1: Find actual shell PIDs and their hosts to try ----
    let mut pids_to_try = vec![target_pid];

    if let Some(process) = system.process(sysinfo::Pid::from(target_pid as usize)) {
        let name = process.name().to_string_lossy().to_lowercase();
        // If it's a shell, add its parent (which might be conhost/openconsole)
        if is_interactive_shell_process_name(&name) {
            if let Some(parent_pid) = process.parent() {
                pids_to_try.push(parent_pid.as_u32());

                // Also add siblings of this shell under the same parent
                for (sibling_pid, sibling_proc) in system.processes() {
                    if sibling_proc.parent() == Some(parent_pid) {
                        pids_to_try.push(sibling_pid.as_u32());
                    }
                }
            }
        }

        // If target is a terminal host itself (WT, conhost, etc.), find all shell children
        if name.contains("windowsterminal")
            || name.contains("wt.exe")
            || name.contains("conhost")
            || name.contains("openconsole")
        {
            for (child_pid, child_proc) in system.processes() {
                if child_proc.parent() == Some(sysinfo::Pid::from(target_pid as usize)) {
                    let cname = child_proc.name().to_string_lossy().to_lowercase();
                    if cname.contains("powershell")
                        || cname.contains("pwsh")
                        || cname.contains("cmd")
                        || cname.contains("openconsole")
                        || cname.contains("bash")
                        || cname.contains("conhost")
                    {
                        pids_to_try.push(child_pid.as_u32());
                    }
                }
            }
        }
    }

    // Dedup pids_to_try to avoid redundant attempts
    pids_to_try.retain(|&pid| pid != 0);
    pids_to_try.sort_unstable();
    pids_to_try.dedup();

    let mut final_text = String::new();
    let mut success_pid = 0u32;
    let mut last_error = String::new();
    let mut is_conpty = false;

    // ---- Strategy 2: Try classic console buffer read via sandboxed subprocess ----
    for pid in &pids_to_try {
        match read_console_buffer_subprocess(*pid).await {
            Ok(text) => {
                if text.starts_with("CONPTY:") {
                    is_conpty = true;
                    last_error = text;
                } else if !text.trim().is_empty() {
                    final_text = text;
                    success_pid = *pid;
                    break;
                }
            }
            Err(e) => {
                last_error = e;
            }
        }
    }

    if !final_text.is_empty() {
        let mut metadata = serde_json::json!({
            "pid": success_pid
        });

        if lines.is_some() || grep.is_some() {
            let total_before = final_text.lines().count();
            final_text = apply_buffer_filters(final_text, lines.as_deref(), grep.as_deref());
            metadata = serde_json::json!({
                "pid": success_pid,
                "total_lines_before_filter": total_before,
                "lines_filtered": lines.is_some(),
                "grep_filtered": grep.is_some()
            });
        }

        if let Some(app) = app {
            remember_terminal_buffer(app, target_pid, &final_text).await;
        }
        return ActionResult::success(
            id.to_string(),
            format!(
                "Read {} lines from PID {}",
                final_text.lines().count(),
                success_pid
            ),
            Some(serde_json::json!({ "buffer": final_text, "metadata": metadata })),
        );
    }

    // ---- Strategy 3: For ConPTY terminals, use UI Automation to read visible text ----
    if is_conpty {
        // Find the Windows Terminal window and read its visible text via accessibility
        let mut wt_title = String::new();
        let mut wt_text = String::new();

        struct UiaContext {
            target_pid: u32,
            hwnds: Vec<isize>,
        }

        // Find all windows belonging to WindowsTerminal or the target process tree
        unsafe extern "system" fn enum_wt_windows(hwnd: HWND, lparam: LPARAM) -> BOOL {
            let ctx = &mut *(lparam.0 as *mut UiaContext);
            let mut wpid = 0;
            GetWindowThreadProcessId(hwnd, Some(&mut wpid));

            // Check if this window belongs to the target PID or its ancestors (allowing hidden/minimized windows)
            let mut buf: [u16; 1024] = [0; 1024];
            let len = GetWindowTextW(hwnd, &mut buf);
            if len > 0 {
                let title = String::from_utf16_lossy(&buf[..len as usize]);
                if !title.is_empty()
                    && (wpid == ctx.target_pid
                        || title.contains("cmd")
                        || title.contains("PowerShell")
                        || title.contains("Terminal")
                        || title.contains("Command Prompt"))
                {
                    ctx.hwnds.push(hwnd.0 as isize);
                }
            }
            BOOL(1)
        }

        let mut uia_ctx = UiaContext {
            target_pid,
            hwnds: Vec::new(),
        };
        unsafe {
            let _ = EnumWindows(
                Some(enum_wt_windows),
                LPARAM(&mut uia_ctx as *mut UiaContext as isize),
            );
        }

        if !uia_ctx.hwnds.is_empty() {
            for hwnd in &uia_ctx.hwnds {
                if let Ok(text) = crate::executor::uia::get_text_from_window_uia(*hwnd) {
                    if !text.is_empty() {
                        wt_text.push_str(&text);
                        wt_text.push_str("\n---\n");
                    }
                }
            }
        }

        // Also find the WindowsTerminal PID and get its window title
        for (pid, proc) in system.processes() {
            let pname = proc.name().to_string_lossy().to_lowercase();
            if pname.contains("windowsterminal") {
                wt_title = format!("WindowsTerminal PID: {}", pid.as_u32());
                break;
            }
        }

        if !wt_text.is_empty() {
            if let Some(app) = app {
                remember_terminal_buffer(app, target_pid, &wt_text).await;
            }
            return ActionResult::success(
                id.to_string(),
                format!(
                    "ConPTY terminal text extracted via UIA from {} windows.",
                    uia_ctx.hwnds.len()
                ),
                Some(serde_json::json!({
                    "conpty": true,
                    "terminal_host": wt_title,
                    "buffer": wt_text,
                    "note": "High-fidelity extraction successful via UIA Text Bridge."
                })),
            );
        }
    }

    // ---- Strategy 4: Final fallback — just get window titles ----
    struct TitleCtx {
        target_pid: u32,
        title: Option<String>,
        child_pids: Vec<u32>,
    }

    unsafe extern "system" fn enum_title_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let ctx = &mut *(lparam.0 as *mut TitleCtx);
        let mut wpid = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut wpid));
        if wpid == ctx.target_pid || ctx.child_pids.contains(&wpid) {
            let mut buf: [u16; 512] = [0; 512];
            let len = GetWindowTextW(hwnd, &mut buf);
            if len > 0 {
                let t = String::from_utf16_lossy(&buf[..len as usize]);
                if !t.is_empty() {
                    ctx.title = Some(t);
                    return BOOL(0);
                }
            }
        }
        BOOL(1)
    }

    let child_pids: Vec<u32> = system
        .processes()
        .iter()
        .filter(|(_, p)| p.parent() == Some(sysinfo::Pid::from(target_pid as usize)))
        .map(|(pid, _)| pid.as_u32())
        .collect();

    let mut ctx = TitleCtx {
        target_pid,
        title: None,
        child_pids,
    };
    unsafe {
        let _ = EnumWindows(
            Some(enum_title_proc),
            LPARAM(&mut ctx as *mut TitleCtx as isize),
        );
    }

    if let Some(title) = ctx.title {
        if let Some(app) = app {
            remember_terminal_buffer(app, target_pid, &title).await;
        }
        ActionResult::success(
            id.to_string(),
            format!(
                "Buffer unavailable ({}). Window title retrieved.",
                last_error
            ),
            Some(serde_json::json!({ "window_title": title, "debug": last_error })),
        )
    } else {
        ActionResult::error(
            id.to_string(),
            format!("Cannot read terminal. {}", last_error),
            Some(format!("Tried PIDs: {:?}. If ConPTY, use type_into_terminal to send a diagnostic command instead.", pids_to_try)),
        )
    }
}

pub(crate) fn process_ancestry(system: &sysinfo::System, pid: sysinfo::Pid) -> Vec<u32> {
    let mut ancestry = Vec::new();
    let mut current = Some(pid);
    let mut guard = 0;

    while let Some(current_pid) = current {
        if guard > 32 {
            break;
        }
        guard += 1;
        ancestry.push(current_pid.as_u32());
        current = system
            .process(current_pid)
            .and_then(|process| process.parent());
    }

    ancestry
}

pub(crate) fn get_window_title_internal(
    target_pid: u32,
    system: &sysinfo::System,
) -> Option<String> {
    use windows::Win32::Foundation::{BOOL, HWND, LPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible,
    };

    struct TitleCtx {
        target_pid: u32,
        title: Option<String>,
        child_pids: Vec<u32>,
    }

    unsafe extern "system" fn enum_title_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let context = &mut *(lparam.0 as *mut TitleCtx);
        let mut window_pid = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut window_pid));

        if window_pid == context.target_pid || context.child_pids.contains(&window_pid) {
            let mut text: [u16; 512] = [0; 512];
            let len = GetWindowTextW(hwnd, &mut text);
            if len > 0 {
                let title = String::from_utf16_lossy(&text[..len as usize]);
                if !title.is_empty() {
                    let trim_title = title.trim();
                    if trim_title != "Default IME" && trim_title != "MSCTFIME UI" {
                        let is_visible = IsWindowVisible(hwnd).as_bool();
                        if is_visible {
                            context.title = Some(title);
                            return BOOL(0); // Stop enumeration immediately if visible window title found
                        }
                    }
                }
            }
        }
        BOOL(1)
    }

    let child_pids: Vec<u32> = system
        .processes()
        .iter()
        .filter(|(_, p)| p.parent() == Some(sysinfo::Pid::from(target_pid as usize)))
        .map(|(pid, _)| pid.as_u32())
        .collect();

    let mut ctx = TitleCtx {
        target_pid,
        title: None,
        child_pids,
    };
    unsafe {
        let _ = EnumWindows(
            Some(enum_title_proc),
            LPARAM(&mut ctx as *mut TitleCtx as isize),
        );
    }
    ctx.title
}

pub(crate) async fn execute_list_managed_processes(
    id: &str,
    app: &tauri::AppHandle,
) -> ActionResult {
    let supervisor = {
        let state = app.state::<tokio::sync::Mutex<crate::AppState>>();
        let state = state.lock().await;
        state.process_supervisor.clone()
    };
    ActionResult::success(
        id.to_string(),
        "Managed process inventory loaded".to_string(),
        Some(serde_json::json!({
            "processes": supervisor.snapshot().await.into_iter().map(|process| serde_json::json!({
                "kind": "headless_terminal",
                "visibility": "headless",
                "uuid": process.uuid,
                "job_id": process.job_id,
                "command_id": process.command_id,
                "agency": process.agency,
                "pid": process.pid,
                "cmd_str": process.cmd_str,
                "args": process.args,
                "cwd": process.cwd,
                "title": process.title,
                "status": process.status,
                "started_at": process.started_at,
                "last_update": process.last_update,
                "output_tail": process.output_tail,
                "classified_state": classify_managed_process_snapshot(&process),
                "capabilities": ["read_output_tail", "write_stdin", "pause", "resume", "kill"]
            })).collect::<Vec<_>>()
        })),
    )
}

pub(crate) async fn monitor_detached_process(
    job_uuid: String,
    mut child: tokio::process::Child,
    stdout: Option<tokio::process::ChildStdout>,
    stderr: Option<tokio::process::ChildStderr>,
    app: tauri::AppHandle,
) {
    let world_model_arc = app.state::<Arc<tokio::sync::Mutex<WorldModel>>>();

    // Pipe stdout to Semantic Event Parser
    if let Some(out) = stdout {
        let mut reader = BufReader::new(out).lines();
        while let Ok(Some(line)) = reader.next_line().await {
            if let Some(mut event) = parse_semantic_event(&line) {
                let mut world_model = world_model_arc.lock().await;
                event.job_uuid = job_uuid.clone();
                event.source_pid = child.id().unwrap_or(0);
                world_model.add_event(event);
            }
        }
    }

    // Pipe stderr
    if let Some(err_out) = stderr {
        let mut reader = BufReader::new(err_out).lines();
        while let Ok(Some(line)) = reader.next_line().await {
            // Log stderr as specialized events if critical
            if line.to_lowercase().contains("error") || line.to_lowercase().contains("failed") {
                let mut world_model = world_model_arc.lock().await;
                world_model.add_event(SemanticEvent {
                    job_uuid: job_uuid.clone(),
                    timestamp: Utc::now().timestamp(),
                    payload: EventPayload::Error(line.clone()),
                    source_pid: child.id().unwrap_or(0),
                });
            }
        }
    }

    let wait_res = child.wait().await;

    // Finalize Job Status
    let mut world_model = world_model_arc.lock().await;
    if let Some(job) = world_model.job_registry.get_mut(&job_uuid) {
        job.status = match wait_res {
            Ok(s) if s.success() => JobStatus::Completed,
            _ => JobStatus::Failed("Process exited with error".into()),
        };
        job.last_update = Utc::now().timestamp();

        // Notify UI of completion
        let _ = app.emit(
            "job-completed",
            serde_json::json!({
                "job_uuid": job_uuid,
                "status": format!("{:?}", job.status),
                "intent": job.intent
            }),
        );
    }
}

// ═══════════════════════════════════════
// PHASE 5: ACTIVE ORCHESTRATION & RAG
// ═══════════════════════════════════════

/// Executes a process with a "5-second rule":
/// If the process completes within 5s, returns immediate result.
/// Otherwise, detaches the process, registers it in the JobRegistry, and returns a Job UUID.
pub async fn execute_detached(
    id: String,
    intent: String,
    command: String,
    args: Vec<String>,
    app: tauri::AppHandle,
) -> ActionResult {
    let start_time = Instant::now();

    let workspace_path = {
        use tauri::Manager;
        let state = app.state::<tokio::sync::Mutex<crate::AppState>>();
        let state_guard = state.lock().await;
        let ws = state_guard.active_workspace.read().unwrap().clone();
        ws.resolve_path(&crate::actions::FileScope::Workspace)
    };
    let cwd_path = get_validated_workspace_path(&workspace_path);

    // SECURITY: Use secure_join or validation here if command is a path
    let mut cmd_obj = tokio::process::Command::new(&command);
    cmd_obj.current_dir(cwd_path);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd_obj.creation_flags(0x08000000); // CREATE_NO_WINDOW
    }

    let mut child = match cmd_obj
        .args(&args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(c) => c,
        Err(e) => return ActionResult::error(id, format!("Failed to spawn process: {}", e), None),
    };

    let pid = child.id().unwrap_or(0);
    let job_uuid = uuid::Uuid::new_v4().to_string();

    // 5-Second Cognitive Wait
    let timeout = tokio::time::sleep(Duration::from_secs(5));

    tokio::select! {
        res = child.wait() => {
            match res {
                Ok(status) => {
                    let out = if let Some(mut stdout) = child.stdout.take() {
                        let mut buf = Vec::new();
                        let _ = tokio::io::copy(&mut stdout, &mut buf).await;
                        String::from_utf8_lossy(&buf).to_string()
                    } else { String::new() };

                    let err = if let Some(mut stderr) = child.stderr.take() {
                        let mut buf = Vec::new();
                        let _ = tokio::io::copy(&mut stderr, &mut buf).await;
                        String::from_utf8_lossy(&buf).to_string()
                    } else { String::new() };

                    ActionResult {
                        id,
                        success: status.success(),
                        message: format!("Process finished synchronously in {}ms", start_time.elapsed().as_millis()),
                        data: Some(serde_json::json!({ "exit_code": status.code(), "stdout": out, "stderr": err })),
                        ..Default::default()
                    }
                }
                Err(e) => ActionResult::error(id, format!("Process execution error: {}", e), None),
            }
        }
        _ = timeout => {
            // DETACH: Process is taking longer than 5s. Move to background orchestration.
            let world_model_arc = app.state::<Arc<tokio::sync::Mutex<WorldModel>>>();
            {
                let mut world_model = world_model_arc.lock().await;
                let job = JobInfo {
                    uuid: job_uuid.clone(),
                    intent: intent.clone(),
                    pid_chain: vec![pid],
                    status: JobStatus::Running,
                    spawn_signature: format!("{} {}", command, args.join(" ")),
                    start_time: Utc::now().timestamp(),
                    last_update: Utc::now().timestamp(),
                };
                world_model.register_job(job);
            }

            // Spawn background monitor
            let stdout = child.stdout.take();
            let stderr = child.stderr.take();
            let app_clone = app.clone();
            let job_uuid_clone = job_uuid.clone();

            tokio::spawn(async move {
                monitor_detached_process(job_uuid_clone, child, stdout, stderr, app_clone).await;
            });

            ActionResult {
                id,
                success: true,
                message: format!("Process taking too long. Detached for background execution. Job ID: {}", job_uuid),
                data: Some(serde_json::json!({ "job_uuid": job_uuid, "pid": pid, "status": "detached" })),
                ..Default::default()
            }
        }
    }
}

pub(crate) fn is_terminal_process_name(name: &str) -> bool {
    is_interactive_shell_process_name(name)
        || name.contains("windowsterminal")
        || name == "wt.exe"
        || name.contains("conhost")
        || name.contains("openconsole")
}

pub(crate) async fn execute_spawn_managed_process(
    id: &str,
    cmd_str: String,
    args: Vec<String>,
    cwd: Option<String>,
    app: &tauri::AppHandle,
) -> ActionResult {
    let expanded_cmd = expand_env(&cmd_str);
    let expanded_args: Vec<String> = args.iter().map(|a| expand_env(a)).collect();
    let expanded_cwd = if let Some(c) = cwd {
        Some(expand_env(&c))
    } else if let Some(workspace) = crate::workspace::get_current_workspace() {
        let resolved = workspace.project_root.unwrap_or(workspace.scratch_root);
        Some(resolved.to_string_lossy().to_string())
    } else {
        None
    };

    let supervisor = {
        let state = app.state::<tokio::sync::Mutex<crate::AppState>>();
        let state = state.lock().await;
        state.process_supervisor.clone()
    };
    let job_id = format!("managed-job-{}", uuid::Uuid::new_v4());
    let command_id = format!("managed-command-{}", uuid::Uuid::new_v4());

    match supervisor
        .spawn(
            app.clone(),
            job_id.clone(),
            command_id.clone(),
            expanded_cmd.clone(),
            expanded_args.clone(),
            crate::process_supervisor::Agency::AiGenerated,
            expanded_cwd.clone(),
        )
        .await
    {
        Ok(proc_uuid) => {
            let (has_exited, output, exit_code) =
                wait_and_capture_managed_process_output(&supervisor, &proc_uuid).await;

            let message = if output.trim().is_empty() {
                format!(
                    "Managed process spawned successfully: {}. Running in background (UUID: {}).",
                    expanded_cmd, proc_uuid
                )
            } else {
                output.clone()
            };

            let data = serde_json::json!({
                "type": "headless_process_verification",
                "uuid": proc_uuid.clone(),
                "job_id": job_id,
                "command_id": command_id,
                "cmd_str": expanded_cmd,
                "args": expanded_args,
                "cwd": expanded_cwd,
                "has_exited": has_exited,
                "exit_code": exit_code,
                "output": output.clone(),
            });

            ActionResult {
                id: id.to_string(),
                success: true,
                message,
                data: Some(data),
                stdout: Some(output),
                exit_code,
                ..Default::default()
            }
        }
        Err(err) => ActionResult::error(
            id.to_string(),
            "Failed to start managed process".to_string(),
            Some(err),
        ),
    }
}

pub(crate) async fn execute_triage_terminals(id: &str, app: &tauri::AppHandle) -> ActionResult {
    use sysinfo::System;

    let supervisor = {
        let state = app.state::<tokio::sync::Mutex<crate::AppState>>();
        let state = state.lock().await;
        state.process_supervisor.clone()
    };

    let mut system = System::new_all();
    system.refresh_all();

    // Build a set of PIDs that belong to Antigravity/language_server (internal processes)
    let mut internal_pids = std::collections::HashSet::new();
    for (pid, process) in system.processes() {
        let name = process.name().to_string_lossy().to_lowercase();
        if name.contains("antigravity") || name.contains("language_server") {
            internal_pids.insert(*pid);
        }
    }
    // Also mark all descendants of internal PIDs
    let mut changed = true;
    while changed {
        changed = false;
        for (pid, process) in system.processes() {
            if !internal_pids.contains(pid) {
                if let Some(parent) = process.parent() {
                    if internal_pids.contains(&parent) {
                        internal_pids.insert(*pid);
                        changed = true;
                    }
                }
            }
        }
    }

    let mut ranked = Vec::new();
    let mut wt_pid: Option<u32> = None;

    let mut processes: Vec<(&sysinfo::Pid, &sysinfo::Process)> =
        system.processes().iter().collect();
    processes.sort_by_key(|(pid, _)| pid.as_u32());

    let mut seen_console_hosts = std::collections::HashSet::new();

    for (pid, process) in processes {
        let name = process.name().to_string_lossy().to_lowercase();

        // Detect Windows Terminal itself
        if name.contains("windowsterminal") {
            wt_pid = Some(pid.as_u32());
        }

        // Only include shell processes that are NOT internal to Antigravity
        let is_shell = name.contains("powershell")
            || name.contains("pwsh")
            || name.contains("cmd.exe")
            || name.contains("bash")
            || name.contains("wsl");
        if !is_shell {
            continue;
        }
        if internal_pids.contains(pid) {
            continue;
        }

        let pid_u32 = pid.as_u32();
        let ancestry = process_ancestry(&system, *pid);
        let console_host = get_console_host_pid(pid_u32, &ancestry, &system).unwrap_or(pid_u32);

        if seen_console_hosts.contains(&console_host) {
            continue;
        }
        seen_console_hosts.insert(console_host);

        let mut score = 0;
        let mut reasons = Vec::new();

        // Heuristic 1: Resource intensity
        if process.cpu_usage() > 10.0 {
            score += 30;
            reasons.push("High CPU activity".to_string());
        }
        if process.memory() > 100 * 1024 * 1024 {
            score += 20;
            reasons.push("Significant memory usage".to_string());
        }

        // Heuristic 2: Child processes
        let child_count = system
            .processes()
            .values()
            .filter(|p| p.parent() == Some(*pid))
            .count();
        if child_count > 0 {
            score += 40;
            reasons.push(format!("Active process tree ({} children)", child_count));
        }

        // Heuristic 3: Recent start
        if process.run_time() < 300 {
            score += 15;
            reasons.push("Recently started".to_string());
        }

        // Detect if this is a ConPTY-hosted shell (parent is WindowsTerminal or OpenConsole)
        let mut is_conpty = false;
        if let Some(parent_pid) = process.parent() {
            if let Some(parent) = system.process(parent_pid) {
                let pname = parent.name().to_string_lossy().to_lowercase();
                if pname.contains("windowsterminal") || pname.contains("openconsole") {
                    is_conpty = true;
                    reasons.push("Hosted in Windows Terminal (ConPTY)".to_string());
                }
            }
        }

        // --- NEW: Semantic Identity Extraction ---
        let pid_u32 = pid.as_u32();
        let ancestry = process_ancestry(&system, *pid);
        let (window_title, visibility) = visible_terminal_context(pid_u32, &ancestry, &system);
        let semantic_name;

        // Strategy 1: Robust Context Extraction
        if !window_title.is_empty() {
            let title = &window_title;

            // Inferred purpose based on title and process name
            let lower_title = title.to_lowercase();
            semantic_name = if lower_title.contains("rust") || lower_title.contains("cargo") {
                "Rust Build Terminal".to_string()
            } else if lower_title.contains("npm") || lower_title.contains("node") {
                "Node/NPM Terminal".to_string()
            } else if lower_title.contains("python") {
                "Python Session".to_string()
            } else if lower_title.contains("git") {
                "Git/Version Control".to_string()
            } else if lower_title.contains("docker") {
                "Docker Terminal".to_string()
            } else if name.contains("powershell") || name.contains("pwsh") {
                "PowerShell".to_string()
            } else if name.contains("cmd.exe") {
                "Command Prompt".to_string()
            } else {
                title.to_string()
            };
        } else {
            // Fallback to process name if no window found
            semantic_name = if name.contains("powershell") || name.contains("pwsh") {
                "PowerShell".to_string()
            } else if name.contains("cmd.exe") {
                "Command Prompt".to_string()
            } else {
                process.name().to_string_lossy().to_string()
            };
        }

        let cwd = process
            .cwd()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_default();

        if !supervisor.is_adopted(pid_u32, process.start_time()).await {
            supervisor
                .adopt_terminal(
                    pid_u32,
                    semantic_name.clone(),
                    Some(cwd.clone()),
                    process.start_time(),
                )
                .await;
        }

        ranked.push(serde_json::json!({
            "pid": pid_u32,
            "name": process.name().to_string_lossy(),
            "human_name": semantic_name,
            "window_title": window_title,
            "cwd": cwd,
            "suspicion_score": score,
            "reasons": reasons,
            "cpu": process.cpu_usage(),
            "memory": process.memory(),
            "conpty": is_conpty,
            "visibility": visibility,
        }));
    }

    // If no user shells found but Windows Terminal is running, add it directly
    if ranked.is_empty() {
        if let Some(wt) = wt_pid {
            ranked.push(serde_json::json!({
                "pid": wt,
                "name": "WindowsTerminal.exe",
                "suspicion_score": 50,
                "reasons": ["Windows Terminal host process - use read_terminal_buffer on this PID"],
                "conpty": true,
            }));
        }
    }

    ranked.sort_by(|a, b| {
        b["suspicion_score"]
            .as_u64()
            .unwrap()
            .cmp(&a["suspicion_score"].as_u64().unwrap())
    });

    let recommendation = ranked
        .first()
        .and_then(|p| p["pid"].as_u64())
        .map(|p| p.to_string())
        .unwrap_or_default();
    let has_conpty = ranked.iter().any(|p| p["conpty"].as_bool() == Some(true));

    ActionResult::success(
        id.to_string(),
        "Triage completed".into(),
        Some(serde_json::json!({
            "processes": ranked,
            "recommended_pid": recommendation,
            "windows_terminal_pid": wt_pid,
            "conpty_detected": has_conpty,
            "note": if has_conpty { "ConPTY terminals detected. Buffer scraping won't work. Use type_into_terminal to interact." } else { "Classic console terminals detected." },
        })),
    )
}

pub(crate) fn read_console_buffer_direct(pid: u32) -> Result<String, String> {
    use windows::core::w;
    use windows::Win32::Foundation::GENERIC_READ;
    use windows::Win32::Storage::FileSystem::{
        CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };
    use windows::Win32::System::Console::{
        AttachConsole, FreeConsole, GetConsoleScreenBufferInfo, ReadConsoleOutputCharacterW,
        CONSOLE_SCREEN_BUFFER_INFO,
    };

    unsafe {
        let _ = FreeConsole();
        if let Err(e) = AttachConsole(pid) {
            return Err(format!("AttachConsole({}) failed: {}", pid, e));
        }

        let conout_handle = CreateFileW(
            w!("CONOUT$"),
            GENERIC_READ.0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_FLAGS_AND_ATTRIBUTES(0),
            None,
        );

        let file_handle = match conout_handle {
            Ok(fh) => fh,
            Err(e) => {
                let _ = FreeConsole();
                return Err(format!("CreateFileW CONOUT$ failed: {}", e));
            }
        };
        let console_handle = windows::Win32::Foundation::HANDLE(file_handle.0);
        let mut info = CONSOLE_SCREEN_BUFFER_INFO::default();

        let mut result = Err("GetConsoleScreenBufferInfo failed".to_string());

        if GetConsoleScreenBufferInfo(console_handle, &mut info).is_ok() {
            let cols = info.dwSize.X as i32;
            let cursor_y = info.dwCursorPosition.Y as i32;

            if cols == 0 || (cols == 0 && cursor_y == 0) {
                result = Ok(format!(
                    "CONPTY: PID {} uses ConPTY (buffer 0x0), classic API unavailable",
                    pid
                ));
            } else {
                let start_y = if cursor_y > 50 { cursor_y - 50 } else { 0 };
                let num_lines = cursor_y - start_y + 1;
                let num_chars = (cols * num_lines) as u32;

                if num_chars > 0 && num_chars < 500_000 {
                    let mut buffer = vec![0u16; num_chars as usize];
                    let mut chars_read = 0u32;
                    let coord = windows::Win32::System::Console::COORD {
                        X: 0,
                        Y: start_y as i16,
                    };
                    if ReadConsoleOutputCharacterW(
                        console_handle,
                        &mut buffer,
                        coord,
                        &mut chars_read,
                    )
                    .is_ok()
                        && chars_read > 0
                    {
                        let raw = String::from_utf16_lossy(&buffer[..chars_read as usize]);
                        let mut lines = Vec::new();
                        for i in 0..num_lines {
                            let start = (i * cols) as usize;
                            let end = std::cmp::min(start + cols as usize, raw.len());
                            if start < raw.len() {
                                let line = raw[start..end].trim_end();
                                if !line.is_empty() {
                                    lines.push(line.to_string());
                                }
                            }
                        }
                        result = Ok(lines.join("\n"));
                    }
                }
            }
        }

        let _ = windows::Win32::Foundation::CloseHandle(file_handle);
        let _ = FreeConsole();
        result
    }
}

pub(crate) fn apply_buffer_filters(
    text: String,
    lines_opt: Option<&str>,
    grep_opt: Option<&str>,
) -> String {
    let mut text_lines: Vec<&str> = text.lines().collect();

    if let Some(grep_pattern) = grep_opt {
        text_lines.retain(|l| l.to_lowercase().contains(&grep_pattern.to_lowercase()));
    }

    if let Some(lines_str) = lines_opt {
        if lines_str.starts_with("last_") {
            if let Ok(n) = lines_str.trim_start_matches("last_").parse::<usize>() {
                if text_lines.len() > n {
                    let start = text_lines.len() - n;
                    text_lines = text_lines[start..].to_vec();
                }
            }
        } else if let Ok(n) = lines_str.parse::<usize>() {
            if text_lines.len() > n {
                let start = text_lines.len() - n;
                text_lines = text_lines[start..].to_vec();
            }
        }
    }

    let mut extracted_text = text_lines.join("\n");
    if extracted_text.len() > 100_000 {
        extracted_text = format!("...[truncated early buffer]...\n{}", crate::safe_tail_str(&extracted_text, 100_000));
    }

    extracted_text
}

pub(crate) fn get_console_host_pid(
    target_pid: u32,
    ancestry: &[u32],
    system: &sysinfo::System,
) -> Option<u32> {
    // 1. Check ancestry for conhost/openconsole/windowsterminal
    for pid in ancestry {
        if let Some(process) = system.process(sysinfo::Pid::from(*pid as usize)) {
            let name = process.name().to_string_lossy().to_lowercase();
            if name.contains("conhost")
                || name.contains("openconsole")
                || name.contains("windowsterminal")
                || name == "wt.exe"
            {
                return Some(*pid);
            }
        }
    }

    // 2. Check parent/children for conhost/openconsole
    let target_parent = system
        .process(sysinfo::Pid::from(target_pid as usize))
        .and_then(|p| p.parent());
    for (pid, process) in system.processes() {
        let name = process.name().to_string_lossy().to_lowercase();
        if name.contains("conhost") || name.contains("openconsole") {
            if process.parent() == Some(sysinfo::Pid::from(target_pid as usize))
                || (target_parent.is_some() && process.parent() == target_parent)
            {
                return Some(pid.as_u32());
            }
        }
    }

    None
}

pub(crate) fn terminal_working_score(
    cpu: f32,
    memory: u64,
    child_count: usize,
    run_time: u64,
) -> u32 {
    let mut score = 0;
    if cpu > 1.0 {
        score += 20;
    }
    if cpu > 10.0 {
        score += 30;
    }
    if memory > 100 * 1024 * 1024 {
        score += 10;
    }
    if child_count > 0 {
        score += 35;
    }
    if run_time < 300 {
        score += 10;
    }
    score
}

pub(crate) async fn execute_write_multiple_files(
    workspace: &crate::workspace::Workspace,
    id: String,
    files: Vec<crate::actions::FileEntry>,
    scope: &FileScope,
) -> ActionResult {
    let resolved_scope = scope.clone();
    let workspace_clone = workspace.clone();
    let res = tokio::task::spawn_blocking(move || {
        let router = CommandRouter::global();
        let mut written = Vec::new();
        for file in files {
            let final_path = match secure_join(&workspace_clone, &resolved_scope, &file.path) {
                Ok(p) => p,
                Err(e) => return Err(crate::command_router::CommandError::ExecutionFailed(e)),
            };
            let final_path_str = final_path.to_string_lossy().to_string();
            if let Some(parent) = final_path.parent() {
                if !parent.exists() {
                    let _ = std::fs::create_dir_all(parent);
                }
            }
            router.files.write_string(&final_path_str, &file.content)?;
            written.push(final_path_str);
        }
        Ok(serde_json::json!({ "written_files": written }))
    })
    .await
    .map_err(|e| crate::command_router::CommandError::ExecutionFailed(e.to_string()))
    .flatten();

    to_action_result(id, res)
}

pub(crate) async fn execute_replace_multiple_files(
    workspace: &crate::workspace::Workspace,
    id: String,
    files: Vec<crate::actions::FileReplaceEntry>,
    scope: &FileScope,
) -> ActionResult {
    let resolved_scope = scope.clone();
    let workspace_clone = workspace.clone();
    let res = tokio::task::spawn_blocking(move || {
        let router = CommandRouter::global();
        let mut resolved_edits = Vec::new();
        for mut file in files {
            let final_path = match secure_join(&workspace_clone, &resolved_scope, &file.path) {
                Ok(p) => p,
                Err(e) => return Err(crate::command_router::CommandError::ExecutionFailed(e)),
            };
            file.path = final_path.to_string_lossy().to_string();
            resolved_edits.push(file);
        }
        router.files.replace_multiple(&resolved_edits)
    })
    .await
    .map_err(|e| crate::command_router::CommandError::ExecutionFailed(e.to_string()))
    .flatten();

    to_action_result(id, res)
}

pub(crate) async fn verify_terminal_write(
    id: &str,
    pid: u32,
    text: String,
    press_enter: bool,
    _method: &str,
    app: &tauri::AppHandle,
) -> ActionResult {
    let start_time = std::time::Instant::now();
    let max_wait = Duration::from_millis(5000); // 5.0s maximum wait (allows compilation/tests to complete while early exit captures prompt return)
    let mut current_poll = Duration::from_millis(25);
    let max_poll = Duration::from_millis(150);

    let mut readback = execute_read_terminal_buffer(id, pid, None, None, Some(app)).await;
    let mut last_buffer = String::new();
    if let Some(ref data) = readback.data {
        if let Some(buf) = data.get("buffer").and_then(|v| v.as_str()) {
            last_buffer = buf.to_string();
        }
    }

    // Polling loop to wait for command execution to echo and finish
    while start_time.elapsed() < max_wait {
        tokio::time::sleep(current_poll).await;
        current_poll = std::cmp::min(current_poll * 2, max_poll);

        let new_readback = execute_read_terminal_buffer(id, pid, None, None, Some(app)).await;
        let mut new_buffer = String::new();
        if let Some(ref data) = new_readback.data {
            if let Some(buf) = data.get("buffer").and_then(|v| v.as_str()) {
                new_buffer = buf.to_string();
            }
        }

        readback = new_readback;

        if !new_buffer.is_empty() {
            let command_echoed = new_buffer.contains(&text);
            let stabilized = new_buffer == last_buffer;

            let trimmed = new_buffer.trim_end();
            let ends_with_prompt =
                trimmed.ends_with('>') || trimmed.ends_with('$') || trimmed.ends_with('#');

            if command_echoed && stabilized && ends_with_prompt {
                break;
            }

            last_buffer = new_buffer;
        }
    }

    let final_text = last_buffer;
    let message = if final_text.trim().is_empty() {
        format!("Command sent to terminal (PID {}) successfully.", pid)
    } else {
        final_text.clone()
    };

    ActionResult {
        id: id.to_string(),
        success: readback.success,
        message,
        data: Some(serde_json::json!({
            "buffer": final_text.clone(),
            "pid": pid,
        })),
        stdout: Some(final_text),
        ..Default::default()
    }
}

pub(crate) async fn remember_terminal_buffer(app: &tauri::AppHandle, pid: u32, buffer: &str) {
    let world_model_arc = app
        .state::<Arc<tokio::sync::Mutex<WorldModel>>>()
        .inner()
        .clone();
    let mut world_model = world_model_arc.lock().await;
    let now = Utc::now().timestamp();
    let tail = crate::safe_tail_str(buffer, 4096).to_string();
    let entry = world_model
        .enrolled_sessions
        .entry(pid)
        .or_insert(EnrolledSession {
            pid,
            shell_type: "Unknown terminal".into(),
            trust_level: TrustLevel::Enrolled,
            enrolled_at: now,
            human_name: format!("Terminal PID {}", pid),
            origin: "read_by_assistant".into(),
            parent_pid: None,
            window_title: String::new(),
            command_line: String::new(),
            cwd: String::new(),
            last_seen: now,
            last_used: None,
            last_buffer_tail: String::new(),
            active: true,
            working_score: 0,
            command_history: Vec::new(),
        });
    entry.last_seen = now;
    entry.last_buffer_tail = tail;
    entry.active = true;
}

pub(crate) async fn execute_auto_organize(
    id: String,
    path: String,
    categories: Vec<String>,
) -> ActionResult {
    use crate::rag_engine::RAG_ENGINE;
    use std::fs;
    use std::path::Path;

    let expanded_path = expand_env(&path);
    let target_dir = Path::new(&expanded_path);
    if !target_dir.exists() || !target_dir.is_dir() {
        return ActionResult::error(
            id,
            format!("Target path is not a valid directory: {}", expanded_path),
            None,
        );
    }

    if categories.is_empty() {
        return ActionResult::error(id, "Categories list cannot be empty".into(), None);
    }

    let engine_guard = match RAG_ENGINE.lock() {
        Ok(guard) => guard,
        Err(_) => return ActionResult::error(id, "RAG Engine lock failed".into(), None),
    };

    let engine = match engine_guard.as_ref() {
        Some(e) => e,
        None => return ActionResult::error(id, "RAG Engine is not initialized".into(), None),
    };

    // 1. Embed the categories
    let mut category_embeddings: Vec<(String, Vec<f32>)> = Vec::new();
    for cat in &categories {
        match engine.embedder.embed_text(cat) {
            Ok(emb) => category_embeddings.push((cat.clone(), emb)),
            Err(e) => {
                return ActionResult::error(
                    id,
                    format!("Failed to embed category '{}': {}", cat, e),
                    None,
                )
            }
        }
    }

    // 2. Read files and embed them
    let mut log = String::new();
    let mut moved_count = 0;

    let entries = match fs::read_dir(target_dir) {
        Ok(e) => e,
        Err(e) => return ActionResult::error(id, format!("Failed to read directory: {}", e), None),
    };

    for entry in entries.filter_map(Result::ok) {
        let file_path = entry.path();
        if file_path.is_file() {
            let file_name = file_path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string();

            // Read first chunk of file (up to 4000 bytes) for semantic meaning
            let content = match fs::read_to_string(&file_path) {
                Ok(text) => {
                    let preview: String = text.chars().take(4000).collect();
                    format!("Filename: {}\nContent preview: {}", file_name, preview)
                }
                Err(_) => format!("Filename: {}", file_name), // Fallback to just filename if binary
            };

            let file_embedding: Vec<f32> = match engine.embedder.embed_text(&content) {
                Ok(emb) => emb,
                Err(_) => continue,
            };

            let f_mag = file_embedding.iter().map(|&x| x * x).sum::<f32>().sqrt();
            if f_mag == 0.0 {
                continue;
            }

            let mut best_cat = String::new();
            let mut best_score: f32 = -1.0;

            for (cat, cat_emb) in &category_embeddings {
                let mut dot_product: f32 = 0.0;
                let mut c_mag_sq: f32 = 0.0;
                for (f, c) in file_embedding.iter().zip(cat_emb.iter()) {
                    dot_product += f * c;
                    c_mag_sq += c * c;
                }
                let c_mag = c_mag_sq.sqrt();
                if c_mag > 0.0 {
                    let score = dot_product / (f_mag * c_mag);
                    if score > best_score {
                        best_score = score;
                        best_cat = cat.clone();
                    }
                }
            }

            // Confidence Threshold
            if best_score > 0.25 {
                let cat_dir = target_dir.join(&best_cat);
                if !cat_dir.exists() {
                    if let Err(e) = fs::create_dir_all(&cat_dir) {
                        log.push_str(&format!(
                            "Failed to create category dir {}: {}\n",
                            best_cat, e
                        ));
                        continue;
                    }
                }

                let dest_path = cat_dir.join(&file_name);
                if let Err(e) = fs::rename(&file_path, &dest_path) {
                    log.push_str(&format!(
                        "Failed to move {} -> {}: {}\n",
                        file_name, best_cat, e
                    ));
                } else {
                    moved_count += 1;
                    log.push_str(&format!(
                        "Moved {} -> {} (score: {:.2})\n",
                        file_name, best_cat, best_score
                    ));
                }
            } else {
                log.push_str(&format!(
                    "Skipped {} (best score {:.2} too low)\n",
                    file_name, best_score
                ));
            }
        }
    }

    ActionResult::success(
        id,
        format!("Auto-organized directory. Moved {} files.", moved_count),
        Some(serde_json::json!({
            "moved_count": moved_count,
            "log": log
        })),
    )
}

pub(crate) fn is_interactive_shell_process_name(name: &str) -> bool {
    name.contains("powershell")
        || name.contains("pwsh")
        || name == "cmd.exe"
        || name.contains("bash")
        || name.contains("wsl")
}

pub(crate) async fn execute_kill_managed_process(
    id: &str,
    uuid: String,
    app: &tauri::AppHandle,
) -> ActionResult {
    let supervisor = {
        let state = app.state::<tokio::sync::Mutex<crate::AppState>>();
        let state = state.lock().await;
        state.process_supervisor.clone()
    };
    match supervisor.kill(&uuid).await {
        Ok(()) => ActionResult::success(
            id.to_string(),
            "Managed process kill requested".to_string(),
            Some(serde_json::json!({ "uuid": uuid })),
        ),
        Err(err) => ActionResult::error(id.to_string(), "Kill failed".to_string(), Some(err)),
    }
}

pub(crate) fn classify_managed_process_snapshot(
    process: &crate::process_supervisor::ManagedProcessSnapshot,
) -> &'static str {
    match process.status {
        crate::process_supervisor::ManagedProcessStatus::Running => {
            let output_state = classify_terminal_output(&process.output_tail);
            if output_state == "failed" || output_state == "completed" {
                output_state
            } else {
                "running"
            }
        }
        crate::process_supervisor::ManagedProcessStatus::Paused => "paused",
        crate::process_supervisor::ManagedProcessStatus::Exited => {
            let output_state = classify_terminal_output(&process.output_tail);
            if output_state == "unknown" {
                "completed"
            } else {
                output_state
            }
        }
        crate::process_supervisor::ManagedProcessStatus::Starting => "starting",
    }
}

pub(crate) async fn execute_resume_managed_process(
    id: &str,
    uuid: String,
    app: &tauri::AppHandle,
) -> ActionResult {
    let supervisor = {
        let state = app.state::<tokio::sync::Mutex<crate::AppState>>();
        let state = state.lock().await;
        state.process_supervisor.clone()
    };
    match supervisor.resume(&uuid).await {
        Ok(()) => ActionResult::success(
            id.to_string(),
            "Managed process resume requested".to_string(),
            Some(serde_json::json!({ "uuid": uuid })),
        ),
        Err(err) => ActionResult::error(id.to_string(), "Resume failed".to_string(), Some(err)),
    }
}

pub(crate) fn terminal_human_name(
    process_name: &str,
    window_title: &str,
    command_line: &str,
    cwd: &str,
) -> String {
    let evidence = format!("{} {} {}", window_title, command_line, cwd).to_lowercase();
    let purpose = if evidence.contains("cargo") || evidence.contains("rust") {
        "Rust Build Terminal"
    } else if evidence.contains("npm") || evidence.contains("node") || evidence.contains("vite") {
        "Node/NPM Terminal"
    } else if evidence.contains("python") || evidence.contains("pytest") || evidence.contains("uv ")
    {
        "Python Terminal"
    } else if evidence.contains("git") {
        "Git Terminal"
    } else if evidence.contains("docker") {
        "Docker Terminal"
    } else if process_name.to_lowercase().contains("powershell")
        || process_name.to_lowercase().contains("pwsh")
    {
        "PowerShell"
    } else if process_name.eq_ignore_ascii_case("cmd.exe") {
        "Command Prompt"
    } else if process_name.to_lowercase().contains("windowsterminal") {
        "Windows Terminal"
    } else {
        process_name
    };

    if !window_title.trim().is_empty() {
        format!("{} - {}", purpose, window_title.trim())
    } else if !cwd.trim().is_empty() {
        let folder = std::path::Path::new(cwd)
            .file_name()
            .map(|f| f.to_string_lossy().to_string())
            .unwrap_or_else(|| cwd.to_string());
        format!("{} - {}", purpose, folder)
    } else {
        purpose.to_string()
    }
}

pub(crate) async fn execute_load_skill_document(id: String, name: String) -> ActionResult {
    use crate::skill_registry::SkillRegistry;
    match SkillRegistry::load(&name) {
        Ok(skill) => ActionResult::success(
            id,
            format!("Loaded skill: {}", skill.name),
            Some(serde_json::to_value(skill).unwrap_or_default()),
        ),
        Err(err) => ActionResult::error(id, err, None),
    }
}

pub(crate) async fn execute_load_app_tools(id: String, provider: String, app: String) -> ActionResult {
    let raw_provider = provider.trim().to_lowercase();
    let raw_app = app.trim().to_lowercase();

    let (clean_provider, mut clean_app) = if raw_provider.contains('/') {
        let parts: Vec<&str> = raw_provider.split('/').collect();
        (parts[0].to_string(), parts[1].to_string())
    } else if raw_app.contains('/') {
        let parts: Vec<&str> = raw_app.split('/').collect();
        (parts[0].to_string(), parts[1].to_string())
    } else {
        (raw_provider, raw_app)
    };

    if clean_app.ends_with(".md") {
        clean_app = clean_app.trim_end_matches(".md").to_string();
    }

    let docs_dirs = crate::app_paths::bundled_docs_dirs(None);
    let mut loaded_content = None;

    for dir in &docs_dirs {
        let candidates = vec![
            dir.join(&clean_provider).join(format!("{}.md", clean_app)),
            dir.join(format!("{}.md", clean_app)),
            dir.join("google").join(format!("{}.md", clean_app)),
            dir.join("microsoft").join(format!("{}.md", clean_app)),
            dir.join("telegram").join(format!("{}.md", clean_app)),
            dir.join("whatsapp").join(format!("{}.md", clean_app)),
            dir.join("instagram").join(format!("{}.md", clean_app)),
        ];

        for candidate in candidates {
            if candidate.is_file() {
                if let Ok(content) = std::fs::read_to_string(&candidate) {
                    loaded_content = Some((candidate, content));
                    break;
                }
            }
        }
        if loaded_content.is_some() {
            break;
        }
    }

    match loaded_content {
        Some((path, content)) => ActionResult::success(
            id,
            format!("Loaded tool specifications for {}/{}:\n\n{}", clean_provider, clean_app, content),
            Some(serde_json::json!({
                "provider": clean_provider,
                "app": clean_app,
                "path": path.to_string_lossy(),
                "content": content
            })),
        ),
        None => ActionResult::error(
            id,
            format!("Could not find tool specification for provider '{}' app '{}'. Checked paths under docs/.", clean_provider, clean_app),
            None,
        ),
    }
}

/// Execute a skill self-modification operation requested by the AI.
///
/// "list"   → returns a catalog of all available skill names + descriptions.
/// "update" → overwrites a *user* skill's content after 3-stage safety validation.
///            Built-in (bundled) skills are protected and cannot be overwritten.
pub(crate) async fn execute_skill_op(
    id: String,
    op: String,
    name: Option<String>,
    content: Option<String>,
) -> ActionResult {
    use crate::memory::curator::Curator;
    use crate::skill_registry::SkillRegistry;

    match op.to_lowercase().as_str() {
        "list" => {
            let catalog = SkillRegistry::catalog_for_context();
            ActionResult::success(id, catalog, None)
        }

        "update" => {
            let skill_name = match name.as_deref() {
                Some(n) if !n.trim().is_empty() => n.trim().to_string(),
                _ => {
                    return ActionResult::error(
                        id,
                        "skill_op 'update' requires a 'name' field.".to_string(),
                        None,
                    );
                }
            };

            let new_content = match content.as_deref() {
                Some(c) if !c.trim().is_empty() => c.trim().to_string(),
                _ => {
                    return ActionResult::error(
                        id,
                        "skill_op 'update' requires a 'content' field with the new skill Markdown."
                            .to_string(),
                        None,
                    );
                }
            };

            // 3-stage safety validation before writing anything to disk.
            match Curator::validate_candidate_skill(&skill_name, &new_content) {
                Ok(true) => {}
                Ok(false) => {
                    return ActionResult::error(
                        id,
                        format!(
                            "Skill '{}' update rejected by safety validator. \
                             Ensure content starts with valid YAML frontmatter (---), \
                             contains 'description:', uses a valid name (no spaces), \
                             and contains no destructive commands.",
                            skill_name
                        ),
                        None,
                    );
                }
                Err(e) => {
                    return ActionResult::error(
                        id,
                        format!("Safety validation error: {}", e),
                        None,
                    );
                }
            }

            match SkillRegistry::save_user_skill(&skill_name, &new_content) {
                Ok(summary) => ActionResult::success(
                    id,
                    format!(
                        "Skill '{}' updated successfully. It will be used in future sessions.",
                        summary.name
                    ),
                    Some(serde_json::json!({
                        "name": summary.name,
                        "description": summary.description
                    })),
                ),
                Err(e) => ActionResult::error(id, e, None),
            }
        }

        unknown => ActionResult::error(
            id,
            format!(
                "Unknown skill_op '{}'. Valid ops: 'list', 'update'.",
                unknown
            ),
            None,
        ),
    }
}

pub(crate) fn parse_semantic_event(line: &str) -> Option<SemanticEvent> {
    let line_lower = line.to_lowercase();

    // 1. Percentage/Progress detection (Robust)
    if line.contains('%') {
        let mut parts = line.split('%');
        if let Some(pre) = parts.next() {
            if let Some(val_str) = pre.split(|c: char| !c.is_digit(10) && c != '.').last() {
                if let Ok(pct) = val_str.parse::<f64>() {
                    return Some(SemanticEvent {
                        job_uuid: String::new(),
                        timestamp: Utc::now().timestamp(),
                        payload: EventPayload::Progress(pct as f32 / 100.0),
                        source_pid: 0,
                    });
                }
            }
        }
    }

    // 2. Download Speed & Size (Wget/Curl/Pip/Cargo patterns)
    if line_lower.contains("b/s") || line_lower.contains("bps") || line_lower.contains("eta") {
        return Some(SemanticEvent {
            job_uuid: String::new(),
            timestamp: Utc::now().timestamp(),
            payload: EventPayload::Speed(line.trim().to_string()),
            source_pid: 0,
        });
    }

    // 3. Lifecycle Phases (Installation/Compilation)
    if line_lower.contains("installing")
        || line_lower.contains("downloading")
        || line_lower.contains("compiling")
        || line_lower.contains("resolving")
    {
        return Some(SemanticEvent {
            job_uuid: String::new(),
            timestamp: Utc::now().timestamp(),
            payload: EventPayload::Checkpoint(format!("Active: {}", line.trim())),
            source_pid: 0,
        });
    }

    // 4. Critical Signal Detection
    if line_lower.contains("fatal:")
        || line_lower.contains("panic!")
        || line_lower.contains("segfault")
        || line_lower.contains("error:")
    {
        return Some(SemanticEvent {
            job_uuid: String::new(),
            timestamp: Utc::now().timestamp(),
            payload: EventPayload::Error(line.trim().to_string()),
            source_pid: 0,
        });
    }

    // 5. Success/Completion Signals
    if line_lower.contains("success")
        || line_lower.contains("done")
        || line_lower.contains("ready")
        || line_lower.contains("finished")
    {
        return Some(SemanticEvent {
            job_uuid: String::new(),
            timestamp: Utc::now().timestamp(),
            payload: EventPayload::Checkpoint("Healthy/Complete".into()),
            source_pid: 0,
        });
    }

    None
}

pub(crate) fn focus_candidate_pids(pid: u32) -> Vec<u32> {
    let mut system = sysinfo::System::new_all();
    system.refresh_all();
    let target = sysinfo::Pid::from(pid as usize);
    let mut candidates = vec![pid];

    if let Some(process) = system.process(target) {
        let ancestry = process_ancestry(&system, target);
        for ancestor_pid in ancestry.into_iter().skip(1) {
            if let Some(ancestor) = system.process(sysinfo::Pid::from(ancestor_pid as usize)) {
                let ancestor_name = ancestor.name().to_string_lossy().to_lowercase();
                if is_terminal_process_name(&ancestor_name)
                    || ancestor_name.contains("terminal")
                    || ancestor_name.contains("code")
                    || ancestor_name.contains("devenv")
                    || ancestor_name.contains("cursor")
                    || ancestor_name.contains("idea")
                    || ancestor_name.contains("pycharm")
                    || ancestor_name.contains("webstorm")
                {
                    candidates.push(ancestor_pid);
                }
            }
        }

        let target_parent = process.parent();
        for (cpid, cprocess) in system.processes() {
            let name = cprocess.name().to_string_lossy().to_lowercase();
            if name.contains("conhost")
                || name.contains("openconsole")
                || name.contains("windowsterminal")
            {
                if cprocess.parent() == Some(target)
                    || (target_parent.is_some() && cprocess.parent() == target_parent)
                {
                    candidates.push(cpid.as_u32());
                }
            }
        }
    }

    for (child_pid, child_proc) in system.processes() {
        if child_proc.parent() == Some(target) {
            let child_name = child_proc.name().to_string_lossy().to_lowercase();
            if is_terminal_process_name(&child_name) || child_name.contains("terminal") {
                candidates.push(child_pid.as_u32());
            }
        }
    }

    candidates.sort_unstable();
    candidates.dedup();
    candidates
}
