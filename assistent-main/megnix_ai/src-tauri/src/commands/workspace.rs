use crate::database::{SessionMetadata, SessionResource, SessionVariable, TimelineEvent};
use crate::AppState;
use chrono::Utc;
use tauri::State;
use tokio::sync::Mutex;

#[tauri::command]
pub async fn get_session_metadata(
    state: State<'_, Mutex<AppState>>,
    session_id: String,
) -> Result<SessionMetadata, String> {
    let state = state.lock().await;
    let mut meta = state
        .db
        .get_session_metadata(&session_id)
        .map_err(|e| e.to_string())?;

    // Fallback sandbox folder logic (Step 1.3)
    if meta.root_folder.is_none() || meta.root_folder.as_ref().unwrap().is_empty() {
        let fallback_path = crate::app_paths::session_workspace_dir(&session_id);
        meta.root_folder = Some(fallback_path.to_string_lossy().to_string());
    }

    Ok(meta)
}

#[tauri::command]
pub async fn update_session_metadata(
    state: State<'_, Mutex<AppState>>,
    session_id: String,
    root_folder: Option<String>,
    current_goal: Option<String>,
    notes: Option<String>,
    variables: Option<String>,
    context_memory: Option<String>,
    template_name: Option<String>,
) -> Result<(), String> {
    let state = state.lock().await;
    state
        .db
        .update_session_metadata(
            &session_id,
            root_folder,
            current_goal,
            notes,
            variables,
            context_memory,
            template_name,
        )
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub async fn get_session_resources(
    state: State<'_, Mutex<AppState>>,
    session_id: String,
) -> Result<Vec<SessionResource>, String> {
    let state = state.lock().await;
    let res = state
        .db
        .get_session_resources(&session_id)
        .map_err(|e| e.to_string())?;
    Ok(res)
}

#[tauri::command]
pub async fn add_session_resource(
    state: State<'_, Mutex<AppState>>,
    session_id: String,
    resource_type: String,
    resource_path: String,
    alias: Option<String>,
) -> Result<String, String> {
    let state = state.lock().await;
    let id = state
        .db
        .add_session_resource(
            &session_id,
            &resource_type,
            &resource_path,
            alias.as_deref(),
        )
        .map_err(|e| e.to_string())?;

    // Log timeline event
    let _ = state.db.add_session_timeline_event(
        &session_id,
        "resource_added",
        &format!("Added {} resource: {}", resource_type, resource_path),
        None,
    );

    Ok(id)
}

#[tauri::command]
pub async fn delete_session_resource(
    state: State<'_, Mutex<AppState>>,
    resource_id: String,
    session_id: String,
) -> Result<(), String> {
    let state = state.lock().await;
    state
        .db
        .delete_session_resource(&resource_id)
        .map_err(|e| e.to_string())?;

    // Log timeline event
    let _ = state.db.add_session_timeline_event(
        &session_id,
        "resource_deleted",
        &format!("Removed resource: {}", resource_id),
        None,
    );

    Ok(())
}

#[tauri::command]
pub async fn get_session_variables(
    state: State<'_, Mutex<AppState>>,
    session_id: String,
) -> Result<Vec<SessionVariable>, String> {
    let state = state.lock().await;
    let vars = state
        .db
        .get_session_variables(&session_id)
        .map_err(|e| e.to_string())?;
    Ok(vars)
}

#[tauri::command]
pub async fn set_session_variable(
    state: State<'_, Mutex<AppState>>,
    session_id: String,
    key: String,
    value: String,
) -> Result<(), String> {
    let state = state.lock().await;
    state
        .db
        .set_session_variable(&session_id, &key, &value)
        .map_err(|e| e.to_string())?;

    // Log timeline event
    let _ = state.db.add_session_timeline_event(
        &session_id,
        "variable_set",
        &format!("Set variable: {} = {}", key, value),
        None,
    );

    Ok(())
}

#[tauri::command]
pub async fn delete_session_variable(
    state: State<'_, Mutex<AppState>>,
    session_id: String,
    key: String,
) -> Result<(), String> {
    let state = state.lock().await;
    state
        .db
        .delete_session_variable(&session_id, &key)
        .map_err(|e| e.to_string())?;

    // Log timeline event
    let _ = state.db.add_session_timeline_event(
        &session_id,
        "variable_deleted",
        &format!("Removed variable: {}", key),
        None,
    );

    Ok(())
}

#[tauri::command]
pub async fn get_session_timeline(
    state: State<'_, Mutex<AppState>>,
    session_id: String,
) -> Result<Vec<TimelineEvent>, String> {
    let state = state.lock().await;
    let events = state
        .db
        .get_session_timeline(&session_id)
        .map_err(|e| e.to_string())?;
    Ok(events)
}

#[tauri::command]
pub async fn add_session_timeline_event(
    state: State<'_, Mutex<AppState>>,
    session_id: String,
    event_type: String,
    description: String,
    metadata: Option<String>,
) -> Result<String, String> {
    let state = state.lock().await;
    let id = state
        .db
        .add_session_timeline_event(&session_id, &event_type, &description, metadata.as_deref())
        .map_err(|e| e.to_string())?;
    Ok(id)
}
