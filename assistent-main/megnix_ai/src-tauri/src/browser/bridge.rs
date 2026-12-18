use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
    routing::{get, post},
    Json, Router,
};
use base64::Engine as _;
use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::sync::{oneshot, Mutex, Notify};
use tower_http::cors::{Any, CorsLayer};

pub const BRIDGE_PORT: u16 = 47321;

#[derive(Debug, Clone, Serialize)]
pub struct BridgeCommand {
    pub id: String,
    pub cmd: String,
    pub selector: Option<String>,
    pub value: Option<String>,
    pub params: Option<serde_json::Value>,
}

#[derive(Debug, Deserialize)]
pub struct BridgeResultPayload {
    pub id: String,
    pub ok: bool,
    pub data: Option<serde_json::Value>,
    pub error: Option<String>,
}

struct BridgeState {
    queue: Mutex<VecDeque<BridgeCommand>>,
    pending: Mutex<HashMap<String, oneshot::Sender<Result<serde_json::Value, String>>>>,
    notify: Notify,
    last_poll_ms: AtomicU64,
}

static BRIDGE: Lazy<Arc<BridgeState>> = Lazy::new(|| {
    Arc::new(BridgeState {
        queue: Mutex::new(VecDeque::new()),
        pending: Mutex::new(HashMap::new()),
        notify: Notify::new(),
        last_poll_ms: AtomicU64::new(0),
    })
});

static SERVER_STARTED: AtomicBool = AtomicBool::new(false);

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn is_extension_connected() -> bool {
    let last = BRIDGE.last_poll_ms.load(Ordering::Relaxed);
    last > 0 && now_ms().saturating_sub(last) < 25_000
}

fn is_allowed_origin(headers: &HeaderMap) -> bool {
    match headers.get("origin").and_then(|v| v.to_str().ok()) {
        // Non-browser local health/self-checks omit Origin
        None => true,
        Some(origin) => {
            let lower = origin.to_ascii_lowercase();
            lower.starts_with("chrome-extension://")
                || lower.starts_with("extension://")
                || lower.starts_with("moz-extension://")
        }
    }
}

async fn health_handler() -> impl IntoResponse {
    Json(serde_json::json!({
        "ok": true,
        "bridge": "megnix-browser-bridge",
        "port": BRIDGE_PORT,
        "connected": is_extension_connected(),
    }))
}

async fn poll_handler(
    State(state): State<Arc<BridgeState>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    if !is_allowed_origin(&headers) {
        return (StatusCode::FORBIDDEN, "Forbidden origin").into_response();
    }

    state.last_poll_ms.store(now_ms(), Ordering::Relaxed);

    if let Some(cmd) = state.queue.lock().await.pop_front() {
        return (StatusCode::OK, Json(cmd)).into_response();
    }

    // Long-poll up to 15s for instant command delivery without busy polling
    let _ = tokio::time::timeout(Duration::from_secs(15), state.notify.notified()).await;
    state.last_poll_ms.store(now_ms(), Ordering::Relaxed);

    if let Some(cmd) = state.queue.lock().await.pop_front() {
        (StatusCode::OK, Json(cmd)).into_response()
    } else {
        StatusCode::NO_CONTENT.into_response()
    }
}

async fn result_handler(
    State(state): State<Arc<BridgeState>>,
    headers: HeaderMap,
    Json(payload): Json<BridgeResultPayload>,
) -> impl IntoResponse {
    if !is_allowed_origin(&headers) {
        return (StatusCode::FORBIDDEN, "Forbidden origin").into_response();
    }

    state.last_poll_ms.store(now_ms(), Ordering::Relaxed);

    if let Some(tx) = state.pending.lock().await.remove(&payload.id) {
        let outcome = if payload.ok {
            Ok(payload.data.unwrap_or(serde_json::json!({ "ok": true })))
        } else {
            Err(payload
                .error
                .unwrap_or_else(|| "Browser extension action failed".to_string()))
        };
        let _ = tx.send(outcome);
    }

    (StatusCode::OK, Json(serde_json::json!({ "ok": true }))).into_response()
}

