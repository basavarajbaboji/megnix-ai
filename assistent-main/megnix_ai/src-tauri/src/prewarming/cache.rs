// src-tauri/src/prewarming/cache.rs
use std::collections::HashMap;

pub struct PrewarmCache {
    pub prewarmed_items: HashMap<String, String>,
}

impl PrewarmCache {
    pub fn new() -> Self {
        Self {
            prewarmed_items: HashMap::new(),
        }
    }

    pub fn insert_item(&mut self, skill: &str, raw_data: String) {
        self.prewarmed_items.insert(skill.to_string(), raw_data);
    }

    pub fn take_item(&mut self, skill: &str) -> Option<String> {
        self.prewarmed_items.remove(skill)
    }
}
