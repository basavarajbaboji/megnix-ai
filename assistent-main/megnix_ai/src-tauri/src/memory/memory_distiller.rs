// src-tauri/src/memory/memory_distiller.rs
// Automated Background Memory Distiller ("Dreaming") for Megnix AI

use futures::StreamExt;
use tauri::{AppHandle, Emitter, Manager};

/// Asynchronously distills durable facts from a conversation session without blocking the user
pub async fn distill_session_memory_background(
    app: AppHandle,
    session_id: String,
    model: String,
    provider_id: crate::providers::ProviderId,
) {
    tracing::info!("[DISTILLER] Checking session {} for durable memory facts...", session_id);

    // 1. Fetch recent messages from SQLite
    let state_mutex = app.state::<tokio::sync::Mutex<crate::AppState>>();
    let messages = {
        let state = state_mutex.lock().await;
        match state.db.get_session_messages(&session_id) {
            Ok(msgs) => msgs,
            Err(e) => {
                tracing::warn!("[DISTILLER] Failed to load messages: {}", e);
                return;
            }
        }
    };

    // Only distill if session has at least 4 messages (meaningful depth)
    if messages.len() < 4 {
        return;
    }

    // Filter out internal command-only turns (<cmd> tags) and take up to the last 10 messages
    let relevant_turns: Vec<String> = messages
        .iter()
        .filter(|m| !m.content.trim().starts_with("<cmd>") && !m.content.trim().is_empty())
        .rev()
        .take(10)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .map(|m| format!("{}: {}", m.role, m.content.chars().take(400).collect::<String>()))
        .collect();

    if relevant_turns.is_empty() {
        return;
    }

    let conversation_text = relevant_turns.join("\n\n");

    let prompt = format!(
        "You are an autonomous memory distiller.
Analyze this conversation segment. Extract ONLY 1-3 permanent, durable facts about the user's project, preferences, tech stack, architecture, or explicit decisions that will matter in future sessions.
Do NOT include transient bugs, greetings, one-off code snippets, or conversational filler.
Respond ONLY with a JSON array of concise 1-line statements (strings).
Example output:
[\"User is building Megnix AI, a native Windows desktop agent\", \"Project tech stack uses Tauri v2, Rust, and SQLite\"]

If there are NO durable facts to remember, respond ONLY with: []

Conversation:
{}",
        conversation_text
    );

    let messages_for_llm = vec![
        crate::backend::Message {
            role: "system".into(),
            content: "You are a precise, minimal memory extraction engine. You output valid JSON arrays only.".into(),
            images: None,
        },
        crate::backend::Message {
            role: "user".into(),
            content: prompt,
            images: None,
        },
    ];

    let client = reqwest::Client::new();
    let mut stream = crate::multi_send::send_with_provider(client, model, provider_id, messages_for_llm);

    let mut response_text = String::new();
    while let Some(chunk) = stream.next().await {
        if let Ok(text) = chunk {
            if text
                .strip_prefix(crate::provider_adapters::THINKING_STREAM_PREFIX)
                .is_some()
            {
                continue;
            }
            response_text.push_str(&text);
        }
    }

    // Extract JSON array from LLM response
    let clean_json = if let Some(start) = response_text.find('[') {
        if let Some(end) = response_text.rfind(']') {
            &response_text[start..=end]
        } else {
            "[]"
        }
    } else {
        "[]"
    };

    let extracted_facts: Vec<String> = match serde_json::from_str(clean_json) {
        Ok(facts) => facts,
        Err(_) => return,
    };

    if extracted_facts.is_empty() {
        return;
    }

    // 2. Persist extracted facts with deduplication
    let config = crate::config::load_config().unwrap_or_default();
    let existing_notes_lower: Vec<String> = config
        .settings
        .system_notes
        .iter()
        .map(|n| n.content.to_lowercase())
        .collect();

    let mut new_facts_saved = 0;
    for fact in extracted_facts {
        let trimmed_fact = fact.trim();
        if trimmed_fact.len() < 5 {
            continue;
        }

        let lower_fact = trimmed_fact.to_lowercase();
        // Check if exact or near-identical fact already exists
        let is_duplicate = existing_notes_lower.iter().any(|existing| {
            existing.contains(&lower_fact) || lower_fact.contains(existing)
        });

        if is_duplicate {
            continue;
        }

        // Add to persistent system notes (settings)
        if crate::commands::system::add_system_note(trimmed_fact.to_string()).await.is_ok() {
            new_facts_saved += 1;
        }

        // Also save to SQLite memory_store for multi-keyword search
        let fact_key = format!("distilled_{}", &uuid::Uuid::new_v4().to_string()[..8]);
        let state = state_mutex.lock().await;
        let _ = state.db.memory_save(&fact_key, trimmed_fact);
    }

    if new_facts_saved > 0 {
        tracing::info!("[DISTILLER] Successfully distilled and saved {} new durable facts", new_facts_saved);
        let _ = app.emit("memory-updated", ());
    }
}
