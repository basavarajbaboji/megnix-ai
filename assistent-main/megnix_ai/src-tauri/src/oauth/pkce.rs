// src-tauri/src/oauth/pkce.rs
use base64::{engine::general_purpose::URL_SAFE_NO_PAD as BASE64, Engine as _};
use rand::{thread_rng, Rng};
use sha2::{Digest, Sha256};

#[derive(Debug, Clone)]
pub struct Pkce {
    pub verifier: String,
    pub challenge: String,
    pub method: &'static str,
}

impl Pkce {
    pub fn new() -> Self {
        let mut rng = thread_rng();
        let verifier_bytes: Vec<u8> = (0..32).map(|_| rng.gen::<u8>()).collect();
        let verifier = BASE64.encode(&verifier_bytes);

        let mut hasher = Sha256::new();
        hasher.update(verifier.as_bytes());
        let challenge = BASE64.encode(hasher.finalize());

        Self {
            verifier,
            challenge,
            method: "S256",
        }
    }

    pub fn verify(&self, input_verifier: &str) -> bool {
        let mut hasher = Sha256::new();
        hasher.update(input_verifier.as_bytes());
        let computed_challenge = BASE64.encode(hasher.finalize());
        computed_challenge == self.challenge
    }
}

impl Default for Pkce {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_pkce_generation_and_verification() {
        let pkce = Pkce::new();
        assert!(!pkce.verifier.is_empty());
        assert!(!pkce.challenge.is_empty());
        assert_eq!(pkce.method, "S256");
        assert!(pkce.verify(&pkce.verifier));
        assert!(!pkce.verify("invalid_verifier"));
    }
}