pub fn start_server() {
    if SERVER_STARTED.swap(true, Ordering::SeqCst) {
        return;
    }

    let state = BRIDGE.clone();
    tauri::async_runtime::spawn(async move {
        let cors = CorsLayer::new()
            .allow_origin(Any)
            .allow_methods(Any)
            .allow_headers(Any);

        let app = Router::new()
            .route("/health", get(health_handler))
            .route("/poll", get(poll_handler))
            .route("/result", post(result_handler))
            .layer(cors)
            .with_state(state);

        let addr = format!("127.0.0.1:{}", BRIDGE_PORT);
        match tokio::net::TcpListener::bind(&addr).await {
            Ok(listener) => {
                println!("[BROWSER_BRIDGE] Listening on http://{}", addr);
                if let Err(e) = axum::serve(listener, app).await {
                    eprintln!("[BROWSER_BRIDGE] Server error: {}", e);
                }
            }
            Err(e) => {
                eprintln!("[BROWSER_BRIDGE] Failed to bind {}: {}", addr, e);
                SERVER_STARTED.store(false, Ordering::SeqCst);
            }
        }
    });
}

fn validate_http_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    let candidate = if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        trimmed.to_string()
    } else if !trimmed.contains("://") && trimmed.contains('.') && !trimmed.contains(' ') {
        format!("https://{}", trimmed)
    } else {
        return Err(format!(
            "Only http:// and https:// URLs are allowed (got '{}').",
            trimmed
        ));
    };
    let parsed = url::Url::parse(&candidate)
        .map_err(|e| format!("Invalid URL '{}': {}", candidate, e))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err("Only http:// and https:// URLs are allowed.".to_string());
    }
    Ok(parsed.to_string())
}

pub fn open_in_default_browser(raw_url: &str) -> Result<String, String> {
    let url = validate_http_url(raw_url)?;
    #[cfg(target_os = "windows")]
    {
        // rundll32 invokes the registered Windows default browser directly without shell parsing
        std::process::Command::new("rundll32")
            .args(["url.dll,FileProtocolHandler", &url])
            .spawn()
            .map_err(|e| format!("Failed to open default browser: {}", e))?;
    }
    #[cfg(not(target_os = "windows"))]
    {
        let opener = if cfg!(target_os = "macos") {
            "open"
        } else {
            "xdg-open"
        };
        std::process::Command::new(opener)
            .arg(&url)
            .spawn()
            .map_err(|e| format!("Failed to open default browser: {}", e))?;
    }
    Ok(url)
}

async fn send_to_extension(
    cmd: &str,
    selector: &Option<String>,
    value: &Option<String>,
    params: &Option<serde_json::Value>,
) -> Result<serde_json::Value, String> {
    if !is_extension_connected() {
        return Err(
            "Browser extension bridge is not connected yet. Load the unpacked extension from \
             'assistent-main/megnix_ai/browser_extension' in your default browser \
             (edge://extensions, chrome://extensions, brave://extensions, opera://extensions, or vivaldi://extensions) \
             with Developer Mode enabled."
                .to_string(),
        );
    }

    let id = uuid::Uuid::new_v4().to_string();
    let (tx, rx) = oneshot::channel();
    BRIDGE.pending.lock().await.insert(id.clone(), tx);
    BRIDGE.queue.lock().await.push_back(BridgeCommand {
        id: id.clone(),
        cmd: cmd.to_string(),
        selector: selector.clone(),
        value: value.clone(),
        params: params.clone(),
    });
    BRIDGE.notify.notify_one();

    match tokio::time::timeout(Duration::from_secs(15), rx).await {
        Ok(Ok(res)) => res,
        Ok(Err(_)) => Err("Browser extension disconnected before returning a result.".to_string()),
        Err(_) => {
            BRIDGE.pending.lock().await.remove(&id);
            Err(format!("Timed out waiting for browser extension to run '{}'.", cmd))
        }
    }
}

