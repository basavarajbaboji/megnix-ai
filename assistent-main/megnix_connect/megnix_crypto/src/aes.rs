//! AES-256-GCM authenticated encryption for EventEnvelope payloads.
//!
//! Provides encrypt/decrypt operations for the binary payload inside
//! [`EventEnvelope`]. Each encryption uses a unique 96-bit random nonce
//! prepended to the ciphertext for self-contained decryption.

use aes_gcm::{
    aead::{Aead, KeyInit},
    Aes256Gcm, Nonce,
};
use rand::RngCore;

use crate::error::CryptoError;

/// Nonce size for AES-256-GCM (96 bits = 12 bytes).
const NONCE_SIZE: usize = 12;

/// Symmetric cipher for encrypting/decrypting EventEnvelope payloads.
///
/// Wraps AES-256-GCM with automatic nonce generation and prepending.
///
/// # Wire Format
/// ```text
/// ┌──────────┬──────────────────────────────────┐
/// │ nonce    │ ciphertext + auth tag             │
/// │ (12 B)   │ (payload_len + 16 B)              │
/// └──────────┴──────────────────────────────────┘
/// ```
pub struct PayloadCipher {
    cipher: Aes256Gcm,
}

impl PayloadCipher {
    /// Create a new cipher from a 256-bit session key.
    pub fn new(key: &[u8; 32]) -> Self {
        let cipher = Aes256Gcm::new_from_slice(key)
            .expect("AES-256-GCM key length is always valid for 32 bytes");

        Self { cipher }
    }

    /// Encrypt plaintext payload, returning `nonce || ciphertext || tag`.
    ///
    /// A fresh 96-bit random nonce is generated for each call.
    /// The nonce is prepended to the output so the receiver can extract it.
    pub fn encrypt(&self, plaintext: &[u8]) -> Result<Vec<u8>, CryptoError> {
        let mut nonce_bytes = [0u8; NONCE_SIZE];
        rand::rngs::OsRng.fill_bytes(&mut nonce_bytes);
        let nonce = Nonce::from_slice(&nonce_bytes);

        let ciphertext = self
            .cipher
            .encrypt(nonce, plaintext)
            .map_err(|e| CryptoError::CipherError(format!("encryption failed: {}", e)))?;

        // Prepend nonce to ciphertext for self-contained decryption.
        let mut output = Vec::with_capacity(NONCE_SIZE + ciphertext.len());
        output.extend_from_slice(&nonce_bytes);
        output.extend_from_slice(&ciphertext);
        Ok(output)
    }

    /// Decrypt a `nonce || ciphertext || tag` blob back to plaintext.
    ///
    /// Extracts the nonce from the first 12 bytes of the input.
    pub fn decrypt(&self, nonce_and_ciphertext: &[u8]) -> Result<Vec<u8>, CryptoError> {
        if nonce_and_ciphertext.len() < NONCE_SIZE {
            return Err(CryptoError::CipherError(
                "ciphertext too short to contain nonce".to_string(),
            ));
        }

        let (nonce_bytes, ciphertext) = nonce_and_ciphertext.split_at(NONCE_SIZE);
        let nonce = Nonce::from_slice(nonce_bytes);

        self.cipher
            .decrypt(nonce, ciphertext)
            .map_err(|e| CryptoError::CipherError(format!("decryption failed: {}", e)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_key() -> [u8; 32] {
        let mut key = [0u8; 32];
        rand::rngs::OsRng.fill_bytes(&mut key);
        key
    }

    #[test]
    fn test_encrypt_decrypt_roundtrip() {
        let key = test_key();
        let cipher = PayloadCipher::new(&key);

        let plaintext = b"hello megnix connect";
        let encrypted = cipher.encrypt(plaintext).unwrap();
        let decrypted = cipher.decrypt(&encrypted).unwrap();

        assert_eq!(decrypted, plaintext);
    }

    #[test]
    fn test_encrypt_produces_different_ciphertexts() {
        let key = test_key();
        let cipher = PayloadCipher::new(&key);
        let plaintext = b"same message";

        let enc1 = cipher.encrypt(plaintext).unwrap();
        let enc2 = cipher.encrypt(plaintext).unwrap();

        // Different nonces should produce different ciphertexts.
        assert_ne!(enc1, enc2);

        // But both should decrypt to the same plaintext.
        assert_eq!(cipher.decrypt(&enc1).unwrap(), plaintext);
        assert_eq!(cipher.decrypt(&enc2).unwrap(), plaintext);
    }

    #[test]
    fn test_decrypt_wrong_key_fails() {
        let key1 = test_key();
        let key2 = test_key();

        let cipher1 = PayloadCipher::new(&key1);
        let cipher2 = PayloadCipher::new(&key2);

        let encrypted = cipher1.encrypt(b"secret data").unwrap();
        let result = cipher2.decrypt(&encrypted);

        assert!(result.is_err());
    }

    #[test]
    fn test_decrypt_tampered_ciphertext_fails() {
        let key = test_key();
        let cipher = PayloadCipher::new(&key);

        let mut encrypted = cipher.encrypt(b"integrity test").unwrap();

        // Tamper with the ciphertext (after the nonce).
        if encrypted.len() > NONCE_SIZE + 1 {
            encrypted[NONCE_SIZE + 1] ^= 0xFF;
        }

        let result = cipher.decrypt(&encrypted);
        assert!(result.is_err());
    }

    #[test]
    fn test_decrypt_too_short_fails() {
        let key = test_key();
        let cipher = PayloadCipher::new(&key);

        let result = cipher.decrypt(&[0u8; 5]); // shorter than nonce
        assert!(result.is_err());
    }

    #[test]
    fn test_encrypt_empty_payload() {
        let key = test_key();
        let cipher = PayloadCipher::new(&key);

        let encrypted = cipher.encrypt(b"").unwrap();
        let decrypted = cipher.decrypt(&encrypted).unwrap();
        assert!(decrypted.is_empty());
    }

    #[test]
    fn test_encrypt_large_payload() {
        let key = test_key();
        let cipher = PayloadCipher::new(&key);

        let large_payload = vec![42u8; 1_000_000]; // 1 MB
        let encrypted = cipher.encrypt(&large_payload).unwrap();
        let decrypted = cipher.decrypt(&encrypted).unwrap();
        assert_eq!(decrypted, large_payload);
    }
}
