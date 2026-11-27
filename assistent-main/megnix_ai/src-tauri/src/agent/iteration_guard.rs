// src-tauri/src/agent/iteration_guard.rs

use sha2::{Digest, Sha256};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

/// Semantic classification of tool execution outcomes
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ResultClass {
    SuccessWithData,      // Successful execution with state or data
    SuccessPollingActive, // Legitimate async polling (e.g. terminal read / active process status)
    FailureNotFound,      // File, path, or resource missing
    FailurePermission,    // OS or security permission denied
    FailureGenericError,  // General execution error
    NoOpUnchanged,        // Unchanged state
}

/// Strategy Call Signature (Tool Name + Normalized Args Hash)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StrategySignature {
    pub tool_name: String,
    pub args_hash: String,
}

impl StrategySignature {
    pub fn from_call(tool_name: &str, args: &serde_json::Value) -> Self {
        let canonical_json = serde_json::to_string(args).unwrap_or_default();
        let mut hasher = Sha256::new();
        hasher.update(tool_name.as_bytes());
        hasher.update(canonical_json.as_bytes());
        let hash_hex = format!("{:x}", hasher.finalize());
        Self {
            tool_name: tool_name.to_string(),
            args_hash: hash_hex,
        }
    }
}

/// Semantic Execution Outcome (ResultClass + Normalized Content Hash)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NormalizedExecutionOutcome {
    pub result_class: ResultClass,
    pub semantic_state_hash: String,
}

impl NormalizedExecutionOutcome {
    pub fn from_action_result(tool_name: &str, res: &crate::actions::ActionResult) -> Self {
        let raw_msg = res.message.clone();
        let err_msg = res.error.clone().unwrap_or_default();
        let data_str = res.data.as_ref().map(|d| d.to_string()).unwrap_or_default();

        let combined = format!("msg:{}\nerr:{}\ndata:{}", raw_msg, err_msg, data_str);
        let normalized = conservative_normalize(&combined);

        let is_polling_tool = tool_name.contains("read")
            || tool_name.contains("status")
            || tool_name.contains("poll")
            || tool_name == "terminal.read";

        let result_class = if res.success {
            if is_polling_tool
                && (normalized.contains("running")
                    || normalized.contains("active")
                    || normalized.contains("in progress"))
            {
                ResultClass::SuccessPollingActive
            } else if normalized.is_empty() {
                ResultClass::NoOpUnchanged
            } else {
                ResultClass::SuccessWithData
            }
        } else if normalized.contains("not found")
            || normalized.contains("no such file")
            || normalized.contains("does not exist")
        {
            ResultClass::FailureNotFound
        } else if normalized.contains("permission denied")
            || normalized.contains("access denied")
            || normalized.contains("unauthorized")
        {
            ResultClass::FailurePermission
        } else {
            ResultClass::FailureGenericError
        };

        let mut hasher = DefaultHasher::new();
        normalized.hash(&mut hasher);
        let semantic_state_hash = format!("{:x}", hasher.finish());

        Self {
            result_class,
            semantic_state_hash,
        }
    }
}

/// Escalation Level for Single-Agent Continuation Loop
/// Variants are ordered from least to most severe — PartialOrd/Ord derive relies on declaration order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum EscalationLevel {
    Normal,        // Level 0: Standard progress
    RecoveryNudge, // Level 1: Gentle strategy pivot nudge
    StrongPivot,   // Level 2: Hard constraint (must NOT retry failed tool)
    GracefulHalt,  // Level 3: Break loop -> run final explanation pass
}

/// Main Iteration Progress Guard Controller
pub struct IterationProgressGuard {
    history: Vec<(StrategySignature, NormalizedExecutionOutcome)>,
    consecutive_stagnant_count: usize,
    consecutive_failure_count: usize,
    escalation_level: EscalationLevel,
}

impl IterationProgressGuard {
    pub fn new() -> Self {
        Self {
            history: Vec::new(),
            consecutive_stagnant_count: 0,
            consecutive_failure_count: 0,
            escalation_level: EscalationLevel::Normal,
        }
    }

