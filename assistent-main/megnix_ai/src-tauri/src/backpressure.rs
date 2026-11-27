// src-tauri/src/backpressure.rs
// Unified Backpressure, Streaming & Queue Management

use serde::{Deserialize, Serialize};
use std::thread::sleep;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackpressureState {
    pub queue_depth: usize,
    pub active_streams: usize,
    pub throttled: bool,
}

pub struct BackpressureController {
    pub max_active_streams: usize,
    pub max_queue_depth: usize,
}

impl BackpressureController {
    pub fn new(max_active_streams: usize, max_queue_depth: usize) -> Self {
        Self {
            max_active_streams,
            max_queue_depth,
        }
    }

    pub fn evaluate_state(&self, active_streams: usize, queue_depth: usize) -> BackpressureState {
        let throttled =
            active_streams >= self.max_active_streams || queue_depth >= self.max_queue_depth;
        BackpressureState {
            queue_depth,
            active_streams,
            throttled,
        }
    }
}

#[derive(Debug, Clone)]
pub struct QueuedTask {
    pub task_id: String,
    pub parent_task_id: Option<String>,
    pub base_priority: u32,
    pub inherited_priority: u32,
    pub queued_at: Instant,
}

impl QueuedTask {
    pub fn new(
        task_id: String,
        parent_task_id: Option<String>,
        base_priority: u32,
        inherited_priority: u32,
    ) -> Self {
        Self {
            task_id,
            parent_task_id,
            base_priority,
            inherited_priority,
            queued_at: Instant::now(),
        }
    }

    pub fn calculate_effective_priority(&self) -> u32 {
        let age_secs = self.queued_at.elapsed().as_secs();
        let aging_boost = (age_secs / 10) as u32;
        self.base_priority + self.inherited_priority + aging_boost
    }
}

pub struct QueuePrioritizer;

impl QueuePrioritizer {
    pub fn sort_queue(tasks: &mut [QueuedTask]) {
        tasks.sort_by(|a, b| {
            b.calculate_effective_priority()
                .cmp(&a.calculate_effective_priority())
        });
    }
}

pub struct StreamPacer {
    pub pace_duration: Duration,
}

impl StreamPacer {
    pub fn new(pace_ms: u64) -> Self {
        Self {
            pace_duration: Duration::from_millis(pace_ms),
        }
    }

    pub fn pace_stream(&self) {
        if self.pace_duration.as_millis() > 0 {
            sleep(self.pace_duration);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_queued_task_effective_priority() {
        let mut task = QueuedTask::new("task_123".to_string(), None, 10, 5);
        assert_eq!(task.calculate_effective_priority(), 15);
        task.queued_at = Instant::now() - Duration::from_secs(25);
        assert_eq!(task.calculate_effective_priority(), 17);
    }
}
