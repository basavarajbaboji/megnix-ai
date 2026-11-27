// src-tauri/src/prewarming/prediction.rs
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillPrediction {
    pub predicted_skill: String,
    pub confidence: f32,
}

pub struct PrewarmPredictor;

impl PrewarmPredictor {
    /// Predicts prompt/skill requirements based on active intent sequences.
    pub fn predict_next_skill(query_intent: &str) -> Option<SkillPrediction> {
        let lower = query_intent.to_lowercase();
        if lower.contains("code") || lower.contains("html") {
            Some(SkillPrediction {
                predicted_skill: "coding".to_string(),
                confidence: 0.95,
            })
        } else if lower.contains("browser") || lower.contains("search") {
            Some(SkillPrediction {
                predicted_skill: "web_search".to_string(),
                confidence: 0.85,
            })
        } else {
            None
        }
    }
}
