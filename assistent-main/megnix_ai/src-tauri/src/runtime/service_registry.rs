// src-tauri/src/runtime/service_registry.rs
// Service Registry — manages available tool services and enforces capability-based access.
//
// The registry holds all registered `ToolService` implementations and provides:
// - Service lookup by name
// - Capability checking before dispatch
// - Service listing for LLM schema generation
// - Session-scoped capability filtering

use crate::runtime::service_trait::{
    ServiceCapability, ServiceInfo, ServiceRequest, ServiceResponse, ToolService,
};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// The central registry of all available tool services.
///
/// Services are registered at startup and remain available for the lifetime
/// of the application. The registry provides capability-based access control:
/// before dispatching a request to a service, it checks whether the current
/// session has the required capabilities.
#[derive(Clone)]
pub struct ServiceRegistry {
    services: HashMap<String, Arc<dyn ToolService>>,
}

impl ServiceRegistry {
    pub fn new() -> Self {
        Self {
            services: HashMap::new(),
        }
    }

    /// Register a service. Overwrites any existing service with the same name.
    pub fn register(&mut self, service: Arc<dyn ToolService>) {
        let name = service.name().to_string();
        self.services.insert(name, service);
    }

    /// Get a service by name.
    pub fn get(&self, name: &str) -> Option<&Arc<dyn ToolService>> {
        self.services.get(name)
    }

    /// Check if a service exists.
    pub fn has_service(&self, name: &str) -> bool {
        self.services.contains_key(name)
    }

    /// List all registered services with their capabilities.
    pub fn list_services(&self) -> Vec<ServiceInfo> {
        self.services
            .values()
            .map(|service| ServiceInfo {
                name: service.name().to_string(),
                capabilities: service
                    .capabilities()
                    .iter()
                    .map(|c| c.to_string())
                    .collect(),
                enabled: true,
            })
            .collect()
    }

    /// Get all operation schemas (for LLM function-calling schema generation).
    pub fn operation_schemas(&self) -> Vec<serde_json::Value> {
        self.services
            .values()
            .map(|service| service.operation_schema())
            .collect()
    }

    /// Check if a service has a specific capability.
    pub fn service_has_capability(
        &self,
        service_name: &str,
        capability: &ServiceCapability,
    ) -> bool {
        self.services
            .get(service_name)
            .map(|s| s.capabilities().contains(capability))
            .unwrap_or(false)
    }

    /// Dispatch a request to a service, checking capabilities first.
    ///
    /// `allowed_capabilities` is the set of capabilities the current session
    /// is allowed to use. If the requested service requires a capability
    /// not in this set, the dispatch is rejected.
    pub async fn dispatch(
        &self,
        service_name: &str,
        request: ServiceRequest,
        allowed_capabilities: &HashSet<ServiceCapability>,
        app: tauri::AppHandle,
    ) -> ServiceResponse {
        // 1. Look up the service
        let service = match self.services.get(service_name) {
            Some(s) => s,
            None => {
                return ServiceResponse::err(
                    request.request_id,
                    format!("Service '{}' not found", service_name),
                    "SERVICE_NOT_FOUND".to_string(),
                );
            }
        };

        // 2. Check capabilities
        let required_capabilities = service.capabilities();
        for cap in &required_capabilities {
            if !allowed_capabilities.contains(cap) {
                return ServiceResponse::err(
                    request.request_id,
                    format!(
                        "Service '{}' requires capability '{}' which is not allowed in this session",
                        service_name, cap
                    ),
                    "CAPABILITY_DENIED".to_string(),
                );
            }
        }

        // 3. Execute
        let start = std::time::Instant::now();
        let mut response = service.execute(request, app).await;
        response.duration_ms = start.elapsed().as_millis() as u64;
        response
    }

    /// Dispatch without capability checking (for internal/system use only).
    pub async fn dispatch_unchecked(
        &self,
        service_name: &str,
        request: ServiceRequest,
        app: tauri::AppHandle,
    ) -> ServiceResponse {
        let service = match self.services.get(service_name) {
            Some(s) => s,
            None => {
                return ServiceResponse::err(
                    request.request_id,
                    format!("Service '{}' not found", service_name),
                    "SERVICE_NOT_FOUND".to_string(),
                );
            }
        };

        let start = std::time::Instant::now();
        let mut response = service.execute(request, app).await;
        response.duration_ms = start.elapsed().as_millis() as u64;
        response
    }

    /// Get the number of registered services.
    pub fn len(&self) -> usize {
        self.services.len()
    }

    /// Check if the registry is empty.
    pub fn is_empty(&self) -> bool {
        self.services.is_empty()
    }

    /// Get all capabilities across all registered services (union).
    pub fn all_capabilities(&self) -> HashSet<ServiceCapability> {
        self.services
            .values()
            .flat_map(|s| s.capabilities())
            .collect()
    }
}

impl Default for ServiceRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Debug for ServiceRegistry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ServiceRegistry")
            .field("services", &self.services.keys().collect::<Vec<_>>())
            .finish()
    }
}

