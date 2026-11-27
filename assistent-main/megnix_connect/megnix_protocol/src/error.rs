//! Protocol error types.

use thiserror::Error;

/// Errors that can occur during protocol operations.
#[derive(Debug, Error)]
pub enum ProtocolError {
    /// Envelope serialization/deserialization failure.
    #[error("Serialization error: {0}")]
    Serialization(#[from] serde_json::Error),

    /// Protocol version is outside the supported compatibility range.
    #[error("Incompatible protocol version {version} (supported: {min}..={max})")]
    IncompatibleVersion {
        version: u32,
        min: u32,
        max: u32,
    },

    /// The envelope targets a workspace this node is not a member of.
    #[error("Unknown workspace: {0}")]
    UnknownWorkspace(String),

    /// The envelope was received on an unexpected channel.
    #[error("Channel mismatch: expected {expected:?}, got {actual:?}")]
    ChannelMismatch {
        expected: crate::channel::Channel,
        actual: crate::channel::Channel,
    },

    /// Payload decryption or integrity check failed.
    #[error("Payload integrity error: {0}")]
    PayloadIntegrity(String),

    /// A required field was missing from the envelope.
    #[error("Missing required field: {0}")]
    MissingField(String),

    /// Generic catch-all for unexpected protocol conditions.
    #[error("Protocol error: {0}")]
    Other(String),
}
