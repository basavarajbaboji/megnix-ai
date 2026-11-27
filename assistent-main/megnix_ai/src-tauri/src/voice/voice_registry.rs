// Polymorphic Voice Registry and TTSEngine Trait Interface

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VoiceCapabilities {
    pub supports_pitch: bool,
    pub supports_rate: bool,
    pub supports_style: bool,
    pub supports_role: bool,
    pub supports_streaming: bool,
    pub supports_ssml: bool,
}

impl Default for VoiceCapabilities {
    fn default() -> Self {
        Self {
            supports_pitch: true,
            supports_rate: true,
            supports_style: false,
            supports_role: false,
            supports_streaming: true,
            supports_ssml: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EngineHealthStatus {
    Healthy,
    Busy,
    Restarting,
    Dead,
}

#[async_trait]
pub trait TTSEngine: Send + Sync {
    fn name(&self) -> &str;
    fn capabilities(&self) -> VoiceCapabilities;
    fn health(&self) -> EngineHealthStatus;
    async fn list_voices(&self) -> anyhow::Result<Vec<String>>;
    async fn speak(&self, text: &str, session_id: u64, speed: f32) -> anyhow::Result<Vec<u8>>;
    async fn stop(&self, session_id: u64) -> anyhow::Result<()>;
}
