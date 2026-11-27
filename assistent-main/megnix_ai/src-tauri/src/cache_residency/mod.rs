// src-tauri/src/cache_residency/mod.rs
pub mod eviction;
pub mod fingerprints;
pub mod residency;
pub mod reuse;

pub use eviction::EvictionManager;
pub use fingerprints::Fingerprint;
pub use residency::CacheResidency;
pub use reuse::CacheReuseEstimator;
