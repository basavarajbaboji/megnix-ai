// src-tauri/src/worker.rs
// Hardened Parallel Sub-Agent Worker with Autonomous Recovery, Sliding-Window Compaction & KV-Cache Retention

use crate::actions::WorkerTask;
use crate::agent::iteration_guard::{EscalationLevel, IterationProgressGuard};
use crate::model_registry::ModelInfo;
use crate::multi_send;
use futures::StreamExt;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkerResult {
    pub swarm_id: String,
    pub task_id: String,
    pub status: String,
    pub objective: String,   // The sub-task objective description
    pub report_version: u32, // Version of the report schema (defaults to 1)
    pub report: String,      // The structured technical report
    pub result: String,      // Backward compatibility (mapped to report)
    pub tokens: u32,
    pub model: String,
}

pub struct TaskWorker;

impl TaskWorker {
    /// Sandboxes the sub-agent into an isolated `System Prompt` while retaining:
    /// 1. Immutable Tier 0 system prompt across all steps (preventing Step-1 task amnesia & preserving KV-cache)
    /// 2. Autonomous self-healing via `retry_engine::run_with_recovery` (`InferTarget`, `RetryDelay`, `CopyThenDelete`)
    /// 3. `IterationProgressGuard` loop protection + sliding-window compaction for 100-step worker endurance
    pub async fn run(
        client: Client,
        task: WorkerTask,
        model: ModelInfo,
        app: AppHandle,
        swarm_id: String,
    ) -> WorkerResult {
        println!(
            "[WORKER] Spawning Isolated Agent: {} -> {}",
            model.display_name, task.task_id
        );

        let system_prompt = format!(
            "{}\n\n## Assigned Task\n{}\n",
            crate::prompt_loader::load_prompt(
                "worker_prompt.md",
                "You are a bounded sub-agent. Focus only on the assigned sub-task. Return precise results."
            ),
            task.sub_task
        );

        let mut messages = vec![
            crate::Message {
                role: "system".to_string(),
                content: system_prompt,
                images: None,
            },
            crate::Message {
                role: "user".to_string(),
                content: format!(
                    "Execute assigned sub-task now:\n{}",
                    task.sub_task
                ),
                images: None,
            },
        ];

        let executor = crate::executor_registry::EXECUTOR_REGISTRY.get_or_create(&task.task_id);
        let _guard = crate::executor_registry::ExecutorGuard::new(task.task_id.clone());
        let mut progress_guard = IterationProgressGuard::new();

        let max_steps = 100;
        let mut final_saved_response = String::new();

        for _step in 0..max_steps {
            // Check cancellation token
            if executor.cancel_token.is_cancelled() {
                println!("[WORKER-{}] Task cancelled.", task.task_id);
                return WorkerResult {
                    swarm_id: swarm_id.clone(),
                    task_id: task.task_id.clone(),
                    status: "cancelled".to_string(),
                    objective: task.sub_task.clone(),
                    report_version: 1,
                    report: "Task execution was cancelled by user.".to_string(),
                    result: "Task execution was cancelled by user.".to_string(),
                    tokens: executor
                        .total_tokens
                        .load(std::sync::atomic::Ordering::SeqCst)
                        as u32,
                    model: model.display_name.clone(),
                };
            }

            // Increment steps
            executor
                .step_count
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            executor.update_activity();

            // At step 50, emit warning event, but do not block
            if executor
                .step_count
                .load(std::sync::atomic::Ordering::SeqCst)
                == 50
            {
                let _ = app.emit(
                    "agent-step-warning",
                    serde_json::json!({
                        "executor_id": executor.id.clone(),
                        "steps": 50,
                        "message": format!("Worker agent {} has executed 50 steps.", task.task_id)
                    }),
                );
            }

            // Build sliding-window compacted messages while keeping Tier 0 `system` prompt intact!
            // Keeping `messages[0]` (system) on every step preserves the assigned task AND 100% of the LLM prefix KV-cache.
            let total_len = messages.len();
            let full_fidelity_cutoff = total_len.saturating_sub(8);
            let current_messages: Vec<crate::Message> = messages
                .iter()
                .enumerate()
                .map(|(idx, m)| {
                    if idx >= 2 && idx < full_fidelity_cutoff && m.role == "user" && m.content.len() > 700 {
                        crate::Message {
                            role: m.role.clone(),
                            content: format!(
                                "{}...[older worker step compacted]",
                                crate::safe_truncate_str(&m.content, 600)
                            ),
                            images: m.images.clone(),
                        }
                    } else {
                        m.clone()
                    }
                })
                .collect();

            // Call the model
            let mut stream = multi_send::send_with_provider(
                client.clone(),
                model.id.clone(),
                model.provider.clone(),
                current_messages,
            );

            let mut buffered_output = String::new();
            while let Some(chunk) = stream.next().await {
                if let Ok(content) = chunk {
                    buffered_output.push_str(&content);
                }
            }

            // Estimate tokens from this completion
            let prompt_len: usize = messages
                .iter()
                .map(|m| m.content.split_whitespace().count())
                .sum();
            let comp_len = buffered_output.split_whitespace().count();
            let estimated_prompt_tokens = prompt_len + 50;
            let estimated_comp_tokens = comp_len + 20;
            let estimated_total_tokens = estimated_prompt_tokens + estimated_comp_tokens;

            // Update executor telemetry
            executor
                .prompt_tokens
                .fetch_add(estimated_prompt_tokens, std::sync::atomic::Ordering::SeqCst);
            executor
                .completion_tokens
                .fetch_add(estimated_comp_tokens, std::sync::atomic::Ordering::SeqCst);
            executor
                .total_tokens
                .fetch_add(estimated_total_tokens, std::sync::atomic::Ordering::SeqCst);

            // Record response
            final_saved_response = buffered_output.clone();

            // Append assistant's response to conversation history
            messages.push(crate::Message {
                role: "assistant".to_string(),
                content: buffered_output.clone(),
                images: None,
            });

            // Parse response for commands via AgentProcessor::detect_commands
            let commands = crate::agent::AgentProcessor::detect_commands(&buffered_output);

            if commands.is_empty() {
                println!(
                    "[WORKER-{}] No more commands found. Exiting loop.",
                    task.task_id
                );
                break;
            }

            // Execute commands sequentially with deterministic self-healing recovery (`run_with_recovery`)
            let mut results = Vec::new();
            let mut last_tool_name = String::new();
            let mut highest_escalation = EscalationLevel::Normal;

            for cmd in commands {
                if executor.cancel_token.is_cancelled() {
                    break;
                }

                let action_call_res =
                    serde_json::from_value::<crate::actions::Action>(cmd.args.clone());
                match action_call_res {
                    Ok(action) => {
                        if matches!(
                            action,
                            crate::actions::Action::SpawnWorkers { .. }
                                | crate::actions::Action::SpawnWorkerTask { .. }
                        ) {
                            results.push(crate::actions::ActionResult::error(
                                cmd.id.clone(),
                                "Security Policy Violation: Sub-agents are explicitly forbidden from spawning recursive swarms.".to_string(),
                                None,
                            ));
                            continue;
                        }

                        let call = crate::actions::ActionCall {
                            id: cmd.id.clone(),
                            category: crate::actions::ActionCategory::System,
                            action,
                            timestamp: chrono::Utc::now().timestamp(),
                            retry: None,
                            auto_approve: true,
                            is_confirmed: true,
                            recovery_attempt: false,
                        };

                        // Route through retry_engine::run_with_recovery so missing paths trigger InferTarget
                        // (auto-listing the parent directory) and locked files trigger backoff retries!
                        let exec_clone = executor.clone();
                        let app_clone = app.clone();
                        let res = crate::retry_engine::run_with_recovery(call, |c| {
                            let exec_inner = exec_clone.clone();
                            let app_inner = app_clone.clone();
                            async move { exec_inner.execute(c, app_inner).await }
                        })
                        .await;

                        last_tool_name = cmd.name.clone();
                        let lvl = progress_guard.record_action_execution(&cmd.name, &cmd.args, &res);
                        if lvl > highest_escalation {
                            highest_escalation = lvl;
                        }
                        results.push(res);
                    }
                    Err(e) => {
                        eprintln!("[WORKER-{}] Failed to parse action: {}", task.task_id, e);
                        results.push(crate::actions::ActionResult::error(
                            cmd.id.clone(),
                            format!("Invalid command parameters: {}", e),
                            Some(e.to_string()),
                        ));
                    }
                }
            }

            if highest_escalation == EscalationLevel::GracefulHalt {
                println!(
                    "[WORKER-{}] Progress guard triggered GracefulHalt. Breaking loop for final report.",
                    task.task_id
                );
                break;
            }

            // Format results as user feedback for the next loop
            let mut feedback_parts = Vec::new();
            for res in &results {
                let status_str = if res.success { "SUCCESS" } else { "FAILED" };
                let data_str = res
                    .data
                    .as_ref()
                    .map(|d| serde_json::to_string(d).unwrap_or_default())
                    .unwrap_or_default();
                let err_str = res.error.as_ref().cloned().unwrap_or_default();
                let recovery_note = match (&res.classification, &res.suggested_fix) {
                    (Some(cls), Some(fix)) => format!("Recovery Diagnostics: class={}, strategy={}\n", cls, fix),
                    _ => String::new(),
                };
                feedback_parts.push(format!(
                    "Command ID: {}\nStatus: {}\nMessage: {}\n{}Data: {}\nError: {}\n",
                    res.id, status_str, res.message, recovery_note, data_str, err_str
                ));
            }

            let nudge = if highest_escalation >= EscalationLevel::RecoveryNudge {
                format!("\n\n{}", progress_guard.build_nudge_prompt(&last_tool_name))
            } else {
                String::new()
            };

            let system_feedback = format!(
                "System Action Results:\n{}\n\nUse these results to determine if your sub-task is completed or if further action is needed.{}",
                feedback_parts.join("\n---\n"),
                nudge
            );

            messages.push(crate::Message {
                role: "user".to_string(),
                content: system_feedback,
                images: None,
            });
        }

        // Final technical summary pass: append as a "user" turn while keeping messages[0] ("system")
        // so strict user/assistant role alternation is preserved for Anthropic, Gemini, and OpenAI.
        messages.push(crate::Message {
            role: "user".to_string(),
            content: "Compile a clean, structured report containing ONLY the final result and key findings of your sub-task for the parent coordinator LLM. Do NOT include intermediate command outputs, step-by-step logs, or <cmd> tags. Keep it compact, structural, and focused strictly on the final outcome and conclusions.".to_string(),
            images: None,
        });

        let mut stream = multi_send::send_with_provider(
            client.clone(),
            model.id.clone(),
            model.provider.clone(),
            messages,
        );

        let mut report_output = String::new();
        while let Some(chunk) = stream.next().await {
            if let Ok(content) = chunk {
                report_output.push_str(&content);
            }
        }

        let final_report = if report_output.trim().is_empty() {
            final_saved_response.trim().to_string()
        } else {
            report_output.trim().to_string()
        };

        let total_tokens_used = executor
            .total_tokens
            .load(std::sync::atomic::Ordering::SeqCst) as u32;

        WorkerResult {
            swarm_id,
            task_id: task.task_id,
            status: "success".to_string(),
            objective: task.sub_task.clone(),
            report_version: 1,
            report: final_report.clone(),
            result: final_report,
            tokens: total_tokens_used,
            model: model.display_name,
        }
    }
}
