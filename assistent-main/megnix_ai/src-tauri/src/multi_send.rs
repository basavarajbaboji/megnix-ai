// src-tauri/src/multi_send.rs
// Multi-Provider Request Routing with Failover Resilience, StreamCoordinator & Role-Safe Truncation

use crate::backend::Message;
use crate::providers::ProviderId;
use crate::secrets;
use crate::streaming::stream_coordinator::StreamCoordinator;
use anyhow::Result;
use futures::{Stream, StreamExt};
use once_cell::sync::Lazy;
use reqwest::Client;
use std::pin::Pin;
use uuid::Uuid;

pub static HTTP_CLIENT: Lazy<Client> = Lazy::new(|| {
    Client::builder()
        .pool_max_idle_per_host(10)
        .tcp_keepalive(Some(std::time::Duration::from_secs(60)))
        .connect_timeout(std::time::Duration::from_secs(10))
        .build()
        .unwrap_or_else(|_| Client::new())
});

/// Send message with provider-aware routing
pub fn send_with_provider(
    client: Client,
    model: String,
    provider: ProviderId,
    messages: Vec<Message>,
) -> Pin<Box<dyn Stream<Item = Result<String, anyhow::Error>> + Send>> {
    send_with_provider_and_progress(client, model, provider, messages, None, None)
}

/// Send message with provider-aware routing, resilience failover, and StreamCoordinator tracking
pub fn send_with_provider_and_progress(
    client: Client,
    model: String,
    provider: ProviderId,
    messages: Vec<Message>,
    app: Option<tauri::AppHandle>,
    query_session_id: Option<String>,
) -> Pin<Box<dyn Stream<Item = Result<String, anyhow::Error>> + Send>> {
    let session_id = query_session_id
        .clone()
        .unwrap_or_else(|| "default_session".to_string());
    let correlation_id = Uuid::new_v4();
    let provider_order = crate::provider_resilience::get_provider_order(provider);

    Box::pin(async_stream::try_stream! {
        let coordinator = StreamCoordinator::new(correlation_id, &session_id, provider.as_str());

        let mut success_emitted = false;
        let mut last_error_msg = String::new();

        let breaker_mgr = crate::circuit_breaker::CircuitBreakerManager::default();

        for target_provider in &provider_order {
            eprintln!("\n==============================================================");
            eprintln!(
                "[API REQUEST AUDIT] Attempting Provider: {:?}, Model: {}",
                target_provider, model
            );
            eprintln!("==============================================================");

            if let Err(circuit_err) = breaker_mgr.allow_request(*target_provider) {
                eprintln!("[CIRCUIT BREAKER] Bypassing provider {:?}: {}", target_provider, circuit_err);
                last_error_msg = circuit_err.to_string();
                continue;
            }

            let api_key = secrets::get_api_key(*target_provider).unwrap_or_default();
            let base_url = secrets::get_provider_endpoint(*target_provider);

            let adapter = match crate::provider_adapters::PROVIDER_MANAGER.get(*target_provider) {
                Some(a) => a,
                None => {
                    last_error_msg = format!("No adapter registered for provider {:?}", target_provider);
                    continue;
                }
            };

            let chat = match adapter.as_chat() {
                Some(c) => c,
                None => {
                    last_error_msg = format!("Provider {:?} does not support ChatService", target_provider);
                    continue;
                }
            };

            let mut safe_messages = messages.clone();
            // Role-safe context ceiling (240K chars / ~60K tokens) that preserves both
            // messages[0] (Tier 0 system prompt) and the anchor user message (goal + <canonical-state>).
            truncate_context(&mut safe_messages, 240_000);

            let mut inner_stream = chat.generate(
                client.clone(),
                &model,
                &api_key,
                base_url.as_deref(),
                safe_messages,
                app.clone(),
                query_session_id.clone(),
            );

            let mut chunk_received = false;

            while let Some(chunk_res) = inner_stream.next().await {
                match chunk_res {
                    Ok(chunk) => {
                        chunk_received = true;
                        if let Some(valid_chunk) = coordinator.on_chunk(&chunk) {
                            yield valid_chunk;
                        }
                    }
                    Err(e) => {
                        let err_str = e.to_string();
                        breaker_mgr.record_failure(*target_provider, &err_str);
                        crate::provider_resilience::circuit_record_failure(*target_provider);
                        if chunk_received {
                            coordinator.handle_failover(target_provider.as_str(), &err_str);
                            yield format!("\n[Stream Failover: Provider {:?} disconnected mid-stream]", target_provider);
                        } else {
                            last_error_msg = err_str;
                        }
                        break;
                    }
                }
            }

            if chunk_received {
                breaker_mgr.record_success(*target_provider);
                crate::provider_resilience::circuit_record_success(*target_provider);
                coordinator.commit();
                success_emitted = true;
                break;
            }
        }

        if !success_emitted && !last_error_msg.is_empty() {
            yield format!("Error: Provider execution failed across fallbacks: {}", last_error_msg);
        }
    })
}

