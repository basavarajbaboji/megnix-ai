use crate::character_db::CharacterDatabase;
use crate::memory::memory_retriever::MemoryRetriever;
use crate::memory::memory_store::{PersonaMemory, PersonaMemoryStore};
use crate::rag_engine::embedder::LocalEmbedder;
use anyhow::Result;
use chrono::Utc;

pub const MAX_ACTIVE_MEMORIES: usize = 100;
const CONSOLIDATION_BATCH_SIZE: usize = 10;
const DUPLICATE_SIMILARITY_THRESHOLD: f32 = 0.88;

pub struct MemoryProcessor<'a> {
    db: &'a CharacterDatabase,
    embedder: &'a LocalEmbedder,
}

impl<'a> MemoryProcessor<'a> {
    pub fn new(db: &'a CharacterDatabase, embedder: &'a LocalEmbedder) -> Self {
        Self { db, embedder }
    }

    /// Provenance-aware eligibility gate:
    /// Rejects transient chatter, command-only turns, internal recovery prompts,
    /// assistant speculation, and untrusted tool outputs.
    pub fn is_candidate_eligible(role: &str, content: &str) -> bool {
        if role == "assistant" || role == "system" {
            return false; // Disallow assistant speculation and system/recovery messages
        }

        let trimmed = content.trim();
        let lower = trimmed.to_lowercase();

        if trimmed.is_empty() {
            return false;
        }

        // Rejects transient chatter
        let transient_chatter = [
            "ok",
            "okay",
            "thanks",
            "thank you",
            "try again",
            "yes",
            "no",
            "got it",
            "sure",
            "cool",
            "right",
            "fine",
            "hello",
            "hi",
            "bye",
        ];
        if transient_chatter.iter().any(|&c| lower == c) {
            return false;
        }

        // Rejects command-only turns (<cmd> tags) and untrusted tool outputs ([Action Results])
        if lower.contains("<cmd>")
            || lower.contains("[action results]")
            || lower.contains("[internal recovery guidance]")
        {
            return false;
        }

        true
    }

    /// Evaluates text and assigns an importance score (0.0 to 1.0) using heuristic rules
    pub fn score_importance(content: &str) -> f32 {
        let text = content.to_lowercase();
        let mut score = 0.05; // Base score for eligible text (generic chatter gets < 0.20)

        // High priority: personal details, project knowledge & explicit memory directives
        let user_profile_patterns = [
            "i am",
            "i'm",
            "my name is",
            "i live in",
            "i work as",
            "i work at",
            "my favorite",
            "i love to",
            "i love playing",
            "i've been",
            "uses ",
            "database is",
            "framework is",
            "migrated to",
            "project is",
            "project name",
            "my project",
            "our project",
            "working on",
            "developing",
            "building",
            "tech stack",
            "architecture",
            "codebase",
            "remember that",
            "note that",
            "keep in mind",
            "save this",
        ];
        for pattern in &user_profile_patterns {
            if text.contains(pattern) {
                score += 0.35;
                break;
            }
        }

        // Medium priority: strong opinions, preferences, restrictions
        let preference_keywords = [
            "like",
            "love",
            "hate",
            "dislike",
            "prefer",
            "want",
            "need",
            "must",
            "never",
            "always",
            "should",
            "don't like",
            "do not like",
        ];
        let mut preference_matches = 0;
        for keyword in &preference_keywords {
            if text.contains(keyword) {
                preference_matches += 1;
            }
        }
        score += (preference_matches as f32 * 0.05).min(0.20);

        // Core facts: career, location, identity, and technical/project terminology
        let factual_keywords = [
            "work",
            "job",
            "career",
            "live",
            "address",
            "family",
            "born",
            "hobby",
            "interest",
            "profession",
            "developer",
            "engineer",
            "project",
            "megnix",
            "rust",
            "tauri",
            "python",
            "react",
            "javascript",
            "frontend",
            "backend",
            "database",
            "postgresql",
            "mysql",
            "sqlite",
            "api",
            "server",
            "config",
            "architecture",
            "repo",
        ];
        let mut factual_matches = 0;
        for keyword in &factual_keywords {
            if text.contains(keyword) {
                factual_matches += 1;
            }
        }
        score += (factual_matches as f32 * 0.05).min(0.20);

        // Length bonus: longer text has more context
        if text.len() > 60 {
            score += 0.10;
        }

        // Clamp final score strictly between 0.05 and 1.0
        score.max(0.05).min(1.0)
    }

