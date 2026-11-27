use crate::model_registry::{Capability, ModelInfo};

pub struct CapabilityRouter;

impl CapabilityRouter {
    /// Ranks available models via a weighted heuristic matrix and returns the most optimal Model
    pub fn select_model(
        available_models: &[ModelInfo],
        required_cap_str: &str,
        required_tokens: u32,
    ) -> Option<ModelInfo> {
        let ranked = Self::rank_models(available_models, required_cap_str, required_tokens);
        ranked.first().cloned()
    }

    /// Returns the top 3 best-matching models to act as Fallback/Retry chains
    pub fn get_fallback_chain(
        available_models: &[ModelInfo],
        required_cap_str: &str,
        required_tokens: u32,
    ) -> Vec<ModelInfo> {
        Self::rank_models(available_models, required_cap_str, required_tokens)
            .into_iter()
            .take(3)
            .collect()
    }

    fn rank_models(
        available_models: &[ModelInfo],
        required_cap_str: &str,
        required_tokens: u32,
    ) -> Vec<ModelInfo> {
        let required_cap = match required_cap_str.to_lowercase().as_str() {
            "web_search" => Capability::WebSearch,
            "coding" => Capability::Coding,
            "fast" => Capability::Fast,
            "file_io" => Capability::FileIo,
            _ => Capability::Reasoning, // Default fallback capability
        };

        let mut ranked: Vec<(ModelInfo, i32)> = available_models
            .iter()
            .map(|model| {
                let mut score = 0;

                // 1. Capability Match Weighting (* 50 multiplier for dominant traits)
                if model.capabilities.contains(&required_cap) {
                    score += 50;
                }

                // 2. Speed / Latency Score Weighting (* 2 multiplier)
                score += (model.latency_score as i32) * 2;

                // 3. Cost Efficiency Weighting (* 1 multiplier)
                // (Inverting cost: Assuming 10 is max cost. Lower cost = Higher efficiency score)
                let efficiency = 10_i32.saturating_sub(model.cost_score as i32);
                score += efficiency;

                // 4. Context Window Safety Constraint & Weighting (* 1 priority)
                if required_tokens > 0 && model.context < required_tokens {
                    score -= 1000; // Immediate disqualification penalty if context is too small
                } else if model.context > 100000 {
                    score += 5; // Bonus for large contexts (prevents truncation risk)
                }

                // 5. Availability (Assume base availability if passed to router)
                score += 20;

                (model.clone(), score)
            })
            // Filter out mathematically disqualified models (e.g. OOM context drops)
            .filter(|(_, score)| *score > 0)
            .collect();

        // Sort strictly descending by aggregate heuristic score
        ranked.sort_by(|a, b| b.1.cmp(&a.1));

        ranked.into_iter().map(|(m, _)| m).collect()
    }
}
