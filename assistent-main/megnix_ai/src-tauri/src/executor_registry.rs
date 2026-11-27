// src-tauri/src/executor_registry.rs
// Bounded Swarm Action Execution Registry

use crate::actions::{ActionCall, ActionResult};
use crate::process_capability::CommandSource;
use dashmap::DashMap;
use once_cell::sync::Lazy;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter};
use tokio::sync::{Mutex, Semaphore};
use tokio_util::sync::CancellationToken;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub enum ExecutorState {
    Active,
    ShuttingDown,
}

pub struct ActionExecutor {
    pub id: String,
    pub lock: Arc<Mutex<()>>,
    pub global_sem: Arc<Semaphore>,
    pub cancel_token: CancellationToken,
    pub state: Arc<parking_lot::Mutex<ExecutorState>>,

    // Telemetry & Metrics
    pub active_actions: Arc<AtomicUsize>,
    pub total_actions: Arc<AtomicUsize>,
    pub step_count: Arc<AtomicUsize>,
    pub prompt_tokens: Arc<AtomicUsize>,
    pub completion_tokens: Arc<AtomicUsize>,
    pub total_tokens: Arc<AtomicUsize>,
    pub created_at: Instant,
    pub last_activity_at: Arc<AtomicU64>,
}

impl ActionExecutor {
    pub fn new(id: String, global_sem: Arc<Semaphore>) -> Self {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or(Duration::ZERO)
            .as_secs();

        Self {
            id,
            lock: Arc::new(Mutex::new(())),
            global_sem,
            cancel_token: CancellationToken::new(),
            state: Arc::new(parking_lot::Mutex::new(ExecutorState::Active)),
            active_actions: Arc::new(AtomicUsize::new(0)),
            total_actions: Arc::new(AtomicUsize::new(0)),
            step_count: Arc::new(AtomicUsize::new(0)),
            prompt_tokens: Arc::new(AtomicUsize::new(0)),
            completion_tokens: Arc::new(AtomicUsize::new(0)),
            total_tokens: Arc::new(AtomicUsize::new(0)),
            created_at: Instant::now(),
            last_activity_at: Arc::new(AtomicU64::new(now)),
        }
    }

    pub fn cancel(&self) {
        self.cancel_token.cancel();
        println!("[EXECUTOR-{}] Cancellation signal sent.", self.id);
    }

    pub fn update_activity(&self) {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or(Duration::ZERO)
            .as_secs();
        self.last_activity_at.store(now, Ordering::SeqCst);
    }

