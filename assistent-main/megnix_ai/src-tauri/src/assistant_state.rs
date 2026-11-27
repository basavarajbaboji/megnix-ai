use lazy_static::lazy_static;
use std::fs::File;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager};

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize, PartialEq)]
pub enum AssistantMode {
    Idle,
    Listening,
    Processing,
    Speaking,
    Executing,
    Error,
    Offline,
}

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize, PartialEq)]
pub enum PowerMode {
    Active,
    PowerSave,
    Sleeping,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct AssistantState {
    pub version: u32,
    pub mode: AssistantMode,
    pub stt_transcript: String,
    pub llm_stream: String,
    pub wakeword_active: bool,
    pub wakeword_confidence: f32,
    pub power_mode: PowerMode,
    pub expected_visible: bool,
    pub live_mode_active: bool,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct WidgetLayout {
    pub x: i32,
    pub y: i32,
    pub collapsed: bool,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct ValidationResult {
    pub risk: String, // "Safe", "Confirm", "Restricted"
    pub reason: String,
}

pub enum CommandRisk {
    Safe,
    Confirm,
    Restricted,
}

lazy_static! {
    pub static ref ASSISTANT_STATE: Mutex<AssistantState> = Mutex::new(AssistantState {
        version: 1,
        mode: AssistantMode::Idle,
        stt_transcript: String::new(),
        llm_stream: String::new(),
        wakeword_active: true,
        wakeword_confidence: 1.0,
        power_mode: PowerMode::Active,
        expected_visible: false,
        live_mode_active: false,
    });
}

// Layout helper
fn get_layout_file_path(app: &AppHandle) -> Result<PathBuf, String> {
    let mut path = app.path().app_data_dir().map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&path).map_err(|e| e.to_string())?;
    path.push("widget_layout.json");
    Ok(path)
}

fn check_position_bounds(app: &AppHandle, x: i32, y: i32) -> Option<(i32, i32)> {
    if let Ok(monitors) = app.available_monitors() {
        for monitor in monitors {
            let pos = monitor.position();
            let size = monitor.size();
            let mx = pos.x;
            let my = pos.y;
            let mw = size.width as i32;
            let mh = size.height as i32;
            if x >= mx && x <= mx + mw && y >= my && y <= my + mh {
                return Some((x, y));
            }
        }
    }
    None
}

// Commands
#[tauri::command]
pub async fn get_assistant_state() -> Result<AssistantState, String> {
    Ok(get_state())
}

#[tauri::command]
pub async fn set_widget_visible(app: AppHandle, visible: bool) -> Result<(), String> {
    update_state(&app, |s| {
        s.expected_visible = visible;
    });
    if let Some(window) = app.get_webview_window("floating-bar") {
        if visible {
            let center_top = if let Ok(Some(monitor)) = app.primary_monitor() {
                let pos = monitor.position();
                let size = monitor.size();
                let x = pos.x + (size.width as i32 - 580) / 2;
                let y = pos.y + 40;
                Some((x, y))
            } else {
                None
            };

            if let Ok(Some(layout)) = load_widget_layout(app.clone()).await {
                let px = layout.x;
                let py = layout.y;
                if check_position_bounds(&app, px, py).is_none() {
                    if let Some((cx, cy)) = center_top {
                        let _ = window.set_position(tauri::Position::Physical(
                            tauri::PhysicalPosition::new(cx, cy),
                        ));
                    } else {
                        let _ = window.center();
                    }
                } else {
                    let _ = window.set_position(tauri::Position::Physical(
                        tauri::PhysicalPosition::new(px, py),
                    ));
                }
            } else {
                if let Some((cx, cy)) = center_top {
                    let _ = window.set_position(tauri::Position::Physical(
                        tauri::PhysicalPosition::new(cx, cy),
                    ));
                } else {
                    let _ = window.center();
                }
            }
            let _ = window.show();
            let _ = window.set_always_on_top(true);
        } else {
            let _ = window.hide();
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn restore_main_window(app: AppHandle) -> Result<(), String> {
    println!("[RESTORE] Restoring main window and hiding floating bar...");

    // 1. Hide the floating-bar window
    if let Some(widget_win) = app.get_webview_window("floating-bar") {
        let _ = widget_win.hide();
    }

    // Update the assistant state expected visibility
    update_state(&app, |s| {
        s.expected_visible = false;
    });

    // 2. Restore, maximize, and focus the main window
    if let Some(main_win) = app.get_webview_window("main") {
        let _ = main_win.show();
        let _ = main_win.unminimize();
        let _ = main_win.maximize();
        let _ = main_win.set_focus();
    }
    Ok(())
}

#[tauri::command]
pub async fn save_widget_layout(
    app: AppHandle,
    x: i32,
    y: i32,
    collapsed: bool,
) -> Result<(), String> {
    let path = get_layout_file_path(&app)?;
    let layout = WidgetLayout { x, y, collapsed };
    let json = serde_json::to_string(&layout).map_err(|e| e.to_string())?;
    let mut file = File::create(path).map_err(|e| e.to_string())?;
    file.write_all(json.as_bytes()).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub async fn load_widget_layout(app: AppHandle) -> Result<Option<WidgetLayout>, String> {
    let path = get_layout_file_path(&app)?;
    if !path.exists() {
        return Ok(None);
    }
    let mut file = File::open(path).map_err(|e| e.to_string())?;
    let mut contents = String::new();
    file.read_to_string(&mut contents)
        .map_err(|e| e.to_string())?;
    let layout: WidgetLayout = serde_json::from_str(&contents).map_err(|e| e.to_string())?;
    Ok(Some(layout))
}

#[tauri::command]
pub async fn validate_floating_command(command: String) -> Result<ValidationResult, String> {
    match validate_command(&command) {
        CommandRisk::Restricted => Ok(ValidationResult {
            risk: "Restricted".to_string(),
            reason: "Command is blocked due to dangerous path or operation access.".to_string(),
        }),
        CommandRisk::Confirm => Ok(ValidationResult {
            risk: "Confirm".to_string(),
            reason: "Action requires system confirmation approval.".to_string(),
        }),
        CommandRisk::Safe => Ok(ValidationResult {
            risk: "Safe".to_string(),
            reason: "Safe operation.".to_string(),
        }),
    }
}

#[tauri::command]
pub async fn update_power_mode(app: AppHandle, mode: PowerMode) -> Result<(), String> {
    update_state(&app, |s| {
        s.power_mode = mode;
    });
    Ok(())
}

// State helpers
pub fn update_state<F>(app: &AppHandle, f: F)
where
    F: FnOnce(&mut AssistantState),
{
    let state_clone = {
        let mut state = ASSISTANT_STATE.lock().unwrap();
        f(&mut *state);
        state.clone()
    };
    let _ = app.emit("assistant-state-update", state_clone);
}

pub fn update_volume(app: &AppHandle, volume: f32) {
    let _ = app.emit("assistant-volume-update", volume);
}

pub fn get_state() -> AssistantState {
    ASSISTANT_STATE.lock().unwrap().clone()
}

pub fn validate_command(command: &str) -> CommandRisk {
    let lower = command.to_lowercase();
    let trimmed = lower.trim();

    let blocklist = [
        "c:\\windows",
        "/etc",
        "rmdir /s",
        "rm -rf",
        "format",
        "registry",
        "reg delete",
    ];

    for item in &blocklist {
        if trimmed.contains(item) {
            return CommandRisk::Restricted;
        }
    }

    let confirm_list = [
        "taskkill", "kill", "shutdown", "restart", "del", "rm ", "write", "create", "net stop",
    ];

    for item in &confirm_list {
        if trimmed.contains(item) {
            return CommandRisk::Confirm;
        }
    }

    CommandRisk::Safe
}
