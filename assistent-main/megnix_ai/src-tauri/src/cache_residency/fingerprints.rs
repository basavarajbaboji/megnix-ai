// src-tauri/src/cache_residency/fingerprints.rs
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Fingerprint {
    pub hash: String,
    pub schema_version: u32, // Fix 17: Schema-versioned prompt tracking to cleanly invalidate caches
}

impl Fingerprint {
    pub fn new(content: &str, schema_version: u32) -> Self {
        let mut h = 0_u64;
        for byte in content.bytes() {
            h = h.wrapping_add(byte as u64).wrapping_mul(31);
        }
        let hash = format!("{:x}", h);
        Self {
            hash,
            schema_version,
        }
    }

    pub fn matches(&self, other: &Fingerprint) -> bool {
        self.hash == other.hash && self.schema_version == other.schema_version
    }
}
