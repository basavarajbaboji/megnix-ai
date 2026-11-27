// src-tauri/src/runtime/timeouts.rs
use std::time::Duration;

pub struct TimeoutEnforcer {
    pub retrieval_timeout: Duration,
    pub tool_execution_timeout: Duration,
    pub queue_wait_timeout: Duration,
    pub speculative_verification_timeout: Duration,
}

impl Default for TimeoutEnforcer {
    fn default() -> Self {
        Self {
            retrieval_timeout: Duration::from_millis(5000), // 5s limit
            tool_execution_timeout: Duration::from_millis(30000), // 30s limit
            queue_wait_timeout: Duration::from_millis(15000), // 15s limit
            speculative_verification_timeout: Duration::from_millis(2000), // 2s limit
        }
    }
}

impl TimeoutEnforcer {
    /// Audits if a timing duration has breached the timeout threshold (Fix 14).
    pub fn is_timed_out(&self, duration: Duration, operation_type: &str) -> bool {
        let limit = match operation_type {
            "retrieval" => self.retrieval_timeout,
            "tool" => self.tool_execution_timeout,
            "queue" => self.queue_wait_timeout,
            "speculative" => self.speculative_verification_timeout,
            _ => Duration::from_millis(10000), // 10s default
        };

        if duration >= limit {
            println!(
                "[TIMEOUT_ENFORCER] Hard timeout hit on operation '{}' ({}ms >= {}ms). Truncating execution.", 
                operation_type, duration.as_millis(), limit.as_millis()
            );
            true
        } else {
            false
        }
    }
}
