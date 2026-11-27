// src-tauri/src/runtime/services/terminal.rs
// Terminal Service Wrapper.

use crate::actions::{Action, ActionCall, ActionCategory};
use crate::process_capability::CommandSource;
use crate::runtime::service_trait::{
    ServiceCapability, ServiceRequest, ServiceResponse, ToolService,
};
use async_trait::async_trait;

pub struct TerminalService;

#[async_trait]
impl ToolService for TerminalService {
    fn name(&self) -> &str {
        "terminal"
    }

    fn capabilities(&self) -> Vec<ServiceCapability> {
        vec![ServiceCapability::RunShell]
    }

    async fn execute(&self, request: ServiceRequest, app: tauri::AppHandle) -> ServiceResponse {
        let command = match request.args.get("command").and_then(|v| v.as_str()) {
            Some(cmd) => cmd.to_string(),
            None => {
                return ServiceResponse::err(
                    request.request_id,
                    "Missing required argument 'command'".to_string(),
                    "MISSING_ARGUMENT".to_string(),
                );
            }
        };

        let detached = request
            .args
            .get("detached")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);

        // Determine if we should use PowerShell or Bash based on system
        let action = if cfg!(windows) {
            Action::ExecutePowerShell { command, detached }
        } else {
            Action::ExecuteBash { command, detached }
        };

        let call = ActionCall {
            id: request.request_id.clone(),
            category: ActionCategory::Process,
            action,
            timestamp: chrono::Utc::now().timestamp_millis(),
            retry: None,
            auto_approve: true,
            is_confirmed: true,
            recovery_attempt: false,
        };

        // Dispatch via the secure pipeline
        match crate::dispatch::dispatch_action(call, CommandSource::Llm, app).await {
            Ok(result) => {
                let duration_ms = result.duration_ms;
                let mut resp = ServiceResponse {
                    request_id: result.id.clone(),
                    success: result.success,
                    message: result.message.clone(),
                    data: result.data.clone(),
                    error: result.error.clone(),
                    duration_ms,
                };
                if !result.success && resp.error.is_none() {
                    resp.error = Some(result.message);
                }
                resp
            }
            Err(e) => ServiceResponse::err(request.request_id, "Execution failed".to_string(), e),
        }
    }
}
