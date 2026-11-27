// src-tauri/src/optimization/token_merge.rs
pub struct TokenMerger;

impl TokenMerger {
    /// Merges verified speculative tokens back into the main input stream.
    pub fn merge_tokens(input_ids: &mut Vec<u32>, accepted_candidates: &[u32]) {
        for token in accepted_candidates {
            input_ids.push(*token);
        }
    }
}
