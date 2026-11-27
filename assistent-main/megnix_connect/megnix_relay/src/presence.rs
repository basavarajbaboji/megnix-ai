//! Node presence tracking.
//!
//! The relay maintains a [`NodePresence`] record for each connected node,
//! tracking its online/offline status, last heartbeat, and capabilities.

use megnix_protocol::identity::NodeType;
use serde::{Deserialize, Serialize};

/// Online/offline status of a node.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PresenceStatus {
    /// Node is actively connected and heartbeating.
    Online,
    /// Node has missed heartbeats but hasn't been evicted yet.
    Stale,
    /// Node has disconnected or been evicted.
    Offline,
}

/// Presence record for a connected node.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NodePresence {
    /// The node's ID (public key digest).
    pub node_id: String,

    /// The workspace this node is registered in.
    pub workspace_id: String,

    /// Current presence status.
    pub status: PresenceStatus,

    /// Type of node (Desktop, Mobile, etc.).
    pub node_type: NodeType,

    /// Unix timestamp (ms) of the last received heartbeat.
    pub last_heartbeat: u64,

    /// Unix timestamp (ms) when the node first connected in this session.
    pub connected_at: u64,

    /// Remote endpoint address (IP:port) for display/diagnostics only.
    /// This is a ROUTE, not an identity.
    pub remote_addr: Option<String>,
}

impl NodePresence {
    /// Create a new presence record for a freshly connected node.
    pub fn new(
        node_id: String,
        workspace_id: String,
        node_type: NodeType,
        remote_addr: Option<String>,
    ) -> Self {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;

        Self {
            node_id,
            workspace_id,
            status: PresenceStatus::Online,
            node_type,
            last_heartbeat: now,
            connected_at: now,
            remote_addr,
        }
    }

    /// Update the last heartbeat timestamp.
    pub fn heartbeat(&mut self) {
        self.last_heartbeat = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;
        self.status = PresenceStatus::Online;
    }

    /// Check how many seconds since the last heartbeat.
    pub fn seconds_since_heartbeat(&self) -> u64 {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;

        (now.saturating_sub(self.last_heartbeat)) / 1000
    }

    /// Mark this node as stale (missed heartbeats).
    pub fn mark_stale(&mut self) {
        self.status = PresenceStatus::Stale;
    }

    /// Mark this node as offline (disconnected or evicted).
    pub fn mark_offline(&mut self) {
        self.status = PresenceStatus::Offline;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_presence_creation() {
        let presence = NodePresence::new(
            "node-01".to_string(),
            "ws-001".to_string(),
            NodeType::Desktop,
            Some("192.168.1.100:9889".to_string()),
        );

        assert_eq!(presence.status, PresenceStatus::Online);
        assert_eq!(presence.node_type, NodeType::Desktop);
        assert!(presence.seconds_since_heartbeat() < 2);
    }

    #[test]
    fn test_presence_state_transitions() {
        let mut presence = NodePresence::new(
            "node-01".to_string(),
            "ws-001".to_string(),
            NodeType::Mobile,
            None,
        );

        assert_eq!(presence.status, PresenceStatus::Online);

        presence.mark_stale();
        assert_eq!(presence.status, PresenceStatus::Stale);

        presence.heartbeat();
        assert_eq!(presence.status, PresenceStatus::Online);

        presence.mark_offline();
        assert_eq!(presence.status, PresenceStatus::Offline);
    }
}
