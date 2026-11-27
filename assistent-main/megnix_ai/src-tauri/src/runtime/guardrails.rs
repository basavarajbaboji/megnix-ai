// src-tauri/src/runtime/guardrails.rs
// Code-Enforced Guardrails — replaces prompt-based reminders with deterministic checks.
//
// These guardrails are enforced by the Orchestrator in Rust code, not by
// injecting reminder text into LLM prompts. This eliminates the class of bugs
// where the LLM ignores or misinterprets prompt-based constraints.
//
// Guardrails include:
// - Maximum LLM turns per session
// - Maximum retries per step
// - Session timeout
// - Duplicate tool call detection
// - High-risk action approval requirements

use crate::policy::RiskClass;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

// ── Guardrail Configuration ─────────────────────────────────────────────────

/// Configuration for all code-enforced guardrails.
/// These values replace prompt-based reminders like "[REMINDER] no more <cmd>".
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GuardrailConfig {
    /// Maximum number of LLM reasoning turns per session.
    /// Prevents infinite reasoning loops. Default: 25.
    pub max_llm_turns: u32,

    /// Maximum retries per individual plan step before halting.
    /// Prevents retry storms on persistently failing operations. Default: 2.
    pub max_retries_per_step: u32,

    /// Hard session timeout in seconds.
    /// Prevents runaway sessions that consume resources indefinitely. Default: 300 (5 min).
    pub session_timeout_secs: u64,

    /// Maximum identical (tool_name, args_hash) pairs before detecting a loop.
    /// Prevents the agent from repeatedly calling the same tool with the same args. Default: 2.
    pub max_identical_tool_calls: u32,

    /// Risk classes that require user approval before execution.
    /// Default: [High, Critical].
    pub require_approval_for: Vec<RiskClass>,

    /// Whether to halt the session on the first step failure.
    /// If false, the orchestrator may retry or skip. Default: false.
    pub halt_on_first_failure: bool,
}

impl Default for GuardrailConfig {
    fn default() -> Self {
        Self {
            max_llm_turns: 25,
            max_retries_per_step: 2,
            session_timeout_secs: 300,
            max_identical_tool_calls: 2,
            require_approval_for: vec![RiskClass::High, RiskClass::Critical],
            halt_on_first_failure: false,
        }
    }
}

impl GuardrailConfig {
    /// Create a strict configuration for untrusted or high-risk sessions.
    pub fn strict() -> Self {
        Self {
            max_llm_turns: 10,
            max_retries_per_step: 1,
            session_timeout_secs: 120,
            max_identical_tool_calls: 1,
            require_approval_for: vec![RiskClass::Medium, RiskClass::High, RiskClass::Critical],
            halt_on_first_failure: true,
        }
    }

    /// Create a relaxed configuration for trusted or long-running sessions.
    pub fn relaxed() -> Self {
        Self {
            max_llm_turns: 50,
            max_retries_per_step: 3,
            session_timeout_secs: 600,
            max_identical_tool_calls: 3,
            require_approval_for: vec![RiskClass::Critical],
            halt_on_first_failure: false,
        }
    }
}

// ── Loop Detector ───────────────────────────────────────────────────────────

/// Tracks tool invocations to detect repeated calls with identical arguments.
/// Uses a hash of (tool_name, args) to count occurrences.
#[derive(Debug, Clone, Default)]
pub struct LoopDetector {
    /// Maps (tool_name, args_fingerprint) → invocation count
    call_counts: HashMap<(String, u64), u32>,
}

impl LoopDetector {
    pub fn new() -> Self {
        Self::default()
    }

    /// Record a tool invocation. Returns the count of identical calls seen so far.
    pub fn record_call(&mut self, tool_name: &str, args: &serde_json::Value) -> u32 {
        let fingerprint = Self::hash_args(args);
        let key = (tool_name.to_string(), fingerprint);
        let count = self.call_counts.entry(key).or_insert(0);
        *count += 1;
        *count
    }

    /// Check if a tool call would exceed the maximum identical calls limit.
    pub fn would_exceed(
        &self,
        tool_name: &str,
        args: &serde_json::Value,
        max_identical: u32,
    ) -> bool {
        let fingerprint = Self::hash_args(args);
        let key = (tool_name.to_string(), fingerprint);
        self.call_counts
            .get(&key)
            .map(|count| *count >= max_identical)
            .unwrap_or(false)
    }

    /// Reset all tracked calls.
    pub fn reset(&mut self) {
        self.call_counts.clear();
    }