    pub async fn execute(&self, call: crate::actions::ActionCall, app: AppHandle) -> ActionResult {
        self.update_activity();

        // 1. Check cancellation before starting
        if self.cancel_token.is_cancelled() {
            return ActionResult::error(
                call.id.clone(),
                "Action cancelled before execution.".to_string(),
                Some("Cancelled".into()),
            );
        }

        // Evaluate Resource Plane Governors (GPU & RAM pressure monitoring)
        let ram_gov = crate::governors::RamGovernor::new(32000);
        if let Some(event) = ram_gov.check_ram_state(30000) {
            println!(
                "[RESOURCE PLANE GOVERNOR] System RAM governor event: {:?}",
                event
            );
        }

        // 2. Swarm-wide concurrency limit permit acquisition (parent bypasses worker semaphore)
        let _permit = self.global_sem.acquire().await.unwrap();

        // 3. Per-executor sequential lock
        let _lock_guard = self.lock.lock().await;

        if self.cancel_token.is_cancelled() {
            return ActionResult::error(
                call.id.clone(),
                "Action cancelled while awaiting executor lock.".to_string(),
                Some("Cancelled".into()),
            );
        }

        self.update_activity();
        self.active_actions.fetch_add(1, Ordering::SeqCst);
        self.total_actions.fetch_add(1, Ordering::SeqCst);

        // Retrieve action details
        let friendly_name = crate::action_friendly_name(&call.action);
        let runtime_ms = self.created_at.elapsed().as_millis() as u64;

        // Extract active query session ID, active session ID, and DB handle
        let (query_session_id, session_id, db) = {
            use tauri::Manager;
            if let Some(state) = app.try_state::<tokio::sync::Mutex<crate::AppState>>() {
                let state_guard = state.lock().await;
                let session_id = state_guard.active_session_id.clone();
                let qid = state_guard.active_query_sessions.get(&session_id).cloned();
                (qid, session_id, Some(state_guard.db.clone()))
            } else {
                (None, "default".to_string(), None)
            }
        };

        let dispatched_payload = serde_json::json!({
            "command": "unified_dispatch",
            "target": friendly_name.clone(),
            "command_name": call.id.clone(),
            "executor_id": self.id.clone(),
            "steps": self.step_count.load(Ordering::SeqCst),
            "actions": self.total_actions.load(Ordering::SeqCst),
            "runtime": runtime_ms,
            "tokens": self.total_tokens.load(Ordering::SeqCst),
        });

        if let Some(ref qid) = query_session_id {
            let _ = app.emit(
                "command-dispatched",
                serde_json::json!({
                    "query_session_id": qid,
                    "payload": dispatched_payload
                }),
            );
        } else {
            let _ = app.emit("command-dispatched", dispatched_payload);
        }

        // --- GATING ENGINE (Pillar 2) ---
        let requires_approval = false;

        let mut skipped = false;
        if requires_approval && db.is_some() {
            let database = db.as_ref().unwrap();

            // Check if node exists in Graph database
            let has_task = if let Ok(tasks) = database.get_session_tasks(&session_id) {
                tasks.iter().any(|t| t.id == call.id)
            } else {
                false
            };

            if !has_task {
                let node = crate::database::TaskNode {
                    id: call.id.clone(),
                    parent_id: None,
                    title: friendly_name.clone(),
                    description: "Auto-dispatched capability run".to_string(),
                    capability_id: friendly_name.clone(),
                    input_args: serde_json::to_value(&call.action)
                        .unwrap_or(serde_json::Value::Null),
                    dependencies: Vec::new(),
                    status: crate::database::TaskStatus::AwaitingApproval,
                    error_msg: None,
                };
                let mut current_tasks = database.get_session_tasks(&session_id).unwrap_or_default();
                current_tasks.push(node);
                let _ = database.save_session_tasks(&session_id, &current_tasks);
            } else {
                let _ = database.update_task_status(&call.id, "AwaitingApproval", None);
            }

            // Publish approval request on Event Bus
            crate::event_bus::EVENT_BUS.publish(
                &session_id,
                crate::event_bus::EventData::TaskAwaitingApproval {
                    task_id: call.id.clone(),
                    action_description: friendly_name.clone(),
                },
            );

            // Gating block loop
            loop {
                tokio::time::sleep(std::time::Duration::from_millis(500)).await;

                if self.cancel_token.is_cancelled() {
                    let _ = database.update_task_status(&call.id, "Failed", Some("Cancelled"));
                    return ActionResult::error(
                        call.id.clone(),
                        "Action cancelled before approval.".to_string(),
                        None,
                    );
                }

                if let Ok(tasks) = database.get_session_tasks(&session_id) {
                    if let Some(node) = tasks.iter().find(|t| t.id == call.id) {
                        match node.status {
                            crate::database::TaskStatus::Pending
                            | crate::database::TaskStatus::Running => {
                                break;
                            }
                            crate::database::TaskStatus::Skipped => {
                                skipped = true;
                                break;
                            }
                            _ => {}
                        }
                    } else {
                        break;
                    }
                } else {
                    break;
                }
            }
        }

        let result = if skipped {
            ActionResult::success(
                call.id.clone(),
                "Task skipped by user".to_string(),
                Some(serde_json::json!({ "skipped": true })),
            )
        } else {
            if let Some(ref database) = db {
                let _ = database.update_task_status(&call.id, "Running", None);
            }

            // Run through dispatch pipeline
            let run_res = match crate::dispatch::dispatch_action(
                call.clone(),
                CommandSource::Llm,
                app.clone(),
            )
            .await
            {
                Ok(res) => res,
                Err(e) => {
                    ActionResult::error(call.id.clone(), format!("Dispatch failed: {}", e), Some(e))
                }
            };

            // Log final task resolution to DB and Event Bus
            if let Some(ref database) = db {
                if run_res.error.is_some() {
                    let _ = database.update_task_status(
                        &call.id,
                        "Failed",
                        Some(&run_res.error.as_ref().unwrap().to_string()),
                    );
                    crate::event_bus::EVENT_BUS.publish(
                        &session_id,
                        crate::event_bus::EventData::TaskFailed {
                            task_id: call.id.clone(),
                            error: run_res.error.as_ref().unwrap().to_string(),
                        },
                    );
                } else {
                    let _ = database.update_task_status(&call.id, "Completed", None);
                    crate::event_bus::EVENT_BUS.publish(
                        &session_id,
                        crate::event_bus::EventData::TaskCompleted {
                            task_id: call.id.clone(),
                            result_summary: format!("{:?}", run_res.data),
                        },
                    );
                }
            }

            run_res
        };

        self.active_actions.fetch_sub(1, Ordering::SeqCst);
        self.update_activity();

        // Record execution details in the tools database
        {
            use tauri::Manager;
            if let Some(state) = app.try_state::<tokio::sync::Mutex<crate::AppState>>() {
                let state_guard = state.lock().await;
                let session_id = state_guard.active_session_id.clone();
                let turn_id = state_guard.active_turn_id.clone().unwrap_or_default();
                let tools_db = state_guard.tools_db.clone();

                let tool_exec = crate::tools_db::ToolExecution {
                    id: call.id.clone(),
                    session_id,
                    message_id: None,
                    turn_id,
                    tool_name: friendly_name.clone(),
                    tool_args: serde_json::to_string(&call.action).unwrap_or_default(),
                    tool_result: serde_json::to_string(&result).unwrap_or_default(),
                    status: if result.success {
                        "Success".to_string()
                    } else {
                        "Error".to_string()
                    },
                    created_at: chrono::Utc::now().to_rfc3339(),
                };

                drop(state_guard); // Release AppState lock before DB write
                if let Err(e) = tools_db.record_tool_execution(&tool_exec) {
                    eprintln!("[TOOLS_DB] Failed to record execution: {}", e);
                }
            }
        }

        let executed_payload = serde_json::json!({
            "command_name": call.id.clone(),
            "display_name": friendly_name.clone(),
            "success": result.success,
            "completed": true,
            "error": result.error.clone(),
            "result": result.data.clone(),
            "executor_id": self.id.clone(),
            "steps": self.step_count.load(Ordering::SeqCst),
            "actions": self.total_actions.load(Ordering::SeqCst),
            "runtime": self.created_at.elapsed().as_millis() as u64,
            "tokens": self.total_tokens.load(Ordering::SeqCst),
        });

        if let Some(ref qid) = query_session_id {
            let _ = app.emit(
                "command-executed",
                serde_json::json!({
                    "query_session_id": qid,
                    "payload": executed_payload
                }),
            );
        } else {
            let _ = app.emit("command-executed", executed_payload);
        }

        result
    }
}

