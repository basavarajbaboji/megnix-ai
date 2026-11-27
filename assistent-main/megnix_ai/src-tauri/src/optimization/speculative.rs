// src-tauri/src/optimization/speculative.rs
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpeculationControl {
    pub enable_speculative_decoding: bool, // Fix 9: Global override kill-switch
    pub auto_bypass_active: bool,          // Managed by hardware governors on alerts
}

pub struct SpeculativeDecoder {
    pub control: SpeculationControl,
}

impl SpeculativeDecoder {
    pub fn new(control: SpeculationControl) -> Self {
        Self { control }
    }

    /// Evaluates if speculative decoding is allowed under active runtime loads.
    /// Fix 9: Automatically bypassed under degraded mode, thermal alerts, or low VRAM.
    pub fn is_speculation_active(
        &self,
        in_degraded_mode: bool,
        has_thermal_spike: bool,
        is_vram_low: bool,
    ) -> bool {
        if !self.control.enable_speculative_decoding {
            return false;
        }

        if in_degraded_mode || has_thermal_spike || is_vram_low {
            println!("[SPECULATIVE_DECODING] Speculative bypass triggered: speculation dynamically disabled to protect hardware.");
            return false;
        }

        true
    }
}
