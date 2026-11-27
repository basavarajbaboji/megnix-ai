// Secure Secret Storage using OS Credential Manager
// Windows: Credential Manager, macOS: Keychain, Linux: Secret Service

use crate::providers::ProviderId;
use anyhow::Result;

const APP_ID: &str = "desktop-assistant";

/// Store an API key securely for a provider
pub fn store_api_key(provider: ProviderId, api_key: &str) -> Result<()> {
    let service = format!("{}/{}", APP_ID, provider.as_str());
    let entry = keyring::Entry::new(&service, "api_key")?;
    entry.set_password(api_key)?;
    println!("[SECRETS] Stored API key for {}", provider.as_str());
    Ok(())
}

/// Retrieve an API key for a provider (returns None if not set)
pub fn get_api_key(provider: ProviderId) -> Option<String> {
    let service = format!("{}/{}", APP_ID, provider.as_str());
    if let Ok(entry) = keyring::Entry::new(&service, "api_key") {
        if let Ok(key) = entry.get_password() {
            if !key.is_empty() {
                return Some(key);
            }
        }
    }

    // Fallback: If provider is OpenAI and user authenticated via ChatGPT OAuth
    if provider == ProviderId::OpenAI {
        if let Ok(Some(tokens)) = crate::security::credentials::WindowsSecretStore.load_openai_tokens() {
            if !tokens.access_token.is_empty() {
                return Some(tokens.access_token);
            }
        }
    }

    None
}

/// Delete an API key for a provider
pub fn delete_api_key(provider: ProviderId) -> Result<()> {
    let service = format!("{}/{}", APP_ID, provider.as_str());
    if let Ok(entry) = keyring::Entry::new(&service, "api_key") {
        let _ = entry.delete_password();
    }

    if provider == ProviderId::OpenAI {
        let _ = crate::security::credentials::WindowsSecretStore.clear_openai_tokens();
    }

    println!("[SECRETS] Deleted API key for {}", provider.as_str());
    Ok(())
}

/// Check if a provider has an API key configured
pub fn has_api_key(provider: ProviderId) -> bool {
    // Ollama doesn't need an API key
    if provider == ProviderId::Ollama {
        return true;
    }
    get_api_key(provider).is_some()
}

/// Get all providers that have API keys configured
pub fn get_configured_providers() -> Vec<ProviderId> {
    ProviderId::all()
        .iter()
        .filter(|p| has_api_key(**p))
        .copied()
        .collect()
}

/// Store endpoint URL for a provider (e.g. Ollama, Custom)
pub fn store_provider_endpoint(provider: ProviderId, url: &str) -> Result<()> {
    let service = format!("{}/{}_endpoint", APP_ID, provider.as_str());
    let entry = keyring::Entry::new(&service, "url")?;
    entry.set_password(url)?;
    println!("[SECRETS] Stored endpoint for {}: {}", provider.as_str(), url);
    Ok(())
}

/// Retrieve endpoint URL for a provider (falls back to ollama_url.txt or default for Ollama)
pub fn get_provider_endpoint(provider: ProviderId) -> Option<String> {
    let service = format!("{}/{}_endpoint", APP_ID, provider.as_str());
    if let Ok(entry) = keyring::Entry::new(&service, "url") {
        if let Ok(url) = entry.get_password() {
            let trimmed = url.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }

    if provider == ProviderId::Ollama {
        let manifest_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("ollama_url.txt");
        let bundle_path = std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.join("resources").join("ollama_url.txt")));
        let file_url = std::fs::read_to_string(&manifest_path)
            .or_else(|_| bundle_path.ok_or_else(|| std::io::Error::from(std::io::ErrorKind::NotFound)).and_then(std::fs::read_to_string))
            .unwrap_or_else(|_| "http://127.0.0.1:11434".to_string());
        let clean = file_url.trim().replace("localhost", "127.0.0.1");
        return Some(clean);
    }

    None
}

/// Delete endpoint URL for a provider
pub fn delete_provider_endpoint(provider: ProviderId) -> Result<()> {
    let service = format!("{}/{}_endpoint", APP_ID, provider.as_str());
    if let Ok(entry) = keyring::Entry::new(&service, "url") {
        let _ = entry.delete_password();
    }
    Ok(())
}

/// Store custom endpoint URL
pub fn store_custom_endpoint(url: &str) -> Result<()> {
    store_provider_endpoint(ProviderId::Custom, url)
}

/// Get custom endpoint URL
pub fn get_custom_endpoint() -> Option<String> {
    get_provider_endpoint(ProviderId::Custom)
}