/// Role-preserving context guard:
/// 1. Always retains `messages[0]` (`system` prompt) AND the first `"user"` anchor message
///    (which holds the user's goal, `<canonical-state>`, and `<context>`).
/// 2. Ensures the first non-system message is strictly `role == "user"` so Anthropic and Gemini
///    never reject the payload with HTTP 400 (`first message must use the "user" role`).
fn truncate_context(messages: &mut Vec<crate::backend::Message>, max_chars: usize) {
    if messages.is_empty() {
        return;
    }

    let total_chars: usize = messages
        .iter()
        .map(|m| {
            m.content.chars().count()
                + m.images.as_ref().map(|imgs| imgs.len() * 4000).unwrap_or(0)
        })
        .sum();

    if total_chars <= max_chars {
        return;
    }

    let has_system = messages[0].role == "system";
    let system_msg = if has_system {
        Some(messages[0].clone())
    } else {
        None
    };

    let start_idx = if has_system { 1 } else { 0 };
    if start_idx >= messages.len() {
        return;
    }

    // Always pin the initial user anchor message (`messages[start_idx]`) so the task goal and
    // `<canonical-state>` are never dropped mid-task!
    let anchor_user_idx = (start_idx..messages.len()).find(|&i| messages[i].role == "user");

    let mut current_chars = system_msg
        .as_ref()
        .map(|s| s.content.chars().count())
        .unwrap_or(0);

    if let Some(a_idx) = anchor_user_idx {
        current_chars += messages[a_idx].content.chars().count();
    }

    let mut keep_indices = Vec::new();
    let tail_start = anchor_user_idx.map(|i| i + 1).unwrap_or(start_idx);

    for i in (tail_start..messages.len()).rev() {
        let msg = &messages[i];
        let msg_cost = msg.content.chars().count()
            + msg.images.as_ref().map(|imgs| imgs.len() * 4000).unwrap_or(0);

        if current_chars + msg_cost > max_chars && !keep_indices.is_empty() {
            break;
        }

        current_chars += msg_cost;
        keep_indices.push(i);
    }

    keep_indices.reverse();

    // If the earliest retained tail message is "user" while we also have anchor_user_idx ("user"),
    // drop the leading "user" from tail so we don't put two "user" turns back-to-back without an assistant turn
    if anchor_user_idx.is_some()
        && keep_indices
            .first()
            .map(|&idx| messages[idx].role == "user")
            .unwrap_or(false)
        && keep_indices.len() > 1
    {
        keep_indices.remove(0);
    }

    let mut truncated = Vec::new();
    if let Some(sys) = system_msg {
        truncated.push(sys);
    }
    if let Some(a_idx) = anchor_user_idx {
        truncated.push(messages[a_idx].clone());
    }
    for idx in keep_indices {
        truncated.push(messages[idx].clone());
    }

    *messages = truncated;
}
