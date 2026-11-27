// src-tauri/src/retry_engine.rs
// Autonomous Self-Healing Execution Wrapper with Backoff & Diagnostic Enrichment

use crate::actions::{ActionCall, ActionResult};
use crate::error_classifier;
use crate::recovery_planner::{self, RecoveryAction};
use std::future::Future;
use std::time::Duration;

pub async fn run_with_recovery<F, Fut>(call: ActionCall, executor: F) -> ActionResult
where
    F: Fn(ActionCall) -> Fut,
    Fut: Future<Output = ActionResult>,
{
    // First attempt
    let result = executor(call.clone()).await;

    // If successful OR it was already a recovery attempt, don't retry/recover
    if result.success || call.recovery_attempt {
        return result;
    }

    // Diagnostic Layer: Classify the error from both message and error fields
    let combined_err = match &result.error {
        Some(err) if !err.is_empty() => format!("{} | {}", result.message, err),
        _ => result.message.clone(),
    };
    let failure = error_classifier::classify(&combined_err);

    // Strategy Layer: Suggest a recovery action
    let strategy = recovery_planner::suggest(failure, &call.action);

    println!(
        "[RECOVERY] Failure: {:?}. Strategy: {:?}. Attempting autonomous recovery...",
        failure, strategy
    );

    // If strategy specifies a backoff delay (e.g. FileLocked, RateLimited, ProviderDegraded), sleep first
    if let RecoveryAction::RetryDelay { delay_ms } = strategy {
        tokio::time::sleep(Duration::from_millis(delay_ms)).await;
    }

    // Attempt recovery if an actionable recovery call exists
    if let Some(recovery_call) = recovery_planner::apply_recovery(call, strategy) {
        let mut recovered_result = executor(recovery_call).await;

        // If InferTarget succeeded in listing the parent directory, mark success=false so the LLM
        // knows the original Read/Replace still needs to be re-issued using the discovered path!
        if strategy == RecoveryAction::InferTarget && recovered_result.success {
            recovered_result.success = false;
            recovered_result.message = format!(
                "Original path was not found ({}). Auto-listed parent directory so you can pick the exact existing filename: {}",
                result.message, recovered_result.message
            );
        }

        // Enrich result with diagnostic info
        recovered_result.recovered = recovered_result.success;
        recovered_result.retry_count = 1;
        recovered_result.classification = Some(format!("{:?}", failure));
        recovered_result.suggested_fix = Some(format!("{:?}", strategy));
        recovered_result.initial_error = Some(result.message);

        recovered_result
    } else {
        // No automatic call rewrite available; return original error enriched with classification & strategy
        let mut final_res = result;
        final_res.classification = Some(format!("{:?}", failure));
        final_res.suggested_fix = Some(format!("{:?}", strategy));
        final_res
    }
}
