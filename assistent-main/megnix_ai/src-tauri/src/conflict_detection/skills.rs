// src-tauri/src/conflict_detection/skills.rs
use std::collections::HashSet;

pub struct SkillConflictChecker;

impl SkillConflictChecker {
    pub fn check_skill_consistency(skills: &[String]) -> bool {
        let mut seen = HashSet::new();
        for skill in skills {
            if !seen.insert(skill.clone()) {
                println!(
                    "[CONFLICT_DETECTION] Skill conflict detected: duplicate skill namespace: {}",
                    skill
                );
                return false;
            }
        }
        true
    }
}
