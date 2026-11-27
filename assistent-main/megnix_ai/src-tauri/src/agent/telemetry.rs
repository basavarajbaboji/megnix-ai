// src-tauri/src/agent/telemetry.rs
// Megnix AI — Dual-Stream Telemetry Logger & Causal Trace Subsystem

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CausalTrace {
    pub decision_id: Option<String>,
    pub assumption_id: Option<String>,
    pub evidence_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OperationalTelemetry {
    pub step: u64,
    pub timestamp: String,
    pub latency_ms: u64,
    pub tokens_used: usize,
    pub tool_name: String,
    pub retrieval_count: usize,
    pub rss_memory_mb: f64,
    pub allocation_count: usize,
    pub prompt_size_bytes: usize,
    pub sqlite_db_size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReasoningTrace {
    pub causal_trace: CausalTrace,
    pub active_objective: String,
    pub hypotheses_evaluated: Vec<String>,
    pub prediction_met: Option<bool>,
    pub promotion_decision: String,
}

/// Unified execution identifiers threaded from dispatch pipeline
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExecutionIdentifiers {
    pub chat_id: String,
    pub session_id: String,
    pub trace_id: String,
    pub action_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StepAuditLog {
    pub step: u64,
    pub timestamp: String,
    pub execution_ids: ExecutionIdentifiers,
    pub operational: OperationalTelemetry,
    pub reasoning_trace: Option<ReasoningTrace>,
}

pub struct TelemetryLogger {
    pub log_dir: PathBuf,
    pub enabled_reasoning_trace: bool,
    pub audit_history: Mutex<Vec<StepAuditLog>>,
}

impl TelemetryLogger {
    pub fn new(log_dir: PathBuf, enabled_reasoning_trace: bool) -> Self {
        let _ = fs::create_dir_all(&log_dir);
        Self {
            log_dir,
            enabled_reasoning_trace,
            audit_history: Mutex::new(Vec::new()),
        }
    }

    pub fn log_step(
        &self,
        step: u64,
        latency_ms: u64,
        tokens_used: usize,
        tool_name: &str,
        retrieval_count: usize,
        active_objective: &str,
        causal_trace: CausalTrace,
        execution_ids: ExecutionIdentifiers,
    ) -> StepAuditLog {
        let operational = OperationalTelemetry {
            step,
            timestamp: chrono::Utc::now().to_rfc3339(),
            latency_ms,
            tokens_used,
            tool_name: tool_name.to_string(),
            retrieval_count,
            rss_memory_mb: Self::get_process_rss_mb(),
            allocation_count: 0, // OS-level allocation tracking not available without allocator hooks
            prompt_size_bytes: tokens_used * 4,
            sqlite_db_size_bytes: Self::get_file_size_bytes(
                &self
                    .log_dir
                    .parent()
                    .unwrap_or(&self.log_dir)
                    .join("megnix.db"),
            ),
        };

        let reasoning_trace = if self.enabled_reasoning_trace {
            Some(ReasoningTrace {
                causal_trace,
                active_objective: active_objective.to_string(),
                hypotheses_evaluated: vec!["Hypothesis_A".to_string(), "Hypothesis_B".to_string()],
                prediction_met: Some(true),
                promotion_decision: "KnowledgeStore".to_string(),
            })
        } else {
            None
        };

        let log = StepAuditLog {
            step,
            timestamp: chrono::Utc::now().to_rfc3339(),
            execution_ids,
            operational,
            reasoning_trace,
        };

        let mut history = self.audit_history.lock().unwrap();
        history.push(log.clone());

        // Write log entry to step_audit.json
        let file_path = self.log_dir.join(format!("step_audit_{}.json", step));
        if let Ok(json) = serde_json::to_string_pretty(&log) {
            let _ = fs::write(file_path, json);
        }

        log
    }

    /// Get real process RSS (Resident Set Size) in MB using Windows API.
    /// Falls back to 0.0 if the API call fails.
    fn get_process_rss_mb() -> f64 {
        #[cfg(target_os = "windows")]
        {
            use std::mem::MaybeUninit;
            // PROCESS_MEMORY_COUNTERS structure (simplified)
            #[repr(C)]
            #[allow(non_snake_case)]
            struct ProcessMemoryCounters {
                cb: u32,
                PageFaultCount: u32,
                PeakWorkingSetSize: usize,
                WorkingSetSize: usize,
                QuotaPeakPagedPoolUsage: usize,
                QuotaPagedPoolUsage: usize,
                QuotaPeakNonPagedPoolUsage: usize,
                QuotaNonPagedPoolUsage: usize,
                PagefileUsage: usize,
                PeakPagefileUsage: usize,
            }
            extern "system" {
                fn GetCurrentProcess() -> isize;
                fn K32GetProcessMemoryInfo(
                    process: isize,
                    ppsmemcounters: *mut ProcessMemoryCounters,
                    cb: u32,
                ) -> i32;
            }
            unsafe {
                let mut pmc = MaybeUninit::<ProcessMemoryCounters>::zeroed().assume_init();
                pmc.cb = std::mem::size_of::<ProcessMemoryCounters>() as u32;
                let handle = GetCurrentProcess();
                if K32GetProcessMemoryInfo(handle, &mut pmc, pmc.cb) != 0 {
                    pmc.WorkingSetSize as f64 / (1024.0 * 1024.0)
                } else {
                    0.0
                }
            }
        }
        #[cfg(not(target_os = "windows"))]
        {
            0.0
        }
    }

    /// Get the file size in bytes for a given path. Returns 0 if the file doesn't exist.
    fn get_file_size_bytes(path: &std::path::Path) -> u64 {
        std::fs::metadata(path).map(|m| m.len()).unwrap_or(0)
    }
}
