// src-tauri/src/browser/pinchtab.rs
// ── PinchTab HTTP API Client ──────────────────────────────────────────
// Communicates with the PinchTab server via localhost HTTP.
//
// PinchTab HTTP API (v0.10.0):
//   POST /navigate          {"url":"https://example.com"}
//   GET  /snapshot?filter=interactive
//   POST /action            {"kind":"click","ref":"e1"}
//   POST /action            {"kind":"type","ref":"e3","text":"hello"}
//   GET  /health

use crate::browser::manager::BrowserManager;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tokio::sync::Mutex;

/// Represents a single interactive element from the Accessibility Tree.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AXElement {
    /// Stable reference ID (e.g., "e0", "e1") for click/type actions
    #[serde(default, alias = "ref")]
    pub ref_id: String,
    /// Element role (button, link, textbox, etc.)
    #[serde(default)]
    pub role: String,
    /// Human-readable name/label
    #[serde(default)]
    pub name: String,
    /// Current value (for inputs)
    #[serde(default)]
    pub value: String,
    /// Whether the element is focused
    #[serde(default)]
    pub focused: bool,
    /// Description/tooltip
    #[serde(default)]
    pub description: String,
}

/// Filtered snapshot: only interactive, visible, high-priority elements.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FilteredSnapshot {
    /// Current page URL
    pub url: String,
    /// Page title
    pub title: String,
    /// Filtered interactive elements
    pub elements: Vec<AXElement>,
    /// Total elements before filtering (for context)
    pub total_raw: usize,
}

/// Result of a navigation action.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NavigateResult {
    pub success: bool,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub title: String,
    #[serde(default, alias = "tabId")]
    pub tab_id: String,
    #[serde(default)]
    pub message: String,
}

/// Result of an interaction action (click, type, etc.)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActionResult {
    pub success: bool,
    #[serde(default)]
    pub message: String,
}

/// PinchTab API client backed by the BrowserManager.
pub struct PinchTabClient {
    manager: Arc<Mutex<BrowserManager>>,
    http: reqwest::Client,
}