fn save_screenshot_data_url(data_url: &str) -> Result<String, String> {
    let b64 = data_url
        .split_once(";base64,")
        .map(|(_, rest)| rest)
        .unwrap_or(data_url);
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(b64.trim())
        .map_err(|e| format!("Failed to decode screenshot PNG: {}", e))?;
    let path = std::env::temp_dir().join(format!("megnix_browser_{}.png", uuid::Uuid::new_v4()));
    std::fs::write(&path, bytes).map_err(|e| format!("Failed to save screenshot: {}", e))?;
    Ok(path.to_string_lossy().to_string())
}

fn format_snapshot_for_llm(data: &serde_json::Value) -> String {
    let title = data.get("title").and_then(|v| v.as_str()).unwrap_or("");
    let url = data.get("url").and_then(|v| v.as_str()).unwrap_or("");
    let selected = data
        .get("selectedText")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let visible = data
        .get("visibleText")
        .and_then(|v| v.as_str())
        .unwrap_or("");

    let mut lines = vec![
        format!("TITLE: {}", title),
        format!("URL: {}", url),
        format!("SELECTED_TEXT: {:?}", selected),
        "INTERACTIVE_ELEMENTS:".to_string(),
    ];

    if let Some(elements) = data.get("elements").and_then(|v| v.as_array()) {
        if elements.is_empty() {
            lines.push("  (none visible)".to_string());
        } else {
            for el in elements {
                let id = el.get("id").and_then(|v| v.as_str()).unwrap_or("");
                let role = el.get("role").and_then(|v| v.as_str()).unwrap_or("el");
                let text = el.get("label").and_then(|v| v.as_str()).unwrap_or("");
                let val = el.get("value").and_then(|v| v.as_str()).unwrap_or("");
                if val.is_empty() {
                    lines.push(format!("[{}] {} {:?}", id, role, text));
                } else {
                    lines.push(format!("[{}] {} {:?} value={:?}", id, role, text, val));
                }
            }
        }
    }

    if !visible.trim().is_empty() {
        lines.push("VISIBLE_TEXT:".to_string());
        lines.push(visible.trim().to_string());
    }

    lines.join("\n")
}

