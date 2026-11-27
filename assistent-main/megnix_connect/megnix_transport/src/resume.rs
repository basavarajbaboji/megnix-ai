use anyhow::{anyhow, Result};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use rand::{rngs::OsRng, RngCore};
use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct SessionResumeToken {
    pub token: String,
    pub issued_at: u64,
    pub expires_at: u64,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct ResumeRequest {
    pub session_resume_token: SessionResumeToken,
    pub device_signature: Vec<u8>,
}

pub fn generate_resume_token(lifetime_seconds: u64) -> SessionResumeToken {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let mut bytes = [0u8; 32];
    OsRng.fill_bytes(&mut bytes);
    SessionResumeToken {
        token: URL_SAFE_NO_PAD.encode(bytes),
        issued_at: now,
        expires_at: now.saturating_add(lifetime_seconds),
    }
}

pub fn validate_resume_request(req: &ResumeRequest, public_key_bytes: &[u8]) -> Result<()> {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let token = &req.session_resume_token;

    if token.issued_at > now || token.expires_at < now || token.expires_at < token.issued_at {
        return Err(anyhow!("Resume token expired or has invalid timestamps"));
    }
    if token.token.len() < 32 {
        return Err(anyhow!("Resume token is too short"));
    }

    let signature_bytes: [u8; 64] = req
        .device_signature
        .as_slice()
        .try_into()
        .map_err(|_| anyhow!("Signature must be 64 bytes"))?;
    let signature = Signature::from_bytes(&signature_bytes);
    let public_key: [u8; 32] = public_key_bytes
        .try_into()
        .map_err(|_| anyhow!("Public key must be 32 bytes"))?;
    let verifying_key = VerifyingKey::from_bytes(&public_key)
        .map_err(|error| anyhow!("Invalid public key: {}", error))?;

    verifying_key
        .verify(token.token.as_bytes(), &signature)
        .map_err(|error| anyhow!("Invalid resume signature: {}", error))
}
