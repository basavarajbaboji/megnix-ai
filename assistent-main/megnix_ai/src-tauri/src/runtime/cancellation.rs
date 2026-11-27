// src-tauri/src/runtime/cancellation.rs
use std::collections::HashMap;

pub struct TaskCancellationNode {
    pub task_id: String,
    pub parent_task_id: Option<String>,
    pub child_task_ids: Vec<String>,
}

pub struct CancellationRegistry {
    pub nodes: HashMap<String, TaskCancellationNode>,
}

impl CancellationRegistry {
    pub fn new() -> Self {
        Self {
            nodes: HashMap::new(),
        }
    }

    pub fn register_task(&mut self, task_id: String, parent_task_id: Option<String>) {
        let node = TaskCancellationNode {
            task_id: task_id.clone(),
            parent_task_id: parent_task_id.clone(),
            child_task_ids: Vec::new(),
        };
        self.nodes.insert(task_id.clone(), node);

        if let Some(parent) = parent_task_id {
            if let Some(parent_node) = self.nodes.get_mut(&parent) {
                parent_node.child_task_ids.push(task_id);
            }
        }
    }

    /// Recursively gathers child task IDs to cleanly propagate cancellation (Fix 13)
    pub fn collect_children_to_cancel(&self, parent_task_id: &str, collected: &mut Vec<String>) {
        if let Some(node) = self.nodes.get(parent_task_id) {
            for child in &node.child_task_ids {
                collected.push(child.clone());
                self.collect_children_to_cancel(child, collected);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_cancellation_propagation() {
        let mut registry = CancellationRegistry::new();

        // Root task
        registry.register_task("root".to_string(), None);

        // First level children
        registry.register_task("child_a".to_string(), Some("root".to_string()));
        registry.register_task("child_b".to_string(), Some("root".to_string()));

        // Second level child
        registry.register_task("child_a_sub".to_string(), Some("child_a".to_string()));

        // Collect root children
        let mut root_children = Vec::new();
        registry.collect_children_to_cancel("root", &mut root_children);

        assert_eq!(root_children.len(), 3);
        assert!(root_children.contains(&"child_a".to_string()));
        assert!(root_children.contains(&"child_b".to_string()));
        assert!(root_children.contains(&"child_a_sub".to_string()));

        // Collect child_a children
        let mut child_a_children = Vec::new();
        registry.collect_children_to_cancel("child_a", &mut child_a_children);

        assert_eq!(child_a_children.len(), 1);
        assert_eq!(child_a_children[0], "child_a_sub");
    }
}
