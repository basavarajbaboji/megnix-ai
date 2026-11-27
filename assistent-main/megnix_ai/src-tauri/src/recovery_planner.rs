// src-tauri/src/recovery_planner.rs
// Multi-Strategy Autonomous Error Recovery Planner

use crate::actions::{Action, ActionCall, FileOp};
use crate::error_classifier::FailureType;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecoveryAction {
    /// Convert a failed cross-volume or permission-restricted Move into a Copy
    CopyThenDelete,
    /// Wait with exponential backoff and retry the transient operation (FileLocked, 429, 5xx)
    RetryDelay { delay_ms: u64 },
    /// When a Read/Replace fails due to PathMissing, automatically list the parent directory
    /// so the agent discovers the exact filename on disk instead of guessing blindly
    InferTarget,
    /// Force the planner to re-evaluate with enriched diagnostic context
    Replan,
    /// Unrecoverable security or auth block — abort immediately
    Abort,
}

pub fn suggest(failure: FailureType, action: &Action) -> RecoveryAction {
    match failure {
        FailureType::PermissionDenied => {
            if matches!(action, Action::FileSystemOp { op: FileOp::Move, .. }) {
                RecoveryAction::CopyThenDelete
            } else {
                RecoveryAction::Replan
            }
        }
        FailureType::FileLocked => RecoveryAction::RetryDelay { delay_ms: 600 },
        FailureType::PathMissing => {
            if matches!(
                action,
                Action::FileSystemOp {
                    op: FileOp::Read | FileOp::Replace | FileOp::Delete | FileOp::Move,
                    ..
                }
            ) {
                RecoveryAction::InferTarget
            } else {
                RecoveryAction::Replan
            }
        }
        FailureType::PlannerError => RecoveryAction::Replan,
        FailureType::SecurityBlock => RecoveryAction::Abort,
        FailureType::ProviderUnauthorized => RecoveryAction::Abort,
        FailureType::ProviderRateLimited => RecoveryAction::RetryDelay { delay_ms: 1500 },
        FailureType::ProviderAccessDenied => RecoveryAction::Abort,
        FailureType::ProviderDegraded => RecoveryAction::RetryDelay { delay_ms: 1000 },
        FailureType::ProviderNotFound => RecoveryAction::Replan,
        FailureType::Unknown => RecoveryAction::Replan,
    }
}

pub fn apply_recovery(call: ActionCall, strategy: RecoveryAction) -> Option<ActionCall> {
    match strategy {
        RecoveryAction::CopyThenDelete => {
            if let Action::FileSystemOp {
                op: FileOp::Move,
                path,
                target_path,
                content,
                scope,
                ..
            } = &call.action
            {
                Some(ActionCall {
                    action: Action::FileSystemOp {
                        op: FileOp::Copy,
                        path: path.clone(),
                        target_path: target_path.clone(),
                        content: content.clone(),
                        scope: scope.clone(),
                        start_line: None,
                        end_line: None,
                        target_content: None,
                        replacement_content: None,
                    },
                    id: format!("{}-recovery-copy", call.id),
                    category: call.category,
                    timestamp: chrono::Utc::now().timestamp(),
                    retry: call.retry,
                    auto_approve: call.auto_approve,
                    recovery_attempt: true,
                    is_confirmed: call.is_confirmed,
                })
            } else {
                None
            }
        }
        RecoveryAction::RetryDelay { .. } => {
            // Return the identical call marked as recovery_attempt = true;
            // retry_engine::run_with_recovery performs the async sleep before invoking executor.
            let mut retry_call = call;
            retry_call.id = format!("{}-retry", retry_call.id);
            retry_call.recovery_attempt = true;
            Some(retry_call)
        }
        RecoveryAction::InferTarget => {
            // When a file path is missing, automatically pivot to listing the parent directory
            // (or current workspace directory ".") so the LLM gets ground-truth filenames.
            if let Action::FileSystemOp { path, scope, .. } = &call.action {
                let parent_dir = Path::new(path)
                    .parent()
                    .and_then(|p| {
                        let s = p.to_string_lossy().to_string();
                        if s.trim().is_empty() {
                            None
                        } else {
                            Some(s)
                        }
                    })
                    .filter(|p| Path::new(p).exists())
                    .unwrap_or_else(|| ".".to_string());

                Some(ActionCall {
                    action: Action::FileSystemOp {
                        op: FileOp::List,
                        path: parent_dir,
                        target_path: None,
                        content: None,
                        scope: scope.clone(),
                        start_line: None,
                        end_line: None,
                        target_content: None,
                        replacement_content: None,
                    },
                    id: format!("{}-infer-target", call.id),
                    category: call.category,
                    timestamp: chrono::Utc::now().timestamp(),
                    retry: call.retry,
                    auto_approve: true,
                    recovery_attempt: true,
                    is_confirmed: true,
                })
            } else {
                None
            }
        }
        RecoveryAction::Replan | RecoveryAction::Abort => None,
    }
}
