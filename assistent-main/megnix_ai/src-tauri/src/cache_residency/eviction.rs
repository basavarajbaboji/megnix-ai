// src-tauri/src/cache_residency/eviction.rs
use super::residency::CacheResidency;

pub struct EvictionManager {
    pub max_cache_tokens: usize,
}

impl EvictionManager {
    pub fn new(max_cache_tokens: usize) -> Self {
        Self { max_cache_tokens }
    }

    /// Evaluates which fingerprints to evict to fit inside the cache token budget.
    /// Fix 6: Multi-factor eviction based on recency, frequency, and prompt compilation token cost.
    pub fn evaluate_evictions(&self, items: &mut [CacheResidency]) -> Vec<String> {
        let mut total_tokens: usize = items.iter().map(|item| item.token_size).sum();
        let mut evicted_fingerprints = Vec::new();

        if total_tokens <= self.max_cache_tokens {
            return evicted_fingerprints;
        }

        // Sort items by priority score (ascending, so items with the lowest score are evicted first)
        // Score = (frequency * token_cost) / (time_since_last_access_in_hours + 1)
        // This ensures hot prompts with high compilation overhead and high usage stay in cache.
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();

        items.sort_by(|a, b| {
            let age_a = (now.saturating_sub(a.recency) / 3600).max(1);
            let age_b = (now.saturating_sub(b.recency) / 3600).max(1);

            let score_a = (a.frequency * a.token_cost) as f32 / age_a as f32;
            let score_b = (b.frequency * b.token_cost) as f32 / age_b as f32;

            score_a
                .partial_cmp(&score_b)
                .unwrap_or(std::cmp::Ordering::Equal)
        });

        for item in items.iter() {
            if total_tokens > self.max_cache_tokens {
                evicted_fingerprints.push(item.fingerprint.clone());
                total_tokens = total_tokens.saturating_sub(item.token_size);
                println!(
                    "[CACHE_EVICTION] Evicting fingerprint {} (size: {}, frequency: {})",
                    item.fingerprint, item.token_size, item.frequency
                );
            } else {
                break;
            }
        }

        evicted_fingerprints
    }
}
