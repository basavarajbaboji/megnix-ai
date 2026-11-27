//! Event type discriminants for payload routing.
//!
//! Each [`EventType`] tells the receiving node which deserializer to use
//! for the binary payload inside an [`EventEnvelope`].

use serde::{Deserialize, Serialize};

/// Discriminant indicating the kind of payload carried in an EventEnvelope.
///
/// The relay uses this for routing decisions (e.g., prioritizing Control events)
/// without ever inspecting the encrypted payload bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventType {
    // ── Control Events ──────────────────────────────────────────────
    /// Heartbeat ping/pong for presence tracking.
    Heartbeat,

    /// Session handshake initiation or response.
    Handshake,

    /// Node capability negotiation exchange.
    CapabilityNegotiation,

    /// Permission change request or grant.
    PermissionEvent,

    // ── Data Events ─────────────────────────────────────────────────
    /// Chat message exchange between nodes.
    ChatEvent,

    /// Database/state synchronization event.
    SyncEvent,

    /// Tool execution event (AI agent tool-use chains).
    ToolEvent,

    /// File transfer lifecycle event (begin, chunk, complete, resume).
    FileTransferEvent,

    // ── Media Events ────────────────────────────────────────────────
    /// Screen/camera/audio streaming event.
    StreamEvent,

    /// WebRTC signaling (SDP offer/answer, ICE candidates).
    WebRtcSignaling,

    /// Clipboard synchronization (text, images, files, or rich content).
    ClipboardSync,

    // ── Input Events ────────────────────────────────────────────────
    /// Keyboard input event.
    KeyboardInput,

    /// Mouse movement or click event.
    MouseInput,

    /// Touch gesture event (mobile).
    TouchInput,

    // ── Audit Events ────────────────────────────────────────────────
    /// Hash-chained audit log entry.
    AuditEvent,
}

impl EventType {
    /// Returns the default channel this event type should be routed through.
    ///
    /// This provides a sensible default; senders can override the channel
    /// in the envelope if needed (e.g., sending audit events over Control).
    pub fn default_channel(&self) -> crate::channel::Channel {
        use crate::channel::Channel;
        match self {
            // Control channel events
            EventType::Heartbeat
            | EventType::Handshake
            | EventType::CapabilityNegotiation
            | EventType::PermissionEvent => Channel::Control,

            // Data channel events
            EventType::ChatEvent
            | EventType::SyncEvent
            | EventType::ToolEvent
            | EventType::FileTransferEvent
            | EventType::ClipboardSync
            | EventType::AuditEvent => Channel::Data,

            // Media channel events
            EventType::StreamEvent | EventType::WebRtcSignaling => Channel::Media,

            // Input channel events
            EventType::KeyboardInput | EventType::MouseInput | EventType::TouchInput => {
                Channel::Input
            }
        }
    }
}

impl std::fmt::Display for EventType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}", self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::channel::Channel;

    #[test]
    fn test_event_type_default_channels() {
        assert_eq!(EventType::Heartbeat.default_channel(), Channel::Control);
        assert_eq!(EventType::ChatEvent.default_channel(), Channel::Data);
        assert_eq!(EventType::StreamEvent.default_channel(), Channel::Media);
        assert_eq!(EventType::KeyboardInput.default_channel(), Channel::Input);
        assert_eq!(EventType::ClipboardSync.default_channel(), Channel::Data);
    }

    #[test]
    fn test_event_type_serialization() {
        let json = serde_json::to_string(&EventType::FileTransferEvent).unwrap();
        assert_eq!(json, "\"file_transfer_event\"");

        let restored: EventType = serde_json::from_str(&json).unwrap();
        assert_eq!(restored, EventType::FileTransferEvent);
    }
}

/// Media source selector targeting screen, window, monitor, region, camera, or audio.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "type", content = "data", rename_all = "snake_case")]
pub enum MediaSource {
    Desktop,
    Window(String),
    Monitor(u32),
    Region {
        x: u32,
        y: u32,
        width: u32,
        height: u32,
    },
    Camera,
    Audio,
}

/// Category of streaming media.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StreamType {
    Screen,
    Audio,
    Camera,
}

/// WebRTC connection negotiation signaling messages.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum WebRtcSignal {
    Offer {
        sdp: String,
    },
    Answer {
        sdp: String,
    },
    IceCandidate {
        candidate: String,
        sdp_mid: Option<String>,
        sdp_mline_index: Option<u16>,
    },
}

/// File transfer session events.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum FileTransferEvent {
    FileTransferBegin {
        transfer_id: String,
        file_name: String,
        file_size: u64,
        mime_type: String,
    },
    FileTransferChunk {
        transfer_id: String,
        chunk_index: u64,
        #[serde(with = "crate::envelope::payload_base64")]
        data: Vec<u8>,
    },
    ResumeTransferRequest {
        transfer_id: String,
        last_received_chunk: u64,
    },
    TransferCheckpoint {
        transfer_id: String,
        checkpoint_index: u64,
    },
    FileTransferComplete {
        transfer_id: String,
        checksum: String,
    },
}

#[cfg(test)]
mod additional_tests {
    use super::*;

    #[test]
    fn test_media_source_serialization() {
        let source = MediaSource::Monitor(2);
        let serialized = serde_json::to_string(&source).unwrap();
        let deserialized: MediaSource = serde_json::from_str(&serialized).unwrap();
        assert_eq!(source, deserialized);
    }

    #[test]
    fn test_webrtc_signal_serialization() {
        let signal = WebRtcSignal::Offer {
            sdp: "v=0...".to_string(),
        };
        let serialized = serde_json::to_string(&signal).unwrap();
        let deserialized: WebRtcSignal = serde_json::from_str(&serialized).unwrap();
        assert_eq!(signal, deserialized);
    }
}