    /// Get the total number of distinct tool call patterns seen.
    pub fn distinct_patterns(&self) -> usize {
        self.call_counts.len()
    }

    /// Compute a simple hash of JSON args for fingerprinting.
    /// Uses a stable string representation to avoid ordering issues.
    fn hash_args(args: &serde_json::Value) -> u64 {
        use std::hash::{Hash, Hasher};
        let canonical = serde_json::to_string(args).unwrap_or_default();
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        canonical.hash(&mut hasher);
        hasher.finish()
    }
}

// ── Retry Tracker ───────────────────────────────────────────────────────────

/// Tracks per-step retry counts.
#[derive(Debug, Clone, Default)]
pub struct RetryTracker {
    /// Maps step_id → retry count
    retries: HashMap<String, u32>,
}

impl RetryTracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// Record a retry for a step. Returns the total retry count.
    pub fn record_retry(&mut self, step_id: &str) -> u32 {
        let count = self.retries.entry(step_id.to_string()).or_insert(0);
        *count += 1;
        *count
    }

    /// Check if a step has exceeded its retry budget.
    pub fn is_exhausted(&self, step_id: &str, max_retries: u32) -> bool {
        self.retries
            .get(step_id)
            .map(|count| *count >= max_retries)
            .unwrap_or(false)
    }

    /// Get the retry count for a step.
    pub fn count(&self, step_id: &str) -> u32 {
        self.retries.get(step_id).copied().unwrap_or(0)
    }

    /// Reset all retry counts.
    pub fn reset(&mut self) {
        self.retries.clear();
    }
}

// ── Guardrail Verdict ───────────────────────────────────────────────────────

/// The outcome of a guardrail check.
#[derive(Debug, Clone, PartialEq)]
pub enum GuardrailVerdict {
    /// All guardrails pass — proceed with execution.
    Allow,
    /// A guardrail was triggered — the operation should be blocked or paused.
    Block(String),
    /// The operation requires user approval before proceeding.
    RequireApproval(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loop_detector_counts_identical_calls() {
        let mut detector = LoopDetector::new();
        let args = serde_json::json!({"path": "test.txt"});

        assert_eq!(detector.record_call("read_file", &args), 1);
        assert_eq!(detector.record_call("read_file", &args), 2);
        assert_eq!(detector.record_call("read_file", &args), 3);
    }

    #[test]
    fn loop_detector_distinguishes_different_args() {
        let mut detector = LoopDetector::new();

        detector.record_call("read_file", &serde_json::json!({"path": "a.txt"}));
        detector.record_call("read_file", &serde_json::json!({"path": "b.txt"}));

        assert_eq!(detector.distinct_patterns(), 2);
    }

    #[test]
    fn loop_detector_would_exceed_check() {
        let mut detector = LoopDetector::new();
        let args = serde_json::json!({"cmd": "ls"});

        detector.record_call("terminal", &args);
        detector.record_call("terminal", &args);

        assert!(detector.would_exceed("terminal", &args, 2));
        assert!(!detector.would_exceed("terminal", &args, 3));
    }

    #[test]
    fn retry_tracker_counts_retries() {
        let mut tracker = RetryTracker::new();

        assert_eq!(tracker.record_retry("step-1"), 1);
        assert_eq!(tracker.record_retry("step-1"), 2);
        assert_eq!(tracker.count("step-1"), 2);
        assert_eq!(tracker.count("step-2"), 0);
    }

    #[test]
    fn retry_tracker_exhaustion_check() {
        let mut tracker = RetryTracker::new();

        tracker.record_retry("step-1");
        tracker.record_retry("step-1");

        assert!(tracker.is_exhausted("step-1", 2));
        assert!(!tracker.is_exhausted("step-1", 3));
        assert!(!tracker.is_exhausted("step-2", 1));
    }

    #[test]
    fn guardrail_config_defaults_are_reasonable() {
        let config = GuardrailConfig::default();
        assert_eq!(config.max_llm_turns, 25);
        assert_eq!(config.max_retries_per_step, 2);
        assert_eq!(config.session_timeout_secs, 300);
        assert!(!config.halt_on_first_failure);
    }

    #[test]
    fn guardrail_config_strict_is_tighter() {
        let strict = GuardrailConfig::strict();
        let default = GuardrailConfig::default();

        assert!(strict.max_llm_turns < default.max_llm_turns);
        assert!(strict.session_timeout_secs < default.session_timeout_secs);
        assert!(strict.halt_on_first_failure);
    }
}
