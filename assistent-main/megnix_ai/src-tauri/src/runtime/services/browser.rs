// src-tauri/src/runtime/services/browser.rs
// Browser Service Wrapper.

use crate::actions::{Action, ActionCall, ActionCategory};
use crate::process_capability::CommandSource;
use crate::runtime::service_trait::{
    ServiceCapability, ServiceRequest, ServiceResponse, ToolService,
};
use async_trait::async_trait;

pub struct BrowserService;

#[async_trait]
impl ToolService for BrowserService {
    fn name(&self) -> &str {
        "browser"
    }

    fn capabilities(&self) -> Vec<ServiceCapability> {
        vec![ServiceCapability::BrowserControl]
    }

    async fn execute(&self, request: ServiceRequest, app: tauri::AppHandle) -> ServiceResponse {
        let cmd = match request.args.get("cmd").and_then(|v| v.as_str()) {
            Some(c) => c.to_string(),
            None => {
                return ServiceResponse::err(
                    request.request_id,
                    "Missing required argument 'cmd'".to_string(),
                    "MISSING_ARGUMENT".to_string(),
                );
            }
        };

        let selector = request
            .args
            .get("selector")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let value = request
            .args
            .get("value")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let params = request.args.get("params").cloned();

        let action = Action::BrowserControl {
            cmd,
            selector,
            value,
            params,
        };

        let call = ActionCall {
            id: request.request_id.clone(),
            category: ActionCategory::Browser,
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
                "Browser execution failed".to_string(),
                e,
            ),
        }
    }
}
