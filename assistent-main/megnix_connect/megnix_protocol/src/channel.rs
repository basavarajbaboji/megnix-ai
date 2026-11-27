//! Transport channel definitions.
//!
//! Communications are split into four dedicated logical channels
//! to prevent data congestion and ensure priority isolation.

use serde::{Deserialize, Serialize};

/// Logical transport channel for multiplexed communication.
///
/// Each channel has distinct latency and bandwidth characteristics:
/// - **Control**: Low bandwidth, high reliability (heartbeats, handshakes, signaling).
/// - **Data**: Medium bandwidth, ordered delivery (chat, sync events, file transfers).
/// - **Media**: High bandwidth, loss-tolerant (screen streams, audio, camera feeds).
/// - **Input**: Ultra-low latency, small payloads (mouse, keyboard, touch).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Channel {
    /// Heartbeats, permissions adjustments, connection handshakes, WebRTC signaling.
    Control,

    /// Chat exchanges, event log replication, file transfers.
    Data,

    /// High-bandwidth media feeds (Screen, Camera, Audio streams).
    Media,

    /// Ultra-low-latency mouse, keyboard, and touch events.
    Input,
}

impl Channel {
    /// Returns the priority weight for scheduling (lower = higher priority).
    pub fn priority(&self) -> u8 {
        match self {
            Channel::Control => 0, // Control signals are critical (revokes, terminates)
            Channel::Input => 1,   // Input events (mouse, keyboard)
            Channel::Media => 2,   // Media streams
            Channel::Data => 3,    // Sync data/file transfer
        }
    }

    /// Returns all channel variants for iteration.
    pub fn all() -> &'static [Channel] {
        &[
            Channel::Control,
            Channel::Data,
            Channel::Media,
            Channel::Input,
        ]
    }
}

impl std::fmt::Display for Channel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Channel::Control => write!(f, "control"),
            Channel::Data => write!(f, "data"),
            Channel::Media => write!(f, "media"),
            Channel::Input => write!(f, "input"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_channel_priority_ordering() {
        assert!(Channel::Control.priority() < Channel::Input.priority());
        assert!(Channel::Input.priority() < Channel::Media.priority());
        assert!(Channel::Media.priority() < Channel::Data.priority());
    }

    #[test]
    fn test_channel_serialization() {
        let json = serde_json::to_string(&Channel::Control).unwrap();
        assert_eq!(json, "\"control\"");

        let restored: Channel = serde_json::from_str(&json).unwrap();
        assert_eq!(restored, Channel::Control);
    }
}
