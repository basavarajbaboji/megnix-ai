use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

// ── Browser Runtime Configuration (PinchTab Integration) ──────────────
/// Production-ready browser runtime config for the PinchTab sidecar.
/// Controls lifecycle, crash protection, and security.
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct BrowserConfig {
    /// Which browser runtime to use ("pinchtab" is the only supported value)
    #[serde(default = "default_browser_runtime")]
    pub runtime: String,
    /// Auto-start PinchTab on app launch
    #[serde(default = "default_true_browser")]
    pub auto_start: bool,
    /// Run browser in headless mode (no visible Chrome window)
    #[serde(default)]
    pub headless: bool,
    /// Max restart attempts within the cooldown window before disabling
    #[serde(default = "default_max_restart_attempts")]
    pub max_restart_attempts: u32,
    /// Cooldown window in seconds for restart policy (default: 300 = 5 mins)
    #[serde(default = "default_restart_cooldown_secs")]
    pub restart_cooldown_secs: u64,
    /// Master switch: enable/disable browser features entirely
    #[serde(default = "default_true_browser")]
    pub browser_enabled: bool,
    /// Health check timeout in seconds before declaring startup failure
    #[serde(default = "default_health_timeout_secs")]
    pub health_timeout_secs: u64,
    /// Require user confirmation before destructive browser actions (purchase, form submit)
    #[serde(default = "default_true_browser")]
    pub require_confirmation: bool,
    /// Browser search order: ["chrome", "edge", "chromium"]
    #[serde(default = "default_browser_search_order")]
    pub browser_search_order: Vec<String>,
}

fn default_browser_runtime() -> String {
    "pinchtab".to_string()
}
fn default_true_browser() -> bool {
    true
}
fn default_max_restart_attempts() -> u32 {
    3
}
fn default_restart_cooldown_secs() -> u64 {
    300
}
fn default_health_timeout_secs() -> u64 {
    10
}
fn default_browser_search_order() -> Vec<String> {
    vec!["chrome".into(), "edge".into(), "chromium".into()]
}

impl Default for BrowserConfig {
    fn default() -> Self {
        Self {
            runtime: default_browser_runtime(),
            auto_start: true,
            headless: false,
            max_restart_attempts: 3,
            restart_cooldown_secs: 300,
            browser_enabled: true,
            health_timeout_secs: 10,
            require_confirmation: true,
            browser_search_order: default_browser_search_order(),
        }
    }
}

#[derive(Serialize, Deserialize, Default, Clone)]
pub struct Config {
    pub secrets: Secrets,
    #[serde(default)]
    pub settings: Settings,
    #[serde(default)]
    pub browser: BrowserConfig,
}

#[derive(Serialize, Deserialize, Default, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct SystemNoteEntry {
    pub id: String,
    pub content: String,
    pub created_at: String,
}

#[derive(Serialize, Deserialize, Default, Clone)]
pub struct Secrets {
    #[serde(default)]
    pub openai_api_key: String,
    #[serde(default)]
    pub whisper_api_key: String,
}

#[derive(Serialize, Deserialize, Default, Clone)]
pub struct Settings {
    #[serde(default)]
    pub secure_routes: bool,
    #[serde(default)]
    pub custom_endpoint: String,
    #[serde(default)]
    pub personal_context: String,
    #[serde(default)]
    pub system_notes: Vec<SystemNoteEntry>,
    #[serde(default)]
    pub personalization: PersonalizationSettings,
    #[serde(default = "default_tts_engine")]
    pub tts_engine: String,
    #[serde(default = "default_tts_voice")]
    pub tts_voice: String, // Generic fallback voice
    #[serde(default)]
    pub tts_piper_voice: String, // Piper voice model name
    #[serde(default)]
    pub tts_cloud_voice: String, // Cloud TTS provider voice name
    #[serde(default)]
    pub tts_windows_voice: String, // Windows SAPI voice name (empty = system default)
    #[serde(default)]
    pub tts_edge_voice: String, // Edge Neural Cloud voice name
    #[serde(default = "default_true_duplex")]
    pub full_duplex_voice: bool, // Full-duplex: mic stays active during TTS (default: true)
    #[serde(default = "default_voice_mode")]
    pub voice_mode: String, // "offline", "online", "hybrid"
    #[serde(default = "default_tts_speed")]
    pub tts_speed: f32,
    #[serde(default = "default_stt_engine")]
    pub stt_engine: String,
    #[serde(default = "default_stt_model")]
    pub stt_model: String,
    #[serde(default)]
    pub stt_model_path: String,
    #[serde(default)]
    pub max_parallel_actions: Option<u32>,
    #[serde(default)]
    pub bypass_permissions: bool,
    #[serde(default = "default_security_mode")]
    pub security_mode: String,
}

pub fn default_security_mode() -> String {
    "protected".to_string()
}

pub fn default_voice_mode() -> String {
    "hybrid".to_string()
}

