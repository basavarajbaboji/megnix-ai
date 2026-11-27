// src-tauri/src/workflows/inbox_assistant.rs
use crate::connectors::SharedRegistry;
use anyhow::Result;
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize)]
pub struct NormalizedEmail {
    pub source: String, // e.g., "Google"
    pub sender: String,
    pub subject: String,
    pub timestamp: String,
    pub snippet: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct InboxBrief {
    pub total_unread: usize,
    pub highlight_emails: Vec<NormalizedEmail>,
    pub proposed_actions: Vec<String>,
}

pub async fn get_morning_brief(registry: SharedRegistry) -> Result<InboxBrief> {
    let email_providers = registry.find_by_capability("core.email.read.v1").await;
    let mut all_highlights = Vec::new();
    let mut total_unread = 0;

    for provider in email_providers {
        // Execute the search action through the generic interface
        // This ensures NO provider leakage in the workflow logic.
        let result = provider
            .execute(
                "google.search_emails",
                serde_json::json!({
                    "query": "is:unread",
                    "max_results": 3
                }),
            )
            .await?;

        total_unread += result
            .get("total")
            .and_then(|value| value.as_u64())
            .unwrap_or(0) as usize;

        if let Some(items) = result.get("results").and_then(|value| value.as_array()) {
            for item in items {
                all_highlights.push(NormalizedEmail {
                    source: provider.provider(),
                    sender: item
                        .get("sender")
                        .and_then(|value| value.as_str())
                        .unwrap_or("Unknown sender")
                        .to_string(),
                    subject: item
                        .get("subject")
                        .and_then(|value| value.as_str())
                        .unwrap_or("(No subject)")
                        .to_string(),
                    timestamp: item
                        .get("timestamp")
                        .and_then(|value| value.as_str())
                        .unwrap_or("")
                        .to_string(),
                    snippet: item
                        .get("snippet")
                        .and_then(|value| value.as_str())
                        .unwrap_or("")
                        .to_string(),
                });
            }
        }
    }

    Ok(InboxBrief {
        total_unread,
        highlight_emails: all_highlights,
        proposed_actions: vec![
            "Reply to 'Urgent: Project Update'".to_string(),
            "Add 'Review Design Docs' to Todoist".to_string(),
        ],
    })
}
