//! Relay error types.

use thiserror::Error;

/// Errors that can occur in the relay server.
#[derive(Debug, Error)]
pub enum RelayError {
    /// A node tried to register with a workspace it wasn't assigned to.
    #[error("Node {node_id} is not registered in workspace {workspace_id}")]
    NodeNotInWorkspace {
        node_id: String,
        workspace_id: String,
    },

    /// The target node for a unicast message is not connected.
    #[error("Target node {0} is not connected")]
    TargetNotConnected(String),

    /// WebSocket send failure.
    #[error("WebSocket send error: {0}")]
    WebSocketSend(String),

    /// WebSocket receive failure.
    #[error("WebSocket receive error: {0}")]
    WebSocketReceive(String),

    /// Heartbeat timeout — node is presumed dead.
    #[error("Heartbeat timeout for node {0}")]
    HeartbeatTimeout(String),

    /// Invalid message format received on the wire.
    #[error("Invalid message: {0}")]
    InvalidMessage(String),

    /// Internal relay error.
    #[error("Internal relay error: {0}")]
    Internal(String),
}
