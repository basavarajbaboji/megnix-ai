// src-tauri/src/prewarming/mod.rs
pub mod cache;
pub mod heuristics;
pub mod loading;
pub mod prediction;

pub use cache::PrewarmCache;
pub use heuristics::{PrewarmBudget, PrewarmHeuristics};
pub use loading::PrewarmLoader;
pub use prediction::{PrewarmPredictor, SkillPrediction};
