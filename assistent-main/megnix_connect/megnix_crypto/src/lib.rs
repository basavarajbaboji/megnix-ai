//! # megnix Crypto
//!
//! Cryptographic primitives for the megnix Connect infrastructure:
//! - **Keypair Generation**: Ed25519 identity keys and X25519 key exchange keys.
//! - **ECDH Key Exchange**: Derives shared secrets for session encryption.
//! - **AES-256-GCM**: Encrypts and decrypts EventEnvelope payloads.
//! - **KeyBundle Management**: Tracks identity, signing, and session encryption keys.

pub mod keypair;
pub mod ecdh;
pub mod aes;
pub mod key_bundle;
pub mod error;

// Re-exports
pub use keypair::{IdentityKeypair, NodeIdentity};
pub use ecdh::SessionKeyExchange;
pub use aes::PayloadCipher;
pub use key_bundle::KeyBundle;
pub use error::CryptoError;