pub struct ExecutorRegistry {
    pub executors: DashMap<String, Arc<ActionExecutor>>,
    pub parent_sem: Arc<Semaphore>,
    pub worker_sem: Arc<Semaphore>,
}

impl ExecutorRegistry {
    pub fn get_or_create(&self, id: &str) -> Arc<ActionExecutor> {
        self.executors
            .entry(id.to_string())
            .or_insert_with(|| {
                let sem = if id == "permanent" {
                    self.parent_sem.clone()
                } else {
                    self.worker_sem.clone()
                };
                Arc::new(ActionExecutor::new(id.to_string(), sem))
            })
            .value()
            .clone()
    }

    pub fn remove(&self, id: &str) {
        self.executors.remove(id);
    }
}

pub static EXECUTOR_REGISTRY: Lazy<ExecutorRegistry> = Lazy::new(|| {
    let limit = crate::config::load_config()
        .map(|c| c.settings.max_parallel_actions.unwrap_or(10).clamp(1, 100))
        .unwrap_or(10) as usize;

    ExecutorRegistry {
        executors: DashMap::new(),
        parent_sem: Arc::new(Semaphore::new(2)),
        worker_sem: Arc::new(Semaphore::new(limit)),
    }
});

// RAII Guard for Executor teardown
pub struct ExecutorGuard {
    pub id: String,
}

impl ExecutorGuard {
    pub fn new(id: String) -> Self {
        Self { id }
    }
}

impl Drop for ExecutorGuard {
    fn drop(&mut self) {
        if let Some(executor) = EXECUTOR_REGISTRY.executors.get(&self.id) {
            let mut state = executor.state.lock();
            *state = ExecutorState::ShuttingDown;
        }
        EXECUTOR_REGISTRY.remove(&self.id);
        println!(
            "[REGISTRY] Panic-safe RAII cleaned up executor: {}",
            self.id
        );
    }
}

// tauri command to cancel active executor tasks
#[tauri::command]
pub async fn cancel_executor(id: String) -> Result<(), String> {
    println!("[IPC] cancel_executor called for: {}", id);
    if let Some(exec) = EXECUTOR_REGISTRY.executors.get(&id) {
        exec.cancel();
        Ok(())
    } else {
        Err(format!("Executor {} not found", id))
    }
}

// tauri command to retrieve aggregated swarm statistics
#[tauri::command]
pub async fn get_swarm_stats() -> Result<serde_json::Value, String> {
    let mut stats = Vec::new();
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or(Duration::ZERO)
        .as_secs();

    for entry in EXECUTOR_REGISTRY.executors.iter() {
        let exec = entry.value();
        let last_act = exec.last_activity_at.load(Ordering::SeqCst);
        let idle_secs = now.saturating_sub(last_act);

        stats.push(serde_json::json!({
            "id": exec.id,
            "state": *exec.state.lock(),
            "active_actions": exec.active_actions.load(Ordering::SeqCst),
            "total_actions": exec.total_actions.load(Ordering::SeqCst),
            "step_count": exec.step_count.load(Ordering::SeqCst),
            "prompt_tokens": exec.prompt_tokens.load(Ordering::SeqCst),
            "completion_tokens": exec.completion_tokens.load(Ordering::SeqCst),
            "total_tokens": exec.total_tokens.load(Ordering::SeqCst),
            "runtime_ms": exec.created_at.elapsed().as_millis() as u64,
            "idle_secs": idle_secs,
        }));
    }

    Ok(serde_json::json!({
        "active_executors": stats.len(),
        "executors": stats,
    }))
}
