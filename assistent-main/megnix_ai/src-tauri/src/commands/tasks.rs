use crate::database::{Database, ScheduledTask, ScheduledTaskHistory};
use tauri::{AppHandle, Emitter, State};
use uuid::Uuid;

#[tauri::command]
pub async fn get_scheduled_tasks(
    db: State<'_, Database>,
    status_filter: Option<String>,
) -> Result<Vec<ScheduledTask>, String> {
    db.list_scheduled_tasks(status_filter.as_deref())
        .map_err(|e| format!("Failed to list scheduled tasks: {}", e))
}

#[tauri::command]
pub async fn create_scheduled_task(
    app: AppHandle,
    db: State<'_, Database>,
    title: String,
    description: Option<String>,
    scheduled_time: String,
    priority: Option<String>,
    situation: Option<String>,
    recurrence: Option<String>,
) -> Result<ScheduledTask, String> {
    let task = ScheduledTask {
        id: format!("task-{}", Uuid::new_v4()),
        title,
        description,
        scheduled_time,
        priority: priority.unwrap_or_else(|| "medium".to_string()),
        situation,
        status: "pending".to_string(),
        created_by: "user".to_string(),
        created_at: chrono::Utc::now().to_rfc3339(),
        triggered_at: None,
        recurrence: recurrence.unwrap_or_else(|| "none".to_string()),
        original_time: None,
        rescheduled_count: 0,
        last_run_at: None,
    };

    let created = db
        .create_scheduled_task(&task)
        .map_err(|e| format!("Failed to create scheduled task: {}", e))?;

    let _ = app.emit("scheduled-tasks-updated", &created);
    Ok(created)
}

#[tauri::command]
pub async fn update_scheduled_task_status(
    app: AppHandle,
    db: State<'_, Database>,
    id: String,
    status: String,
) -> Result<(), String> {
    db.update_scheduled_task_status(&id, &status)
        .map_err(|e| format!("Failed to update scheduled task status: {}", e))?;

    let _ = app.emit("scheduled-tasks-updated", serde_json::json!({ "id": id, "status": status }));
    Ok(())
}

#[tauri::command]
pub async fn reschedule_scheduled_task(
    app: AppHandle,
    db: State<'_, Database>,
    id: String,
    new_time: String,
    kind: Option<String>,
    reason: Option<String>,
) -> Result<ScheduledTask, String> {
    let kind_str = kind.unwrap_or_else(|| "postponed".to_string());
    let updated = db
        .reschedule_task(&id, &new_time, &kind_str, reason.as_deref())
        .map_err(|e| format!("Failed to reschedule task: {}", e))?;

    let _ = app.emit("scheduled-tasks-updated", &updated);
    Ok(updated)
}

#[tauri::command]
pub async fn record_scheduled_task_run(
    app: AppHandle,
    db: State<'_, Database>,
    task_id: String,
    task_title: String,
    status: String,
    report: Option<String>,
    advance_recurring: Option<bool>,
) -> Result<(), String> {
    let now_iso = chrono::Utc::now().to_rfc3339();
    let history_entry = ScheduledTaskHistory {
        id: format!("hist-{}", Uuid::new_v4()),
        task_id: task_id.clone(),
        task_title: task_title.clone(),
        run_at: now_iso.clone(),
        status: status.clone(),
        report: report.clone(),
        created_at: now_iso.clone(),
    };

    let _ = db.record_task_history(&history_entry);

    if advance_recurring.unwrap_or(false) {
        let all_tasks = db.list_scheduled_tasks(None).unwrap_or_default();
        if let Some(t) = all_tasks.iter().find(|x| x.id == task_id) {
            if t.recurrence != "none" && !t.recurrence.is_empty() {
                if let Some(next_time) = crate::database::compute_next_recurring_time(&t.scheduled_time, &t.recurrence) {
                    let _ = db.advance_recurring_task(&task_id, &next_time, &now_iso);
                }
            } else {
                let _ = db.update_scheduled_task_status(&task_id, "completed");
            }
        }
    } else if status == "success" || status == "completed" {
        let _ = db.update_scheduled_task_status(&task_id, "completed");
    }

    let _ = app.emit("scheduled-tasks-updated", serde_json::json!({ "task_id": task_id, "status": status }));
    Ok(())
}

#[tauri::command]
pub async fn get_scheduled_task_history(
    db: State<'_, Database>,
    task_id: Option<String>,
    limit: Option<usize>,
) -> Result<Vec<ScheduledTaskHistory>, String> {
    db.get_task_history(task_id.as_deref(), limit.unwrap_or(50))
        .map_err(|e| format!("Failed to get scheduled task history: {}", e))
}

#[tauri::command]
pub async fn delete_scheduled_task(
    app: AppHandle,
    db: State<'_, Database>,
    id: String,
) -> Result<(), String> {
    db.delete_scheduled_task(&id)
        .map_err(|e| format!("Failed to delete scheduled task: {}", e))?;

    let _ = app.emit("scheduled-tasks-updated", serde_json::json!({ "id": id, "deleted": true }));
    Ok(())
}
