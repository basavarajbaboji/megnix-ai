// src-tauri/src/prewarming/heuristics.rs
pub struct PrewarmBudget {
    pub prewarm_budget_mb: usize, // Fix 8: Absolute hard VRAM cap for prewarmed skills
    pub max_prewarmed_skills: usize,
}

impl Default for PrewarmBudget {
    fn default() -> Self {
        Self {
            prewarm_budget_mb: 2048, // Limit prewarmed assets budget to 2GB VRAM max
            max_prewarmed_skills: 3,
        }
    }
}

pub struct PrewarmHeuristics {
    pub budget: PrewarmBudget,
}

impl PrewarmHeuristics {
    pub fn new(budget: PrewarmBudget) -> Self {
        Self { budget }
    }

    /// Evaluates if prewarming is allowed under VRAM budget limits (Fix 8).
    pub fn is_prewarm_allowed(&self, current_allocated_mb: usize, skill_size_mb: usize) -> bool {
        if current_allocated_mb + skill_size_mb > self.budget.prewarm_budget_mb {
            println!(
                "[PREWARM] Prewarm Denied: Exceeds prewarm memory budget of {}MB.",
                self.budget.prewarm_budget_mb
            );
            false
        } else {
            true
        }
    }
}
