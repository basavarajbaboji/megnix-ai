//! Protocol versioning and compatibility negotiation.
//!
//! Nodes exchange [`ProtocolInfo`] during handshake to determine the
//! highest mutually-supported protocol version for the session.

use serde::{Deserialize, Serialize};

/// Current protocol version shipped with this build.
pub const CURRENT_PROTOCOL_VERSION: u32 = 1;

/// Minimum protocol version this build can interoperate with.
pub const MIN_SUPPORTED_VERSION: u32 = 1;

/// Maximum protocol version this build understands.
pub const MAX_SUPPORTED_VERSION: u32 = 1;

/// Protocol compatibility range exchanged during handshake.
///
/// Both nodes send their [`ProtocolInfo`] and the session uses the
/// highest version both support. If ranges don't overlap, the
/// connection is rejected with [`ProtocolError::IncompatibleVersion`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProtocolInfo {
    /// Minimum protocol version this node can speak.
    pub min_supported_version: u32,

    /// Maximum protocol version this node understands.
    pub max_supported_version: u32,

    /// The version this node was compiled with.
    pub current_version: u32,
}

impl ProtocolInfo {
    /// Create a ProtocolInfo using compile-time constants.
    pub fn current() -> Self {
        Self {
            min_supported_version: MIN_SUPPORTED_VERSION,
            max_supported_version: MAX_SUPPORTED_VERSION,
            current_version: CURRENT_PROTOCOL_VERSION,
        }
    }

    /// Negotiate the highest mutually-compatible protocol version.
    ///
    /// Returns `None` if the version ranges do not overlap.
    pub fn negotiate(&self, remote: &ProtocolInfo) -> Option<u32> {
        let lower = self.min_supported_version.max(remote.min_supported_version);
        let upper = self.max_supported_version.min(remote.max_supported_version);

        if lower <= upper {
            Some(upper)
        } else {
            None
        }
    }

    /// Check if a specific version falls within this node's supported range.
    pub fn supports(&self, version: u32) -> bool {
        version >= self.min_supported_version && version <= self.max_supported_version
    }
}

impl Default for ProtocolInfo {
    fn default() -> Self {
        Self::current()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_current_protocol_info() {
        let info = ProtocolInfo::current();
        assert_eq!(info.current_version, CURRENT_PROTOCOL_VERSION);
        assert!(info.supports(CURRENT_PROTOCOL_VERSION));
    }

    #[test]
    fn test_negotiate_compatible() {
        let local = ProtocolInfo {
            min_supported_version: 1,
            max_supported_version: 3,
            current_version: 3,
        };
        let remote = ProtocolInfo {
            min_supported_version: 2,
            max_supported_version: 5,
            current_version: 5,
        };
        // Overlap is 2..=3, highest is 3
        assert_eq!(local.negotiate(&remote), Some(3));
    }

    #[test]
    fn test_negotiate_incompatible() {
        let local = ProtocolInfo {
            min_supported_version: 1,
            max_supported_version: 2,
            current_version: 2,
        };
        let remote = ProtocolInfo {
            min_supported_version: 3,
            max_supported_version: 5,
            current_version: 5,
        };
        assert_eq!(local.negotiate(&remote), None);
    }

    #[test]
    fn test_negotiate_exact_overlap() {
        let local = ProtocolInfo {
            min_supported_version: 3,
            max_supported_version: 3,
            current_version: 3,
        };
        let remote = ProtocolInfo {
            min_supported_version: 1,
            max_supported_version: 3,
            current_version: 3,
        };
        assert_eq!(local.negotiate(&remote), Some(3));
    }
}