impl PinchTabClient {
    pub fn new(manager: Arc<Mutex<BrowserManager>>) -> Self {
        let http = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(30))
            .build()
            .unwrap_or_default();
        Self { manager, http }
    }

    /// Build the full URL for an API endpoint.
    async fn url(&self, path: &str) -> Result<String, String> {
        let mgr = self.manager.lock().await;
        let base = mgr.base_url().await?;
        Ok(format!("{}{}", base, path))
    }

    /// Get the auth token.
    async fn token(&self) -> String {
        let mgr = self.manager.lock().await;
        mgr.token().await
    }

    // ── Public API Methods ────────────────────────────────────────────

    /// Navigate to a URL.
    /// API: POST /navigate  {"url":"https://example.com"}
    pub async fn navigate(&self, url: &str) -> Result<NavigateResult, String> {
        let endpoint = self.url("/navigate").await?;
        let token = self.token().await;

        let resp = self
            .http
            .post(&endpoint)
            .header("Authorization", format!("Bearer {}", token))
            .header("Content-Type", "application/json")
            .json(&serde_json::json!({ "url": url }))
            .send()
            .await
            .map_err(|e| format!("Navigate request failed: {}", e))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(format!("Navigate failed ({}): {}", status, body));
        }

        // PinchTab returns: {"tabId":"...", "title":"...", "url":"..."}
        let raw: serde_json::Value = resp
            .json()
            .await
            .map_err(|e| format!("Failed to parse navigate response: {}", e))?;

        Ok(NavigateResult {
            success: true,
            url: raw
                .get("url")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
            title: raw
                .get("title")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
            tab_id: raw
                .get("tabId")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
            message: String::new(),
        })
    }

    /// Get a filtered snapshot of the current page's Accessibility Tree.
    /// Only returns interactive, visible elements to save LLM tokens.
    /// API: GET /snapshot?filter=interactive
    pub async fn snapshot(&self) -> Result<FilteredSnapshot, String> {
        let endpoint = self.url("/snapshot?filter=interactive").await?;
        let token = self.token().await;

        let resp = self
            .http
            .get(&endpoint)
            .header("Authorization", format!("Bearer {}", token))
            .send()
            .await
            .map_err(|e| format!("Snapshot request failed: {}", e))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(format!("Snapshot failed ({}): {}", status, body));
        }

        let raw: serde_json::Value = resp
            .json()
            .await
            .map_err(|e| format!("Failed to parse snapshot response: {}", e))?;

        // Extract metadata
        let url = raw
            .get("url")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let title = raw
            .get("title")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();

        // PinchTab returns nodes in "nodes" array:
        // {"nodes": [{"ref":"e0","role":"link","name":"Docs"}, ...]}
        let raw_nodes: Vec<serde_json::Value> = raw
            .get("nodes")
            .or_else(|| raw.get("elements"))
            .or_else(|| raw.get("tree"))
            .and_then(|v| v.as_array().cloned())
            .unwrap_or_default();

        let total_raw = raw_nodes.len();

        let elements: Vec<AXElement> = raw_nodes
            .iter()
            .filter_map(|el| {
                let ref_id = el
                    .get("ref")
                    .or_else(|| el.get("ref_id"))
                    .or_else(|| el.get("id"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();

                // Only include elements with a valid ref ID
                if ref_id.is_empty() {
                    return None;
                }

                Some(AXElement {
                    ref_id,
                    role: el
                        .get("role")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                    name: el
                        .get("name")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                    value: el
                        .get("value")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                    focused: el.get("focused").and_then(|v| v.as_bool()).unwrap_or(false),
                    description: el
                        .get("description")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                })
            })
            .collect();

        Ok(FilteredSnapshot {
            url,
            title,
            elements,
            total_raw,
        })
    }

    /// Perform an action by reference ID (click, type, etc.)
    /// API: POST /action  {"kind":"click","ref":"e1"}
    /// API: POST /action  {"kind":"type","ref":"e3","text":"hello world"}
    pub async fn action(
        &self,
        ref_id: &str,
        kind: &str,
        value: Option<&str>,
    ) -> Result<ActionResult, String> {
        let endpoint = self.url("/action").await?;
        let token = self.token().await;

        let mut body = serde_json::json!({
            "kind": kind,
            "ref": ref_id,
        });

        if let Some(val) = value {
            body.as_object_mut()
                .unwrap()
                .insert("text".into(), serde_json::Value::String(val.to_string()));
        }

        let resp = self
            .http
            .post(&endpoint)
            .header("Authorization", format!("Bearer {}", token))
            .header("Content-Type", "application/json")
            .json(&body)
            .send()
            .await
            .map_err(|e| format!("Action request failed: {}", e))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(format!("Action failed ({}): {}", status, body));
        }

        let raw: serde_json::Value = resp
            .json()
            .await
            .map_err(|e| format!("Failed to parse action response: {}", e))?;

        let success = raw.get("success").and_then(|v| v.as_bool()).unwrap_or(true);
        let message = raw
            .get("message")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();

        Ok(ActionResult { success, message })
    }

    /// Check server health (used for readiness probes).
    /// API: GET /health
    pub async fn health(&self) -> Result<bool, String> {
        let endpoint = self.url("/health").await?;

        match self
            .http
            .get(&endpoint)
            .timeout(std::time::Duration::from_secs(3))
            .send()
            .await
        {
            Ok(resp) => Ok(resp.status().is_success()),
            Err(_) => Ok(false),
        }
    }

    /// Format the snapshot as a compact text representation for the LLM prompt.
    /// This is the "Agent Vision" — what the AI sees of the page.
    pub fn format_snapshot_for_llm(snapshot: &FilteredSnapshot) -> String {
        let mut output = String::with_capacity(2048);
        output.push_str(&format!("Page: {} ({})\n", snapshot.title, snapshot.url));
        output.push_str(&format!(
            "Interactive elements ({} of {} total):\n",
            snapshot.elements.len(),
            snapshot.total_raw
        ));

        for el in &snapshot.elements {
            let focused_marker = if el.focused { " [FOCUSED]" } else { "" };
            let value_part = if el.value.is_empty() {
                String::new()
            } else {
                format!(" value=\"{}\"", el.value)
            };
            let desc_part = if el.description.is_empty() {
                String::new()
            } else {
                format!(" ({})", el.description)
            };

            output.push_str(&format!(
                "  [{}] {} \"{}\"{}{}{}\n",
                el.ref_id, el.role, el.name, value_part, desc_part, focused_marker
            ));
        }

        output
    }
}
