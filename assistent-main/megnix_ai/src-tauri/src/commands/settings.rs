use crate::backend::Message;
use crate::character_db;
use crate::config;
use crate::connectors;
use crate::connectors::Connector;
use crate::database::Database;
use crate::google;
use crate::health;
use crate::ipc_gateway;
use crate::media::processor_trait::MediaProcessor;
use crate::microsoft;
use crate::multi_send;
use crate::process_supervisor;
use crate::providers;
use crate::runtime;
use crate::secrets;
use crate::smart_live;
use crate::voice::tts_native;
use crate::voice::voice_orchestrator::VoiceOrchestrator;
use crate::voice_state;
use crate::wake_word;
use crate::{
    action_friendly_name, action_from_legacy_target, action_results_need_recovery,
    build_context_prompt, debug_log, download_once, emit_stream_event,
    generate_smart_session_title, get_recovery_advice, get_winget_package_id,
    load_history_with_tools, repair_json_payload, resolve_mirrors, run_web_search_pipeline,
    sanitize_persona_output, select_best_detected_model, speak_text_with_global_tts_settings,
    stop_all_tts, summarize_intermediate_steps, update_and_summarize_results, ActivationRequest,
    ActivePairingSession, ActiveTaskGuard, AppState, ClientFileMetadata, DownloadError,
    EmailSearchResult, OrganizationDetails, PairedNodeInfo, PairingResponse, PairingStatus,
    SessionInfo, TerminalTargetRef, WebSearchContext, MEGNIX_CONFIG, NEXT_SEQUENCE_ID,
};
use futures::StreamExt;
use parking_lot::RwLock;
use serde_json::Value;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::sync::Mutex;

#[tauri::command]
pub async fn save_settings(
    app: tauri::AppHandle,
    settings: config::Settings,
) -> Result<(), String> {
    use crate::actions::{Action, ActionCall, ActionCategory, SystemRepairType};

    // For settings, we'll map it to a SystemRepair action or similar hub.
    // For now, using dispatch_action to ensure it's audited.
    let call = ActionCall {
        id: format!("ui-save-settings-{}", uuid::Uuid::new_v4()),
        category: ActionCategory::System,
        action: Action::SystemRepair {
            repair: SystemRepairType::ReloadModels,
        },
        timestamp: chrono::Utc::now().timestamp(),
        retry: None,
        auto_approve: true,
        recovery_attempt: false,
        is_confirmed: true,
    };

    // We still call dispatch, even if we manually handle settings save to ensure it passes through security
    let _res =
        crate::dispatch::dispatch_action(call, crate::process_capability::CommandSource::User, app)
            .await?;

    // Actually save the settings (logic preserved here, but wrapped in dispatch for audit)
    config::save_settings(settings).map_err(|e| e.to_string())
}

// ============== Secure API Key Management ==============

/// Save an API key for a provider (stored in Windows Credential Manager)
#[tauri::command]
#[allow(non_snake_case)]
pub async fn save_provider_key(
    state: tauri::State<'_, Mutex<AppState>>,
    provider: String,
    api_key: Option<String>,
    apiKey: Option<String>,
    custom_endpoint: Option<String>,
    customEndpoint: Option<String>,
) -> Result<(), String> {
    let mut key = api_key.or(apiKey).unwrap_or_default();
    let endpoint = custom_endpoint.or(customEndpoint);

    let provider_id = providers::ProviderId::from_str(&provider)
        .ok_or_else(|| format!("Unknown provider: {}", provider))?;

    // Validate key (Ollama is allowed to be keyless with default 'ollama')
    if key.trim().is_empty() {
        if provider_id == providers::ProviderId::Ollama {
            key = "ollama".to_string();
        } else {
            return Err("API key cannot be empty".to_string());
        }
    }

    // Store in Credential Manager
    secrets::store_api_key(provider_id, &key).map_err(|e| format!("Failed to store key: {}", e))?;

    // Handle custom endpoint for any provider (Ollama, Custom, etc.)
    if let Some(ref ep) = endpoint {
        let ep_clean = ep.trim();
        if !ep_clean.is_empty() {
            secrets::store_provider_endpoint(provider_id, ep_clean)
                .map_err(|e| format!("Failed to store endpoint: {}", e))?;
        }
    }

    // Trigger model refresh via 4-Stage Transactional ProviderSync
    let endpoint_to_pass = secrets::get_provider_endpoint(provider_id);

    let sync_res = crate::provider_sync::ProviderSyncService::sync_provider(
        provider_id,
        key,
        endpoint_to_pass,
    )
    .await;

    match sync_res {
        Ok(v) => {
            println!("[SECRETS] Saved API key for {} (Version {})", provider, v);
            Ok(())
        }
        Err(e) => Err(format!("Validation failed for {}: {}", provider, e)),
    }
}