pub async fn execute(
    id: String,
    raw_cmd: &str,
    selector: &Option<String>,
    value: &Option<String>,
    params: &Option<serde_json::Value>,
) -> crate::actions::ActionResult {
    let cmd = raw_cmd.trim().to_ascii_lowercase();
    let param_str = |key: &str| {
        params
            .as_ref()
            .and_then(|p| p.get(key))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
    };

    match cmd.as_str() {
        "status" => {
            let connected = is_extension_connected();
            let msg = if connected {
                "Browser extension bridge is connected to the active browser."
            } else {
                "Browser extension bridge is NOT connected. Navigate/search still open your Windows default browser; load 'assistent-main/megnix_ai/browser_extension' in your browser for click/type/select/snapshot/screenshot."
            };
            crate::actions::ActionResult::success(
                id,
                msg.to_string(),
                Some(serde_json::json!({ "connected": connected, "port": BRIDGE_PORT })),
            )
        }
        "navigate" | "open" | "goto" | "open_url" => {
            let raw_url = value
                .clone()
                .or_else(|| param_str("url"))
                .unwrap_or_default();
            let url = match validate_http_url(&raw_url) {
                Ok(u) => u,
                Err(e) => return crate::actions::ActionResult::error(id, e, None),
            };
            if is_extension_connected() {
                match send_to_extension("navigate", selector, &Some(url.clone()), params).await {
                    Ok(data) => crate::actions::ActionResult::success(
                        id,
                        format!("Navigated active tab to {}", url),
                        Some(data),
                    ),
                    Err(e) => crate::actions::ActionResult::error(id, e, None),
                }
            } else {
                match open_in_default_browser(&url) {
                    Ok(opened) => crate::actions::ActionResult::success(
                        id,
                        format!("Opened {} in default browser.", opened),
                        Some(serde_json::json!({ "url": opened, "via": "default_browser" })),
                    ),
                    Err(e) => crate::actions::ActionResult::error(id, e, None),
                }
            }
        }
        "search" => {
            let query = value
                .clone()
                .or_else(|| param_str("query"))
                .unwrap_or_default();
            if query.trim().is_empty() {
                return crate::actions::ActionResult::error(
                    id,
                    "Missing search query in 'value' or 'params.query'.".to_string(),
                    None,
                );
            }
            let url = format!(
                "https://www.google.com/search?q={}",
                urlencoding::encode(query.trim())
            );
            if is_extension_connected() {
                match send_to_extension("navigate", selector, &Some(url.clone()), params).await {
                    Ok(data) => crate::actions::ActionResult::success(
                        id,
                        format!("Searched '{}' in active browser tab.", query.trim()),
                        Some(data),
                    ),
                    Err(e) => crate::actions::ActionResult::error(id, e, None),
                }
            } else {
                match open_in_default_browser(&url) {
                    Ok(opened) => crate::actions::ActionResult::success(
                        id,
                        format!("Opened search for '{}' in default browser.", query.trim()),
                        Some(serde_json::json!({ "url": opened, "via": "default_browser" })),
                    ),
                    Err(e) => crate::actions::ActionResult::error(id, e, None),
                }
            }
        }
        "snapshot" | "read" | "observe" | "get_page" => {
            match send_to_extension("snapshot", selector, value, params).await {
                Ok(data) => {
                    let formatted = format_snapshot_for_llm(&data);
                    crate::actions::ActionResult::success(id, formatted, Some(data))
                }
                Err(e) => crate::actions::ActionResult::error(id, e, None),
            }
        }
        "screenshot" | "capture" => {
            match send_to_extension("screenshot", selector, value, params).await {
                Ok(data) => {
                    if let Some(data_url) = data.get("dataUrl").and_then(|v| v.as_str()) {
                        match save_screenshot_data_url(data_url) {
                            Ok(path) => {
                                let title =
                                    data.get("title").and_then(|v| v.as_str()).unwrap_or("");
                                let url = data.get("url").and_then(|v| v.as_str()).unwrap_or("");
                                crate::actions::ActionResult::success(
                                    id,
                                    format!("Saved browser screenshot to {}", path),
                                    Some(serde_json::json!({
                                        "path": path,
                                        "title": title,
                                        "url": url,
                                    })),
                                )
                            }
                            Err(e) => crate::actions::ActionResult::error(id, e, None),
                        }
                    } else {
                        crate::actions::ActionResult::error(
                            id,
                            "Extension did not return screenshot dataUrl.".to_string(),
                            Some(data.to_string()),
                        )
                    }
                }
                Err(e) => crate::actions::ActionResult::error(id, e, None),
            }
        }
        "click" | "type" | "fill" | "input" | "select_text" | "highlight" | "get_selection"
        | "scroll" | "tabs" | "list_tabs" | "switch_tab" | "activate_tab" | "new_tab"
        | "close_tab" | "back" | "forward" | "reload" => {
            let normalized = match cmd.as_str() {
                "fill" | "input" => "type",
                "highlight" => "select_text",
                "tabs" => "list_tabs",
                "activate_tab" => "switch_tab",
                other => other,
            };
            match send_to_extension(normalized, selector, value, params).await {
                Ok(data) => {
                    let msg = data
                        .get("message")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string())
                        .unwrap_or_else(|| serde_json::to_string(&data).unwrap_or_default());
                    crate::actions::ActionResult::success(id, msg, Some(data))
                }
                Err(e) => crate::actions::ActionResult::error(id, e, None),
            }
        }
        other => crate::actions::ActionResult::error(
            id,
            format!(
                "Unsupported browser_control cmd '{}'. Valid: status, navigate, search, snapshot, click, type, select_text, get_selection, scroll, screenshot, list_tabs, switch_tab, new_tab, close_tab, back, forward, reload.",
                other
            ),
            None,
        ),
    }
}