#[cfg(test)]
#[allow(invalid_value)]
mod tests {
    use super::*;
    use async_trait::async_trait;

    struct ReadOnlyService;

    #[async_trait]
    impl ToolService for ReadOnlyService {
        fn name(&self) -> &str {
            "readonly"
        }
        fn capabilities(&self) -> Vec<ServiceCapability> {
            vec![ServiceCapability::ReadFiles]
        }
        async fn execute(
            &self,
            request: ServiceRequest,
            _app: tauri::AppHandle,
        ) -> ServiceResponse {
            ServiceResponse::ok(request.request_id, "read ok".to_string(), None)
        }
    }

    struct ShellService;

    #[async_trait]
    impl ToolService for ShellService {
        fn name(&self) -> &str {
            "shell"
        }
        fn capabilities(&self) -> Vec<ServiceCapability> {
            vec![ServiceCapability::RunShell, ServiceCapability::ReadFiles]
        }
        async fn execute(
            &self,
            request: ServiceRequest,
            _app: tauri::AppHandle,
        ) -> ServiceResponse {
            ServiceResponse::ok(request.request_id, "shell ok".to_string(), None)
        }
    }

    fn make_request(id: &str) -> ServiceRequest {
        ServiceRequest {
            request_id: id.to_string(),
            operation: "test".to_string(),
            args: serde_json::json!({}),
            session_id: "test-session".to_string(),
        }
    }

    #[test]
    fn registry_registers_and_finds_services() {
        let mut registry = ServiceRegistry::new();
        registry.register(Arc::new(ReadOnlyService));
        registry.register(Arc::new(ShellService));

        assert_eq!(registry.len(), 2);
        assert!(registry.has_service("readonly"));
        assert!(registry.has_service("shell"));
        assert!(!registry.has_service("nonexistent"));
    }

    #[test]
    fn registry_lists_services() {
        let mut registry = ServiceRegistry::new();
        registry.register(Arc::new(ReadOnlyService));

        let services = registry.list_services();
        assert_eq!(services.len(), 1);
        assert_eq!(services[0].name, "readonly");
        assert!(services[0].enabled);
    }

    #[tokio::test]
    async fn registry_dispatch_succeeds_with_capabilities() {
        let mut registry = ServiceRegistry::new();
        registry.register(Arc::new(ReadOnlyService));

        let mut allowed = HashSet::new();
        allowed.insert(ServiceCapability::ReadFiles);

        let handle: tauri::AppHandle = unsafe { std::mem::zeroed() };
        let response = registry
            .dispatch("readonly", make_request("r1"), &allowed, handle)
            .await;
        assert!(response.success);
        assert_eq!(response.message, "read ok");
    }

    #[tokio::test]
    async fn registry_dispatch_denied_without_capabilities() {
        let mut registry = ServiceRegistry::new();
        registry.register(Arc::new(ShellService));

        // Only allow ReadFiles, not RunShell
        let mut allowed = HashSet::new();
        allowed.insert(ServiceCapability::ReadFiles);

        let handle: tauri::AppHandle = unsafe { std::mem::zeroed() };
        let response = registry
            .dispatch("shell", make_request("r2"), &allowed, handle)
            .await;
        assert!(!response.success);
        assert_eq!(response.error.unwrap(), "CAPABILITY_DENIED");
    }

    #[tokio::test]
    async fn registry_dispatch_service_not_found() {
        let registry = ServiceRegistry::new();
        let allowed = HashSet::new();

        let handle: tauri::AppHandle = unsafe { std::mem::zeroed() };
        let response = registry
            .dispatch("nonexistent", make_request("r3"), &allowed, handle)
            .await;
        assert!(!response.success);
        assert_eq!(response.error.unwrap(), "SERVICE_NOT_FOUND");
    }

    #[tokio::test]
    async fn registry_dispatch_unchecked_skips_capability_check() {
        let mut registry = ServiceRegistry::new();
        registry.register(Arc::new(ShellService));

        let handle: tauri::AppHandle = unsafe { std::mem::zeroed() };
        let response = registry
            .dispatch_unchecked("shell", make_request("r4"), handle)
            .await;
        assert!(response.success);
    }

    #[test]
    fn registry_all_capabilities_returns_union() {
        let mut registry = ServiceRegistry::new();
        registry.register(Arc::new(ReadOnlyService));
        registry.register(Arc::new(ShellService));

        let all_caps = registry.all_capabilities();
        assert!(all_caps.contains(&ServiceCapability::ReadFiles));
        assert!(all_caps.contains(&ServiceCapability::RunShell));
        assert_eq!(all_caps.len(), 2); // ReadFiles appears in both but is deduplicated
    }

    #[test]
    fn registry_operation_schemas() {
        let mut registry = ServiceRegistry::new();
        registry.register(Arc::new(ReadOnlyService));

        let schemas = registry.operation_schemas();
        assert_eq!(schemas.len(), 1);
        assert_eq!(schemas[0]["service"], "readonly");
    }
}