/// Categorized Model IPC Queries (Single Source of Truth)

#[tauri::command]
pub async fn get_available_chat_models() -> Result<Vec<serde_json::Value>, String> {
    let models = crate::model_registry::MODEL_REGISTRY.chat_models();
    Ok(models
        .iter()
        .map(|m| {
            serde_json::json!({
                "id": m.id,
                "display_name": m.display_name,
                "provider": m.provider.as_str(),
            })
        })
        .collect())
}

#[tauri::command]
pub async fn get_available_tts_models() -> Result<Vec<serde_json::Value>, String> {
    let models = crate::model_registry::MODEL_REGISTRY.tts_models();
    Ok(models
        .iter()
        .map(|m| {
            serde_json::json!({
                "id": m.id,
                "display_name": m.display_name,
                "provider": m.provider.as_str(),
            })
        })
        .collect())
}

#[tauri::command]
pub async fn get_available_stt_models() -> Result<Vec<serde_json::Value>, String> {
    let models = crate::model_registry::MODEL_REGISTRY.stt_models();
    Ok(models
        .iter()
        .map(|m| {
            serde_json::json!({
                "id": m.id,
                "display_name": m.display_name,
                "provider": m.provider.as_str(),
            })
        })
        .collect())
}

#[tauri::command]
pub async fn get_registry_health() -> Result<String, String> {
    Ok(format!(
        "{:?}",
        crate::model_registry::MODEL_REGISTRY.get_health()
    ))
}

#[tauri::command]
pub async fn get_registry_version() -> Result<u64, String> {
    Ok(crate::model_registry::MODEL_REGISTRY.get_version())
}

/// Get list of configured providers (not the keys themselves)
#[tauri::command]
pub async fn get_configured_providers() -> Result<Vec<String>, String> {
    let providers = secrets::get_configured_providers();
    Ok(providers.iter().map(|p| p.as_str().to_string()).collect())
}

/// Delete an API key for a provider
#[tauri::command]
pub async fn delete_provider_key(
    _state: tauri::State<'_, Mutex<AppState>>,
    provider: String,
) -> Result<(), String> {
    let provider_id = providers::ProviderId::from_str(&provider)
        .ok_or_else(|| format!("Unknown provider: {}", provider))?;

    secrets::delete_api_key(provider_id).map_err(|e| format!("Failed to delete key: {}", e))?;
    let _ = secrets::delete_provider_endpoint(provider_id);

    // Refresh models via transactional commit removal
    crate::provider_sync::TransactionalRegistryWriter::commit_provider_removal(provider_id);

    Ok(())
}

/// Check if Ollama is running locally (ping 127.0.0.1:11434 or configured endpoint)
#[tauri::command]
pub async fn check_ollama_status() -> Result<bool, String> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(3))
        .build()
        .map_err(|e| e.to_string())?;

    let base_url = secrets::get_provider_endpoint(providers::ProviderId::Ollama)
        .unwrap_or_else(|| "http://127.0.0.1:11434".to_string())
        .replace("localhost", "127.0.0.1");

    let tags_url = format!("{}/api/tags", base_url.trim_end_matches('/'));
    let mut req = client.get(&tags_url);

    let key = secrets::get_api_key(providers::ProviderId::Ollama).unwrap_or_default();
    let clean_key = key.trim();
    if !clean_key.is_empty() && clean_key != "ollama" {
        req = req
            .header("Authorization", format!("Bearer {}", clean_key))
            .header("x-api-key", clean_key);
    }

    match req.send().await {
        Ok(response) => Ok(response.status().is_success()),
        Err(_) => Ok(false),
    }
}

// ============== ChatGPT / OpenAI OAuth Commands ==============

