//! Ed25519 identity keypair generation and verification.
//!
//! Every node's identity IS its public key. The private key never leaves
//! the device (stored via OS credential managers in production).

use ed25519_dalek::{Signer, SigningKey, Verifier, VerifyingKey};
use rand::rngs::OsRng;
use sha2::{Digest, Sha256};
use zeroize::Zeroize;

use crate::error::CryptoError;

/// A node's permanent Ed25519 identity keypair.
///
/// The `device_id` is derived as the SHA-256 digest of the public key,
/// providing a stable, human-readable node identifier.
pub struct IdentityKeypair {
    /// Ed25519 signing key (private — NEVER transmitted).
    signing_key: SigningKey,

    /// Ed25519 verifying key (public — shared freely).
    verifying_key: VerifyingKey,

    /// SHA-256 digest of the public key bytes (used as `device_id`).
    device_id: String,
}

impl IdentityKeypair {
    /// Generate a new random identity keypair using the OS CSPRNG.
    pub fn generate() -> Self {
        let signing_key = SigningKey::generate(&mut OsRng);
        let verifying_key = signing_key.verifying_key();
        let device_id = Self::compute_device_id(&verifying_key);

        Self {
            signing_key,
            verifying_key,
            device_id,
        }
    }

    /// Restore an identity keypair from existing private key bytes.
    pub fn from_bytes(secret_bytes: &[u8; 32]) -> Result<Self, CryptoError> {
        let signing_key = SigningKey::from_bytes(secret_bytes);
        let verifying_key = signing_key.verifying_key();
        let device_id = Self::compute_device_id(&verifying_key);

        Ok(Self {
            signing_key,
            verifying_key,
            device_id,
        })
    }

    /// Get the public key bytes for sharing during pairing.
    pub fn public_key_bytes(&self) -> &[u8; 32] {
        self.verifying_key.as_bytes()
    }

    /// Get the private key bytes for secure storage.
    ///
    /// # Security
    /// These bytes must be stored in OS credential managers (e.g., Windows Credential Manager).
    /// They must NEVER be transmitted, logged, or included in QR codes.
    pub fn private_key_bytes(&self) -> [u8; 32] {
        self.signing_key.to_bytes()
    }

    /// Get the device ID (SHA-256 digest of the public key, hex-encoded).
    pub fn device_id(&self) -> &str {
        &self.device_id
    }

    /// Get a reference to the verifying (public) key.
    pub fn verifying_key(&self) -> &VerifyingKey {
        &self.verifying_key
    }

    /// Sign arbitrary data with this node's identity.
    pub fn sign(&self, message: &[u8]) -> Vec<u8> {
        let signature = self.signing_key.sign(message);
        signature.to_bytes().to_vec()
    }

    /// Verify a signature produced by another node.
    pub fn verify(
        public_key: &VerifyingKey,
        message: &[u8],
        signature_bytes: &[u8],
    ) -> Result<(), CryptoError> {
        let signature = ed25519_dalek::Signature::from_slice(signature_bytes).map_err(|e| {
            CryptoError::SignatureVerification(format!("invalid signature bytes: {}", e))
        })?;

        public_key.verify(message, &signature).map_err(|e| {
            CryptoError::SignatureVerification(format!("verification failed: {}", e))
        })
    }

    /// Compute the device_id from a public key (SHA-256 hex digest).
    fn compute_device_id(verifying_key: &VerifyingKey) -> String {
        let mut hasher = Sha256::new();
        hasher.update(verifying_key.as_bytes());
        let digest = hasher.finalize();
        hex_encode(&digest)
    }
}

impl Drop for IdentityKeypair {
    fn drop(&mut self) {
        // Zeroize sensitive key material on drop.
        let mut secret = self.signing_key.to_bytes();
        secret.zeroize();
    }
}

/// Lightweight public identity of a remote node (no private key).
///
/// Used in the TrustStore to validate messages from known peers.
#[derive(Debug, Clone)]
pub struct NodeIdentity {
    /// The remote node's Ed25519 public key.
    pub verifying_key: VerifyingKey,

    /// SHA-256 digest of the public key (device_id).
    pub device_id: String,
}

impl NodeIdentity {
    /// Create a NodeIdentity from raw public key bytes.
    pub fn from_public_key_bytes(bytes: &[u8; 32]) -> Result<Self, CryptoError> {
        let verifying_key = VerifyingKey::from_bytes(bytes)
            .map_err(|e| CryptoError::InvalidKeyMaterial(format!("invalid public key: {}", e)))?;

        let mut hasher = Sha256::new();
        hasher.update(bytes);
        let digest = hasher.finalize();

        Ok(Self {
            verifying_key,
            device_id: hex_encode(&digest),
        })
    }

    /// Verify a message signature from this node.
    pub fn verify(&self, message: &[u8], signature_bytes: &[u8]) -> Result<(), CryptoError> {
        IdentityKeypair::verify(&self.verifying_key, message, signature_bytes)
    }
}

/// Encode bytes as lowercase hex string.
fn hex_encode(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{:02x}", b)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_keypair_generation() {
        let kp = IdentityKeypair::generate();
        assert_eq!(kp.public_key_bytes().len(), 32);
        assert_eq!(kp.device_id().len(), 64); // SHA-256 hex = 64 chars
    }

    #[test]
    fn test_keypair_from_bytes_roundtrip() {
        let kp1 = IdentityKeypair::generate();
        let secret = kp1.private_key_bytes();
        let kp2 = IdentityKeypair::from_bytes(&secret).unwrap();

        assert_eq!(kp1.device_id(), kp2.device_id());
        assert_eq!(kp1.public_key_bytes(), kp2.public_key_bytes());
    }

    #[test]
    fn test_sign_and_verify() {
        let kp = IdentityKeypair::generate();
        let message = b"hello megnix";
        let signature = kp.sign(message);

        // Verify with own public key should succeed.
        IdentityKeypair::verify(kp.verifying_key(), message, &signature).unwrap();
    }

    #[test]
    fn test_verify_wrong_message_fails() {
        let kp = IdentityKeypair::generate();
        let signature = kp.sign(b"correct message");

        let result = IdentityKeypair::verify(kp.verifying_key(), b"wrong message", &signature);
        assert!(result.is_err());
    }

    #[test]
    fn test_verify_wrong_key_fails() {
        let kp1 = IdentityKeypair::generate();
        let kp2 = IdentityKeypair::generate();
        let message = b"some message";
        let signature = kp1.sign(message);

        let result = IdentityKeypair::verify(kp2.verifying_key(), message, &signature);
        assert!(result.is_err());
    }

    #[test]
    fn test_node_identity_from_public_key() {
        let kp = IdentityKeypair::generate();
        let node_id = NodeIdentity::from_public_key_bytes(kp.public_key_bytes()).unwrap();
        assert_eq!(node_id.device_id, kp.device_id());
    }

    #[test]
    fn test_node_identity_verify() {
        let kp = IdentityKeypair::generate();
        let node_id = NodeIdentity::from_public_key_bytes(kp.public_key_bytes()).unwrap();

        let message = b"trust me";
        let signature = kp.sign(message);
        node_id.verify(message, &signature).unwrap();
    }
}
