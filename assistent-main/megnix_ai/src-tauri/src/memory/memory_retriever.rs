use crate::character_db::CharacterDatabase;
use crate::memory::memory_store::{PersonaMemory, PersonaMemoryStore};
use anyhow::Result;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

const WEIGHT_SIMILARITY: f32 = 0.70;
const WEIGHT_IMPORTANCE: f32 = 0.15;
const WEIGHT_RECENCY: f32 = 0.15;

// Decay constant lambda: 0.005 decays a memory to ~70% after 3 days, ~40% after a week
const RECENCY_DECAY_LAMBDA: f32 = 0.005;

/// Unified retrieval contract for all custom persona memory searches
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RetrievedMemory {
    pub content: String,
    pub similarity: f32,
    pub importance: f32,
    pub recency: f32,
    pub final_score: f32,
}

pub struct MemoryRetriever<'a> {
    db: &'a CharacterDatabase,
}

impl<'a> MemoryRetriever<'a> {
    pub fn new(db: &'a CharacterDatabase) -> Self {
        Self { db }
    }

    /// Computes the dot product divided by the product of magnitudes (Cosine Similarity)
    pub fn cosine_similarity(a: &[f32], b: &[f32]) -> f32 {
        if a.len() != b.len() || a.is_empty() {
            return 0.0;
        }
        let dot: f32 = a.iter().zip(b.iter()).map(|(&x, &y)| x * y).sum();
        let mag_a: f32 = a.iter().map(|&x| x * x).sum::<f32>().sqrt();
        let mag_b: f32 = b.iter().map(|&x| x * x).sum::<f32>().sqrt();
        if mag_a == 0.0 || mag_b == 0.0 {
            return 0.0;
        }
        dot / (mag_a * mag_b)
    }

    /// Computes exponential time decay: e^(-lambda * elapsed_hours)
    pub fn calculate_recency(created_at_str: &str) -> f32 {
        let created_at = match DateTime::parse_from_rfc3339(created_at_str) {
            Ok(dt) => dt.with_timezone(&Utc),
            Err(_) => return 0.5, // Default/fallback score if parsing fails
        };
        let now = Utc::now();
        let duration = now.signed_duration_since(created_at);
        let hours = duration.num_minutes() as f32 / 60.0;

        // Ensure non-negative hours in case of clock drifts
        let hours = if hours < 0.0 { 0.0 } else { hours };

        (-RECENCY_DECAY_LAMBDA * hours).exp()
    }

    /// Retrieve the top N memories for a persona scored using multi-factor RAG ranking:
    /// Score = 0.70 * Similarity + 0.15 * Importance + 0.15 * Recency
    pub fn retrieve_relevant_memories(
        &self,
        persona_id: &str,
        query_embedding: &[f32],
        limit: usize,
    ) -> Result<Vec<RetrievedMemory>> {
        // 1. Get all active (unarchived) memories for this persona (SQL limits to top 500 recent)
        let active_memories = self.db.get_active_memories(persona_id)?;

        if active_memories.is_empty() {
            return Ok(Vec::new());
        }

        // 2. Score each memory
        let mut scored_memories: Vec<RetrievedMemory> = active_memories
            .into_iter()
            .map(|mem| {
                let similarity = Self::cosine_similarity(&mem.embedding, query_embedding);
                let recency = Self::calculate_recency(&mem.created_at);

                // Hard-clamp importance_score strictly between 0.0 and 1.0 for rank safety
                let importance = mem.importance_score.max(0.0).min(1.0);

                // Combined scoring formula
                let total_score = (WEIGHT_SIMILARITY * similarity)
                    + (WEIGHT_IMPORTANCE * importance)
                    + (WEIGHT_RECENCY * recency);

                RetrievedMemory {
                    content: mem.content,
                    similarity,
                    importance,
                    recency,
                    final_score: total_score,
                }
            })
            .collect();

        // 3. Sort memories by total score descending
        scored_memories.sort_by(|a, b| {
            b.final_score
                .partial_cmp(&a.final_score)
                .unwrap_or(std::cmp::Ordering::Equal)
        });

        // 4. Return top limit items
        scored_memories.truncate(limit);
        Ok(scored_memories)
    }
}
