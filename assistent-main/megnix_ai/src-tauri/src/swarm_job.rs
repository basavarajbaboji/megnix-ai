use dashmap::{mapref::one::Ref, DashMap};
use once_cell::sync::Lazy;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{mpsc, OnceCell};
use tokio_util::sync::CancellationToken;

pub struct SwarmJob {
    pub swarm_id: String,         // Uuid
    pub session_id: String,       // Chat session this belongs to
    pub parent_objective: String, // Original user message that triggered the swarm
    pub model: String,            // Model for merge turn
    pub provider_id: String,      // Provider for merge turn
    pub worker_count: usize,
    pub started_workers: Arc<AtomicUsize>, // Workers spawned so far
    pub completed_workers: Arc<AtomicUsize>, // Workers finished successfully
    pub failed_workers: Arc<AtomicUsize>,  // Workers that errored/timed out
    pub cancelled_workers: Arc<AtomicUsize>, // Workers killed by user cancellation
    pub checkpoint_message_id: i64,        // DB message ID at swarm creation time
    pub status: SwarmStatus,
    pub cancel_token: CancellationToken, // Propagated to orchestrator + workers + merge
    pub created_at: Instant,
}

pub enum SwarmStatus {
    Queued,
    Running,
    Merging,
    Completed,
    Failed { error: String },
    Cancelled,
}

const MAX_RETAINED_JOBS: usize = 50;

pub struct SwarmRegistry {
    pub active_jobs: DashMap<String, SwarmJob>,
}

impl SwarmRegistry {
    pub fn insert(&self, job: SwarmJob) {
        self.active_jobs.insert(job.swarm_id.clone(), job);
        self.cleanup_stale();
    }

    pub fn update_status(&self, swarm_id: &str, status: SwarmStatus) {
        if let Some(mut job) = self.active_jobs.get_mut(swarm_id) {
            job.status = status;
        }
    }

    pub fn get(&self, swarm_id: &str) -> Option<Ref<'_, String, SwarmJob>> {
        self.active_jobs.get(swarm_id)
    }

    /// Increment worker progress counters (called by orchestrator)
    pub fn worker_started(&self, swarm_id: &str) {
        if let Some(job) = self.active_jobs.get(swarm_id) {
            job.started_workers.fetch_add(1, Ordering::SeqCst);
        }
    }

    pub fn worker_completed(&self, swarm_id: &str) {
        if let Some(job) = self.active_jobs.get(swarm_id) {
            job.completed_workers.fetch_add(1, Ordering::SeqCst);
        }
    }

    pub fn worker_failed(&self, swarm_id: &str) {
        if let Some(job) = self.active_jobs.get(swarm_id) {
            job.failed_workers.fetch_add(1, Ordering::SeqCst);
        }
    }

    pub fn worker_cancelled(&self, swarm_id: &str) {
        if let Some(job) = self.active_jobs.get(swarm_id) {
            job.cancelled_workers.fetch_add(1, Ordering::SeqCst);
        }
    }

    /// Remove completed/failed/cancelled job from registry
    pub fn finalize(&self, swarm_id: &str) {
        self.active_jobs.remove(swarm_id);
    }

    pub fn active_count(&self) -> usize {
        self.active_jobs
            .iter()
            .filter(|e| {
                matches!(
                    e.status,
                    SwarmStatus::Queued | SwarmStatus::Running | SwarmStatus::Merging
                )
            })
            .count()
    }

    /// Cancel a swarm: set status + trigger CancellationToken
    pub fn cancel(&self, swarm_id: &str) -> bool {
        if let Some(mut job) = self.active_jobs.get_mut(swarm_id) {
            job.cancel_token.cancel(); // Propagates to orchestrator + workers + merge
            job.status = SwarmStatus::Cancelled;
            true
        } else {
            false
        }
    }

    /// SAFETY NET ONLY — catches leaked jobs from crashes/panics.
    /// Normal cleanup path is delayed `finalize()` after completion.
    /// This runs on `insert()` as a passive garbage collector.
    fn cleanup_stale(&self) {
        let cutoff = Instant::now() - Duration::from_secs(300);
        let stale: Vec<String> = self
            .active_jobs
            .iter()
            .filter(|e| {
                matches!(
                    e.status,
                    SwarmStatus::Completed | SwarmStatus::Failed { .. } | SwarmStatus::Cancelled
                ) && e.created_at < cutoff
            })
            .map(|e| e.swarm_id.clone())
            .collect();
        for id in stale {
            self.active_jobs.remove(&id);
        }
        // Hard cap — only evicts terminal jobs, never active ones
        if self.active_jobs.len() > MAX_RETAINED_JOBS {
            let mut by_age: Vec<_> = self
                .active_jobs
                .iter()
                .filter(|e| {
                    matches!(
                        e.status,
                        SwarmStatus::Completed
                            | SwarmStatus::Failed { .. }
                            | SwarmStatus::Cancelled
                    )
                })
                .map(|e| (e.swarm_id.clone(), e.created_at))
                .collect();
            by_age.sort_by_key(|(_, t)| *t);
            for (id, _) in by_age
                .into_iter()
                .take(self.active_jobs.len() - MAX_RETAINED_JOBS)
            {
                self.active_jobs.remove(&id);
            }
        }
    }
}

pub static SWARM_REGISTRY: Lazy<SwarmRegistry> = Lazy::new(|| SwarmRegistry {
    active_jobs: DashMap::new(),
});

pub struct SwarmCompletionEvent {
    pub swarm_id: String,
    pub session_id: String,
    pub model: String,
    pub provider_id: String,
    pub checkpoint_message_id: i64,
    pub synthesis_prompt: String,
    pub cancel_token: CancellationToken, // Forwarded for merge-stage cancellation
}

/// Sender stored via OnceCell — no panic path, safe initialization.
static SWARM_TX: OnceCell<mpsc::Sender<SwarmCompletionEvent>> = OnceCell::const_new();

/// Called once during app setup. Creates channel, stores tx in OnceCell, returns rx.
///
/// Channel capacity = 32. This is intentional bounded backpressure.
/// If 32 swarms complete before the scheduler processes them,
/// send().await blocks the producer until the scheduler catches up.
/// This prevents unbounded memory growth from rapid swarm completions.
/// If this becomes a bottleneck, increase capacity — do NOT switch to unbounded.
pub fn init_swarm_runtime() -> mpsc::Receiver<SwarmCompletionEvent> {
    let (tx, rx) = mpsc::channel(32);
    SWARM_TX.set(tx).expect("init_swarm_runtime called twice");
    rx // Caller moves this into scheduler task
}

/// Safe accessor for producers (background orchestrator)
pub fn swarm_tx() -> &'static mpsc::Sender<SwarmCompletionEvent> {
    SWARM_TX.get().expect("Swarm runtime not initialized")
}