    /// Processes a new memory candidate: checks for duplicates, scores it, embeds it, and saves it.
    pub fn process_new_memory(&self, persona_id: &str, content: &str) -> Result<String> {
        let content_trimmed = content.trim();
        if content_trimmed.is_empty() {
            anyhow::bail!("Memory content cannot be empty.");
        }

        // 1. Generate local embedding
        let embedding = self.embedder.embed_text(content_trimmed)?;

        // 2. Deduplication check: verify if we already have an active memory with extremely high similarity
        let active_memories = self.db.get_active_memories(persona_id)?;
        for mem in &active_memories {
            let sim = MemoryRetriever::cosine_similarity(&mem.embedding, &embedding);
            if sim >= DUPLICATE_SIMILARITY_THRESHOLD {
                // If it is a duplicate, we skip adding it to avoid flooding the context with redundant records
                tracing::info!(
                    "[Memory Processor] Duplicate memory detected (Similarity = {:.2}). Skipping.",
                    sim
                );
                return Ok(mem.id.clone());
            }
        }

        // 3. Compute importance score
        let importance = Self::score_importance(content_trimmed);

        // 4. Save to store
        let memory_id = format!("mem-{}", uuid::Uuid::new_v4());
        let now = Utc::now().to_rfc3339();

        let mem = PersonaMemory {
            id: memory_id.clone(),
            persona_id: persona_id.to_string(),
            content: content_trimmed.to_string(),
            embedding,
            importance_score: importance,
            is_archived: false,
            created_at: now,
        };

        self.db.add_persona_memory(&mem)?;
        tracing::info!(
            "[Memory Processor] Saved new memory '{}' (Importance = {:.2})",
            memory_id,
            importance
        );

        // 5. Enforce budget limit: if active memories exceed cap, trigger consolidation/archival
        self.enforce_memory_budget(persona_id)?;

        Ok(memory_id)
    }

    /// Checks if active memory budget is exceeded. If so, compiles older memories into a summary and archives them.
    pub fn enforce_memory_budget(&self, persona_id: &str) -> Result<()> {
        let active_count = self.db.count_active_memories(persona_id)?;
        if active_count <= MAX_ACTIVE_MEMORIES {
            return Ok(());
        }

        tracing::info!(
            "[Memory Processor] Active memories ({}) exceeded maximum budget ({}). Starting consolidation...",
            active_count, MAX_ACTIVE_MEMORIES
        );

        // 1. Fetch active memories
        let mut active_memories = self.db.get_active_memories(persona_id)?;

        // 2. Sort by created_at ascending (oldest first)
        active_memories.sort_by(|a, b| a.created_at.cmp(&b.created_at));

        // 3. Take the oldest N memories to consolidate
        let to_consolidate =
            &active_memories[0..CONSOLIDATION_BATCH_SIZE.min(active_memories.len())];
        if to_consolidate.is_empty() {
            return Ok(());
        }

        // 4. Compile a unified bulleted summary
        let mut summary_content =
            String::from("Consolidated historical user facts and preferences:\n");
        for mem in to_consolidate {
            summary_content.push_str(&format!("- {}\n", mem.content));
        }

        // 5. Generate embedding for the new summary
        let summary_embedding = self.embedder.embed_text(&summary_content)?;

        // 6. Save the new consolidated high-importance summary record
        let new_summary_id = format!("mem-summary-{}", uuid::Uuid::new_v4());
        let now = Utc::now().to_rfc3339();

        let consolidated_mem = PersonaMemory {
            id: new_summary_id.clone(),
            persona_id: persona_id.to_string(),
            content: summary_content,
            embedding: summary_embedding,
            importance_score: 0.85, // High value consolidated record
            is_archived: false,
            created_at: now,
        };

        self.db.add_persona_memory(&consolidated_mem)?;

        // 7. Archive the consolidated original memories in a transaction
        let ids_to_archive: Vec<String> = to_consolidate.iter().map(|m| m.id.clone()).collect();
        self.db.archive_memories(&ids_to_archive)?;

        tracing::info!(
            "[Memory Processor] Successfully consolidated {} memories into '{}'",
            to_consolidate.len(),
            consolidated_mem.id
        );

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_candidate_eligibility_and_transient_chatter() {
        // Disallow assistant speculation and system messages
        assert!(!MemoryProcessor::is_candidate_eligible(
            "assistant",
            "I think the file is at /tmp"
        ));
        assert!(!MemoryProcessor::is_candidate_eligible(
            "system",
            "[INTERNAL RECOVERY GUIDANCE]"
        ));

        // Disallow transient chatter
        assert!(!MemoryProcessor::is_candidate_eligible("user", "ok"));
        assert!(!MemoryProcessor::is_candidate_eligible("user", "thanks"));
        assert!(!MemoryProcessor::is_candidate_eligible("user", "try again"));

        // Disallow command-only turns and untrusted tool outputs
        assert!(!MemoryProcessor::is_candidate_eligible(
            "user",
            "<cmd>exec ls</cmd>"
        ));
        assert!(!MemoryProcessor::is_candidate_eligible(
            "user",
            "[Action Results]\nstdout: ok"
        ));

        // Allow durable user fact statements
        assert!(MemoryProcessor::is_candidate_eligible(
            "user",
            "My main database is PostgreSQL"
        ));
        assert!(MemoryProcessor::is_candidate_eligible(
            "user",
            "I live in Seattle"
        ));

        // Verify transient chatter score is low (< 0.20)
        let chatter_score = MemoryProcessor::score_importance("ok");
        assert!(
            chatter_score < 0.20,
            "Transient chatter score should be < 0.20, got {}",
            chatter_score
        );

        // Verify factual user statement score is high (>= 0.35)
        let fact_score = MemoryProcessor::score_importance("My main database is PostgreSQL");
        assert!(
            fact_score >= 0.35,
            "Durable fact score should be >= 0.35, got {}",
            fact_score
        );
    }
}
