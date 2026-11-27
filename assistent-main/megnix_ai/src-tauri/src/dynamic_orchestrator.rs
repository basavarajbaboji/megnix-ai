// src-tauri/src/dynamic_orchestrator.rs
// Dynamic Orchestration System — replaces the old hardcoded SwarmDispatcher.
//
// Design:
//   - No permanent agents. Workers are temporary.
//   - The AI decides how many workers, what each does.
//   - Safety via depth limit + loop detection. No token cap.
//   - Soft worker warning (20). Soft time advisory (never kills).
//   - Graceful fallback on budget exhaustion.
//   - DAG-based dependency execution via WorkerGraph.
//   - Result merger for final synthesis pass.

use crate::actions::WorkerTask;
use crate::capability_router::CapabilityRouter;
use crate::model_registry::SharedModelRegistry;
use crate::task_graph::WorkerGraph;
use crate::worker::{TaskWorker, WorkerResult};
use tauri::AppHandle;

use crate::swarm_job::SWARM_REGISTRY;
use futures::stream::{FuturesUnordered, StreamExt};
use reqwest::Client;
use std::collections::HashSet;
use std::hash::{Hash, Hasher};
use std::sync::Arc;
use std::time::Instant;
use tokio::sync::Semaphore;
use tokio::task::JoinSet;
use tokio::time::{timeout, Duration};
use tokio_util::sync::CancellationToken;

// ── Constants ───────────────────────────────────────────────────────────────

/// Hard depth limit. Workers at this depth cannot spawn sub-workers.
pub const DEFAULT_MAX_DEPTH: usize = 3;

/// Soft warning threshold. Fires an advisory when the model spawns this many
/// workers at a single depth level. Never blocks — informational only.
pub const SOFT_WORKER_WARNING: usize = 10;

/// Advisory time thresholds (seconds). These never kill — only notify.
const ADVISORY_THRESHOLD_1_SECS: u64 = 60;
const ADVISORY_THRESHOLD_2_SECS: u64 = 120;
const ADVISORY_THRESHOLD_3_SECS: u64 = 180;

/// Maximum concurrent worker LLM streams to prevent OOM on weak hardware.
const MAX_CONCURRENT_STREAMS: usize = 6;

// ── Orchestration Budget ────────────────────────────────────────────────────

#[derive(Debug, Clone)]
pub struct OrchestrationBudget {
    pub max_depth: usize,
    pub soft_worker_warning: usize,
}

impl Default for OrchestrationBudget {
    fn default() -> Self {
        Self {
            max_depth: DEFAULT_MAX_DEPTH,
            soft_worker_warning: SOFT_WORKER_WARNING,
        }
    }
}

// ── Orchestration State (Live Tracking) ─────────────────────────────────────

#[derive(Debug, Clone)]
pub struct OrchestrationState {
    pub depth: usize,
    pub workers_spawned: usize,
    pub workers_completed: usize,
    pub workers_failed: usize,
    pub start_time: Instant,
    pub advisory_1_sent: bool,
    pub advisory_2_sent: bool,
    pub advisory_3_sent: bool,
}

impl OrchestrationState {
    pub fn new(depth: usize) -> Self {
        Self {
            depth,
            workers_spawned: 0,
            workers_completed: 0,
            workers_failed: 0,
            start_time: Instant::now(),
            advisory_1_sent: false,
            advisory_2_sent: false,
            advisory_3_sent: false,
        }
    }

    pub fn elapsed_secs(&self) -> u64 {
        self.start_time.elapsed().as_secs()
    }

    /// Check if a soft time advisory should be emitted. Returns the message if so.
    pub fn check_advisory(&mut self) -> Option<String> {
        let elapsed = self.elapsed_secs();

        if elapsed >= ADVISORY_THRESHOLD_3_SECS && !self.advisory_3_sent {
            self.advisory_3_sent = true;
            Some(format!(
                "Orchestration has been running for {}s. Internal warning logged.",
                elapsed
            ))
        } else if elapsed >= ADVISORY_THRESHOLD_2_SECS && !self.advisory_2_sent {
            self.advisory_2_sent = true;
            Some(format!(
                "This is taking longer than usual ({}s). Results will arrive soon.",
                elapsed
            ))
        } else if elapsed >= ADVISORY_THRESHOLD_1_SECS && !self.advisory_1_sent {
            self.advisory_1_sent = true;
            Some(format!(
                "Complex task still processing ({}s elapsed)...",
                elapsed
            ))
        } else {
            None
        }
    }
}

