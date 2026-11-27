// src-tauri/src/browser/actions.rs
// ── High-Level Agentic Browser Actions ────────────────────────────────
// Public API consumed by executor.rs and the 12-Layer dispatch pipeline.
// All actions delegate to the PinchTab HTTP client.

use crate::browser::manager::BrowserManager;
use crate::browser::pinchtab::{FilteredSnapshot, PinchTabClient};
use std::sync::Arc;
use tokio::sync::Mutex;

/// Shared handle to the browser runtime used across the app.
pub type SharedBrowserManager = Arc<Mutex<BrowserManager>>;

// ── Action Functions ──────────────────────────────────────────────────

/// Navigate to a URL and return a summary of the result.
pub async fn navigate(client: &PinchTabClient, url: &str) -> Result<String, String> {
    let result = client.navigate(url).await?;
    if result.success {
        Ok(format!("Navigated to '{}' — {}", result.title, result.url))
    } else {
        Err(format!("Navigation failed: {}", result.message))
    }
}

/// Take a snapshot of the current page and return an LLM-optimized text view.
/// This is the "Agent Vision" — what the AI sees.
pub async fn snapshot(client: &PinchTabClient) -> Result<String, String> {
    let snap = client.snapshot().await?;
    Ok(PinchTabClient::format_snapshot_for_llm(&snap))
}

/// Take a snapshot and return structured data (for programmatic use).
pub async fn snapshot_structured(client: &PinchTabClient) -> Result<FilteredSnapshot, String> {
    client.snapshot().await
}

/// Click an element by its stable reference ID (e.g., "e5").
pub async fn click_ref(client: &PinchTabClient, ref_id: &str) -> Result<String, String> {
    let result = client.action(ref_id, "click", None).await?;
    if result.success {
        Ok(format!("Clicked element [{}]", ref_id))
    } else {
        Err(format!("Click failed on [{}]: {}", ref_id, result.message))
    }
}

/// Type text into an element by its stable reference ID.
pub async fn type_ref(client: &PinchTabClient, ref_id: &str, text: &str) -> Result<String, String> {
    let result = client.action(ref_id, "type", Some(text)).await?;
    if result.success {
        Ok(format!("Typed '{}' into element [{}]", text, ref_id))
    } else {
        Err(format!("Type failed on [{}]: {}", ref_id, result.message))
    }
}

/// Search: navigate + type into search box + submit.
/// Convenience function for common "search for X" pattern.
pub async fn search(client: &PinchTabClient, query: &str) -> Result<String, String> {
    // Navigate to Google if not already on a search engine
    let nav = client
        .navigate(&format!(
            "https://www.google.com/search?q={}",
            urlencoding::encode(query)
        ))
        .await?;
    if nav.success {
        Ok(format!("Searched for '{}' — {}", query, nav.url))
    } else {
        Err(format!("Search failed: {}", nav.message))
    }
}

/// Check if the browser runtime is healthy and ready.
pub async fn health(client: &PinchTabClient) -> Result<bool, String> {
    client.health().await
}
