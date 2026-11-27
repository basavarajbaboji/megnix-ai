use base64::engine::general_purpose;
use base64::Engine;
use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs;
use std::path::Path;

#[derive(Serialize, Deserialize, Debug)]
pub struct Manifest {
    pub files: HashMap<String, String>, // filepath -> sha256 hash
}

#[derive(Serialize, Deserialize, Debug)]
pub struct SignedManifest {
    pub manifest: Manifest,
    pub signature_b64: String,
}

// In production, use a different key pair for the manifest vs the user tokens
fn get_manifest_verifying_key() -> Result<VerifyingKey, &'static str> {
    let part1: [u8; 16] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];
    let part2: [u8; 16] = [
        16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31,
    ];
    let mut full_key = [0u8; 32];
    full_key[..16].copy_from_slice(&part1);
    full_key[16..].copy_from_slice(&part2);
    VerifyingKey::from_bytes(&full_key).map_err(|_| "Invalid public key")
}

pub fn verify_frontend_integrity(manifest_path: &Path, base_dir: &Path) -> Result<bool, String> {
    // 1. Read Manifest
    let raw_manifest = match fs::read_to_string(manifest_path) {
        Ok(c) => c,
        Err(_) => {
            #[cfg(not(debug_assertions))]
            return Err("Missing integrity manifest".into());

            #[cfg(debug_assertions)]
            return Ok(true); // Allow dev mode to run without manifest
        }
    };

    let signed_manifest: SignedManifest =
        serde_json::from_str(&raw_manifest).map_err(|_| "Invalid manifest format")?;

    let manifest_json = serde_json::to_string(&signed_manifest.manifest).unwrap();

    // 2. Verify Manifest Signature
    let sig_bytes = general_purpose::STANDARD
        .decode(&signed_manifest.signature_b64)
        .map_err(|_| "Invalid base64 signature")?;

    if sig_bytes.len() != 64 {
        return Err("Invalid signature length".into());
    }

    let mut sig_arr = [0u8; 64];
    sig_arr.copy_from_slice(&sig_bytes);
    let signature = Signature::from_bytes(&sig_arr);

    let vk = get_manifest_verifying_key()?;
    if vk.verify(manifest_json.as_bytes(), &signature).is_err() {
        return Err("Manifest signature forged!".into());
    }

    // 3. Verify File Hashes
    for (rel_path, expected_hash) in signed_manifest.manifest.files {
        let full_path = base_dir.join(rel_path);
        let file_bytes =
            fs::read(&full_path).map_err(|_| format!("Missing file: {:?}", full_path))?;

        let mut hasher = Sha256::new();
        hasher.update(&file_bytes);
        let actual_hash = format!("{:x}", hasher.finalize());

        if actual_hash != expected_hash {
            return Err(format!("Tampered file detected: {:?}", full_path));
        }
    }

    Ok(true)
}
