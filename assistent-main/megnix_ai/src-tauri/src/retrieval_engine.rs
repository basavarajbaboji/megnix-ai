use std::collections::HashSet;

/// Represents a distinct semantic chunk with its metadata
#[derive(Debug, Clone)]
pub struct MemoryChunk {
    pub id: i64,
    pub content: String,
    pub token_count: usize,
    pub score: f32, // Pre-computed combination of cosine + recency + importance
    pub cluster_id: i32,
    pub embedding: Vec<f32>,
}

/// Token Allocation Budget
pub const MINIMUM_VIABLE_TOKEN_BLOCK: usize = 12; // Fragmentation Guard

/// Compute exact vector dot-product cosine similarity between two float slices.
/// Returns 0.0 if dimensions differ or magnitude is zero.
pub fn cosine_similarity(a: &[f32], b: &[f32]) -> f32 {
    if a.is_empty() || b.is_empty() || a.len() != b.len() {
        return 0.0;
    }
    let mut dot = 0.0f32;
    let mut norm_a = 0.0f32;
    let mut norm_b = 0.0f32;

    for (x, y) in a.iter().zip(b.iter()) {
        dot += x * y;
        norm_a += x * x;
        norm_b += y * y;
    }

    let denom = norm_a.sqrt() * norm_b.sqrt();
    if denom <= f32::EPSILON {
        0.0
    } else {
        (dot / denom).clamp(-1.0, 1.0)
    }
}

pub struct RetrievalEngine;

impl RetrievalEngine {
    /// Applies Centroid-based clustering to filter out near-duplicates
    /// and ensures no chunk is smaller than MINIMUM_VIABLE_TOKEN_BLOCK
    pub fn filter_and_cluster(
        mut chunks: Vec<MemoryChunk>,
        max_per_cluster: usize,
    ) -> Vec<MemoryChunk> {
        // 1. Fragmentation Guard: Remove useless micro-context blocks
        chunks.retain(|c| c.token_count >= MINIMUM_VIABLE_TOKEN_BLOCK);

        // 2. Centroid Clustering Filter
        let mut cluster_counts = std::collections::HashMap::new();
        let mut filtered = Vec::new();

        // Sort by highest score first to ensure clusters keep their best representatives
        chunks.sort_by(|a, b| {
            b.score
                .partial_cmp(&a.score)
                .unwrap_or(std::cmp::Ordering::Equal)
        });

        for chunk in chunks {
            let count = cluster_counts.entry(chunk.cluster_id).or_insert(0);
            if *count < max_per_cluster {
                filtered.push(chunk);
                *count += 1;
            }
        }

        filtered
    }

    /// Strict Deterministic MMR (Maximal Marginal Relevance)
    /// Lambda = 0.7 as per v3.2 specs
    /// Tie-breaker: lowest ID wins
    pub fn apply_mmr(candidates: Vec<MemoryChunk>, lambda: f32, limit: usize) -> Vec<MemoryChunk> {
        if candidates.is_empty() {
            return vec![];
        }

        let mut selected: Vec<MemoryChunk> = Vec::new();
        let mut remaining = candidates;

        // Ensure deterministic sort for initial processing
        remaining.sort_by(|a, b| {
            b.score
                .partial_cmp(&a.score)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.id.cmp(&b.id)) // Lower ID tie-breaker
        });

        // 1. Pick the best absolute candidate first
        if let Some(first) = remaining.first().cloned() {
            selected.push(first.clone());
            remaining.retain(|c| c.id != first.id);
        }

        // 2. Iteratively pick candidates maximizing MMR
        while selected.len() < limit && !remaining.is_empty() {
            let mut best_score = f32::NEG_INFINITY;
            let mut best_idx = 0;

            for (i, candidate) in remaining.iter().enumerate() {
                // Compute MAX cosine similarity between candidate and all already-selected chunks
                let sim_to_selected = if selected.is_empty() {
                    0.0
                } else {
                    selected
                        .iter()
                        .map(|s| cosine_similarity(&candidate.embedding, &s.embedding))
                        .fold(0.0f32, f32::max)
                };

                let mmr_score = lambda * candidate.score - (1.0 - lambda) * sim_to_selected;

                // Deterministic Tie-Breaker included naturally by strict > comparison
                // and already sorted ID order
                if mmr_score > best_score {
                    best_score = mmr_score;
                    best_idx = i;
                }
            }

            let winner = remaining.remove(best_idx);
            selected.push(winner);
        }

        selected
    }
}
