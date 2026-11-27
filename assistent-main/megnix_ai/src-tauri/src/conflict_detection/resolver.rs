// src-tauri/src/conflict_detection/resolver.rs
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Conflict {
    pub source_a: String,
    pub source_b: String,
    pub severity: u8,
}

pub struct ConflictResolver;

impl ConflictResolver {
    /// Audits system prompt segments and resolves rule conflicts prior to finalizing prompt compilation.
    /// Fix 5: Proactive pruning of contradicting rules BEFORE context finalization to prevent token wastage.
    pub fn resolve_conflicts(
        &self,
        instructions: &mut Vec<String>,
        memories: &mut Vec<String>,
    ) -> Vec<Conflict> {
        let mut conflicts = Vec::new();
        let mut memories_to_remove = Vec::new();

        for (i, mem) in memories.iter().enumerate() {
            let lower_mem = mem.to_lowercase();
            for inst in instructions.iter() {
                let lower_inst = inst.to_lowercase();

                // Example conflict check: CSS rules
                if lower_mem.contains("tailwind") && lower_inst.contains("vanilla css") {
                    println!("[CONFLICT_DETECTION] Proactively resolved conflict (Tailwind memory vs. Vanilla CSS instruction). Pruning memory.");
                    conflicts.push(Conflict {
                        source_a: "Memory: Tailwind".to_string(),
                        source_b: "Instruction: Vanilla CSS".to_string(),
                        severity: 2,
                    });
                    memories_to_remove.push(i);
                }
            }
        }

        // Apply proactive pruning: remove conflicting memories to prevent token waste
        for idx in memories_to_remove.into_iter().rev() {
            if idx < memories.len() {
                memories.remove(idx);
            }
        }

        conflicts
    }
}
