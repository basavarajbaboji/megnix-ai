use crate::AppState;
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};

pub struct TaskScheduler;

impl TaskScheduler {
    /// Spawns the background scheduler worker Tokio loop.
    /// Checks every 10 seconds for tasks whose scheduled_time <= now.
    pub fn start(app: AppHandle) {
        tauri::async_runtime::spawn(async move {
            let mut ticker = tokio::time::interval(Duration::from_secs(10));
            // First tick completes immediately, skip it or let it run
            ticker.tick().await;

            loop {
                ticker.tick().await;

                let db = app.state::<crate::database::Database>();

                let now_iso = chrono::Utc::now().to_rfc3339();
                match db.get_due_scheduled_tasks(&now_iso) {
                    Ok(due_tasks) => {
                        for task in due_tasks {
                            println!(
                                "[SCHEDULER] Task due: '{}' (ID: {}, Priority: {})",
                                task.title, task.id, task.priority
                            );

                            // Mark as triggered in database
                            if let Err(e) = db.update_scheduled_task_status(&task.id, "triggered") {
                                eprintln!("[SCHEDULER_ERROR] Failed to update task {}: {}", task.id, e);
                                continue;
                            }

                            // Prepare updated task object with triggered status
                            let mut triggered_task = task.clone();
                            triggered_task.status = "triggered".to_string();
                            triggered_task.triggered_at = Some(now_iso.clone());

                            // Emit triggered event to UI for notification & AI auto-dispatch
                            let _ = app.emit("scheduled-task-triggered", &triggered_task);

                            // Also emit general update event to refresh UI lists and badge count
                            let _ = app.emit("scheduled-tasks-updated", &triggered_task);
                        }
                    }
                    Err(e) => {
                        eprintln!("[SCHEDULER_ERROR] Failed to query due tasks: {}", e);
                    }
                }
            }
        });
    }
}