pub fn default_stt_engine() -> String {
    "windows-wvs".to_string()
}

pub fn default_stt_model() -> String {
    "tiny".to_string()
}

pub fn default_tts_engine() -> String {
    if cfg!(target_os = "windows") {
        "windows".to_string()
    } else {
        "web".to_string()
    }
}

fn default_tts_voice() -> String {
    crate::piper_support::DEFAULT_PIPER_VOICE.to_string()
}

fn default_true_duplex() -> bool {
    true
}

fn default_tts_speed() -> f32 {
    1.0
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct PersonalizationSettings {
    #[serde(default = "default_base_style")]
    pub base_style: String,
    #[serde(default)]
    pub characteristics: CharacteristicSettings,
    #[serde(default)]
    pub custom_instructions: String,
    #[serde(default)]
    pub about_you: AboutYouSettings,
    #[serde(default = "default_true")]
    pub memory_enabled: bool,
    #[serde(default = "default_true")]
    pub chat_history_enabled: bool,
}

fn default_base_style() -> String {
    "professional".to_string()
}

fn default_true() -> bool {
    true
}

impl Default for PersonalizationSettings {
    fn default() -> Self {
        Self {
            base_style: "professional".to_string(),
            characteristics: CharacteristicSettings::default(),
            custom_instructions: String::new(),
            about_you: AboutYouSettings::default(),
            memory_enabled: true,
            chat_history_enabled: true,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct CharacteristicSettings {
    #[serde(default = "default_one")]
    pub warm: u8,
    #[serde(default = "default_one")]
    pub enthusiastic: u8,
    #[serde(default = "default_two")]
    pub headers: u8,
    #[serde(default = "default_one")]
    pub emoji: u8,
    #[serde(default = "default_one")]
    pub empathy: u8,
}

fn default_one() -> u8 {
    1
}
fn default_two() -> u8 {
    2
}

impl Default for CharacteristicSettings {
    fn default() -> Self {
        Self {
            warm: 1,
            enthusiastic: 1,
            headers: 2,
            emoji: 1,
            empathy: 1,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct AboutYouSettings {
    #[serde(default)]
    pub nickname: String,
    #[serde(default)]
    pub occupation: String,
    #[serde(default)]
    pub interests: String,
}

lazy_static::lazy_static! {
    static ref GLOBAL_CONFIG_CACHE: parking_lot::RwLock<Option<Config>> = parking_lot::RwLock::new(None);
}

/// Get config file path in the per-user app data directory (OS-resolved).
fn get_config_path() -> PathBuf {
    crate::app_paths::config_file_path()
}

pub fn get_cached_config() -> Config {
    if let Some(cfg) = GLOBAL_CONFIG_CACHE.read().as_ref() {
        return cfg.clone();
    }
    load_config().unwrap_or_default()
}

pub fn invalidate_config_cache() {
    let mut guard = GLOBAL_CONFIG_CACHE.write();
    *guard = None;
}

pub fn load_config() -> Result<Config> {
    if let Some(cfg) = GLOBAL_CONFIG_CACHE.read().as_ref() {
        return Ok(cfg.clone());
    }

    let loaded = load_config_from_disk()?;
    *GLOBAL_CONFIG_CACHE.write() = Some(loaded.clone());
    Ok(loaded)
}

fn load_config_from_disk() -> Result<Config> {
    let config_path = get_config_path();

    // First try AppData location
    if config_path.exists() {
        let content = fs::read_to_string(&config_path)?;
        let config: Config = toml::from_str(&content)?;
        return Ok(config);
    }

    // Fallback: migrate legacy DesktopAssistant folder if present
    let legacy_path = crate::app_paths::legacy_app_data_dir().join("config.toml");
    if legacy_path.exists() {
        let content = fs::read_to_string(&legacy_path)?;
        let config: Config = toml::from_str(&content)?;
        let _ = fs::copy(&legacy_path, &config_path);
        return Ok(config);
    }

    // Fallback: try old location (current directory) and migrate
    let old_path = "config.toml";
    if std::path::Path::new(old_path).exists() {
        let content = fs::read_to_string(old_path)?;
        let config: Config = toml::from_str(&content)?;

        // Migrate to new location
        if let Err(e) = save_config(&config) {
            println!("[CONFIG] Migration failed: {}", e);
        } else {
            // Delete old file after successful migration
            let _ = fs::remove_file(old_path);
            println!("[CONFIG] Migrated config to AppData");
        }

        return Ok(config);
    }

    // Return default (empty) config if file doesn't exist
    Ok(Config::default())
}

pub fn save_config(config: &Config) -> Result<()> {
    let config_path = get_config_path();
    let content = toml::to_string(config)?;
    fs::write(config_path, content)?;
    *GLOBAL_CONFIG_CACHE.write() = Some(config.clone());
    Ok(())
}

pub fn save_settings(settings: Settings) -> Result<()> {
    let mut config = load_config().unwrap_or_default();
    config.settings = settings;
    save_config(&config)
}