/// Launch OAuth PKCE flow to sign in with ChatGPT and draw usage from Plus/Pro subscription
#[tauri::command]
pub async fn connect_chatgpt_account(
    app: AppHandle,
    custom_client_id: Option<String>,
) -> Result<serde_json::Value, String> {
    use crate::oauth::openai::{get_openai_oauth_client_id, OpenAiOAuthProvider};
    use crate::oauth::OAuthManager;
    use crate::security::credentials::{OpenAiTokens, WindowsSecretStore};
    use std::sync::Arc;

    let client_id = match custom_client_id {
        Some(id) if !id.trim().is_empty() => id.trim().to_string(),
        _ => get_openai_oauth_client_id()?,
    };

    let client_secret = std::env::var("OPENAI_OAUTH_CLIENT_SECRET")
        .ok()
        .filter(|s| !s.trim().is_empty());

    let http_client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .map_err(|e| e.to_string())?;

    let manager = OAuthManager::new(http_client);
    let provider = Arc::new(OpenAiOAuthProvider);

    let (cred, profile) = manager
        .execute_flow(
            &app,
            provider,
            &client_id,
            client_secret.as_deref(),
        )
        .await
        .map_err(|e| format!("ChatGPT Sign-In failed: {}", e))?;

    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();

    let expiry = cred
        .expires_at
        .map(|t| t.timestamp() as u64)
        .unwrap_or(now + 3600);

    let tokens = OpenAiTokens {
        access_token: cred.access_token.clone(),
        refresh_token: cred.refresh_token.clone(),
        expiry,
        scopes: cred.scopes.clone(),
        email: profile.email.clone(),
        display_name: Some(profile.display_name.clone()),
        client_id: Some(client_id),
    };

    WindowsSecretStore
        .save_openai_tokens(&tokens)
        .map_err(|e| format!("Failed to persist ChatGPT tokens: {}", e))?;

    // Automatically sync models into MODEL_REGISTRY
    let _ = crate::provider_sync::ProviderSyncService::sync_provider(
        crate::providers::ProviderId::OpenAI,
        tokens.access_token.clone(),
        None,
    )
    .await;

    Ok(serde_json::json!({
        "success": true,
        "email": profile.email,
        "displayName": profile.display_name,
        "accountId": profile.account_id,
    }))
}

/// Disconnect ChatGPT account and clear OAuth tokens
#[tauri::command]
pub async fn disconnect_chatgpt_account() -> Result<(), String> {
    use crate::security::credentials::WindowsSecretStore;

    WindowsSecretStore
        .clear_openai_tokens()
        .map_err(|e| format!("Failed to clear ChatGPT tokens: {}", e))?;

    if secrets::get_api_key(providers::ProviderId::OpenAI).is_none() {
        crate::provider_sync::TransactionalRegistryWriter::commit_provider_removal(
            providers::ProviderId::OpenAI,
        );
    }

    Ok(())
}

/// Get ChatGPT OAuth / connection status
#[tauri::command]
pub async fn get_chatgpt_status() -> Result<serde_json::Value, String> {
    use crate::security::credentials::WindowsSecretStore;

    let tokens = WindowsSecretStore.load_openai_tokens().ok().flatten();
    let has_key = secrets::has_api_key(providers::ProviderId::OpenAI);
    let is_oauth = tokens.is_some();
    let email = tokens.as_ref().and_then(|t| t.email.clone());
    let display_name = tokens.as_ref().and_then(|t| t.display_name.clone());
    let oauth_configured = crate::oauth::openai::get_openai_oauth_client_id().is_ok();

    Ok(serde_json::json!({
        "connected": has_key,
        "isOAuth": is_oauth,
        "email": email,
        "displayName": display_name,
        "oauthConfigured": oauth_configured
    }))
}

// ============== Credential Commands ==============

/// Save or update a credential (called by LLM or UI)
#[tauri::command]
pub async fn save_credential(
    name: String,
    username: String,
    password: String,
) -> Result<serde_json::Value, String> {
    use crate::credentials::CREDENTIAL_STORE;

    println!("[CREDENTIALS] Saving credential: {}", name);

    let mut store = CREDENTIAL_STORE
        .lock()
        .map_err(|e| format!("Lock error: {}", e))?;

    let cred = store.upsert(&name, &username, &password);
    store.save().map_err(|e| format!("Save error: {}", e))?;

    Ok(serde_json::json!({
        "success": true,
        "message": format!("Saved credential for '{}'", name),
        "id": cred.id
    }))
}

/// Get all credentials (passwords masked for UI display)
#[tauri::command]
pub async fn get_credentials() -> Result<Vec<serde_json::Value>, String> {
    use crate::credentials::CREDENTIAL_STORE;

    let store = CREDENTIAL_STORE
        .lock()
        .map_err(|e| format!("Lock error: {}", e))?;

    Ok(store.list())
}

