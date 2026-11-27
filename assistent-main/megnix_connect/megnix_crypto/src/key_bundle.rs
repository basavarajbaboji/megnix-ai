//! KeyBundle management for tracking identity, signing, and session keys.
//!
//! Each node maintains a [`KeyBundle`] that maps logical key roles
//! (identity, signing, encryption) to their current key IDs and rotation
//! timestamps.

use serde::{Deserialize, Serialize};

/// Tracks the current key identifiers for a node's cryptographic keys.
///
/// Key rotation updates the signing/encryption key IDs and timestamp,
/// while the identity key remains fixed for the node's lifetime.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KeyBundle {
    /// Root node identity key ID (Ed25519 — never rotated).
    pub identity_key_id: String,

    /// Current session authentication signing key ID.
    pub signing_key_id: String,

    /// Current session payload encryption key ID.
    pub encryption_key_id: String,

    /// Unix timestamp of the last key rotation.
    pub rotated_at: u64,
}

impl KeyBundle {
    /// Create a new KeyBundle with all key IDs set to the same initial value.
    ///
    /// On first creation, all key IDs point to the identity key. After the
    /// first session handshake, signing and encryption key IDs are updated
    /// to session-specific derived keys.
    pub fn new(identity_key_id: String) -> Self {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;

        Self {
            signing_key_id: identity_key_id.clone(),
            encryption_key_id: identity_key_id.clone(),
            identity_key_id,
            rotated_at: now,
        }
    }

    /// Record a key rotation by updating session key IDs and timestamp.
    pub fn rotate(
        &mut self,
        new_signing_key_id: String,
        new_encryption_key_id: String,
    ) {
        self.signing_key_id = new_signing_key_id;
        self.encryption_key_id = new_encryption_key_id;
        self.rotated_at = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;
    }

    /// Check if session keys have been rotated from the initial identity key.
    pub fn is_rotated(&self) -> bool {
        self.signing_key_id != self.identity_key_id
            || self.encryption_key_id != self.identity_key_id
    }

    /// Returns the age of the current session keys in seconds.
    pub fn key_age_secs(&self) -> u64 {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;

        (now.saturating_sub(self.rotated_at)) / 1000
    }
}

/// Session resume token for reconnection without full re-handshake.
///
/// Contains signatures from both the identity key and the current session
/// key so the relay can verify continuity without inspecting payloads.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResumeRequest {
    /// Dynamic key rotation token (opaque string issued by the peer).
    pub session_resume_token: String,

    /// Ed25519 signature of the token using the node's identity key.
    pub device_signature: Vec<u8>,

    /// Signature using the active session signing key.
    pub session_signature: Vec<u8>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_key_bundle_creation() {
        let bundle = KeyBundle::new("id-key-001".to_string());
        assert_eq!(bundle.identity_key_id, "id-key-001");
        assert_eq!(bundle.signing_key_id, "id-key-001");
        assert_eq!(bundle.encryption_key_id, "id-key-001");
        assert!(!bundle.is_rotated());
    }

    #[test]
    fn test_key_bundle_rotation() {
        let mut bundle = KeyBundle::new("id-key-001".to_string());
        assert!(!bundle.is_rotated());

        bundle.rotate(
            "sign-key-002".to_string(),
            "enc-key-002".to_string(),
        );

        assert!(bundle.is_rotated());
        assert_eq!(bundle.signing_key_id, "sign-key-002");
        assert_eq!(bundle.encryption_key_id, "enc-key-002");
        assert_eq!(bundle.identity_key_id, "id-key-001"); // unchanged
    }

    #[test]
    fn test_key_age_is_non_negative() {
        let bundle = KeyBundle::new("id-key-001".to_string());
        // Just created, age should be 0 or very small.
        assert!(bundle.key_age_secs() < 2);
    }
}
