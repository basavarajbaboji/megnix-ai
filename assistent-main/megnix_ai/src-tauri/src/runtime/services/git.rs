// src-tauri/src/runtime/services/git.rs
// Git Service Wrapper.

use crate::actions::{Action, ActionCall, ActionCategory};
use crate::process_capability::CommandSource;
use crate::runtime::service_trait::{
    ServiceCapability, ServiceRequest, ServiceResponse, ToolService,
};
use async_trait::async_trait;

pub struct GitService;

#[async_trait]
impl ToolService for GitService {
    fn name(&self) -> &str {
        "git"
    }

    fn capabilities(&self) -> Vec<ServiceCapability> {
        vec![ServiceCapability::GitOperations]
    }

    async fn execute(&self, request: ServiceRequest, app: tauri::AppHandle) -> ServiceResponse {
        let op = request.operation.as_str();

        let git_cmd = match op {
            "status" => "git status".to_string(),
            "log" => "git log -n 5".to_string(),
            "commit" => {
                let msg = match request.args.get("message").and_then(|v| v.as_str()) {
                    Some(m) => m,
                    None => {
                        return ServiceResponse::err(
                            request.request_id,
                            "Missing required argument 'message'".to_string(),
                            "MISSING_ARGUMENT".to_string(),
                        );
                    }
                };
                format!(
                    "git add -A && git commit -m \"{}\"",
                    msg.replace("\"", "\\\"")
                )
            }
            "branch" => {
                let name = match request.args.get("name").and_then(|v| v.as_str()) {
                    Some(n) => n,
                    None => {
                        return ServiceResponse::err(
                            request.request_id,
                            "Missing required argument 'name'".to_string(),
                            "MISSING_ARGUMENT".to_string(),
                        );
                    }
                };
                format!("git branch \"{}\"", name)
            }
            "checkout" => {
                let target = match request.args.get("target").and_then(|v| v.as_str()) {
                    Some(t) => t,
                    None => {
                        return ServiceResponse::err(
                            request.request_id,
                            "Missing required argument 'target'".to_string(),
                            "MISSING_ARGUMENT".to_string(),
                        );
                    }
                };
                format!("git checkout \"{}\"", target)
            }
            "clone" => {
                let url = match request.args.get("url").and_then(|v| v.as_str()) {
                    Some(u) => u,
                    None => {
                        return ServiceResponse::err(
                            request.request_id,
                            "Missing required argument 'url'".to_string(),
                            "MISSING_ARGUMENT".to_string(),
                        );
                    }
                };
                format!("git clone \"{}\"", url)
            }
            "pull" => "git pull".to_string(),
            "push" => "git push".to_string(),
            _ => {
                return ServiceResponse::err(
                    request.request_id,
                    format!("Unsupported operation '{}'", op),
                    "UNSUPPORTED_OPERATION".to_string(),
                );
            }
        };

        let action = if cfg!(windows) {
            Action::ExecutePowerShell {
                command: git_cmd,
                detached: false,
            }
        } else {
            Action::ExecuteBash {
                command: git_cmd,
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
            Err(e) => {
                ServiceResponse::err(request.request_id, "Git execution failed".to_string(), e)
            }
        }
    }
}
