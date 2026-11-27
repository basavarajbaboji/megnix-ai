// src-tauri/src/governors.rs
// Unified Hardware Resource Governors (GPU, RAM, Thermals, Concurrency Scaling)

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum GovernorEvent {
    ThermalSpike {
        current_temp: f32,
        limit: f32,
    },
    HighVramUsage {
        current_mb: usize,
        limit_mb: usize,
    },
    HighRamUsage {
        current_mb: usize,
        limit_mb: usize,
    },
    ResourceThrottleApplied {
        concurrency_limit: usize,
        disable_speculative: bool,
        retrieval_frequency_ms: u64,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResourceLimits {
    pub max_vram_mb: usize,
    pub max_ram_mb: usize,
    pub thermal_limit_c: f32,
}

impl Default for ResourceLimits {
    fn default() -> Self {
        Self {
            max_vram_mb: 8192,
            max_ram_mb: 16384,
            thermal_limit_c: 85.0,
        }
    }
}

pub struct ThermalGovernor {
    pub limit_c: f32,
}

impl ThermalGovernor {
    pub fn new(limit_c: f32) -> Self {
        Self { limit_c }
    }

    pub fn check_thermal_state(&self, current_temp: f32) -> Option<GovernorEvent> {
        if current_temp >= self.limit_c {
            println!("[GOVERNOR] Thermal spike detected ({}°C >= {}°C). Emitting dynamic throttle event.", current_temp, self.limit_c);
            Some(GovernorEvent::ResourceThrottleApplied {
                concurrency_limit: 1,
                disable_speculative: true,
                retrieval_frequency_ms: 1000,
            })
        } else {
            None
        }
    }
}

pub struct GpuGovernor {
    pub max_vram_mb: usize,
}

impl GpuGovernor {
    pub fn new(max_vram_mb: usize) -> Self {
        Self { max_vram_mb }
    }

    pub fn check_vram_state(&self, current_vram_mb: usize) -> Option<GovernorEvent> {
        if current_vram_mb >= self.max_vram_mb {
            println!("[GOVERNOR] High VRAM usage detected ({}MB >= {}MB). Emitting dynamic throttle event.", current_vram_mb, self.max_vram_mb);
            Some(GovernorEvent::ResourceThrottleApplied {
                concurrency_limit: 1,
                disable_speculative: true,
                retrieval_frequency_ms: 500,
            })
        } else {
            None
        }
    }
}

pub struct RamGovernor {
    pub max_ram_mb: usize,
}

impl RamGovernor {
    pub fn new(max_ram_mb: usize) -> Self {
        Self { max_ram_mb }
    }

    pub fn check_ram_state(&self, current_ram_mb: usize) -> Option<GovernorEvent> {
        if current_ram_mb >= self.max_ram_mb {
            println!("[GOVERNOR] High RAM usage detected ({}MB >= {}MB). Emitting dynamic throttle event.", current_ram_mb, self.max_ram_mb);
            Some(GovernorEvent::ResourceThrottleApplied {
                concurrency_limit: 1,
                disable_speculative: true,
                retrieval_frequency_ms: 800,
            })
        } else {
            None
        }
    }
}

pub struct ConcurrencyScaler;

impl ConcurrencyScaler {
    pub fn scale_concurrency(events: &[GovernorEvent], default_limit: usize) -> usize {
        let mut min_limit = default_limit;
        for event in events {
            if let GovernorEvent::ResourceThrottleApplied {
                concurrency_limit, ..
            } = event
            {
                if *concurrency_limit < min_limit {
                    min_limit = *concurrency_limit;
                }
            }
        }
        min_limit
    }
}
