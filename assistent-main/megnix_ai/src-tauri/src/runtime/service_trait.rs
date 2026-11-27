// src-tauri/src/runtime/service_trait.rs
// Unified Service Trait — abstraction for all tool/service integrations.
//
// Every domain-specific action (Terminal, FileSystem, Git, Browser, Search, etc.)
// implements this trait. The Orchestrator dispatches to services via the
// ServiceRegistry, which checks capabilities before allowing execution.
//
// This enforces least-privilege: each service declares what it can do,
// and the orchestrator only invokes operations within the declared scope.

use crate::actions::ActionResult;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};

// ── Capability Declarations ─────────────────────────────────────────────────

/// A capability that a service declares it can perform.
/// Used for access control: the orchestrator checks whether a session
/// has permission to use a given capability before dispatching.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ServiceCapability {
    /// Can execute shell commands (PowerShell, Bash, etc.)
    RunShell,
    /// Can read files from the workspace.
    ReadFiles,
    /// Can write/create/delete files in the workspace.
    WriteFiles,
    /// Can perform Git operations (commit, branch, merge, etc.)
    GitOperations,
    /// Can launch or control browser windows.
    BrowserControl,
    /// Can perform web searches or HTTP requests.
    NetworkAccess,
    /// Can run build tools (cargo, npm, etc.)
    BuildTools,
    /// Can run diagnostic/lint tools.
    Diagnostics,
    /// Can access system information (CPU, memory, processes, etc.)
    SystemInfo,
    /// Can control hardware (volume, brightness, etc.)
    HardwareControl,
    /// A custom capability with a name (for plugins/extensions).
    Custom(String),
}

impl std::fmt::Display for ServiceCapability {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ServiceCapability::RunShell => write!(f, "run_shell"),
            ServiceCapability::ReadFiles => write!(f, "read_files"),
            ServiceCapability::WriteFiles => write!(f, "write_files"),
            ServiceCapability::GitOperations => write!(f, "git_operations"),
            ServiceCapability::BrowserControl => write!(f, "browser_control"),
            ServiceCapability::NetworkAccess => write!(f, "network_access"),
            ServiceCapability::BuildTools => write!(f, "build_tools"),
            ServiceCapability::Diagnostics => write!(f, "diagnostics"),
            ServiceCapability::SystemInfo => write!(f, "system_info"),
            ServiceCapability::HardwareControl => write!(f, "hardware_control"),
            ServiceCapability::Custom(name) => write!(f, "custom:{}", name),
        }
    }
}

// ── Service Request / Response ──────────────────────────────────────────────

/// A structured request to a service.
/// Replaces free-text `<cmd>` blocks with typed, validated data.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServiceRequest {
    /// Unique ID for this request (for tracing/audit).
    pub request_id: String,
    /// The operation to perform (service-specific).
    pub operation: String,
    /// Structured arguments as JSON.
    pub args: serde_json::Value,
    /// The session ID (for context and audit trail).
    pub session_id: String,
}

/// A structured response from a service.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServiceResponse {
    /// The request ID this response corresponds to.
    pub request_id: String,
    /// Whether the operation succeeded.
    pub success: bool,
    /// Human-readable summary of the result.
    pub message: String,
    /// Structured output data (service-specific).
    pub data: Option<serde_json::Value>,
    /// Error details if the operation failed.
    pub error: Option<String>,
    /// Execution time in milliseconds.
    pub duration_ms: u64,
}

impl ServiceResponse {
    pub fn ok(request_id: String, message: String, data: Option<serde_json::Value>) -> Self {
        Self {
            request_id,
            success: true,
            message,
            data,
            error: None,
            duration_ms: 0,
        }
    }

    pub fn err(request_id: String, message: String, error: String) -> Self {
        Self {
            request_id,
            success: false,
            message,
            data: None,
            error: Some(error),
            duration_ms: 0,
        }
    }

