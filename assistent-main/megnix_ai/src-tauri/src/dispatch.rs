// src-tauri/src/dispatch.rs
// megnix AI — Secure Action Dispatch Pipeline
// SOLE ENTRY POINT for all system operations.
//
// ACTIVE PIPELINE LAYERS:
//   1. Audit Start              (Logging entry)
//   2. Security Engine          (central static policy + dynamic connector bypass)
//   3. Rollback Prepare         (State checkpointing)
//   4. Confirmation Gate        (User approval for critical actions)
//   5. Execution                (Action fulfillment)
//   6. Audit Finish             (Logging completion)
//
// ID HIERARCHY (every action carries):
//   chat_id    → conversation lifetime
//   session_id → execution session / workflow
//   trace_id   → pipeline trace (one dispatch run)
//   action_id  → atomic action (one executor call)

use crate::actions::{Action, ActionCall, ActionResult};
use crate::command_router::CommandRouter;
use crate::execution_context::ExecutionContext;
use crate::executor::rollback;
use crate::policy::{Decision, RiskClass};
use crate::process_capability::CommandSource;
use crate::security::security_policy;
use crate::{audit, execution_context, executor, trust};
use std::sync::Arc;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum PlanAlignment {
    High,
    Medium,
    Low,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum EvidenceStrength {
    Strong,
    Moderate,
    Weak,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum DispatchRecommendation {
    Execute,
    ExecuteWithObservation { note: String },
    Warn { warning: String },
    RequireReplan { reason: String },
    Reject { violation: String },
}

pub fn evaluate_action_plan_alignment(
    _action_name: &str,
    has_evidence: bool,
    enforce_mode: bool,
) -> DispatchRecommendation {
    if has_evidence {
        DispatchRecommendation::Execute
    } else if enforce_mode {
        DispatchRecommendation::RequireReplan {
            reason: "Action has low plan alignment and missing evidence. Replan required."
                .to_string(),
        }
    } else {
        DispatchRecommendation::ExecuteWithObservation {
            note: "[LOGGING MODE]: Action executed with logging recommendation.".to_string(),
        }
    }
}

/// Dispatches an action call through the secure pipeline.
pub async fn dispatch_action(
    call: crate::actions::ActionCall,
    source: CommandSource,
    app: tauri::AppHandle,
) -> Result<ActionResult, String> {
    use crate::actions::Action;
    use tauri::Manager;
    use tokio::time::{sleep, timeout, Duration};

    let dispatch_start = std::time::Instant::now();
    let action = &call.action;

    // --- CONTEXT GENERATION ---
    let ctx = execution_context::context_for_dispatch(source.clone());
    let id = ctx.action_id.clone();

    // Get cancellation token from AppState's active task
    let cancel_token = {
        if let Some(state_mutex) = app.try_state::<tokio::sync::Mutex<crate::AppState>>() {
            let state_guard = state_mutex.lock().await;
            state_guard
                .runtime_state
                .active_task
                .as_ref()
                .map(|t| t.cancel_token.clone())
        } else {
            None
        }
    };

    if let Some(ref token) = cancel_token {
        if token.is_cancelled() {
            let res = ActionResult::error(
                id.clone(),
                "Task cancelled".to_string(),
                Some("Cancelled".into()),
            );
            return Ok(res);
        }
    }

    // ═══════════════════════════════════════
    // LAYER 0: DEGRADED-MODE & PLAN-AWARE EVALUATION GATE
    // ═══════════════════════════════════════
    let action_name_str = action.name();
    let plan_eval = evaluate_action_plan_alignment(action_name_str, true, false);
    if let DispatchRecommendation::RequireReplan { reason } = plan_eval {
        eprintln!("[PLAN_GATE] Action blocked requiring replan: {}", reason);
        return Ok(ActionResult::error(
            id,
            reason,
            Some("Plan Alignment Gate".into()),
        ));
    }

    {
        if let Some(state_mutex) = app.try_state::<tokio::sync::Mutex<crate::AppState>>() {
            let state_guard = state_mutex.lock().await;
            if state_guard.runtime_state.degraded_mode {
                let risk = crate::policy::classify_action(action);
                if risk >= crate::policy::RiskClass::High {
                    eprintln!(
                        "[DEGRADED] Blocking {:?} action (risk={:?}) — system in degraded mode",
                        std::mem::discriminant(action),
                        risk
                    );
                    let res = ActionResult::error(
                        id,
                        "Action blocked: system is in degraded mode after consecutive failures. \
                         Only safe operations are allowed until a successful action clears the state."
                            .to_string(),
                        Some("Degraded Mode".into()),
                    );
                    return Ok(res);
                }
            }
        }
    }

    eprintln!(
        "{} Dispatch START for {:?}",
        ctx.log_prefix(),
        action_name_str
    );

    // Phase 6 HookContext Initialization
    let hook_ctx = crate::command_router::HookContext::new(action_name_str, &ctx.session_id, None);

    let mut _action_args = serde_json::to_value(action).unwrap_or(serde_json::Value::Null);

    // Phase 6 Pre-Hook Execution Pipeline
    match crate::command_router::HOOK_PIPELINE.run_before_hooks(&hook_ctx, &_action_args) {
        crate::command_router::HookDecision::Continue => {}
        crate::command_router::HookDecision::ReplaceArguments(new_args) => {
            _action_args = new_args;
        }
        crate::command_router::HookDecision::Reject(reason) => {
            crate::command_router::HOOK_PIPELINE.run_cleanup(&hook_ctx);
            let res = ActionResult::error(
                id,
                format!("Hook Rejected Execution: {}", reason),
                Some("Pre-Hook Policy".into()),
            );
            return Ok(res);
        }
        crate::command_router::HookDecision::SkipTool(reason) => {
            crate::command_router::HOOK_PIPELINE.run_cleanup(&hook_ctx);
            let res = ActionResult::success(id, format!("Tool Skipped by Hook: {}", reason), None);
            return Ok(res);
        }
    }

    // ═══════════════════════════════════════
    // LAYER 1: AUDIT START
    // ═══════════════════════════════════════
    let trace = audit::start_with_context(ctx.clone());

    // ═══════════════════════════════════════
    // LAYER 2: SECURITY ENGINE
    // ═══════════════════════════════════════
    // Single decision gate for the entire system.
    let security_decision = crate::security::security_policy::check(action);

    match security_decision {
        Decision::Block(msg) => {
            eprintln!("[SECURITY] Blocker triggered: {}", msg);
            let res =
                ActionResult::error(id, msg.clone(), Some(format!("Security Policy: {}", msg)));
            audit::finish(trace, &res);
            return Ok(res);
        }
        Decision::Ask(_) => {
            let query_session_id = {
                use tauri::Manager;
                if let Some(state) = app.try_state::<tokio::sync::Mutex<crate::AppState>>() {
                    let state_guard = state.lock().await;
                    let session_id = state_guard.active_session_id.clone();
                    state_guard.active_query_sessions.get(&session_id).cloned()
                } else {
                    None
                }
            };

            let mut already_bypassed = false;
            if let Some(ref qid) = query_session_id {
                if crate::security::permission::is_task_bypassed(qid).await {
                    already_bypassed = true;
                }
            }

            let must_verify = (source == crate::process_capability::CommandSource::Llm
                || !call.is_confirmed)
                && !already_bypassed;

            println!(
                "[DISPATCH DEBUG] source={:?}, call.is_confirmed={}, already_bypassed={}, must_verify={}",
                source, call.is_confirmed, already_bypassed, must_verify
            );

            if must_verify {
                let msg = get_confirmation_prompt(action);
                let perm_source = match source {
                    crate::process_capability::CommandSource::Llm => {
                        crate::security::permission::PermissionSource::AI
                    }
                    crate::process_capability::CommandSource::User => {
                        crate::security::permission::PermissionSource::User
                    }
                    _ => crate::security::permission::PermissionSource::System,
                };

                let risk = crate::policy::classify_action(action);
                let risk_level = match risk {
                    crate::policy::RiskClass::Low => "Low".to_string(),
                    crate::policy::RiskClass::Medium => "Medium".to_string(),
                    crate::policy::RiskClass::High => "High".to_string(),
                    crate::policy::RiskClass::Critical => "High".to_string(),
                };

                let warning_text = if risk >= crate::policy::RiskClass::High {
                    Some("This action is classified as high risk and could affect system stability or data integrity.".to_string())
                } else {
                    None
                };

                println!(
                    "[DISPATCH DEBUG] Triggering permission prompt: id={}, risk_level={:?}, msg={}",
                    id, risk_level, msg
                );

                let perm_result = trigger_permission_prompt(
                    &app,
                    id.clone(),
                    action,
                    msg,
                    perm_source,
                    risk_level,
                    warning_text,
                    query_session_id,
                    trace.clone(),
                )
                .await?;

                println!(
                    "[DISPATCH DEBUG] Permission prompt result: {:?}",
                    perm_result
                );

                if let Some(res) = perm_result {
                    return Ok(res);
                }
            }
        }
        Decision::Pass => {}
    }

    // ═══════════════════════════════════════
    // LAYER 3: ROLLBACK PREPARE
    // ═══════════════════════════════════════
    let checkpoint_id = rollback::prepare(action).unwrap_or_else(|e| {
        eprintln!("[DISPATCH] Rollback prepare warning: {}", e);
        None
    });

    // LAYER 4 confirmation is driven by the centralized security policy above.

    // ═══════════════════════════════════════
    // LAYER 5: EXECUTION
    // ═══════════════════════════════════════
    let result = match action {
        // Control flow actions handled at dispatch level (recursion-safe)
        Action::WaitMilliseconds { ms } => {
            sleep(Duration::from_millis(*ms)).await;
            ActionResult::success(id, format!("Waited {}ms", ms), None)
        }
        Action::TimeoutExecution {
            timeout_ms,
            call: inner_call,
        } => {
            match timeout(
                Duration::from_millis(*timeout_ms),
                dispatch_action_recursive(*inner_call.clone(), source.clone(), app.clone()),
            )
            .await
            {
                Ok(Ok(api_res)) => api_res,
                Ok(Err(e)) => {
                    ActionResult::error(id, format!("Inner dispatch error: {}", e), Some(e))
                }
                Err(_) => {
                    ActionResult::error(id, "Action timed out".to_string(), Some("Timeout".into()))
                }
            }
        }
        Action::RetryCommand {
            max_retries,
            call: inner_call,
        } => {
            let mut last_res = ActionResult::error(id.clone(), "Not started".into(), None);
            for i in 0..*max_retries {
                last_res =
                    dispatch_action_recursive(*inner_call.clone(), source.clone(), app.clone())
                        .await
                        .unwrap_or_else(|e| ActionResult::error(id.clone(), e, None));
                if last_res.success {
                    break;
                }
                eprintln!(
                    "[DISPATCH] Retry {}/{} failed. {:?}",
                    i + 1,
                    max_retries,
                    last_res.error
                );
            }
            last_res
        }
        Action::LoopExecution {
            iterations,
            call: inner_call,
        } => {
            let mut last_res = ActionResult::success(id.clone(), "Loop started".into(), None);
            for _ in 0..*iterations {
                last_res =
                    dispatch_action_recursive(*inner_call.clone(), source.clone(), app.clone())
                        .await
                        .unwrap_or_else(|e| ActionResult::error(id.clone(), e, None));
                if !last_res.success {
                    break;
                }
            }
            last_res
        }
        // All other actions → executor
        _ => {
            if let Some(ref token) = cancel_token {
                tokio::select! {
                    res = crate::executor::execute(call.clone(), app.clone()) => res,
                    _ = token.cancelled() => {
                        ActionResult::error(id, "Action cancelled mid-flight".to_string(), Some("Cancelled".into()))
                    }
                }
            } else {
                crate::executor::execute(call.clone(), app.clone()).await
            }
        }
    };

    // --- ROLLBACK COMMIT ---
    if let Some(ref cp_id) = checkpoint_id {
        if result.success {
            rollback::commit(cp_id);
        }
    }

    // --- POST HOOKS & CLEANUP ---
    if result.success {
        trust::record_success(&action);
        let _ = crate::command_router::HOOK_PIPELINE.run_after_success(
            &hook_ctx,
            &result.data.clone().unwrap_or(serde_json::Value::Null),
        );
    } else {
        let err = crate::command_router::CommandError::ExecutionFailed(result.message.clone());
        crate::command_router::HOOK_PIPELINE.run_after_failure(&hook_ctx, &err);
    }
    crate::command_router::HOOK_PIPELINE.run_cleanup(&hook_ctx);

    // ═══════════════════════════════════════
    // LAYER 6: AUDIT & PROMOTION ENGINE FINISH
    // ═══════════════════════════════════════
    audit::finish(trace, &result);

    // Wire Rule-Driven Memory Promotion & Dual-Stream Telemetry Logger into live app runtime
    if let Some(state_mutex) = app.try_state::<tokio::sync::Mutex<crate::AppState>>() {
        let guard = state_mutex.lock().await;
        let current_step = guard
            .dispatch_step_counter
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            + 1;
        let elapsed_ms = dispatch_start.elapsed().as_millis() as u64;
        let payload_content = result.message.clone();
        let is_error = !result.success || payload_content.to_lowercase().contains("error");

        // Structural directory-listing detection: check actual Action variant fields
        let is_dir_list = match action {
            Action::FileSystemOp { op, .. } => matches!(
                op,
                crate::actions::FileOp::List
                    | crate::actions::FileOp::Search
                    | crate::actions::FileOp::Tree
            ),
            Action::ProcessOp { op, .. } => matches!(
                op,
                crate::actions::ProcessOpType::List | crate::actions::ProcessOpType::ListServices
            ),
            Action::SystemInfo { .. } => true,
            _ => false,
        };

        let causal_trace = crate::agent::telemetry::CausalTrace {
            decision_id: Some(format!("act_{}", ctx.action_id)),
            assumption_id: None,
            evidence_id: None,
        };

        let execution_ids = crate::agent::telemetry::ExecutionIdentifiers {
            chat_id: ctx.chat_id.clone(),
            session_id: ctx.session_id.clone(),
            trace_id: ctx.trace_id.clone(),
            action_id: ctx.action_id.clone(),
        };

        guard.telemetry_logger.log_step(
            current_step,
            elapsed_ms,
            payload_content.len(),
            action_name_str,
            1,
            "Live Dispatch Execution",
            causal_trace,
            execution_ids,
        );
    }

    Ok(result)
}

// --- Pipeline helpers ---

/// Generates a human-friendly description of the action for confirmation.
fn get_confirmation_prompt(action: &Action) -> String {
    use crate::actions::FileOp;
    match action {
        Action::FileSystemOp { op, path, .. } => {
            let verb = match op {
                FileOp::Write => "Write to",
                FileOp::Replace => "Replace content in",
                FileOp::Delete => "Permanently delete",
                FileOp::Append => "Add content to",
                FileOp::Rename => "Rename",
                FileOp::Move => "Move",
                FileOp::Archive => "Compress",
                FileOp::Extract => "Extract",
                FileOp::Create => "Create",
                FileOp::CreateDirectory => "Create folder",
                _ => "Perform file operation on",
            };
            format!("{} at path: {}", verb, path)
        }
        Action::ProcessOp { op, path, name, .. } => {
            let target = path.as_deref().or(name.as_deref()).unwrap_or("unknown");
            let verb = match op {
                crate::actions::ProcessOpType::Kill => "Stop/Kill",
                crate::actions::ProcessOpType::StartService => "Start service",
                _ => "Modify",
            };
            format!("{} process: {}", verb, target)
        }
        Action::ExecutePowerShell { .. } => "Execute this PowerShell command?".to_string(),
        Action::RunAsAdmin { command, .. } => {
            format!("Execute {} with Administrator privileges?", command)
        }

        Action::ConnectorOp { op, .. } => {
            let desc = match op.as_str() {
                "send_email" => "Send this email",
                "create_draft" => "Save this email draft",
                "reply_email" => "Send this email reply",
                _ => "Run connected app action",
            };
            format!("{}?", desc)
        }
        Action::ListConnectors => "List connection status of external app connectors?".to_string(),
        Action::ListSkills => "List available skills?".to_string(),
        Action::WorkspaceOp { op, path, .. } => {
            if op == "workspace.snapshot" {
                format!("Take a backup snapshot of '{}'?", path)
            } else {
                format!("Rollback '{}' to previous snapshot?", path)
            }
        }
        Action::ListTerminals => "List open terminal windows?".to_string(),
        Action::EnrollTerminal { pid } => format!("Enroll terminal (PID {}) for automation?", pid),
        Action::TriageTerminals => "Perform autonomous triage on suspicious terminals?".to_string(),
        Action::ReadTerminalBuffer { pid, .. } => {
            if let Some(p) = pid {
                format!("Read text buffer from terminal (PID {})?", p)
            } else {
                "Read text buffer from the last active terminal?".to_string()
            }
        }
        Action::TypeIntoTerminal { text, pid, .. } => {
            if let Some(p) = pid {
                format!("Execute '{}' in terminal (PID {})?", text, p)
            } else {
                format!("Execute '{}' in the last active terminal?", text)
            }
        }
        Action::CloseTerminal { pid, uuid } => {
            if let Some(ref u) = uuid {
                format!("Close background terminal session (UUID: {})?", u)
            } else if let Some(p) = pid {
                format!("Terminate terminal process (PID {})?", p)
            } else {
                "Terminate the last used active terminal session?".to_string()
            }
        }
        Action::ValidateCommand { cmd_str, .. } => {
            format!("Dry run validation for '{}'?", cmd_str)
        }
        Action::SaveUserMemory { content } => format!("Save user memory: {}", content),
        Action::UpdateUserMemory { content, .. } => format!("Update user memory: {}", content),
        Action::DeleteUserMemory { id } => format!("Delete user memory ID: {}", id),

        _ => "Confirm this system action?".to_string(),
    }
}

// ============================================================================
// RECURSIVE DISPATCH HELPER
// ============================================================================

/// Helper for recursion of the dispatch pipeline.
/// Uses Box::pin to handle the recursive future safely.
fn dispatch_action_recursive(
    call: crate::actions::ActionCall,
    source: CommandSource,
    app: tauri::AppHandle,
) -> futures::future::BoxFuture<'static, Result<ActionResult, String>> {
    Box::pin(dispatch_action(call, source, app))
}

// ============================================================================
// LEGACY MAP (unchanged)
// ============================================================================

/// Maps legacy string-based targets and JSON args to the new Action enum.
pub fn map_legacy_to_action(
    target: &str,
    args: &serde_json::Value,
) -> Option<crate::actions::Action> {
    use crate::actions::{Action, FileOp, HardwareTarget, ProcessOpType, SystemInfoTarget};
    let target = target.to_lowercase();
    let make_file_op = |op: FileOp, path: String, target_path: Option<String>, content: Option<String>| {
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

    match target.as_str() {
        // --- File System Hub ---
        "file.read" => Some(make_file_op(FileOp::Read, args["path"].as_str()?.to_string(), None, None)),
        "file.write" => Some(make_file_op(
            FileOp::Write,
            args["path"].as_str()?.to_string(),
            None,
            args["content"].as_str().map(|s| s.to_string()),
        )),
        "file.replace" | "file.replace_content" => Some(Action::FileSystemOp {
            op: FileOp::Replace,
            path: args["path"].as_str()?.to_string(),
            target_path: None,
            content: None,
            scope: None,
            start_line: args.get("start_line").and_then(|v| v.as_u64()).map(|n| n as usize),
            end_line: args.get("end_line").and_then(|v| v.as_u64()).map(|n| n as usize),
            target_content: args
                .get("target_content")
                .or_else(|| args.get("target"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string()),
            replacement_content: args
                .get("replacement_content")
                .or_else(|| args.get("replacement"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string()),
        }),
        "file.append" => Some(make_file_op(
            FileOp::Append,
            args["path"].as_str()?.to_string(),
            None,
            args["content"].as_str().map(|s| s.to_string()),
        )),
        "file.delete" => Some(make_file_op(FileOp::Delete, args["path"].as_str()?.to_string(), None, None)),
        "file.move" | "file.rename" => Some(make_file_op(
            FileOp::Move,
            args.get("source").or_else(|| args.get("old_path"))?.as_str()?.to_string(),
            Some(args.get("destination").or_else(|| args.get("new_path"))?.as_str()?.to_string()),
            None,
        )),
        "file.copy" => Some(make_file_op(
            FileOp::Copy,
            args["source"].as_str()?.to_string(),
            Some(args["destination"].as_str()?.to_string()),
            None,
        )),
        "directory.list" => Some(make_file_op(FileOp::List, args["path"].as_str()?.to_string(), None, None)),
        "file.tree" | "file.read_tree" => Some(make_file_op(FileOp::Tree, args["path"].as_str()?.to_string(), None, None)),
        "file.metadata" | "file.size" => Some(make_file_op(FileOp::Metadata, args["path"].as_str()?.to_string(), None, None)),
        "file.create" => Some(make_file_op(
            FileOp::Create,
            args["path"].as_str()?.to_string(),
            None,
            args.get("content").and_then(|v| v.as_str()).map(|s| s.to_string()),
        )),
        "directory.create" | "folder.create" => Some(make_file_op(
            FileOp::CreateDirectory,
            args["path"].as_str()?.to_string(),
            None,
            None,
        )),
        "file.exists" => Some(make_file_op(FileOp::Exists, args["path"].as_str()?.to_string(), None, None)),
        "file.touch" => Some(make_file_op(FileOp::Touch, args["path"].as_str()?.to_string(), None, None)),
        "file.search_regex" => Some(make_file_op(
            FileOp::FindRegex,
            args["path"].as_str()?.to_string(),
            None,
            args["pattern"].as_str().map(|s| s.to_string()),
        )),
        "file.hash" => Some(make_file_op(FileOp::CalculateHash, args["path"].as_str()?.to_string(), None, None)),
        "file.zip" | "file.archive" => Some(make_file_op(
            FileOp::Archive,
            args["source"].as_str()?.to_string(),
            Some(args["destination"].as_str()?.to_string()),
            None,
        )),
        "file.unzip" | "file.extract" => Some(make_file_op(
            FileOp::Extract,
            args["source"].as_str()?.to_string(),
            Some(args["destination"].as_str()?.to_string()),
            None,
        )),
        "file.permissions.get" => Some(make_file_op(
            FileOp::GetPermissions,
            args["path"].as_str()?.to_string(),
            None,
            None,
        )),
        "file.permissions.set" => Some(make_file_op(
            FileOp::SetPermissions,
            args["path"].as_str()?.to_string(),
            None,
            args["mode"].as_str().map(|s| s.to_string()),
        )),
        "system.disk_space" | "file.disk_space" => Some(make_file_op(
            FileOp::DiskSpace,
            args.get("path").and_then(|v| v.as_str()).unwrap_or("C:").to_string(),
            None,
            None,
        )),
        "file.search" => Some(make_file_op(
            FileOp::Search,
            args["directory"].as_str()?.to_string(),
            None,
            Some(args["pattern"].as_str()?.to_string()),
        )),

        // --- Process Hub ---
        "process.list" => Some(Action::ProcessOp {
            op: ProcessOpType::List,
            name: None,
            pid: None,
            path: None,
            args: None,
        }),
        "process.kill" => {
            let pid_val = args.get("pid")?;
            if let Some(pid) = pid_val.as_u64() {
                Some(Action::ProcessOp {
                    op: ProcessOpType::Kill,
                    pid: Some(pid as u32),
                    name: None,
                    path: None,
                    args: None,
                })
            } else {
                Some(Action::ProcessOp {
                    op: ProcessOpType::Kill,
                    pid: None,
                    name: pid_val.as_str().map(|s| s.to_string()),
                    path: None,
                    args: None,
                })
            }
        }
        "app.launch" => Some(Action::ProcessOp {
            op: ProcessOpType::Launch,
            path: Some(args["path"].as_str()?.to_string()),
            args: args["args"]
                .as_str()
                .map(|s| s.split_whitespace().map(|a| a.to_string()).collect()),
            name: None,
            pid: None,
        }),
        "app.open" | "open" | "open_url" | "browser.open" => Some(Action::ProcessOp {
            op: ProcessOpType::Launch,
            path: Some(
                args.get("target")
                    .or_else(|| args.get("url"))
                    .or_else(|| args.get("path"))?
                    .as_str()?
                    .to_string(),
            ),
            args: None,
            name: None,
            pid: None,
        }),

        // --- Hardware Hub ---
        "audio.output.volume" | "volume.set" => Some(Action::HardwareControl {
            target: HardwareTarget::Volume,
            value: Some(args["value"].as_f64()? as i32),
            enabled: None,
        }),
        "audio.output.mute" | "volume.mute" => Some(Action::HardwareControl {
            target: HardwareTarget::Mute,
            value: None,
            enabled: Some(args["mute"].as_bool().unwrap_or(true)),
        }),
        "brightness.set" | "display.brightness.set" => Some(Action::HardwareControl {
            target: HardwareTarget::Brightness,
            value: Some(args["value"].as_u64()? as i32),
            enabled: None,
        }),

        // --- System Info Hub ---
        "system.info.os" => Some(Action::SystemInfo {
            targets: vec![SystemInfoTarget::OsVersion],
        }),
        "system.info.memory" => Some(Action::SystemInfo {
            targets: vec![SystemInfoTarget::Memory],
        }),
        "system.info.uptime" => Some(Action::SystemInfo {
            targets: vec![SystemInfoTarget::Uptime],
        }),

        // --- Core Actions ---
        "image.generate" => Some(Action::GenerateImage {
            prompt: args["prompt"].as_str()?.to_string(),
            negative_prompt: args
                .get("negative_prompt")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string()),
            width: args.get("width").and_then(|v| v.as_u64()).map(|v| v as u32),
            height: args
                .get("height")
                .and_then(|v| v.as_u64())
                .map(|v| v as u32),
            steps: args.get("steps").and_then(|v| v.as_u64()).map(|v| v as u32),
            guidance: args
                .get("guidance")
                .and_then(|v| v.as_f64())
                .map(|v| v as f32),
            model: args
                .get("model")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string()),
        }),
        "screenshot" | "ui.screenshot" => Some(Action::TakeScreenshot),
        "notification.show" | "notify" => Some(Action::Speak {
            text: args["message"].as_str()?.to_string(),
        }),

        // --- Terminal & Process Hub ---
        "terminal.list" => Some(Action::ListTerminals),
        "terminal.enroll" => {
            let pid = args.get("pid").and_then(|v| {
                v.as_u64()
                    .map(|n| n as u32)
                    .or_else(|| v.as_str().and_then(|s| s.parse::<u32>().ok()))
            })?;
            Some(Action::EnrollTerminal { pid })
        }
        "terminal.create" => Some(Action::CreateTerminalTab {
            shell: args
                .get("shell")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string()),
            title: args
                .get("title")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string()),
        }),
        "terminal.type" => {
            let pid = args.get("pid").and_then(|v| {
                v.as_u64()
                    .map(|n| n as u32)
                    .or_else(|| v.as_str().and_then(|s| s.parse::<u32>().ok()))
            });
            let text = args.get("text")?.as_str()?.to_string();
            let press_enter = args
                .get("press_enter")
                .or_else(|| args.get("pressEnter"))
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            Some(Action::TypeIntoTerminal {
                pid,
                text,
                press_enter,
            })
        }
        "terminal.triage" => Some(Action::TriageTerminals),
        "terminal.read" => {
            let pid = args.get("pid").and_then(|v| {
                v.as_u64()
                    .map(|n| n as u32)
                    .or_else(|| v.as_str().and_then(|s| s.parse::<u32>().ok()))
            });
            let lines = args
                .get("lines")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let grep = args
                .get("grep")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            Some(Action::ReadTerminalBuffer { pid, lines, grep })
        }
        "terminal.spawn_headless" => {
            let cmd_str = args
                .get("cmd_str")
                .or_else(|| args.get("cmd"))
                .or_else(|| args.get("command"))?
                .as_str()?
                .to_string();
            let cmd_args = if let Some(arr) = args.get("args").and_then(|v| v.as_array()) {
                arr.iter()
                    .filter_map(|v| v.as_str().map(|s| s.to_string()))
                    .collect()
            } else if let Some(s) = args.get("args").and_then(|v| v.as_str()) {
                s.split_whitespace().map(|a| a.to_string()).collect()
            } else {
                Vec::new()
            };
            let cwd = args
                .get("cwd")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            Some(Action::SpawnManagedProcess {
                cmd_str,
                args: cmd_args,
                cwd,
            })
        }
        "terminal.close" => {
            let pid = args.get("pid").and_then(|v| {
                v.as_u64()
                    .map(|n| n as u32)
                    .or_else(|| v.as_str().and_then(|s| s.parse::<u32>().ok()))
            });
            let uuid = args
                .get("uuid")
                .or_else(|| args.get("id"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            Some(Action::CloseTerminal { pid, uuid })
        }
        "process.spawn" => {
            let cmd_str = args
                .get("cmd_str")
                .or_else(|| args.get("cmd"))
                .or_else(|| args.get("command"))?
                .as_str()?
                .to_string();
            let cmd_args = if let Some(arr) = args.get("args").and_then(|v| v.as_array()) {
                arr.iter()
                    .filter_map(|v| v.as_str().map(|s| s.to_string()))
                    .collect()
            } else if let Some(s) = args.get("args").and_then(|v| v.as_str()) {
                s.split_whitespace().map(|a| a.to_string()).collect()
            } else {
                Vec::new()
            };
            let cwd = args
                .get("cwd")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            Some(Action::SpawnManagedProcess {
                cmd_str,
                args: cmd_args,
                cwd,
            })
        }
        "process.write_stdin" => {
            let uuid = args.get("uuid")?.as_str()?.to_string();
            let text = args.get("text")?.as_str()?.to_string();
            let press_enter = args
                .get("press_enter")
                .or_else(|| args.get("pressEnter"))
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            Some(Action::WriteManagedProcessStdin {
                uuid,
                text,
                press_enter,
            })
        }
        "process.pause" => {
            let uuid = args.get("uuid")?.as_str()?.to_string();
            Some(Action::PauseManagedProcess { uuid })
        }
        "process.resume" => {
            let uuid = args.get("uuid")?.as_str()?.to_string();
            Some(Action::ResumeManagedProcess { uuid })
        }
        "process.kill_managed" => {
            let uuid = args.get("uuid")?.as_str()?.to_string();
            Some(Action::KillManagedProcess { uuid })
        }
        "process.list_managed" => Some(Action::ListManagedProcesses),
        "terminal.validate_command" => {
            let cmd_str = args
                .get("cmd_str")
                .or_else(|| args.get("cmd"))
                .or_else(|| args.get("command"))?
                .as_str()?
                .to_string();
            let cmd_args = if let Some(arr) = args.get("args").and_then(|v| v.as_array()) {
                arr.iter()
                    .filter_map(|v| v.as_str().map(|s| s.to_string()))
                    .collect()
            } else if let Some(s) = args.get("args").and_then(|v| v.as_str()) {
                s.split_whitespace().map(|a| a.to_string()).collect()
            } else {
                Vec::new()
            };
            let cwd = args
                .get("cwd")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            Some(Action::ValidateCommand {
                cmd_str,
                args: cmd_args,
                cwd,
            })
        }

        "connector.list" | "connectors.list" | "connector_status" => Some(Action::ListConnectors),
        "skill.list" | "skills.list" => Some(Action::ListSkills),
        "current_session_search" | "session.current_search" => {
            let query = args
                .get("query")
                .or_else(|| args.get("q"))
                .and_then(|v| v.as_str())?
                .to_string();
            let limit = args
                .get("limit")
                .and_then(|v| v.as_u64())
                .map(|n| n as usize);
            Some(Action::CurrentSessionSearch { query, limit })
        }
        "session_content_search" | "session.content_search" => {
            let query = args
                .get("query")
                .or_else(|| args.get("q"))
                .and_then(|v| v.as_str())?
                .to_string();
            let focus = args
                .get("focus")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let limit = args
                .get("limit")
                .and_then(|v| v.as_u64())
                .map(|n| n as usize);
            Some(Action::SessionContentSearch {
                query,
                focus,
                limit,
            })
        }
        "tool_history_search" | "session.tools_history_search" => {
            let query = args
                .get("query")
                .or_else(|| args.get("q"))
                .and_then(|v| v.as_str())?
                .to_string();
            let scope = args
                .get("scope")
                .and_then(|v| v.as_str())
                .unwrap_or("current")
                .to_string();
            let limit = args
                .get("limit")
                .and_then(|v| v.as_u64())
                .map(|n| n as usize);
            Some(Action::ToolHistorySearch {
                query,
                scope,
                limit,
            })
        }
        "memory.save" | "save_user_memory" => {
            let content = args.get("content")?.as_str()?.to_string();
            Some(Action::SaveUserMemory { content })
        }
        "memory.update" | "update_user_memory" => {
            let id = args.get("id")?.as_str()?.to_string();
            let content = args.get("content")?.as_str()?.to_string();
            Some(Action::UpdateUserMemory { id, content })
        }
        "memory.delete" | "delete_user_memory" => {
            let id = args.get("id")?.as_str()?.to_string();
            Some(Action::DeleteUserMemory { id })
        }
        _ => None,
    }
}

async fn trigger_permission_prompt(
    app: &tauri::AppHandle,
    id: String,
    action: &Action,
    msg: String,
    perm_source: crate::security::permission::PermissionSource,
    risk_level: String,
    warning: Option<String>,
    query_session_id: Option<String>,
    trace: audit::AuditTrace,
) -> Result<Option<ActionResult>, String> {
    use tauri::Emitter;
    let _ = app.emit(
        "chat-response",
        serde_json::json!({
            "content": format!("\n[System]: Awaiting authorization for {}...", msg),
            "streaming": true
        }),
    );

    match crate::security::permission::request_interactive(
        app,
        id.clone(),
        action,
        msg.clone(),
        perm_source,
        risk_level,
        warning,
    )
    .await
    {
        Ok(crate::security::permission::PermissionResult::Allowed) => {
            println!("[DISPATCH] Permission granted for {}", id);
            Ok(None)
        }
        Ok(crate::security::permission::PermissionResult::AllowAllForTask) => {
            println!(
                "[DISPATCH] Permission granted (Allow All for Task) for {}",
                id
            );
            if let Some(ref qid) = query_session_id {
                crate::security::permission::register_bypassed_task(qid.clone()).await;
            }
            Ok(None)
        }
        Ok(crate::security::permission::PermissionResult::Rejected) => {
            let res = ActionResult::error(
                id,
                "Action explicitly rejected by user".to_string(),
                Some("Permission Denied".into()),
            );
            audit::finish(trace, &res);
            Ok(Some(res))
        }
        Ok(crate::security::permission::PermissionResult::TimedOut) => {
            let res = ActionResult::error(
                id,
                "Authorization timed out after 300 seconds".to_string(),
                Some("Permission Timeout".into()),
            );
            audit::finish(trace, &res);
            Ok(Some(res))
        }
        Err(e) => {
            let res = ActionResult::error(
                id,
                format!("Internal permission error: {}", e),
                Some("System Error".into()),
            );
            audit::finish(trace, &res);
            Ok(Some(res))
        }
    }
}
