//! Opacity-preserving message forwarder.
//!
//! The relay reads only the envelope HEADER (workspace_id, node_id, target_node_id)
//! to determine routing. It NEVER inspects or decrypts the payload.
//!
//! Routing rules:
//! - **Unicast**: If `target_node_id` is set, deliver only to that node.
//! - **Broadcast**: If `target_node_id` is `None`, deliver to all workspace members
//!   except the sender.

use tracing::{debug, warn};

use crate::error::RelayError;
use crate::state::RelayState;

/// Forward an EventEnvelope (as raw bytes) to the appropriate recipients.
///
/// The forwarder parses only the envelope header to extract routing info.
/// The payload bytes are forwarded verbatim — the relay is opaque.
pub async fn forward_envelope(
    state: &RelayState,
    sender_node_id: &str,
    envelope_bytes: &[u8],
) -> Result<usize, RelayError> {
    // Parse only the routing fields from the envelope.
    let routing = parse_routing_header(envelope_bytes)?;

    if let Some(ref target_id) = routing.target_node_id {
        // ── Unicast ──
        forward_to_node(state, sender_node_id, target_id, envelope_bytes).await?;
        Ok(1)
    } else {
        // ── Broadcast to workspace ──
        let members = state.workspace_members(&routing.workspace_id);
        let mut delivered = 0;

        for member_id in &members {
            // Don't echo back to sender.
            if member_id == sender_node_id {
                continue;
            }

            match forward_to_node(state, sender_node_id, member_id, envelope_bytes).await {
                Ok(_) => delivered += 1,
                Err(e) => {
                    warn!(
                        sender = sender_node_id,
                        target = member_id.as_str(),
                        "Failed to forward to workspace member: {}",
                        e
                    );
                }
            }
        }

        debug!(
            sender = sender_node_id,
            workspace = routing.workspace_id.as_str(),
            delivered,
            "Broadcast envelope to workspace"
        );

        Ok(delivered)
    }
}

/// Forward raw envelope bytes to a specific node.
async fn forward_to_node(
    state: &RelayState,
    sender_node_id: &str,
    target_node_id: &str,
    envelope_bytes: &[u8],
) -> Result<(), RelayError> {
    println!(
        "[RELAY SERVER] Forwarding message (len={}) from sender {} to target {}",
        envelope_bytes.len(), sender_node_id, target_node_id
    );

    let conn = state
        .connections
        .get(target_node_id)
        .ok_or_else(|| {
            println!("[RELAY SERVER] ERROR: Target node {} is not connected!", target_node_id);
            RelayError::TargetNotConnected(target_node_id.to_string())
        })?;

    conn.sender
        .send(envelope_bytes.to_vec())
        .map_err(|e| RelayError::WebSocketSend(format!("channel closed: {}", e)))?;

    debug!(
        sender = sender_node_id,
        target = target_node_id,
        bytes = envelope_bytes.len(),
        "Forwarded envelope"
    );

    Ok(())
}

/// Minimal routing header extracted from an envelope.
///
/// We parse only what's needed for routing — nothing else.
struct RoutingHeader {
    workspace_id: String,
    #[allow(dead_code)]
    node_id: String,
    target_node_id: Option<String>,
}

/// Parse only the routing fields from raw envelope bytes.
///
/// Uses a lightweight JSON value parse to avoid full deserialization
/// of the EventEnvelope (which would require decoding the payload).
fn parse_routing_header(envelope_bytes: &[u8]) -> Result<RoutingHeader, RelayError> {
    let value: serde_json::Value = serde_json::from_slice(envelope_bytes)
        .map_err(|e| RelayError::InvalidMessage(format!("invalid JSON: {}", e)))?;

    let workspace_id = value
        .get("workspace_id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| RelayError::InvalidMessage("missing workspace_id".to_string()))?
        .to_string();

    let node_id = value
        .get("node_id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| RelayError::InvalidMessage("missing node_id".to_string()))?
        .to_string();

    let target_node_id = value
        .get("target_node_id")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());

    Ok(RoutingHeader {
        workspace_id,
        node_id,
        target_node_id,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_routing_header_unicast() {
        let json = serde_json::json!({
            "event_id": "evt-001",
            "workspace_id": "ws-001",
            "node_id": "node-01",
            "target_node_id": "node-02",
            "timestamp": 12345,
            "channel": "control",
            "event_type": "heartbeat",
            "protocol_version": 1,
            "payload": ""
        });

        let bytes = serde_json::to_vec(&json).unwrap();
        let header = parse_routing_header(&bytes).unwrap();

        assert_eq!(header.workspace_id, "ws-001");
        assert_eq!(header.node_id, "node-01");
        assert_eq!(header.target_node_id, Some("node-02".to_string()));
    }

    #[test]
    fn test_parse_routing_header_broadcast() {
        let json = serde_json::json!({
            "event_id": "evt-001",
            "workspace_id": "ws-001",
            "node_id": "node-01",
            "target_node_id": null,
            "timestamp": 12345,
            "channel": "data",
            "event_type": "chat_event",
            "protocol_version": 1,
            "payload": ""
        });

        let bytes = serde_json::to_vec(&json).unwrap();
        let header = parse_routing_header(&bytes).unwrap();

        assert_eq!(header.workspace_id, "ws-001");
        assert!(header.target_node_id.is_none());
    }

    #[test]
    fn test_parse_routing_header_invalid() {
        let result = parse_routing_header(b"not json");
        assert!(result.is_err());
    }

    #[test]
    fn test_parse_routing_header_missing_fields() {
        let json = serde_json::json!({"event_id": "evt-001"});
        let bytes = serde_json::to_vec(&json).unwrap();
        let result = parse_routing_header(&bytes);
        assert!(result.is_err());
    }
}