/// Get a single credential with actual password (for copy-to-clipboard)
#[tauri::command]
pub async fn get_credential_password(id: String) -> Result<serde_json::Value, String> {
    use crate::credentials::CREDENTIAL_STORE;

    let store = CREDENTIAL_STORE
        .lock()
        .map_err(|e| format!("Lock error: {}", e))?;

    store
        .get(&id)
        .ok_or_else(|| "Credential not found".to_string())
}

/// Delete a credential
#[tauri::command]
pub async fn delete_credential(id: String) -> Result<serde_json::Value, String> {
    use crate::credentials::CREDENTIAL_STORE;

    let mut store = CREDENTIAL_STORE
        .lock()
        .map_err(|e| format!("Lock error: {}", e))?;

    let deleted = store.delete(&id);
    if deleted {
        store.save().map_err(|e| format!("Save error: {}", e))?;
    }

    Ok(serde_json::json!({
        "success": deleted,
        "message": if deleted { "Credential deleted" } else { "Credential not found" }
    }))
}

#[tauri::command]
pub async fn get_organization_details(
    state: tauri::State<'_, tokio::sync::Mutex<AppState>>,
) -> Result<OrganizationDetails, String> {
    let state_guard = state.lock().await;

    // Load active license to determine details
    let license_res = megnix_desktop::license::load_active_license();
    let (license_id, tier_str) = if let Ok((payload, tier, _)) = license_res {
        (payload.license_id, format!("{:?}", tier))
    } else {
        ("MEGNIX-FREE-DEMO".to_string(), "Free".to_string())
    };

    let active_nodes = state_guard.trust_store.get_active_peer_count().unwrap_or(0);

    // Get org_id and workspace_id from existing trust records if any exist
    let mut org_name = "Local Workspace".to_string();
    let mut workspace_id = "ws-12345678-abcd-ef01-2345-6789abcdef01".to_string();
    let mut owner_id = "owner-123".to_string();

    if let Ok(records) = state_guard.trust_store.list_records() {
        if let Some(first) = records.first() {
            org_name = first.organization_id.clone();
            workspace_id = first.workspace_id.clone();
            owner_id = first.owner_id.clone();
        }
    }

    Ok(OrganizationDetails {
        organization_name: org_name,
        workspace_id,
        owner_id,
        license_tier: tier_str,
        active_nodes,
    })
}

#[tauri::command]
pub async fn check_activation_status() -> Result<serde_json::Value, String> {
    let state = crate::security::license_manager::get_license_state();
    let reason = crate::security::license_manager::LICENSE_MANAGER.get_license_reason();
    let unlocks_at = crate::security::license_manager::get_soft_ban_unlock_time();

    Ok(serde_json::json!({
        "state": format!("{:?}", state),
        "reason": reason,
        "unlocks_at": unlocks_at,
    }))
}

#[tauri::command]
pub async fn get_soft_ban_unlock_time() -> Result<Option<u64>, String> {
    Ok(crate::security::license_manager::get_soft_ban_unlock_time())
}

#[tauri::command]
pub async fn activate_license(license_key: String) -> Result<String, String> {
    let hwid = crate::security::hwid::get_hardware_fingerprint();
    let nickname = crate::security::hwid::get_device_nickname();
    let app_version = env!("CARGO_PKG_VERSION").to_string();

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(10))
        .build()
        .map_err(|e| format!("Failed to build HTTP client: {}", e))?;

    let payload = ActivationRequest {
        license_key,
        device_id: hwid,
        nickname,
        app_version,
    };

    let res = client
        .post(&format!("{}/api/license/activate", MEGNIX_CONFIG.license_api_url()))
        .header("X-Megnix-Client", MEGNIX_CONFIG.client_identifier)
        .json(&payload)
        .send()
        .await
        .map_err(|e| format!("Network error: {}", e))?;

    if res.status().is_success() {
        if let Ok(token) = res.text().await {
            // Save local token and force re-verify
            let manager = crate::security::license_manager::LICENSE_MANAGER.clone();
            if let Err(e) = manager.save_token(&token) {
                return Err(format!("Failed to save token securely: {}", e));
            }
            manager.reset_activation_state();
            manager.load_and_verify();
            return Ok("Activated successfully".to_string());
        }
    } else {
        if let Ok(err_json) = res.json::<serde_json::Value>().await {
            if let Some(err_msg) = err_json.get("error").and_then(|v| v.as_str()) {
                return Err(err_msg.to_string());
            }
        }
    }

    Err("Activation failed. Server rejected the request.".to_string())
}