    /// Convert this service response into an ActionResult for backward compatibility
    /// with the existing dispatch pipeline.
    pub fn into_action_result(self) -> ActionResult {
        if self.success {
            let mut result = ActionResult::success(self.request_id, self.message, self.data);
            result.duration_ms = self.duration_ms;
            result
        } else {
            let mut result = ActionResult::error(self.request_id, self.message, self.error);
            result.duration_ms = self.duration_ms;
            result
        }
    }
}

// ── Service Trait ───────────────────────────────────────────────────────────

/// The unified trait that all tool services implement.
///
/// Each service:
/// - Declares its name and capabilities
/// - Handles structured requests
/// - Returns structured responses
///
/// The Orchestrator uses this trait to dispatch tool calls without
/// the LLM generating free-text commands.
#[async_trait]
pub trait ToolService: Send + Sync {
    /// The unique name of this service (e.g., "terminal", "filesystem", "git").
    fn name(&self) -> &str;

    /// The capabilities this service provides.
    /// Used for access control and LLM schema generation.
    fn capabilities(&self) -> Vec<ServiceCapability>;

    /// Execute a structured request.
    /// The implementation should validate the request, perform the operation,
    /// and return a structured response.
    async fn execute(&self, request: ServiceRequest, app: tauri::AppHandle) -> ServiceResponse;

    /// Get a JSON schema describing the operations this service supports.
    /// Used to generate function-calling schemas for the LLM.
    fn operation_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "service": self.name(),
            "capabilities": self.capabilities().iter().map(|c| c.to_string()).collect::<Vec<_>>(),
        })
    }
}

// ── Service Info (for registry listing) ─────────────────────────────────────

/// Metadata about a registered service (used for listing/introspection).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServiceInfo {
    pub name: String,
    pub capabilities: Vec<String>,
    pub enabled: bool,
}

#[cfg(test)]
#[allow(invalid_value)]
mod tests {
    use super::*;

    struct MockService;

    #[async_trait]
    impl ToolService for MockService {
        fn name(&self) -> &str {
            "mock"
        }

        fn capabilities(&self) -> Vec<ServiceCapability> {
            vec![ServiceCapability::ReadFiles, ServiceCapability::WriteFiles]
        }

        async fn execute(
            &self,
            request: ServiceRequest,
            _app: tauri::AppHandle,
        ) -> ServiceResponse {
            ServiceResponse::ok(
                request.request_id,
                format!("Mock executed: {}", request.operation),
                None,
            )
        }
    }

    #[tokio::test]
    async fn mock_service_executes_request() {
        let service = MockService;
        let request = ServiceRequest {
            request_id: "req-1".to_string(),
            operation: "read".to_string(),
            args: serde_json::json!({"path": "test.txt"}),
            session_id: "sess-1".to_string(),
        };

        let handle: tauri::AppHandle = unsafe { std::mem::zeroed() };
        let response = service.execute(request, handle).await;
        assert!(response.success);
        assert!(response.message.contains("Mock executed"));
    }

    #[test]
    fn service_response_converts_to_action_result() {
        let response = ServiceResponse::ok(
            "req-1".to_string(),
            "done".to_string(),
            Some(serde_json::json!({"key": "value"})),
        );
        let action_result = response.into_action_result();
        assert!(action_result.success);
        assert_eq!(action_result.message, "done");
        assert!(action_result.data.is_some());
    }

    #[test]
    fn service_response_error_converts_correctly() {
        let response = ServiceResponse::err(
            "req-2".to_string(),
            "failed".to_string(),
            "disk full".to_string(),
        );
        let action_result = response.into_action_result();
        assert!(!action_result.success);
        assert_eq!(action_result.error.unwrap(), "disk full");
    }

    #[test]
    fn capability_display_formatting() {
        assert_eq!(ServiceCapability::RunShell.to_string(), "run_shell");
        assert_eq!(
            ServiceCapability::Custom("mcp_tool".to_string()).to_string(),
            "custom:mcp_tool"
        );
    }

    #[test]
    fn operation_schema_includes_service_info() {
        let service = MockService;
        let schema = service.operation_schema();
        assert_eq!(schema["service"], "mock");
        let caps = schema["capabilities"].as_array().unwrap();
        assert_eq!(caps.len(), 2);
    }
}
