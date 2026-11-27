// src-tauri/src/cache_residency/residency.rs
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CacheResidency {
    pub fingerprint: String,
    pub token_size: usize,
    pub recency: u64,    // Fix 6: Last-accessed timestamp
    pub frequency: u32,  // Fix 6: Call frequency count
    pub token_cost: u32, // Fix 6: Compilation overhead cost in tokens
}

impl CacheResidency {
    pub fn new(fingerprint: String, token_size: usize, token_cost: u32) -> Self {
        let timestamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();

        Self {
            fingerprint,
            token_size,
            recency: timestamp,
            frequency: 1,
            token_cost,
        }
    }

    pub fn record_use(&mut self) {
        self.frequency += 1;
        self.recency = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
    }
}
