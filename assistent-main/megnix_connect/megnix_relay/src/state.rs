//! Shared relay state — the in-memory registry of connected nodes and workspace mappings.

use std::sync::Arc;

use dashmap::DashMap;
use tokio::sync::mpsc;

use crate::presence::NodePresence;

/// Message type sent to a connected node's WebSocket write loop.
pub type OutboundMessage = Vec<u8>;

/// Handle for sending messages to a connected node.
#[derive(Debug, Clone)]
pub struct NodeConnection {
    /// The connected node's ID (public key digest).
    pub node_id: String,

    /// The workspace this node belongs to.
    pub workspace_id: String,

    /// Channel sender for pushing outbound messages to this node's WS writer.
    pub sender: mpsc::UnboundedSender<OutboundMessage>,
}

/// Global relay state shared across all WebSocket handlers.
///
/// Uses `DashMap` for lock-free concurrent access from many connections.
#[derive(Debug, Clone)]
pub struct RelayState {
    /// Active connections: node_id → NodeConnection.
    pub connections: Arc<DashMap<String, NodeConnection>>,

    /// Workspace membership: workspace_id → Vec<node_id>.
    pub workspace_nodes: Arc<DashMap<String, Vec<String>>>,

    /// Node presence records: node_id → NodePresence.
    pub presence: Arc<DashMap<String, NodePresence>>,
}

impl RelayState {
    /// Create a new empty relay state.
    pub fn new() -> Self {
        Self {
            connections: Arc::new(DashMap::new()),
            workspace_nodes: Arc::new(DashMap::new()),
            presence: Arc::new(DashMap::new()),
        }
    }

    /// Register a node connection and add it to the workspace node list.
    pub fn register_node(&self, conn: NodeConnection) {
        let node_id = conn.node_id.clone();
        let workspace_id = conn.workspace_id.clone();

        // Add to connections map.
        self.connections.insert(node_id.clone(), conn);

        // Add to workspace node list.
        self.workspace_nodes
            .entry(workspace_id)
            .or_insert_with(Vec::new)
            .push(node_id);
    }

    /// Remove a node connection and clean up workspace membership.
    pub fn unregister_node(&self, node_id: &str) {
        if let Some((_, conn)) = self.connections.remove(node_id) {
            // Remove from workspace node list.
            if let Some(mut nodes) = self.workspace_nodes.get_mut(&conn.workspace_id) {
                nodes.retain(|id| id != node_id);
            }
        }

        // Remove presence record.
        self.presence.remove(node_id);
    }

    /// Get all connected node IDs in a workspace.
    pub fn workspace_members(&self, workspace_id: &str) -> Vec<String> {
        self.workspace_nodes
            .get(workspace_id)
            .map(|v| v.clone())
            .unwrap_or_default()
    }

    /// Check if a specific node is currently connected.
    pub fn is_connected(&self, node_id: &str) -> bool {
        self.connections.contains_key(node_id)
    }

    /// Get the total number of active connections.
    pub fn connection_count(&self) -> usize {
        self.connections.len()
    }
}

impl Default for RelayState {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_connection(node_id: &str, workspace_id: &str) -> NodeConnection {
        let (sender, _rx) = mpsc::unbounded_channel();
        NodeConnection {
            node_id: node_id.to_string(),
            workspace_id: workspace_id.to_string(),
            sender,
        }
    }

    #[test]
    fn test_register_and_lookup() {
        let state = RelayState::new();
        state.register_node(make_connection("node-01", "ws-001"));

        assert!(state.is_connected("node-01"));
        assert!(!state.is_connected("node-99"));
        assert_eq!(state.connection_count(), 1);
    }

    #[test]
    fn test_workspace_members() {
        let state = RelayState::new();
        state.register_node(make_connection("node-01", "ws-001"));
        state.register_node(make_connection("node-02", "ws-001"));
        state.register_node(make_connection("node-03", "ws-002"));

        let ws1_members = state.workspace_members("ws-001");
        assert_eq!(ws1_members.len(), 2);
        assert!(ws1_members.contains(&"node-01".to_string()));
        assert!(ws1_members.contains(&"node-02".to_string()));

        let ws2_members = state.workspace_members("ws-002");
        assert_eq!(ws2_members.len(), 1);
    }

    #[test]
    fn test_unregister_node() {
        let state = RelayState::new();
        state.register_node(make_connection("node-01", "ws-001"));
        state.register_node(make_connection("node-02", "ws-001"));

        assert_eq!(state.connection_count(), 2);

        state.unregister_node("node-01");

        assert!(!state.is_connected("node-01"));
        assert!(state.is_connected("node-02"));
        assert_eq!(state.connection_count(), 1);

        let members = state.workspace_members("ws-001");
        assert_eq!(members.len(), 1);
        assert!(members.contains(&"node-02".to_string()));
    }
}
