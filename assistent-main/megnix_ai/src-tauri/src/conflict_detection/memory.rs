// src-tauri/src/conflict_detection/memory.rs
pub struct MemoryConflictChecker;

impl MemoryConflictChecker {
    pub fn check_memory_consistency(memories: &[String]) -> bool {
        let mut has_tailwind = false;
        let mut has_vanilla = false;

        for mem in memories {
            let lower = mem.to_lowercase();
            if lower.contains("tailwind") {
                has_tailwind = true;
            }
            if lower.contains("vanilla css") {
                has_vanilla = true;
            }
        }

        !(has_tailwind && has_vanilla)
    }
}
