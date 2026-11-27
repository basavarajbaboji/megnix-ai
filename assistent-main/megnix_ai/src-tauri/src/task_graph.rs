use crate::actions::WorkerTask;
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone)]
pub struct WorkerGraph {
    /// Maps task dependencies natively using their unique identifiers
    nodes: HashMap<String, WorkerTask>,
    /// Securely tracks historical successes to cascade unblocking actions
    completed: HashSet<String>,
}

impl WorkerGraph {
    /// Constructs a completely new DAG from a flattened vector of parsed Orchestrator commands
    pub fn build(tasks: Vec<WorkerTask>) -> Self {
        let mut nodes = HashMap::new();
        for t in tasks {
            nodes.insert(t.task_id.clone(), t);
        }
        Self {
            nodes,
            completed: HashSet::new(),
        }
    }

    /// Evaluates the entire graph layer to determine mathematically unblocked tasks, returning them sequenced by Strict Priority heuristics
    pub fn ready(&self) -> Vec<WorkerTask> {
        let mut ready_tasks: Vec<WorkerTask> = self
            .nodes
            .values()
            .filter(|node| {
                // Task is unblocked IF AND ONLY IF all of its explicit parent graph boundaries have safely crossed into Completion
                node.depends_on
                    .iter()
                    .all(|dep| self.completed.contains(dep))
            })
            .cloned()
            .collect();

        // Native Scheduler integration: Sort descending (Score 4 -> 0)
        ready_tasks.sort_by(|a, b| b.priority.cmp(&a.priority));
        ready_tasks
    }

    /// Removes the completed task from the blocked queue and persists the node resolution across active DAG trees
    pub fn mark_completed(&mut self, id: &str) {
        self.completed.insert(id.to_string());
        self.nodes.remove(id);
    }

    /// True if the orchestration sequence has resolved or evacuated all actions
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }
}