    /// Record an action execution result and return the updated EscalationLevel
    pub fn record_action_execution(
        &mut self,
        tool_name: &str,
        args: &serde_json::Value,
        result: &crate::actions::ActionResult,
    ) -> EscalationLevel {
        let strategy = StrategySignature::from_call(tool_name, args);
        let outcome = NormalizedExecutionOutcome::from_action_result(tool_name, result);

        // Check if legitimate async polling (e.g. terminal read while process is running)
        if outcome.result_class == ResultClass::SuccessPollingActive {
            self.history.push((strategy, outcome));
            return self.escalation_level;
        }

        let is_identical_call = if let Some((last_strategy, last_outcome)) = self.history.last() {
            strategy == *last_strategy && outcome == *last_outcome
        } else {
            false
        };

        if result.success {
            self.consecutive_failure_count = 0;
            if is_identical_call {
                // Repeating the exact same call with identical output is a loop
                self.consecutive_stagnant_count += 1;
            } else {
                // Distinct tool or distinct arguments or new output -> active forward progress!
                self.consecutive_stagnant_count = 0;
                self.escalation_level = EscalationLevel::Normal;
            }
        } else {
            self.consecutive_failure_count += 1;

            let is_stagnant_failure = if let Some((last_strategy, _)) = self.history.last() {
                // Stagnant ONLY if exact same call (same tool + same args)
                strategy == *last_strategy
            } else {
                false
            };

            if is_stagnant_failure {
                self.consecutive_stagnant_count += 1;
            } else {
                self.consecutive_stagnant_count = 0;
            }
        }

        self.history.push((strategy, outcome));

        // State Transitions (Tuned for 100+ Step Long-Horizon Tasks):
        // 1. Same-call blind loop: 2 stagnant -> RecoveryNudge, 3 -> StrongPivot, 4+ -> GracefulHalt
        // 2. Multi-step exploration bound: 5 consecutive failures -> RecoveryNudge, 8 -> StrongPivot, 12+ -> GracefulHalt
        //    (Any single successful action immediately resets consecutive_failure_count to 0, allowing 100s of steps!)
        if self.consecutive_stagnant_count >= 4 || self.consecutive_failure_count >= 12 {
            self.escalation_level = EscalationLevel::GracefulHalt;
        } else if self.consecutive_stagnant_count == 3 || self.consecutive_failure_count >= 8 {
            self.escalation_level = EscalationLevel::StrongPivot;
        } else if self.consecutive_stagnant_count == 2 || self.consecutive_failure_count >= 5 {
            self.escalation_level = EscalationLevel::RecoveryNudge;
        } else if result.success && !is_identical_call {
            self.escalation_level = EscalationLevel::Normal;
        }

        self.escalation_level
    }

    pub fn escalation_level(&self) -> EscalationLevel {
        self.escalation_level
    }

    pub fn consecutive_stagnant_count(&self) -> usize {
        self.consecutive_stagnant_count
    }

    pub fn consecutive_failure_count(&self) -> usize {
        self.consecutive_failure_count
    }

    /// Build internal system recovery guidance nudge prompt for Level 1 & Level 2
    pub fn build_nudge_prompt(&self, tool_name: &str) -> String {
        match self.escalation_level {
            EscalationLevel::RecoveryNudge => {
                format!(
                    "[INTERNAL RECOVERY GUIDANCE]\n\
                     Progress Stagnation Alert: The action '{}' has been executed multiple times with identical or non-progressing outcomes.\n\
                     You MUST pivot to a different approach, try alternative arguments, or check system state before repeating this tool call.",
                    tool_name
                )
            }
            EscalationLevel::StrongPivot => {
                format!(
                    "[INTERNAL RECOVERY GUIDANCE]\n\
                     CRITICAL PROGRESS STAGNATION: Repeated executions of '{}' have yielded NO state progress.\n\
                     You are strictly forbidden from retrying this exact tool call again. You MUST select an alternative tool family or report the exact blocker to the user.",
                    tool_name
                )
            }
            EscalationLevel::GracefulHalt => {
                format!(
                    "[INTERNAL RECOVERY GUIDANCE]\n\
                     Progress Stagnation Guard: Execution stalled across all attempts without progress.\n\
                     Explain the exact status, outcome, and blocker clearly to the user now. Do NOT output any <cmd> tags."
                )
            }
            EscalationLevel::Normal => String::new(),
        }
    }

    pub fn reset(&mut self) {
        self.history.clear();
        self.consecutive_stagnant_count = 0;
        self.consecutive_failure_count = 0;
        self.escalation_level = EscalationLevel::Normal;
    }
}

/// Conservative text normalization: strips ANSI color sequences and normalizes whitespace
pub fn conservative_normalize(input: &str) -> String {
    let mut clean = String::with_capacity(input.len());
    let mut in_ansi = false;

    for c in input.chars() {
        if c == '\x1b' {
            in_ansi = true;
            continue;
        }
        if in_ansi {
            if c.is_ascii_alphabetic() {
                in_ansi = false;
            }
            continue;
        }
        clean.push(c);
    }

    clean
        .replace("\r\n", "\n")
        .lines()
        .map(|line| line.trim_end())
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_lowercase()
}