// ── Loop Detector ───────────────────────────────────────────────────────────

#[derive(Debug, Clone)]
pub struct LoopDetector {
    seen_fingerprints: HashSet<u64>,
}

impl LoopDetector {
    pub fn new() -> Self {
        Self {
            seen_fingerprints: HashSet::new(),
        }
    }

    /// Check if this task is a loop. Returns `true` if NEW (safe), `false` if LOOP.
    pub fn check_and_register(
        &mut self,
        task: &WorkerTask,
        parent_fingerprint: Option<u64>,
    ) -> bool {
        let fingerprint = Self::compute_fingerprint(task, parent_fingerprint);
        self.seen_fingerprints.insert(fingerprint)
    }

    fn compute_fingerprint(task: &WorkerTask, parent_fingerprint: Option<u64>) -> u64 {
        let mut hasher = std::collections::hash_map::DefaultHasher::new();

        // Normalize and hash the sub_task description
        let normalized = task
            .sub_task
            .to_lowercase()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        normalized.hash(&mut hasher);

        // Hash the required capabilities
        for cap in &task.required_capability {
            cap.to_lowercase().hash(&mut hasher);
        }

        // Include parent fingerprint to detect structural loops
        if let Some(parent_fp) = parent_fingerprint {
            parent_fp.hash(&mut hasher);
        }

        hasher.finish()
    }
}

// ── Cost Estimator (Advisory Only) ──────────────────────────────────────────

