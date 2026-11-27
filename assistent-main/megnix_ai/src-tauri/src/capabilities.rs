// src-tauri/src/capabilities.rs
// Capability Detection - System Probing & Graceful Fallbacks
// Detects CPU features, voice systems, models, and provides fallback UX

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

// ============== Capability Types ==============

/// Complete system capability report
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SystemCapabilities {
    pub cpu: CpuCapabilities,
    pub memory: MemoryCapabilities,
    pub voice: VoiceCapabilities,
    pub models: ModelCapabilities,
    pub ollama: OllamaStatus,
    pub timestamp: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CpuCapabilities {
    pub architecture: String,
    pub vendor: String,
    pub model_name: String,
    pub core_count: usize,
    pub logical_processors: usize,
    pub supports_avx: bool,
    pub supports_avx2: bool,
    pub supports_sse42: bool,
    pub supports_fma: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryCapabilities {
    pub total_bytes: u64,
    pub available_bytes: u64,
    pub total_gb: f64,
    pub available_gb: f64,
    pub is_sufficient: bool, // >= 4GB
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VoiceCapabilities {
    pub sapi_available: bool,
    pub sapi_voices: Vec<String>,
    pub piper_available: bool,
    pub piper_binary_path: Option<String>,
    pub piper_arch_match: bool,
    pub openai_api_key_present: bool,
    pub anthropic_api_key_present: bool,
    pub gemini_api_key_present: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelCapabilities {
    pub piper_model_present: bool,
    pub piper_model_path: Option<String>,
    pub piper_model_size_mb: Option<u64>,
    pub voice_pack_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum OllamaStatus {
    Running {
        version: String,
        models: Vec<String>,
    },
    NotRunning,
    Misconfigured {
        error: String,
    },
    UnsupportedVersion {
        version: String,
    },
    PortConflict {
        port: u16,
    },
    Unknown,
}

// ============== Fallback Actions ==============

/// Fallback action for user-facing UX
#[derive(Debug, Clone, Serialize)]
pub struct FallbackAction {
    pub feature: String,
    pub status: FeatureStatus,
    pub user_message: String,
    pub action_label: Option<String>,
    pub action_url: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub enum FeatureStatus {
    Available,
    Degraded,
    Unavailable,
    Error,
}

// ============== Probe Functions ==============

/// Run full capability probe (call at startup)
pub async fn capability_probe() -> SystemCapabilities {
    let cpu = detect_cpu_capabilities();
    let memory = detect_memory_capabilities();
    let voice = detect_voice_capabilities().await;
    let models = detect_model_capabilities();
    let ollama = detect_ollama_status().await;

    SystemCapabilities {
        cpu,
        memory,
        voice,
        models,
        ollama,
        timestamp: chrono::Utc::now().to_rfc3339(),
    }
}

/// Detect CPU capabilities using cpuid
pub fn detect_cpu_capabilities() -> CpuCapabilities {
    #[cfg(target_arch = "x86_64")]
    {
        let has_avx = std::arch::is_x86_feature_detected!("avx");
        let has_avx2 = std::arch::is_x86_feature_detected!("avx2");
        let has_sse42 = std::arch::is_x86_feature_detected!("sse4.2");
        let has_fma = std::arch::is_x86_feature_detected!("fma");

        CpuCapabilities {
            architecture: "x86_64".to_string(),
            vendor: get_cpu_vendor(),
            model_name: get_cpu_model_name(),
            core_count: num_cpus::get_physical(),
            logical_processors: num_cpus::get(),
            supports_avx: has_avx,
            supports_avx2: has_avx2,
            supports_sse42: has_sse42,
            supports_fma: has_fma,
        }
    }

    #[cfg(target_arch = "aarch64")]
    {
        CpuCapabilities {
            architecture: "aarch64".to_string(),
            vendor: "ARM".to_string(),
            model_name: "ARM64 Processor".to_string(),
            core_count: num_cpus::get_physical(),
            logical_processors: num_cpus::get(),
            supports_avx: false,
            supports_avx2: false,
            supports_sse42: false,
            supports_fma: false, // ARM has different SIMD
        }
    }

    #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
    {
        CpuCapabilities {
            architecture: std::env::consts::ARCH.to_string(),
            vendor: "Unknown".to_string(),
            model_name: "Unknown".to_string(),
            core_count: num_cpus::get_physical(),
            logical_processors: num_cpus::get(),
            supports_avx: false,
            supports_avx2: false,
            supports_sse42: false,
            supports_fma: false,
        }
    }
}

/// Detect memory capabilities
pub fn detect_memory_capabilities() -> MemoryCapabilities {
    #[cfg(target_os = "windows")]
    {
        use sysinfo::System;
        let mut sys = System::new_all();
        sys.refresh_memory();

        let total = sys.total_memory();
        let available = sys.available_memory();

        MemoryCapabilities {
            total_bytes: total,
            available_bytes: available,
            total_gb: total as f64 / (1024.0 * 1024.0 * 1024.0),
            available_gb: available as f64 / (1024.0 * 1024.0 * 1024.0),
            is_sufficient: total >= 4 * 1024 * 1024 * 1024, // 4GB minimum
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        MemoryCapabilities {
            total_bytes: 0,
            available_bytes: 0,
            total_gb: 0.0,
            available_gb: 0.0,
            is_sufficient: true, // Assume sufficient on non-Windows
        }
    }
}

/// Detect voice capabilities
pub async fn detect_voice_capabilities() -> VoiceCapabilities {
    // Detect SAPI voices (Windows)
    let (sapi_available, sapi_voices) = detect_sapi_voices();

    // Detect Piper
    let piper_path = find_piper_binary();
    let piper_available = piper_path.is_some();
    let piper_arch_match = piper_available; // Assume match if found

    // Micro-benchmark Piper if available
    let _piper_perf_ms = if piper_available {
        benchmark_piper().await
    } else {
        None
    };

    // Check OpenAI API key
    let openai_api_key_present = std::env::var("OPENAI_API_KEY").ok().is_some();

    // Check Anthropic API key
    let anthropic_api_key_present = std::env::var("ANTHROPIC_API_KEY").ok().is_some();

    // Check Gemini API key
    let gemini_api_key_present = std::env::var("GEMINI_API_KEY").ok().is_some();

    VoiceCapabilities {
        sapi_available,
        sapi_voices,
        piper_available,
        piper_binary_path: piper_path.map(|p| p.display().to_string()),
        piper_arch_match,
        openai_api_key_present,
        anthropic_api_key_present,
        gemini_api_key_present,
    }
}

/// Detect model file availability
pub fn detect_model_capabilities() -> ModelCapabilities {
    let piper_model_path = find_piper_model();
    let piper_model_present = piper_model_path.is_some();
    let piper_model_size_mb = piper_model_path
        .as_ref()
        .and_then(|p| std::fs::metadata(p).ok())
        .map(|m| m.len() / (1024 * 1024));

    let voice_pack_count = detect_sapi_voices().1.len();

    ModelCapabilities {
        piper_model_present,
        piper_model_path: piper_model_path.map(|p| p.display().to_string()),
        piper_model_size_mb,
        voice_pack_count,
    }
}

/// Detect Ollama status
pub async fn detect_ollama_status() -> OllamaStatus {
    let port = std::env::var("OLLAMA_PORT")
        .unwrap_or_else(|_| "11434".to_string())
        .parse()
        .unwrap_or(11434u16);

    let version_url = format!("http://localhost:{}/api/version", port);
    let tags_url = format!("http://localhost:{}/api/tags", port);

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .build()
        .unwrap_or_default();

    // Check version
    match client.get(&version_url).send().await {
        Ok(resp) => {
            if !resp.status().is_success() {
                return OllamaStatus::Misconfigured {
                    error: format!("HTTP {}", resp.status()),
                };
            }

            let version = resp.text().await.unwrap_or_default();

            // Get models
            let models = match client.get(&tags_url).send().await {
                Ok(resp) => {
                    if let Ok(json) = resp.json::<serde_json::Value>().await {
                        json["models"]
                            .as_array()
                            .map(|arr| {
                                arr.iter()
                                    .filter_map(|m| m["name"].as_str().map(|s| s.to_string()))
                                    .collect()
                            })
                            .unwrap_or_default()
                    } else {
                        Vec::new()
                    }
                }
                Err(_) => Vec::new(),
            };

            OllamaStatus::Running {
                version: version.trim().to_string(),
                models,
            }
        }
        Err(_) => {
            // Check if port is in use by something else
            if is_port_in_use(port) {
                OllamaStatus::PortConflict { port }
            } else {
                OllamaStatus::NotRunning
            }
        }
    }
}

// ============== Helper Functions ==============

fn get_cpu_vendor() -> String {
    #[cfg(target_arch = "x86_64")]
    {
        if std::arch::is_x86_feature_detected!("avx") {
            // Simple heuristic - in production use cpuid crate
            "Intel/AMD x86_64".to_string()
        } else {
            "x86_64".to_string()
        }
    }

    #[cfg(not(target_arch = "x86_64"))]
    {
        "Unknown".to_string()
    }
}

fn get_cpu_model_name() -> String {
    #[cfg(target_os = "windows")]
    {
        std::env::var("PROCESSOR_IDENTIFIER").unwrap_or_else(|_| "Unknown".to_string())
    }

    #[cfg(not(target_os = "windows"))]
    {
        "Unknown".to_string()
    }
}

fn detect_sapi_voices() -> (bool, Vec<String>) {
    #[cfg(target_os = "windows")]
    {
        // In production, use Windows Speech API to enumerate voices
        // For now, return placeholder
        (
            true,
            vec!["Microsoft David".to_string(), "Microsoft Zira".to_string()],
        )
    }

    #[cfg(not(target_os = "windows"))]
    {
        (false, Vec::new())
    }
}

fn find_piper_binary() -> Option<PathBuf> {
    let possible_paths = ["piper.exe", "./piper/piper.exe", "../piper/piper.exe"];

    for path in &possible_paths {
        let p = Path::new(path);
        if p.exists() {
            return Some(p.to_path_buf());
        }
    }

    // Check in app directory
    if let Ok(exe_path) = std::env::current_exe() {
        if let Some(dir) = exe_path.parent() {
            let piper_path = dir.join("piper").join("piper.exe");
            if piper_path.exists() {
                return Some(piper_path);
            }
        }
    }

    None
}

fn find_piper_model() -> Option<PathBuf> {
    let possible_paths = [
        "./piper/en_US-amy-medium.onnx",
        "../piper/en_US-amy-medium.onnx",
    ];

    for path in &possible_paths {
        let p = Path::new(path);
        if p.exists() {
            return Some(p.to_path_buf());
        }
    }

    None
}

async fn benchmark_piper() -> Option<u64> {
    // Micro-benchmark: Generate a short phrase
    let start = Instant::now();

    // In production, this would actually invoke Piper
    // For now, return placeholder
    tokio::time::sleep(Duration::from_millis(50)).await;

    Some(start.elapsed().as_millis() as u64)
}

fn is_port_in_use(port: u16) -> bool {
    std::net::TcpListener::bind(("127.0.0.1", port)).is_err()
}

// ============== Fallback Generation ==============

/// Generate user-facing fallback actions based on capabilities
pub fn get_fallback_actions(caps: &SystemCapabilities) -> Vec<FallbackAction> {
    let mut actions = Vec::new();

    // Memory warning
    if !caps.memory.is_sufficient {
        actions.push(FallbackAction {
            feature: "Memory".to_string(),
            status: FeatureStatus::Degraded,
            user_message: format!(
                "Low memory detected ({:.1}GB). Performance may be degraded.",
                caps.memory.total_gb
            ),
            action_label: None,
            action_url: None,
        });
    }

    // Piper TTS
    if !caps.voice.piper_available {
        actions.push(FallbackAction {
            feature: "Offline TTS (Piper)".to_string(),
            status: FeatureStatus::Unavailable,
            user_message: "Piper TTS not installed. Using Windows SAPI voices.".to_string(),
            action_label: Some("Download Piper".to_string()),
            action_url: Some("https://github.com/rhasspy/piper/releases".to_string()),
        });
    }

    // SAPI voices
    if caps.voice.sapi_voices.is_empty() {
        actions.push(FallbackAction {
            feature: "Voice Output".to_string(),
            status: FeatureStatus::Degraded,
            user_message: "No voice packs installed. Install voice packs for better TTS."
                .to_string(),
            action_label: Some("Open Voice Settings".to_string()),
            action_url: Some("ms-settings:speech".to_string()),
        });
    }

    // OpenAI
    if !caps.voice.openai_api_key_present {
        actions.push(FallbackAction {
            feature: "OpenAI Features".to_string(),
            status: FeatureStatus::Unavailable,
            user_message: "OpenAI API key not configured.".to_string(),
            action_label: Some("Get API Key".to_string()),
            action_url: Some("https://platform.openai.com/".to_string()),
        });
    }

    // Ollama
    match &caps.ollama {
        OllamaStatus::NotRunning => {
            actions.push(FallbackAction {
                feature: "Local AI (Ollama)".to_string(),
                status: FeatureStatus::Unavailable,
                user_message: "Ollama is not running. Local models unavailable.".to_string(),
                action_label: Some("Start Ollama".to_string()),
                action_url: Some("https://ollama.com/".to_string()),
            });
        }
        OllamaStatus::Running { models, .. } if models.is_empty() => {
            actions.push(FallbackAction {
                feature: "Local AI Models".to_string(),
                status: FeatureStatus::Degraded,
                user_message: "Ollama running but no models installed.".to_string(),
                action_label: Some("Download Model".to_string()),
                action_url: Some("https://ollama.com/library".to_string()),
            });
        }
        OllamaStatus::PortConflict { port } => {
            actions.push(FallbackAction {
                feature: "Local AI (Ollama)".to_string(),
                status: FeatureStatus::Error,
                user_message: format!("Port {} is in use by another application.", port),
                action_label: None,
                action_url: None,
            });
        }
        _ => {}
    }

    // CPU features
    if !caps.cpu.supports_avx {
        actions.push(FallbackAction {
            feature: "CPU Optimization".to_string(),
            status: FeatureStatus::Degraded,
            user_message: "AVX not supported. Some AI features may be slower.".to_string(),
            action_label: None,
            action_url: None,
        });
    }

    actions
}

// ============== Unit Tests ==============

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_cpu_detection() {
        let caps = detect_cpu_capabilities();
        assert!(!caps.architecture.is_empty());
        assert!(caps.core_count > 0);
        assert!(caps.logical_processors > 0);
    }

    #[test]
    fn test_memory_detection() {
        let caps = detect_memory_capabilities();
        // Should detect some memory
        assert!(caps.total_bytes > 0 || cfg!(not(target_os = "windows")));
    }

    #[test]
    fn test_fallback_actions_empty_when_all_available() {
        let caps = SystemCapabilities {
            cpu: CpuCapabilities {
                architecture: "x86_64".to_string(),
                vendor: "Intel".to_string(),
                model_name: "Test".to_string(),
                core_count: 8,
                logical_processors: 16,
                supports_avx: true,
                supports_avx2: true,
                supports_sse42: true,
                supports_fma: true,
            },
            memory: MemoryCapabilities {
                total_bytes: 16 * 1024 * 1024 * 1024,
                available_bytes: 8 * 1024 * 1024 * 1024,
                total_gb: 16.0,
                available_gb: 8.0,
                is_sufficient: true,
            },
            voice: VoiceCapabilities {
                sapi_available: true,
                sapi_voices: vec!["Voice1".to_string()],
                piper_available: true,
                piper_binary_path: Some("/path/to/piper".to_string()),
                piper_arch_match: true,
                openai_api_key_present: true,
                anthropic_api_key_present: true,
                gemini_api_key_present: true,
            },
            models: ModelCapabilities {
                piper_model_present: true,
                piper_model_path: Some("/path/to/model".to_string()),
                piper_model_size_mb: Some(100),
                voice_pack_count: 2,
            },
            ollama: OllamaStatus::Running {
                version: "0.1.0".to_string(),
                models: vec!["llama2".to_string()],
            },
            timestamp: "2024-01-01T00:00:00Z".to_string(),
        };

        let actions = get_fallback_actions(&caps);
        assert!(
            actions.is_empty(),
            "Expected no fallback actions for fully available system"
        );
    }

    #[test]
    fn test_fallback_actions_for_missing_features() {
        let caps = SystemCapabilities {
            cpu: CpuCapabilities {
                architecture: "x86_64".to_string(),
                vendor: "Intel".to_string(),
                model_name: "Test".to_string(),
                core_count: 4,
                logical_processors: 8,
                supports_avx: false, // Missing AVX
                supports_avx2: false,
                supports_sse42: true,
                supports_fma: false,
            },
            memory: MemoryCapabilities {
                total_bytes: 2 * 1024 * 1024 * 1024, // Only 2GB
                available_bytes: 1 * 1024 * 1024 * 1024,
                total_gb: 2.0,
                available_gb: 1.0,
                is_sufficient: false,
            },
            voice: VoiceCapabilities {
                sapi_available: true,
                sapi_voices: vec![],    // No voices
                piper_available: false, // No Piper
                piper_binary_path: None,
                piper_arch_match: false,
                openai_api_key_present: false,
                anthropic_api_key_present: false,
                gemini_api_key_present: false,
            },
            models: ModelCapabilities {
                piper_model_present: false,
                piper_model_path: None,
                piper_model_size_mb: None,
                voice_pack_count: 0,
            },
            ollama: OllamaStatus::NotRunning,
            timestamp: "2024-01-01T00:00:00Z".to_string(),
        };

        let actions = get_fallback_actions(&caps);
        assert!(
            !actions.is_empty(),
            "Expected fallback actions for missing features"
        );

        // Should have actions for: memory, piper, sapi voices, whisper, ollama, avx
        assert!(actions.len() >= 5);
    }
}
