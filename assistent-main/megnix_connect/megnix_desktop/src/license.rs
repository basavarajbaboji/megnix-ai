use anyhow::{anyhow, Result};
use base64::{prelude::BASE64_STANDARD, Engine};
use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use megnix_protocol::identity::LicenseTier;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::PathBuf;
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

const DEV_VERIFYING_KEY_BYTES: [u8; 32] = [
    138, 136, 227, 221, 116, 9, 241, 149, 253, 82, 219, 45, 60, 186, 93, 114,
    202, 103, 9, 191, 29, 148, 18, 27, 243, 116, 136, 1, 180, 15, 111, 92,
];

fn get_verifying_key() -> Result<VerifyingKey> {
    let runtime_key = std::env::var("MEGNIX_LICENSE_PUBLIC_KEY")
        .ok()
        .filter(|s| !s.trim().is_empty());
    let hex_key = runtime_key.as_deref().or(option_env!("MEGNIX_LICENSE_PUBLIC_KEY"));

    if let Some(hex) = hex_key {
        let hex = hex.trim();
        if hex.len() != 64 {
            return Err(anyhow!("MEGNIX_LICENSE_PUBLIC_KEY must be a 64-character hex string"));
        }
        let mut key_bytes = [0u8; 32];
        for i in 0..32 {
            key_bytes[i] = u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16)
                .map_err(|_| anyhow!("Invalid hex in MEGNIX_LICENSE_PUBLIC_KEY"))?;
        }
        return VerifyingKey::from_bytes(&key_bytes)
            .map_err(|e| anyhow!("Invalid public key: {}", e));
    }

    VerifyingKey::from_bytes(&DEV_VERIFYING_KEY_BYTES)
        .map_err(|e| anyhow!("Invalid dev public key: {}", e))
}

pub fn get_license_token_path() -> PathBuf {
    if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
        PathBuf::from(local_app_data).join("MegnixAI").join("license.jwt")
    } else {
        std::env::temp_dir().join("MegnixAI").join("license.jwt")
    }
}

#[cfg(target_os = "windows")]
pub fn get_hardware_fingerprint() -> String {
    use winreg::enums::HKEY_LOCAL_MACHINE;
    use winreg::RegKey;

    let mut parts = Vec::new();
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);

    if let Ok(crypto_key) = hklm.open_subkey("SOFTWARE\\Microsoft\\Cryptography") {
        if let Ok(guid) = crypto_key.get_value::<String, _>("MachineGuid") {
            let s = guid.trim();
            if !s.is_empty() {
                parts.push(s.to_string());
            }
        }
    }

    if let Ok(cpu_key) = hklm.open_subkey("HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0") {
        if let Ok(cpu_name) = cpu_key.get_value::<String, _>("ProcessorNameString") {
            let s = cpu_name.trim();
            if !s.is_empty() {
                parts.push(s.to_string());
            }
        }
        if let Ok(cpu_id) = cpu_key.get_value::<String, _>("Identifier") {
            let s = cpu_id.trim();
            if !s.is_empty() {
                parts.push(s.to_string());
            }
        }
    }

    if let Ok(bios_key) = hklm.open_subkey("HARDWARE\\DESCRIPTION\\System\\BIOS") {
        if let Ok(baseboard) = bios_key.get_value::<String, _>("BaseBoardProduct") {
            let s = baseboard.trim();
            if !s.is_empty() && s != "To Be Filled By O.E.M." {
                parts.push(s.to_string());
            }
        }
    }

    if parts.is_empty() {
        parts.push("FALLBACK_UNKNOWN_DEVICE".to_string());
    }

    let raw_hwid = parts.join("-");
    let mut hasher = Sha256::new();
    hasher.update(raw_hwid.as_bytes());
    let result = hasher.finalize();
    format!("{:x}", result)
}

#[cfg(not(target_os = "windows"))]
pub fn get_hardware_fingerprint() -> String {
    "FALLBACK_UNKNOWN_DEVICE_NON_WINDOWS".to_string()
}

/// Verifies license token and returns payload and license tier slot configuration.
pub fn verify_license_token(raw_token: &str) -> Result<(LicensePayload, LicenseTier, bool)> {
    let signed_token: SignedToken = serde_json::from_str(raw_token)?;
    let payload_json = serde_json::to_string(&signed_token.payload)?;

    let sig_bytes = BASE64_STANDARD.decode(&signed_token.signature_b64)
        .map_err(|e| anyhow!("Invalid base64 signature: {}", e))?;
    
    if sig_bytes.len() != 64 {
        return Err(anyhow!("Invalid signature length"));
    }

    let mut sig_arr = [0u8; 64];
    sig_arr.copy_from_slice(&sig_bytes);
    let signature = Signature::from_bytes(&sig_arr);

    let vk = get_verifying_key()?;

    vk.verify(payload_json.as_bytes(), &signature)
        .map_err(|e| anyhow!("Signature verification failed: {}", e))?;

    // Verify hardware binding
    let hwid = get_hardware_fingerprint();
    if signed_token.payload.device_id != hwid {
        return Err(anyhow!("Hardware fingerprint mismatch"));
    }

    // Verify expiry
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
    if now > signed_token.payload.expires_at {
        return Err(anyhow!("License token has expired"));
    }

    // Determine tier and slot configuration
    let lic_id = signed_token.payload.license_id.to_uppercase();
    let is_multi_slot = lic_id.contains("-ENT-") || lic_id.contains("-ENTERPRISE-");
    
    let tier = if is_multi_slot {
        LicenseTier::Enterprise
    } else if lic_id.contains("-PRO-") || lic_id.contains("-LIFETIME-") {
        LicenseTier::Pro
    } else {
        LicenseTier::Free
    };

    Ok((signed_token.payload, tier, is_multi_slot))
}

/// Reads the local license token file and returns its payload and tier if valid.
pub fn load_active_license() -> Result<(LicensePayload, LicenseTier, bool)> {
    let path = get_license_token_path();
    if !path.exists() {
        return Err(anyhow!("No license file found"));
    }
    let raw_token = fs::read_to_string(path)?;
    verify_license_token(&raw_token)
}
