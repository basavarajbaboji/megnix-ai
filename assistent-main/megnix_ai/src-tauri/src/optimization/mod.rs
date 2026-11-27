// src-tauri/src/optimization/mod.rs
pub mod draft_model;
pub mod speculative;
pub mod token_merge;
pub mod verifier;

pub use draft_model::DraftModelPredictor;
pub use speculative::{SpeculationControl, SpeculativeDecoder};
pub use token_merge::TokenMerger;
pub use verifier::AuthoritativeVerifier;
