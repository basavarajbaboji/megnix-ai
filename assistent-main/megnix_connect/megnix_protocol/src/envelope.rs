//! EventEnvelope — the universal wire format for all megnix node communication.
//!
//! Every message, sync event, audit record, or control signal is wrapped in an
//! [`EventEnvelope`] before transmission. This guarantees:
//! - Consistent routing via `workspace_id` + `node_id`
//! - End-to-end traceability through `correlation_id`
//! - Deterministic serialization for hash-chain audit ledgers

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::channel::Channel;
use crate::events::EventType;

/// The canonical wire envelope for all inter-node communication.
///
/// # Design Rationale
///
/// The payload is stored as raw bytes (`Vec<u8>`) rather than a typed enum so that:
/// 1. The relay can forward envelopes without deserializing payloads (opacity).
/// 2. Encryption can wrap the payload without changing the envelope shape.
/// 3. Future event types can be added without changing the envelope schema.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EventEnvelope {
    /// Unique identifier for this event (UUID v7 for time-ordering).
    pub event_id: String,

    /// Optional correlation ID to link request-response chains and tool-use traces.
    pub correlation_id: Option<String>,

    /// The workspace this event belongs to.
    pub workspace_id: String,

    /// The originating node's identity (public key digest).
    pub node_id: String,

    /// The intended recipient node ID. `None` means broadcast to all workspace nodes.
    pub target_node_id: Option<String>,

    /// Unix timestamp in milliseconds when this event was created.
    pub timestamp: u64,

    /// The transport channel this envelope should be routed through.
    pub channel: Channel,

    /// Discriminant indicating the type of payload carried.
    pub event_type: EventType,

    /// Protocol version used to encode this envelope.
    pub protocol_version: u32,

    /// Raw binary payload (may be encrypted with AES-256-GCM).
    /// Serialized as a base64 string in JSON to keep payloads compact.
    #[serde(with = "payload_base64")]
    pub payload: Vec<u8>,
}

impl EventEnvelope {
    /// Create a new EventEnvelope with a fresh UUID v7 event ID.
    pub fn new(
        workspace_id: String,
        node_id: String,
        channel: Channel,
        event_type: EventType,
        payload: Vec<u8>,
    ) -> Self {
        Self {
            event_id: Uuid::now_v7().to_string(),
            correlation_id: None,
            workspace_id,
            node_id,
            target_node_id: None,
            timestamp: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as u64,
            channel,
            event_type,
            protocol_version: crate::version::CURRENT_PROTOCOL_VERSION,
            payload,
        }
    }

    /// Attach a correlation ID for request-response tracing.
    pub fn with_correlation(mut self, correlation_id: String) -> Self {
        self.correlation_id = Some(correlation_id);
        self
    }

    /// Set a specific target node (unicast instead of broadcast).
    pub fn with_target(mut self, target_node_id: String) -> Self {
        self.target_node_id = Some(target_node_id);
        self
    }

    /// Serialize this envelope to JSON bytes for wire transmission.
    pub fn to_bytes(&self) -> Result<Vec<u8>, serde_json::Error> {
        serde_json::to_vec(self)
    }

    /// Deserialize an envelope from JSON bytes received on the wire.
    pub fn from_bytes(data: &[u8]) -> Result<Self, serde_json::Error> {
        serde_json::from_slice(data)
    }
}

/// Serde helper for encoding `Vec<u8>` as base64 strings in JSON.
pub(crate) mod payload_base64 {
    use base64::{engine::general_purpose::STANDARD, Engine};
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S>(bytes: &[u8], serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(&STANDARD.encode(bytes))
    }

    pub fn deserialize<'de, D>(deserializer: D) -> Result<Vec<u8>, D::Error>
    where
        D: Deserializer<'de>,
    {
        let s = String::deserialize(deserializer)?;
        STANDARD.decode(&s).map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::channel::Channel;
    use crate::events::EventType;

    #[test]
    fn test_envelope_roundtrip() {
        let envelope = EventEnvelope::new(
            "ws-001".to_string(),
            "node-desktop-01".to_string(),
            Channel::Control,
            EventType::ChatEvent,
            b"hello world".to_vec(),
        );

        let bytes = envelope.to_bytes().expect("serialization failed");
        let restored = EventEnvelope::from_bytes(&bytes).expect("deserialization failed");

        assert_eq!(envelope.event_id, restored.event_id);
        assert_eq!(envelope.workspace_id, restored.workspace_id);
        assert_eq!(envelope.node_id, restored.node_id);
        assert_eq!(envelope.payload, restored.payload);
        assert_eq!(envelope.protocol_version, restored.protocol_version);
    }

    #[test]
    fn test_envelope_binary_payload_roundtrip() {
        // Ensure binary payloads (e.g., encrypted blobs) survive base64 encoding.
        let binary_payload: Vec<u8> = (0..=255).collect();
        let envelope = EventEnvelope::new(
            "ws-001".to_string(),
            "node-01".to_string(),
            Channel::Data,
            EventType::SyncEvent,
            binary_payload.clone(),
        );

        let bytes = envelope.to_bytes().unwrap();
        let restored = EventEnvelope::from_bytes(&bytes).unwrap();
        assert_eq!(restored.payload, binary_payload);
    }

    #[test]
    fn test_envelope_with_correlation() {
        let envelope = EventEnvelope::new(
            "ws-001".to_string(),
            "node-01".to_string(),
            Channel::Data,
            EventType::SyncEvent,
            vec![1, 2, 3],
        )
        .with_correlation("corr-123".to_string());

        assert_eq!(envelope.correlation_id, Some("corr-123".to_string()));
    }

    #[test]
    fn test_envelope_with_target() {
        let envelope = EventEnvelope::new(
            "ws-001".to_string(),
            "node-01".to_string(),
            Channel::Control,
            EventType::PermissionEvent,
            vec![],
        )
        .with_target("node-02".to_string());

        assert_eq!(envelope.target_node_id, Some("node-02".to_string()));
    }

    #[test]
    fn test_envelope_empty_payload() {
        let envelope = EventEnvelope::new(
            "ws-001".to_string(),
            "node-01".to_string(),
            Channel::Control,
            EventType::Heartbeat,
            vec![],
        );

        let bytes = envelope.to_bytes().unwrap();
        let restored = EventEnvelope::from_bytes(&bytes).unwrap();
        assert!(restored.payload.is_empty());
    }
}
