// src-tauri/src/runtime/snapshot.rs
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuntimeSnapshot {
    pub snapshot_id: String,
    pub timestamp: u64,
    pub active_mode: String,
    pub active_skill: Option<String>,
    pub current_task: Option<String>,
    pub degraded_mode: bool,
    pub queue_depth: usize,
    pub active_plan_snapshot: Option<String>, // JSON representation of active PlanIR
    pub cache_residency_keys: Vec<String>,
    pub active_running_tools: Vec<String>,
}

pub struct SnapshotManager;

impl SnapshotManager {
    /// Captures a complete system runtime snapshot (Fix 12)
    pub fn take_snapshot(
        active_mode: &str,
        active_skill: Option<String>,
        current_task: Option<String>,
        degraded_mode: bool,
        queue_depth: usize,
        active_plan_json: Option<String>,
        cache_keys: Vec<String>,
        running_tools: Vec<String>,
    ) -> RuntimeSnapshot {
        let snapshot_id = uuid::Uuid::new_v4().to_string();
        let timestamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();

        RuntimeSnapshot {
            snapshot_id,
            timestamp,
            active_mode: active_mode.to_string(),
            active_skill,
            current_task,
            degraded_mode,
            queue_depth,
            active_plan_snapshot: active_plan_json,
            cache_residency_keys: cache_keys,
            active_running_tools: running_tools,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_take_snapshot() {
        let snapshot = SnapshotManager::take_snapshot(
            "Conversational",
            Some("coding".to_string()),
            Some("refactor core".to_string()),
            false,
            2,
            Some("{\"steps\":[]}".to_string()),
            vec!["system_prompt".to_string()],
            vec!["file_read".to_string()],
        );

        assert!(!snapshot.snapshot_id.is_empty());
        assert!(snapshot.timestamp > 0);
        assert_eq!(snapshot.active_mode, "Conversational");
        assert_eq!(snapshot.active_skill.as_deref(), Some("coding"));
        assert_eq!(snapshot.current_task.as_deref(), Some("refactor core"));
        assert_eq!(snapshot.degraded_mode, false);
        assert_eq!(snapshot.queue_depth, 2);
        assert_eq!(
            snapshot.active_plan_snapshot.as_deref(),
            Some("{\"steps\":[]}")
        );
        assert_eq!(
            snapshot.cache_residency_keys,
            vec!["system_prompt".to_string()]
        );
        assert_eq!(snapshot.active_running_tools, vec!["file_read".to_string()]);
    }
}