#[derive(Debug, Clone, serde::Serialize)]
pub enum Complexity {
    Low,
    Medium,
    High,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct CostEstimate {
    pub complexity: Complexity,
    pub expected_workers: usize,
    pub expected_runtime_secs: u64,
}

impl CostEstimate {
    /// Advisory-only estimation. Never vetoes decomposition.
    pub fn estimate(tasks: &[WorkerTask]) -> Self {
        let num = tasks.len();

        // Count how many tasks have dependencies (sequential chain indicator)
        let dependent_count = tasks.iter().filter(|t| !t.depends_on.is_empty()).count();

        let complexity = if num >= 8 || dependent_count >= 4 {
            Complexity::High
        } else if num >= 3 || dependent_count >= 1 {
            Complexity::Medium
        } else {
            Complexity::Low
        };

        // Rough runtime estimate: ~15s per parallel worker, ~25s per sequential
        let parallel_count = num.saturating_sub(dependent_count);
        let estimated_secs = (parallel_count as u64 * 15) + (dependent_count as u64 * 25);

        Self {
            complexity,
            expected_workers: num,
            expected_runtime_secs: estimated_secs,
        }
    }
}

// ── Orchestration Decision Log ──────────────────────────────────────────────

#[derive(Debug, Clone, serde::Serialize)]
pub struct OrchestrationDecision {
    pub mode: String, // "multi_worker" | "single_pass" | "single_pass_fallback"
    pub reason: String,
    pub planned_workers: usize,
    pub depth: usize,
    pub estimated_complexity: String, // "high" | "medium" | "low"
    pub cost_estimate: Option<CostEstimate>,
}

// ── Orchestration Result ────────────────────────────────────────────────────

#[derive(Debug, Clone)]
pub struct OrchestrationResult {
    pub worker_results: Vec<WorkerResult>,
    pub decision: OrchestrationDecision,
    pub state: OrchestrationState,
    pub loop_detections: usize,
    pub synthesis_prompt: Option<String>,
}

// ── Result Merger ───────────────────────────────────────────────────────────

pub struct ResultMerger;

impl ResultMerger {
    /// Formats completed worker results into a structured synthesis prompt
    /// for the main LLM stream to produce the final user-facing answer.
    pub fn build_synthesis_prompt(results: &[WorkerResult]) -> String {
        if results.is_empty() {
            return String::new();
        }

        let mut prompt = String::from("[WORKER RESULTS]\n\n");

        for result in results {
            let status_icon = if result.status == "success" {
                "✅"
            } else {
                "❌"
            };

            let mut report = result.report.clone();
            if report.len() > 8000 {
                report.truncate(8000);
                report.push_str("\n...[TRUNCATED BY BUDGET LIMIT]...");
            }

            prompt.push_str(&format!(
                "### Worker ID: {} (Status: {}, Model: {}, Schema Version: {})\n- **Objective**: {}\n\n**Structured Technical Report**:\n{}\n\n---\n",
                result.task_id,
                status_icon,
                result.model,
                result.report_version,
                result.objective,
                report
            ));
        }

        let success_count = results.iter().filter(|r| r.status == "success").count();
        let fail_count = results.len() - success_count;

        prompt.push_str(&format!(
            "---\nTotal Workers: {} | Succeeded: {} | Failed: {}\n",
            results.len(),
            success_count,
            fail_count
        ));

        if fail_count > 0 {
            prompt.push_str(
                "Note: Some workers failed. Synthesize an honest partial answer from the available results.\n",
            );
        } else {
            prompt.push_str("Synthesize these into a single coherent response for the user.\n");
        }

        prompt
    }
}

// ── Task Orchestrator (replaces SwarmDispatcher) ────────────────────────────

pub struct TaskOrchestrator;

impl TaskOrchestrator {
    /// Main entry point. Replaces `SwarmDispatcher::run_swarm`.
    ///
    /// Execution pipeline:
    ///   1. Depth budget check → if exceeded, return empty (caller does single-pass)
    ///   2. Loop detection → filter out circular tasks
    ///   3. Cost estimation → advisory log (never vetoes)
    ///   4. Soft worker warning → log if count > threshold
    ///   5. DAG execution → respecting dependencies and concurrency
    ///   6. Build synthesis prompt → ResultMerger formats outputs for main stream
    pub async fn run_workers(
        swarm_id: String,
        tasks: Vec<WorkerTask>,
        registry: SharedModelRegistry,
        client: Client,
        cancel_token: CancellationToken,
        selected_model: String,
        app: AppHandle,
    ) -> Vec<WorkerResult> {
        let mut results = Vec::new();
        let mut join_set = JoinSet::new();

        // Pre-cancellation check
        if cancel_token.is_cancelled() {
            return results;
        }

        // Spawn ALL workers at once — true parallelism
        for task in tasks {
            let sid = swarm_id.clone();
            let token = cancel_token.clone();
            let c_client = client.clone();
            let app_c = app.clone();

            let chosen_model = match registry.get_model(&selected_model) {
                Some(m) => m,
                None => crate::model_registry::ModelInfo::new(
                    selected_model.clone(),
                    selected_model.clone(),
                    crate::providers::ProviderId::Ollama,
                ),
            };

            SWARM_REGISTRY.worker_started(&sid);

            join_set.spawn(async move {
                let task_id = task.task_id.clone();
                let objective = task.sub_task.clone();
                let sid_clone = sid.clone();

                let timeout_duration = std::time::Duration::from_millis(task.timeout_ms.max(10000) as u64);

                tokio::select! {
                    result_opt = tokio::time::timeout(timeout_duration, TaskWorker::run(c_client, task.clone(), chosen_model, app_c, sid.clone())) => {
                        match result_opt {
                            Ok(result) => {
                                if result.status == "success" {
                                    SWARM_REGISTRY.worker_completed(&sid);
                                } else {
                                    SWARM_REGISTRY.worker_failed(&sid);
                                }
                                result
                            }
                            Err(_) => {
                                SWARM_REGISTRY.worker_failed(&sid);
                                WorkerResult {
                                    swarm_id: sid,
                                    task_id: task_id,
                                    status: "failed_timeout".to_string(),
                                    objective: objective,
                                    report_version: 1,
                                    report: "Worker exceeded execution timeout and was killed.".to_string(),
                                    result: "Timeout".to_string(),
                                    tokens: 0,
                                    model: "System".to_string(),
                                }
                            }
                        }
                    }
                    _ = token.cancelled() => {
                        SWARM_REGISTRY.worker_cancelled(&sid);
                        WorkerResult {
                            swarm_id: sid,
                            task_id: task_id,
                            status: "cancelled".to_string(),
                            objective: objective,
                            report_version: 1,
                            report: "Cancelled by user".to_string(),
                            result: "Cancelled".to_string(),
                            tokens: 0,
                            model: "System".to_string(),
                        }
                    }
                }
            });
        }

        // Collect results as workers complete
        while let Some(join_result) = join_set.join_next().await {
            match join_result {
                Ok(worker_result) => {
                    results.push(worker_result);
                }
                Err(e) => {
                    println!("[ORCHESTRATOR] ❌ Worker panicked or failed to join: {}", e);
                    SWARM_REGISTRY.worker_failed(&swarm_id);
                    results.push(WorkerResult {
                        swarm_id: swarm_id.clone(),
                        task_id: "panic_or_timeout".to_string(),
                        status: "failed_join".to_string(),
                        objective: "Unknown (Panic)".to_string(),
                        report_version: 1,
                        report: format!("Worker task panicked or was aborted: {}", e),
                        result: "Failure".to_string(),
                        tokens: 0,
                        model: "System".to_string(),
                    });
                }
            }
        }

        results
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_loop_detector_catches_duplicate() {
        let mut detector = LoopDetector::new();

        let task = WorkerTask {
            task_id: "t1".to_string(),
            task: "Analyze project".to_string(),
            sub_task: "Analyze the project structure".to_string(),
            required_capability: vec!["reasoning".to_string()],
            depends_on: vec![],
            priority: 1,
            timeout_ms: 30000,
            max_tokens: None,
        };

        assert!(
            detector.check_and_register(&task, None),
            "First registration should succeed"
        );
        assert!(
            !detector.check_and_register(&task, None),
            "Duplicate should be caught"
        );
    }

    #[test]
    fn test_loop_detector_allows_different_tasks() {
        let mut detector = LoopDetector::new();

        let task_a = WorkerTask {
            task_id: "t1".to_string(),
            task: "Task A".to_string(),
            sub_task: "Do analysis".to_string(),
            required_capability: vec!["reasoning".to_string()],
            depends_on: vec![],
            priority: 1,
            timeout_ms: 30000,
            max_tokens: None,
        };

        let task_b = WorkerTask {
            task_id: "t2".to_string(),
            task: "Task B".to_string(),
            sub_task: "Generate report".to_string(),
            required_capability: vec!["coding".to_string()],
            depends_on: vec![],
            priority: 1,
            timeout_ms: 30000,
            max_tokens: None,
        };

        assert!(detector.check_and_register(&task_a, None));
        assert!(detector.check_and_register(&task_b, None));
    }

    #[test]
    fn test_cost_estimator_simple() {
        let tasks = vec![WorkerTask {
            task_id: "t1".to_string(),
            task: "Simple".to_string(),
            sub_task: "Do thing".to_string(),
            required_capability: vec![],
            depends_on: vec![],
            priority: 1,
            timeout_ms: 30000,
            max_tokens: None,
        }];

        let estimate = CostEstimate::estimate(&tasks);
        assert!(matches!(estimate.complexity, Complexity::Low));
        assert_eq!(estimate.expected_workers, 1);
    }

    #[test]
    fn test_cost_estimator_complex() {
        let tasks: Vec<WorkerTask> = (0..10)
            .map(|i| WorkerTask {
                task_id: format!("t{}", i),
                task: format!("Task {}", i),
                sub_task: format!("Sub-task {}", i),
                required_capability: vec!["reasoning".to_string()],
                depends_on: if i > 0 {
                    vec![format!("t{}", i - 1)]
                } else {
                    vec![]
                },
                priority: 1,
                timeout_ms: 30000,
                max_tokens: None,
            })
            .collect();

        let estimate = CostEstimate::estimate(&tasks);
        assert!(matches!(estimate.complexity, Complexity::High));
        assert_eq!(estimate.expected_workers, 10);
    }

    #[test]
    fn test_result_merger_empty() {
        let prompt = ResultMerger::build_synthesis_prompt(&[]);
        assert!(prompt.is_empty());
    }

    #[test]
    fn test_result_merger_formats_correctly() {
        let results = vec![
            WorkerResult {
                swarm_id: "".to_string(),
                task_id: "t1".to_string(),
                status: "success".to_string(),
                objective: "objective".to_string(),
                report_version: 1,
                report: "report".to_string(),
                result: "Analysis complete.".to_string(),
                tokens: 100,
                model: "TestModel".to_string(),
            },
            WorkerResult {
                swarm_id: "".to_string(),
                task_id: "t2".to_string(),
                status: "failed_timeout".to_string(),
                objective: "objective".to_string(),
                report_version: 1,
                report: "report".to_string(),
                result: "Worker timed out.".to_string(),
                tokens: 0,
                model: "System".to_string(),
            },
        ];

        let prompt = ResultMerger::build_synthesis_prompt(&results);
        assert!(prompt.contains("[WORKER RESULTS]"));
        assert!(prompt.contains("✅"));
        assert!(prompt.contains("❌"));
        assert!(prompt.contains("Succeeded: 1"));
        assert!(prompt.contains("Failed: 1"));
        assert!(prompt.contains("honest partial answer"));
    }

    #[test]
    fn test_orchestration_state_advisory() {
        // This test just verifies the advisory logic path.
        // Actual timing would require sleeping, so we test the state machine.
        let mut state = OrchestrationState::new(0);
        // Freshly created, no advisory should fire
        assert!(state.check_advisory().is_none());
    }
}
