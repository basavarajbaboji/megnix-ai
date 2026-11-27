// src-tauri/src/cache_residency/reuse.rs
pub struct CacheReuseEstimator;

impl CacheReuseEstimator {
    pub fn estimate_reuse_ratio(hits: u32, misses: u32) -> f32 {
        let total = hits + misses;
        if total == 0 {
            0.0
        } else {
            hits as f32 / total as f32
        }
    }
}
