//! Crypto error types.

use thiserror::Error;

/// Errors that can occur during cryptographic operations.
#[derive(Debug, Error)]
pub enum CryptoError {
    /// Ed25519 signature verification failed.
    #[error("Signature verification failed: {0}")]
    SignatureVerification(String),

    /// ECDH key exchange produced an invalid shared secret.
    #[error("Key exchange failed: {0}")]
    KeyExchange(String),

    /// AES-256-GCM encryption or decryption failed.
    #[error("Cipher error: {0}")]
    CipherError(String),

    /// Key derivation (HKDF) failed.
    #[error("Key derivation failed: {0}")]
    KeyDerivation(String),

    /// Invalid key material (wrong length, corrupt bytes, etc.).
    #[error("Invalid key material: {0}")]
    InvalidKeyMaterial(String),

    /// Nonce reuse detected or nonce generation failed.
    #[error("Nonce error: {0}")]
    NonceError(String),

    /// Key rotation error.
    #[error("Key rotation error: {0}")]
    KeyRotation(String),

    /// Serialization/deserialization error for key bundles.
    #[error("Serialization error: {0}")]
    Serialization(String),
}
