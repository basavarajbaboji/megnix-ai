// Provider Discovery Layer
// Manages provider health, connection state transitions, configuration validation, and API key checks.

use crate::model_registry::ProviderStatus;
use crate::provider_adapters::PROVIDER_MANAGER;
use crate::providers::ProviderId;
use std::time::Duration;

pub struct ProviderDiscovery;

impl ProviderDiscovery {
    /// Ping a provider's endpoint to determine its connectivity and authentication health.
    pub async fn ping_provider(provider: ProviderId) -> Result<(), String> {
        if provider == ProviderId::Ollama {
            let ollama_base = crate::secrets::get_provider_endpoint(ProviderId::Ollama)
                .unwrap_or_else(|| "http://127.0.0.1:11434".to_string())
                .replace("localhost", "127.0.0.1");
            let tags_url = format!("{}/api/tags", ollama_base.trim_end_matches('/'));

            let client = reqwest::Client::builder()
                .timeout(Duration::from_secs(5))
                .build()
                .map_err(|e| e.to_string())?;

            let key = crate::secrets::get_api_key(ProviderId::Ollama).unwrap_or_default();
            let mut req = client.get(&tags_url);
            let clean_key = key.trim();
            if !clean_key.is_empty() && clean_key != "ollama" {
                req = req
                    .header("Authorization", format!("Bearer {}", clean_key))
                    .header("x-api-key", clean_key);
            }

            req.send().await.map(|_| ()).map_err(|_| {
                format!("Ollama service is unreachable at {}. Make sure Ollama is running.", ollama_base)
            })
        } else {
            let key = crate::secrets::get_api_key(provider).unwrap_or_default();
            if key.trim().is_empty() && provider != ProviderId::Custom {
                return Err(format!("API key for {:?} is not configured", provider));
            }

            let adapter = PROVIDER_MANAGER
                .get(provider)
                .ok_or_else(|| format!("No adapter registered for provider {:?}", provider))?;

            let discovery = adapter.as_discovery().ok_or_else(|| {
                format!("Provider {:?} does not support model discovery", provider)
            })?;

            let base_url = crate::secrets::get_provider_endpoint(provider);

            // Attempt to fetch models as a health check/ping
            match discovery.fetch_models(&key, base_url.as_deref()).await {

                Ok(_) => Ok(()),
                Err(e) => Err(format!("Connection test failed: {}", e)),
            }
        }
    }

    /// Check if a provider's credentials and endpoints are fully configured.
    pub fn is_configured(provider: ProviderId) -> bool {
        if provider == ProviderId::Ollama {
            true
        } else if provider == ProviderId::Custom {
            crate::secrets::get_custom_endpoint().is_some()
                && crate::secrets::get_api_key(ProviderId::Custom).is_some()
        } else {
            crate::secrets::get_api_key(provider).is_some()
        }
    }
}