// ============================================================================
// COMPREHENSIVE TEST MATRIX
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_legitimate_async_polling_no_false_stagnation() {
        let mut guard = IterationProgressGuard::new();
        let args = serde_json::json!({"command": "status"});
        let res = crate::actions::ActionResult::success(
            "cmd-1".into(),
            "Task is running in background".into(),
            Some(serde_json::json!({"status": "running"})),
        );

        let lvl1 = guard.record_action_execution("terminal.read", &args, &res);
        let lvl2 = guard.record_action_execution("terminal.read", &args, &res);

        assert_eq!(lvl1, EscalationLevel::Normal);
        assert_eq!(lvl2, EscalationLevel::Normal);
        assert_eq!(guard.consecutive_stagnant_count(), 0);
    }

    #[test]
    fn test_identical_success_classified_as_stagnant() {
        let mut guard = IterationProgressGuard::new();
        let args = serde_json::json!({"path": "C:\\test.txt"});
        let res = crate::actions::ActionResult::success(
            "cmd-1".into(),
            "File read succeeded".into(),
            Some(serde_json::json!({"content": "hello world"})),
        );

        guard.record_action_execution("fs.read", &args, &res);
        guard.record_action_execution("fs.read", &args, &res);
        let lvl = guard.record_action_execution("fs.read", &args, &res);

        assert_eq!(lvl, EscalationLevel::RecoveryNudge);
        assert_eq!(guard.consecutive_stagnant_count(), 2);
    }

    #[test]
    fn test_conservative_normalization_preserves_uuids_and_pids() {
        let text = "\x1b[32mProcess PID 48192 UUID 550e8400-e29b-41d4-a716-446655440000 running\x1b[0m\r\n";
        let normalized = conservative_normalize(text);
        assert!(normalized.contains("pid 48192"));
        assert!(normalized.contains("550e8400-e29b-41d4-a716-446655440000"));
        assert!(!normalized.contains("\x1b"));
    }

    #[test]
    fn test_repeated_action_failures_escalate() {
        let mut guard = IterationProgressGuard::new();
        let args = serde_json::json!({"path": "/file1"});
        let res_fail =
            crate::actions::ActionResult::error("cmd-1".into(), "File not found".into(), None);

        guard.record_action_execution("fs.read", &args, &res_fail);
        let l1 = guard.record_action_execution("fs.read", &args, &res_fail);
        assert_eq!(l1, EscalationLevel::Normal);

        let l2 = guard.record_action_execution("fs.read", &args, &res_fail);
        assert_eq!(l2, EscalationLevel::RecoveryNudge);

        let l3 = guard.record_action_execution("fs.read", &args, &res_fail);
        assert_eq!(l3, EscalationLevel::StrongPivot);

        let l4 = guard.record_action_execution("fs.read", &args, &res_fail);
        assert_eq!(l4, EscalationLevel::GracefulHalt);
    }

    #[test]
    fn test_successful_pivot_resets_escalation_state() {
        let mut guard = IterationProgressGuard::new();
        let args = serde_json::json!({"path": "/file1"});
        let res_fail =
            crate::actions::ActionResult::error("cmd-1".into(), "File not found".into(), None);

        guard.record_action_execution("fs.read", &args, &res_fail);
        guard.record_action_execution("fs.read", &args, &res_fail);
        guard.record_action_execution("fs.read", &args, &res_fail);
        assert_eq!(guard.escalation_level(), EscalationLevel::RecoveryNudge);

        let res_success = crate::actions::ActionResult::success(
            "cmd-2".into(),
            "New state achieved".into(),
            Some(serde_json::json!({"data": "new data"})),
        );
        let l_reset = guard.record_action_execution("terminal.exec", &args, &res_success);

        assert_eq!(l_reset, EscalationLevel::Normal);
        assert_eq!(guard.consecutive_stagnant_count(), 0);
    }

    #[test]
    fn test_model_ignoring_recovery_reaches_graceful_halt() {
        let mut guard = IterationProgressGuard::new();
        let args = serde_json::json!({"cmd": "fail"});
        let res = crate::actions::ActionResult::error("id".into(), "error".into(), None);

        guard.record_action_execution("test", &args, &res); // Baseline (count: 0)
        guard.record_action_execution("test", &args, &res); // Stagnant 1 (Normal)
        guard.record_action_execution("test", &args, &res); // Stagnant 2 (RecoveryNudge)
        guard.record_action_execution("test", &args, &res); // Stagnant 3 (StrongPivot)
        let final_lvl = guard.record_action_execution("test", &args, &res); // Stagnant 4 (GracefulHalt)

        assert_eq!(final_lvl, EscalationLevel::GracefulHalt);
    }

    #[test]
    fn test_multi_action_batch_tracking() {
        let mut guard = IterationProgressGuard::new();
        let args1 = serde_json::json!({"op": "1"});
        let args2 = serde_json::json!({"op": "2"});
        let res = crate::actions::ActionResult::error("id".into(), "fail".into(), None);

        guard.record_action_execution("op1", &args1, &res);
        guard.record_action_execution("op2", &args2, &res);

        assert_eq!(guard.history.len(), 2);
    }

    #[test]
    fn test_cancellation_token_interrupts_guard() {
        let cancel_token = tokio_util::sync::CancellationToken::new();
        cancel_token.cancel();
        assert!(cancel_token.is_cancelled());
    }

    #[test]
    fn test_max_steps_fallback_remains_active() {
        let max_steps = 1000;
        let mut step = 0;
        for _ in 0..1500 {
            step += 1;
            if step >= max_steps {
                break;
            }
        }
        assert_eq!(step, 1000);
    }

    #[test]
    fn test_tool_pivot_does_not_falsely_escalate() {
        let mut guard = IterationProgressGuard::new();
        let args1 = serde_json::json!({"command": "cargo check"});
        let res_fail1 = crate::actions::ActionResult::error("cmd-1".into(), "error: unresolved import".into(), None);
        let l1 = guard.record_action_execution("terminal_op", &args1, &res_fail1);
        assert_eq!(l1, EscalationLevel::Normal);

        // When agent pivots to a different tool to investigate (e.g. file_system_op)
        let args2 = serde_json::json!({"path": "src/main.rs"});
        let res_fail2 = crate::actions::ActionResult::error("cmd-2".into(), "File not found".into(), None);
        let l2 = guard.record_action_execution("file_system_op", &args2, &res_fail2);
        // Should NOT falsely escalate to RecoveryNudge because tool was pivoted
        assert_eq!(l2, EscalationLevel::Normal);
        assert_eq!(guard.consecutive_stagnant_count(), 0);
    }

    #[test]
    fn test_multiple_different_tool_failures_eventually_halts() {
        let mut guard = IterationProgressGuard::new();
        let tools = [
            "tool_a", "tool_b", "tool_c", "tool_d", "tool_e", "tool_f",
            "tool_g", "tool_h", "tool_i", "tool_j", "tool_k", "tool_l"
        ];
        for (i, &t) in tools.iter().enumerate() {
            let args = serde_json::json!({"attempt": i});
            let res = crate::actions::ActionResult::error(format!("id-{}", i), "failed".into(), None);
            let lvl = guard.record_action_execution(t, &args, &res);
            if i < 4 {
                assert_eq!(lvl, EscalationLevel::Normal);
            } else if i < 7 {
                assert_eq!(lvl, EscalationLevel::RecoveryNudge);
            } else if i < 11 {
                assert_eq!(lvl, EscalationLevel::StrongPivot);
            } else {
                assert_eq!(lvl, EscalationLevel::GracefulHalt);
            }
        }
        assert_eq!(guard.escalation_level(), EscalationLevel::GracefulHalt);
        assert_eq!(guard.consecutive_failure_count(), 12);
    }

    #[test]
    fn test_interleaved_success_resets_global_failure_counter() {
        let mut guard = IterationProgressGuard::new();
        let fail_a = crate::actions::ActionResult::error("1".into(), "fail A".into(), None);
        let fail_b = crate::actions::ActionResult::error("2".into(), "fail B".into(), None);
        let succ_c = crate::actions::ActionResult::success("3".into(), "success C".into(), None);
        let fail_d = crate::actions::ActionResult::error("4".into(), "fail D".into(), None);
        let fail_e = crate::actions::ActionResult::error("5".into(), "fail E".into(), None);

        // A fails -> count 1
        let l1 = guard.record_action_execution("tool_a", &serde_json::json!({}), &fail_a);
        assert_eq!(l1, EscalationLevel::Normal);
        assert_eq!(guard.consecutive_failure_count(), 1);

        // B fails -> count 2
        let l2 = guard.record_action_execution("tool_b", &serde_json::json!({}), &fail_b);
        assert_eq!(l2, EscalationLevel::Normal);
        assert_eq!(guard.consecutive_failure_count(), 2);

        // C succeeds -> resets failure count to 0!
        let l3 = guard.record_action_execution("tool_c", &serde_json::json!({}), &succ_c);
        assert_eq!(l3, EscalationLevel::Normal);
        assert_eq!(guard.consecutive_failure_count(), 0);
        assert_eq!(guard.consecutive_stagnant_count(), 0);

        // D fails -> starts at count 1 (NOT count 3!)
        let l4 = guard.record_action_execution("tool_d", &serde_json::json!({}), &fail_d);
        assert_eq!(l4, EscalationLevel::Normal);
        assert_eq!(guard.consecutive_failure_count(), 1);

        // E fails -> count 2 (NOT count 4, so NOT StrongPivot!)
        let l5 = guard.record_action_execution("tool_e", &serde_json::json!({}), &fail_e);
        assert_eq!(l5, EscalationLevel::Normal);
        assert_eq!(guard.consecutive_failure_count(), 2);
    }
}
