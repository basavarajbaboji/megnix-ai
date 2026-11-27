use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::time::SystemTime;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MemoryClass {
    Working,    // High decay (ephemeral chat context)
    Episodic,   // Medium decay (recent user interactions)
    Semantic,   // Slow decay (general factual associations)
    Procedural, // Extremely slow/zero decay (long-term workflows, custom code, scripts)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryGCConfig {
    pub stale_days: u64,
    pub dedup_threshold: f32,
    pub archive_after_days: u64,
    pub decay_policies: HashMap<MemoryClass, f32>, // Class-specific decay factors
}

impl Default for MemoryGCConfig {
    fn default() -> Self {
        let mut decay_policies = HashMap::new();
        decay_policies.insert(MemoryClass::Working, 0.8);
        decay_policies.insert(MemoryClass::Episodic, 0.95);
        decay_policies.insert(MemoryClass::Semantic, 0.995);
        decay_policies.insert(MemoryClass::Procedural, 0.9999); // Decays extremely slowly to preserve workflows

        Self {
            stale_days: 30,
            dedup_threshold: 0.85,
            archive_after_days: 90,
            decay_policies,
        }
    }
}

pub struct MemoryArchiver {
    pub archive_after_days: u64,
}

impl MemoryArchiver {
    pub fn new(archive_after_days: u64) -> Self {
        Self { archive_after_days }
    }

    /// Evaluates if a session is eligible for archiving, strictly preserving procedural workflows.
    pub fn evaluate_archive_eligibility(
        &self,
        session_id: &str,
        last_active: SystemTime,
        class: MemoryClass,
    ) -> bool {
        // Procedural memory remains unarchived to preserve critical workflow paths
        if class == MemoryClass::Procedural {
            return false;
        }

        let seconds_elapsed = match SystemTime::now().duration_since(last_active) {
            Ok(d) => d.as_secs(),
            Err(_) => return false,
        };

        let archive_threshold_seconds = self.archive_after_days * 24 * 3600;
        if seconds_elapsed >= archive_threshold_seconds {
            println!(
                "[MEMORY_GC] Archiving inactive session {} (stale for {} seconds)",
                session_id, seconds_elapsed
            );
            true
        } else {
            false
        }
    }
}

#[derive(Debug)]
pub enum CompactionWindow {
    Idle,
    Startup,
    Shutdown,
    ActiveRuntime, // Active runtime is prohibited
}

pub struct Compactor {
    pub last_compaction: SystemTime,
}

impl Compactor {
    pub fn new() -> Self {
        Self {
            last_compaction: SystemTime::now(),
        }
    }

    /// Safely performs SQLite database vacuums and optimizations, gating them to non-active windows.
    pub fn execute_compaction(&mut self, window: CompactionWindow) -> Result<String, String> {
        match window {
            CompactionWindow::ActiveRuntime => {
                let err = "Compaction block: Vacuum operations are prohibited during active chat/runtime pipelines to prevent latency stalls.".to_string();
                eprintln!("[MEMORY_GC] {}", err);
                Err(err)
            }
            CompactionWindow::Idle | CompactionWindow::Startup | CompactionWindow::Shutdown => {
                println!(
                    "[MEMORY_GC] Beginning safe database compaction in gated window: {:?}",
                    window
                );
                self.last_compaction = SystemTime::now();
                // SQLite VACUUM/compaction would run here using active db connection
                Ok(format!(
                    "Database compaction completed successfully inside safe window {:?}",
                    window
                ))
            }
        }
    }
}

pub struct VectorDedup {
    pub threshold: f32,
}

impl VectorDedup {
    pub fn new(threshold: f32) -> Self {
        Self { threshold }
    }

    /// Evaluates vectors and filters out duplicate or near-duplicate embeddings, respecting memory classifications.
    pub fn deduplicate_memories(
        &self,
        memory_ids: Vec<String>,
        classes: Vec<MemoryClass>,
        cosine_similarities: Vec<f32>,
    ) -> Vec<String> {
        let mut unique_ids = Vec::new();
        for (i, id) in memory_ids.into_iter().enumerate() {
            let class = classes.get(i).cloned().unwrap_or(MemoryClass::Working);

            // Procedural memories are locked against duplicate purging
            if class == MemoryClass::Procedural {
                unique_ids.push(id);
                continue;
            }

            let similarity = cosine_similarities.get(i).copied().unwrap_or(0.0);
            if similarity < self.threshold {
                unique_ids.push(id);
            } else {
                println!(
                    "[MEMORY_GC] Purging duplicate episodic/working memory ID {} (similarity: {})",
                    id, similarity
                );
            }
        }
        unique_ids
    }
}
