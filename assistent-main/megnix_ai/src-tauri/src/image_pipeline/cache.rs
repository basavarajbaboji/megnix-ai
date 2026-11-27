use once_cell::sync::Lazy;
use parking_lot::RwLock;
use std::collections::HashMap;
use std::time::{Duration, Instant};

struct CacheEntry {
    images: Vec<String>,
    timestamp: Instant,
}

// Global In-Memory Cache (24H TTL logical)
static IMAGE_CACHE: Lazy<RwLock<HashMap<String, CacheEntry>>> =
    Lazy::new(|| RwLock::new(HashMap::new()));

pub fn get(query: &str) -> Option<Vec<String>> {
    let cache = IMAGE_CACHE.read();
    if let Some(entry) = cache.get(query) {
        // Enforce 24 hour TTL (86400 seconds)
        if entry.timestamp.elapsed() < Duration::from_secs(86400) {
            return Some(entry.images.clone());
        }
    }
    None
}

pub fn store(query: &str, images: Vec<String>) {
    let mut cache = IMAGE_CACHE.write();
    cache.insert(
        query.to_string(),
        CacheEntry {
            images,
            timestamp: Instant::now(),
        },
    );
}
