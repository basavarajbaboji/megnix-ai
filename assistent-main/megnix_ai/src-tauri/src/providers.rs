// Provider Registry - Data-driven provider configuration
// Each provider has capabilities, endpoints, and auth style

use serde::{Deserialize, Serialize};

/// Authentication style for API calls
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AuthStyle {
    Bearer,     // Authorization: Bearer <key>
    XApiKey,    // X-API-Key: <key>
    QueryParam, // ?api_key=<key>
}

/// Provider identifier
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ProviderId {
    Ollama,
    OpenAI,
    Anthropic,
    Gemini,
    Mistral,
    HuggingFace, // Images, Vision, Multimodal
    Replicate,   // Video, Audio, Multimodal
    ElevenLabs,
    Custom,
}

impl ProviderId {
    pub fn as_str(&self) -> &'static str {
        match self {
            ProviderId::Ollama => "ollama",
            ProviderId::OpenAI => "openai",
            ProviderId::Anthropic => "anthropic",
            ProviderId::Gemini => "gemini",
            ProviderId::Mistral => "mistral",
            ProviderId::HuggingFace => "huggingface",
            ProviderId::Replicate => "replicate",
            ProviderId::ElevenLabs => "elevenlabs",
            ProviderId::Custom => "custom",
        }
    }

    pub fn from_str(s: &str) -> Option<Self> {
        match s.to_lowercase().as_str() {
            "ollama" => Some(ProviderId::Ollama),
            "openai" => Some(ProviderId::OpenAI),
            "anthropic" => Some(ProviderId::Anthropic),
            "gemini" => Some(ProviderId::Gemini),
            "mistral" => Some(ProviderId::Mistral),
            "huggingface" => Some(ProviderId::HuggingFace),
            "replicate" => Some(ProviderId::Replicate),
            "elevenlabs" => Some(ProviderId::ElevenLabs),
            "custom" => Some(ProviderId::Custom),
            _ => None,
        }
    }

    pub fn all() -> &'static [ProviderId] {
        &[
            ProviderId::Ollama,
            ProviderId::OpenAI,
            ProviderId::Anthropic,
            ProviderId::Gemini,
            ProviderId::Mistral,
            ProviderId::HuggingFace,
            ProviderId::Replicate,
            ProviderId::ElevenLabs,
            ProviderId::Custom,
        ]
    }
}

/// Provider configuration with capabilities
#[derive(Debug, Clone)]
pub struct ProviderConfig {
    pub id: ProviderId,
    pub name: &'static str,
    pub base_url: &'static str,
    pub models_endpoint: &'static str,
    pub chat_endpoint: &'static str,
    pub supports_streaming: bool,
    pub supports_system_prompt: bool,
    pub auth_style: AuthStyle,
}

/// Static provider registry
pub const PROVIDERS: &[ProviderConfig] = &[
    ProviderConfig {
        id: ProviderId::Ollama,
        name: "Ollama (Local)",
        base_url: "http://127.0.0.1:11434",
        models_endpoint: "/api/tags",
        chat_endpoint: "/api/chat",
        supports_streaming: true,
        supports_system_prompt: true,
        auth_style: AuthStyle::Bearer, // Not used for Ollama
    },
    ProviderConfig {
        id: ProviderId::OpenAI,
        name: "OpenAI",
        base_url: "https://api.openai.com/v1",
        models_endpoint: "/models",
        chat_endpoint: "/chat/completions",
        supports_streaming: true,
        supports_system_prompt: true,
        auth_style: AuthStyle::Bearer,
    },
    ProviderConfig {
        id: ProviderId::Anthropic,
        name: "Anthropic",
        base_url: "https://api.anthropic.com/v1",
        models_endpoint: "/models", // Anthropic doesn't have a public models endpoint
        chat_endpoint: "/messages",
        supports_streaming: true,
        supports_system_prompt: true,
        auth_style: AuthStyle::XApiKey,
    },
    ProviderConfig {
        id: ProviderId::Gemini,
        name: "Google Gemini",
        base_url: "https://generativelanguage.googleapis.com/v1beta",
        models_endpoint: "/models",
        chat_endpoint: "/models/{model}:generateContent",
        supports_streaming: true,
        supports_system_prompt: true,
        auth_style: AuthStyle::QueryParam,
    },
    ProviderConfig {
        id: ProviderId::Mistral,
        name: "Mistral AI",
        base_url: "https://api.mistral.ai/v1",
        models_endpoint: "/models",
        chat_endpoint: "/chat/completions",
        supports_streaming: true,
        supports_system_prompt: true,
        auth_style: AuthStyle::Bearer,
    },
    ProviderConfig {
        id: ProviderId::HuggingFace,
        name: "HuggingFace",
        base_url: "https://api-inference.huggingface.co",
        models_endpoint: "/models",
        chat_endpoint: "/models/{model}",
        supports_streaming: false,
        supports_system_prompt: false,
        auth_style: AuthStyle::Bearer,
    },
    ProviderConfig {
        id: ProviderId::Replicate,
        name: "Replicate",
        base_url: "https://api.replicate.com/v1",
        models_endpoint: "/models",
        chat_endpoint: "/predictions",
        supports_streaming: false,
        supports_system_prompt: false,
        auth_style: AuthStyle::Bearer, // Uses Token auth
    },
    ProviderConfig {
        id: ProviderId::ElevenLabs,
        name: "ElevenLabs",
        base_url: "https://api.elevenlabs.io/v1",
        models_endpoint: "/models",
        chat_endpoint: "",
        supports_streaming: false,
        supports_system_prompt: false,
        auth_style: AuthStyle::XApiKey, // Adapter sends ElevenLabs' xi-api-key header.
    },
    // Custom provider is handled separately with user-provided URL
];

/// Get provider config by ID
pub fn get_provider(id: ProviderId) -> Option<&'static ProviderConfig> {
    PROVIDERS.iter().find(|p| p.id == id)
}

/// Get provider by name string
pub fn get_provider_by_name(name: &str) -> Option<&'static ProviderConfig> {
    ProviderId::from_str(name).and_then(get_provider)
}
