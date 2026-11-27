use base64::engine::general_purpose;
use base64::Engine;
use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct LicensePayload {
    pub license_id: String,
    pub device_id: String,
    pub issued_at: u64,
    pub expires_at: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_activation_id: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct SignedToken {
    pub payload: LicensePayload,
    pub signature_b64: String,
}

// Reconstruct the public key from MEGNIX_CONFIG at runtime
fn get_verifying_key() -> Result<VerifyingKey, &'static str> {
    let hex_key = crate::MEGNIX_CONFIG.license_public_key();
    let mut key_bytes = [0u8; 32];
    if hex_key.len() != 64 {
        return Err("Public key must be 64 characters hex string");
    }
    for i in 0..32 {
        let byte_str = &hex_key[i * 2..i * 2 + 2];
        key_bytes[i] = u8::from_str_radix(byte_str, 16).map_err(|_| "Invalid hex in public key")?;
    }

    VerifyingKey::from_bytes(&key_bytes).map_err(|_| "Invalid public key bytes")
}

#[derive(Debug, PartialEq)]
pub enum TokenState {
    Valid,
    Expired,
    InvalidSignature,
    HardwareMismatch,
}

/// Parses the JSON token, verifies the cryptographic signature, checks hardware ID and expiry.
pub fn verify_token(
    raw_token_json: &str,
    current_hwid: &str,
) -> Result<(TokenState, LicensePayload), String> {
    let signed_token: SignedToken = serde_json::from_str(raw_token_json)
        .map_err(|e| format!("Failed to parse token: {}", e))?;

    // To verify the signature, we hash the canonical JSON of the payload.
    // In production, ensure the server signs this exact serialized string format.
    let payload_json = serde_json::to_string(&signed_token.payload)
        .map_err(|e| format!("Failed to serialize payload: {}", e))?;

    // 1. Verify Signature
    let sig_bytes = general_purpose::STANDARD
        .decode(&signed_token.signature_b64)
        .map_err(|_| "Invalid base64 signature")?;

    if sig_bytes.len() != 64 {
        return Ok((TokenState::InvalidSignature, signed_token.payload));
    }

    // Safety: we checked len == 64 above.
    let mut sig_arr = [0u8; 64];
    sig_arr.copy_from_slice(&sig_bytes);
    let signature = Signature::from_bytes(&sig_arr);

    let vk = get_verifying_key().map_err(|e| e.to_string())?;

    if vk.verify(payload_json.as_bytes(), &signature).is_err() {
        return Ok((TokenState::InvalidSignature, signed_token.payload));
    }

    // 2. Verify Hardware
    if signed_token.payload.device_id != current_hwid {
        return Ok((TokenState::HardwareMismatch, signed_token.payload));
    }

    // 3. Verify Expiry
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    if now > signed_token.payload.expires_at {
        return Ok((TokenState::Expired, signed_token.payload));
    }

    Ok((TokenState::Valid, signed_token.payload))
}
