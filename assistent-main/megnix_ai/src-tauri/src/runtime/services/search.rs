// src-tauri/src/runtime/services/search.rs
// Web Search Service Wrapper.

use crate::actions::{Action, ActionCall, ActionCategory};
use crate::process_capability::CommandSource;
use crate::runtime::service_trait::{
    ServiceCapability, ServiceRequest, ServiceResponse, ToolService,
};
use async_trait::async_trait;

pub struct SearchService;

#[async_trait]
impl ToolService for SearchService {
    fn name(&self) -> &str {
        "search"
    }

    fn capabilities(&self) -> Vec<ServiceCapability> {
        vec![ServiceCapability::NetworkAccess]
    }

    async fn execute(&self, request: ServiceRequest, app: tauri::AppHandle) -> ServiceResponse {
        let query = match request.args.get("query").and_then(|v| v.as_str()) {
            Some(q) => q.to_string(),
            None => {
                return ServiceResponse::err(
                    request.request_id,
                    "Missing required argument 'query'".to_string(),
                    "MISSING_ARGUMENT".to_string(),
                );
            }
        };

        let deep_search = request
            .args
            .get("deep_search")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);

        let research_mode = request
            .args
            .get("research_mode")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);

        let action = Action::WebSearch {
            query,
            deep_search,
            research_mode,
        };

        let call = ActionCall {
            id: request.request_id.clone(),
            category: ActionCategory::Network,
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
                "WebSearch execution failed".to_string(),
                e,
            ),
        }
    }
}