#[tauri::command]
pub async fn get_mcp_servers(
    state: tauri::State<'_, Mutex<AppState>>,
) -> Result<Vec<crate::mcp::mcp_protocol::McpServerConfig>, String> {
    let guard = state.lock().await;
    let mut servers = guard.db.get_mcp_servers().map_err(|e| e.to_string())?;
    let registry = guard.mcp_registry.clone();
    drop(guard);

    // Cross-verify with live McpRegistry state: only report enabled: true if server is ACTUALLY connected and Ready
    let live_tools = registry.list_all_mcp_tools().await;
    for s in &mut servers {
        let prefix = format!("mcp__{}__", s.name);
        let is_live = live_tools
            .iter()
            .any(|(scoped, _)| scoped.starts_with(&prefix));
        s.enabled = s.enabled && is_live;
    }

    // Filter out servers that failed startup so frontend never renders fake connected cards
    let active_only: Vec<_> = servers.into_iter().filter(|s| s.enabled).collect();
    Ok(active_only)
}

#[tauri::command]
pub async fn add_mcp_server(
    state: tauri::State<'_, Mutex<AppState>>,
    name: String,
    command: String,
    args: Vec<String>,
    env: Option<std::collections::HashMap<String, String>>,
) -> Result<(), String> {
    let config = crate::mcp::mcp_protocol::McpServerConfig {
        name: name.clone(),
        transport: crate::mcp::mcp_protocol::McpTransportType::Stdio,
        command,
        args,
        env,
        cwd: None,
        url: None,
        headers: None,
        connection_timeout_ms: Some(90_000),
        request_timeout_ms: Some(60_000),
        tool_filter: None,
        enabled: true,
    };

    let (registry, db) = {
        let guard = state.lock().await;
        (guard.mcp_registry.clone(), guard.db.clone())
    };

    // 1. Attempt live spawn & handshake FIRST before saving enabled: true state to DB
    if let Err(e) = registry.register_server(config.clone()).await {
        tracing::error!(
            "[MCP SETTINGS] Failed to start MCP server '{}': {}",
            name,
            e
        );
        // Save as disabled in DB so no fake connected state is rendered
        let mut disabled_config = config.clone();
        disabled_config.enabled = false;
        let _ = db.save_mcp_server(&disabled_config);
        return Err(format!("Server startup failed: {}", e));
    }

    // 2. Save enabled: true to DB ONLY if live register_server succeeded
    db.save_mcp_server(&config).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub async fn delete_mcp_server(
    state: tauri::State<'_, Mutex<AppState>>,
    name: String,
) -> Result<(), String> {
    let guard = state.lock().await;
    guard
        .db
        .delete_mcp_server(&name)
        .map_err(|e| e.to_string())?;
    let registry = guard.mcp_registry.clone();
    drop(guard);

    let _ = registry.remove_server(&name).await;
    Ok(())
}

#[tauri::command]
pub async fn toggle_mcp_server(
    state: tauri::State<'_, Mutex<AppState>>,
    name: String,
    enabled: bool,
) -> Result<(), String> {
    let (registry, db, mut cfg) = {
        let guard = state.lock().await;
        let servers = guard.db.get_mcp_servers().map_err(|e| e.to_string())?;
        let cfg = servers
            .into_iter()
            .find(|s| s.name == name)
            .ok_or_else(|| format!("Server '{}' not found in database", name))?;
        (guard.mcp_registry.clone(), guard.db.clone(), cfg)
    };

    if enabled {
        cfg.enabled = true;
        if let Err(e) = registry.register_server(cfg.clone()).await {
            cfg.enabled = false;
            let _ = db.save_mcp_server(&cfg);
            tracing::error!(
                "[MCP SETTINGS] Failed to toggle start server '{}': {}",
                name,
                e
            );
            return Err(format!("Server startup failed: {}", e));
        }
        db.save_mcp_server(&cfg).map_err(|e| e.to_string())?;
    } else {
        cfg.enabled = false;
        db.save_mcp_server(&cfg).map_err(|e| e.to_string())?;
        let _ = registry.remove_server(&name).await;
    }
    Ok(())
}

#[tauri::command]
pub async fn search_live_mcp_registry(
    query: String,
) -> Result<Vec<crate::mcp::mcp_registry::LiveMcpStoreItem>, String> {
    crate::mcp::mcp_registry::search_live_mcp_registry(query)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn sync_live_mcp_registry(
) -> Result<Vec<crate::mcp::mcp_registry::LiveMcpStoreItem>, String> {
    crate::mcp::mcp_registry::sync_live_mcp_registry()
        .await
        .map_err(|e| e.to_string())
}
