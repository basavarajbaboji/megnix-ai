//! Device capability negotiation and service advertisement.
//!
//! Nodes exchange capabilities during handshake to determine which
//! features can be used in the session. Resource advertisements
//! enable service discovery (e.g., "this node can host LLM models").

use serde::{Deserialize, Serialize};

/// Device capabilities exchanged during the handshake phase.
///
/// Both nodes send their capabilities; the session activates only
/// the intersection of what both support (and what the license allows).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct DeviceCapabilities {
    /// Protocol capabilities version for future extensions.
    pub capability_version: u32,

    /// Whether this node supports chat message exchange.
    pub chat: bool,

    /// Whether this node supports state synchronization.
    pub sync: bool,

    /// Whether this node supports push notifications.
    pub notifications: bool,

    /// Whether this node supports remote desktop control.
    pub remote_desktop: bool,

    /// Whether this node supports screen streaming.
    pub screen_stream: bool,

    /// Whether this node supports audio streaming.
    pub audio_stream: bool,

    /// Whether this node supports file transfer.
    pub file_transfer: bool,

    /// Whether this node supports clipboard synchronization.
    pub clipboard_sync: bool,

    /// Whether this node can send remote input/control events.
    pub remote_control: bool,
}

impl DeviceCapabilities {
    /// Full capabilities (desktop node with all features enabled).
    pub fn full() -> Self {
        Self {
            capability_version: 1,
            chat: true,
            sync: true,
            notifications: true,
            remote_desktop: true,
            screen_stream: true,
            audio_stream: true,
            file_transfer: true,
            clipboard_sync: true,
            remote_control: true,
        }
    }

    /// Mobile capabilities (typically cannot host remote desktop).
    pub fn mobile() -> Self {
        Self {
            capability_version: 1,
            chat: true,
            sync: true,
            notifications: true,
            remote_desktop: false,
            screen_stream: false,
            audio_stream: true,
            file_transfer: true,
            clipboard_sync: true,
            remote_control: true,
        }
    }

    /// Compute the intersection of two capability sets.
    ///
    /// The session can only use features both nodes support.
    pub fn negotiate(&self, remote: &DeviceCapabilities) -> DeviceCapabilities {
        DeviceCapabilities {
            capability_version: self.capability_version.min(remote.capability_version),
            chat: self.chat && remote.chat,
            sync: self.sync && remote.sync,
            notifications: self.notifications && remote.notifications,
            remote_desktop: self.remote_desktop && remote.remote_desktop,
            screen_stream: self.screen_stream && remote.screen_stream,
            audio_stream: self.audio_stream && remote.audio_stream,
            file_transfer: self.file_transfer && remote.file_transfer,
            clipboard_sync: self.clipboard_sync && remote.clipboard_sync,
            remote_control: self.remote_control && remote.remote_control,
        }
    }
}

impl Default for DeviceCapabilities {
    fn default() -> Self {
        Self {
            capability_version: 1,
            chat: false,
            sync: false,
            notifications: false,
            remote_desktop: false,
            screen_stream: false,
            audio_stream: false,
            file_transfer: false,
            clipboard_sync: false,
            remote_control: false,
        }
    }
}

/// Resource advertisement broadcast by nodes for service discovery.
///
/// Allows workspace nodes to discover specialized resources
/// (e.g., a GPU server that can host ML models).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResourceAdvertisement {
    /// Whether this node has GPU compute available.
    pub gpu_available: bool,

    /// Available GPU memory in megabytes.
    pub gpu_memory_mb: u64,

    /// Number of CPU cores available.
    pub cpu_cores: u32,

    /// System RAM size in megabytes.
    pub ram_mb: u64,

    /// Whether this node can host AI/ML models.
    pub model_hosting: bool,

    /// Whether this node offers file storage services.
    pub file_storage: bool,

    /// Whether this node has an automation engine.
    pub automation_engine: bool,

    /// Whether this node can capture screen content.
    pub screen_capture: bool,
}

impl Default for ResourceAdvertisement {
    fn default() -> Self {
        Self {
            gpu_available: false,
            gpu_memory_mb: 0,
            cpu_cores: 1,
            ram_mb: 1024,
            model_hosting: false,
            file_storage: false,
            automation_engine: false,
            screen_capture: false,
        }
    }
}

/// Service types that can be advertised and discovered in the workspace mesh.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ServiceType {
    Chat,
    Sync,
    Media,
    FileTransfer,
    ModelHosting,
    AgentExecution,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_capability_negotiation() {
        let desktop = DeviceCapabilities::full();
        let mobile = DeviceCapabilities::mobile();
        let negotiated = desktop.negotiate(&mobile);

        assert!(negotiated.chat);
        assert!(negotiated.sync);
        assert!(!negotiated.remote_desktop); // mobile can't host
        assert!(!negotiated.screen_stream); // mobile can't capture
        assert!(negotiated.file_transfer);
    }

    #[test]
    fn test_capability_self_negotiation() {
        let full = DeviceCapabilities::full();
        let negotiated = full.negotiate(&full);
        assert!(negotiated.remote_desktop);
        assert!(negotiated.screen_stream);
    }
}
