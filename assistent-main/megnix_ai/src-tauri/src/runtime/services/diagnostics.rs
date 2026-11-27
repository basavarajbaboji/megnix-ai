// src-tauri/src/runtime/services/diagnostics.rs
// Diagnostics Service Wrapper.

use crate::actions::{Action, ActionCall, ActionCategory};
use crate::process_capability::CommandSource;
use crate::runtime::service_trait::{
    ServiceCapability, ServiceRequest, ServiceResponse, ToolService,
};
use async_trait::async_trait;

pub struct DiagnosticsService;

#[async_trait]
impl ToolService for DiagnosticsService {
    fn name(&self) -> &str {
        "diagnostics"
    }

    fn capabilities(&self) -> Vec<ServiceCapability> {
        vec![ServiceCapability::Diagnostics]
    }

    async fn execute(&self, request: ServiceRequest, app: tauri::AppHandle) -> ServiceResponse {
        let op = request.operation.as_str();

        let diag_cmd = match op {
            "cargo_check" => "cargo check".to_string(),
            "cargo_test" => "cargo test".to_string(),
            "cargo_clippy" => "cargo clippy".to_string(),
            "npm_lint" => "npm run lint".to_string(),
            "npm_test" => "npm test".to_string(),
            _ => {
                return ServiceResponse::err(
                    request.request_id,
                    format!("Unsupported diagnostics operation '{}'", op),
                    "UNSUPPORTED_OPERATION".to_string(),
                );
            }
        };

        let action = if cfg!(windows) {
            Action::ExecutePowerShell {
                command: diag_cmd,
                detached: false,
            }
        } else {
            Action::ExecuteBash {
                command: diag_cmd,
                detached: false,
            }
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
            Err(e) => ServiceResponse::err(
                request.request_id,
                "Diagnostics execution failed".to_string(),
                e,
            ),
        }
    }
}
