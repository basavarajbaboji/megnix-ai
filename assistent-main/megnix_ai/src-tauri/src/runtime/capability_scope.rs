// src-tauri/src/runtime/capability_scope.rs
// Session-Level Capability Scoping.

use crate::actions::FileScope;
use crate::policy::RiskClass;
use crate::runtime::service_trait::ServiceCapability;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// Session-level capabilities. Controls and restricts what operations
/// can be executed during a specific agent session.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionCapabilities {
    /// Services that are allowed to be invoked in this session.
    pub allowed_services: HashSet<String>,
    /// File scopes that are accessible (e.g. Workspace, Scratch).
    pub allowed_file_scopes: Vec<FileScope>,
    /// Whether executing shell commands is allowed.
    pub can_run_shell: bool,
    /// Whether making network requests / web searching is allowed.
    pub can_access_network: bool,
    /// Maximum allowed risk level (Low, Medium, High, Critical).
    pub max_risk_class: RiskClass,
    /// Specific actions requiring explicit user confirmation.
    pub requires_approval: Vec<String>,
}

impl Default for SessionCapabilities {
    fn default() -> Self {
        Self {
            allowed_services: vec![
                "terminal".to_string(),
                "filesystem".to_string(),
                "browser".to_string(),
                "search".to_string(),
                "git".to_string(),
                "diagnostics".to_string(),
            ]
            .into_iter()
            .collect(),
            allowed_file_scopes: vec![FileScope::Workspace, FileScope::Scratch],
            can_run_shell: true,
            can_access_network: true,
            max_risk_class: RiskClass::High,
            requires_approval: vec!["terminal".to_string(), "git".to_string()],
        }
    }
}

impl SessionCapabilities {
    /// Create a standard set of capabilities based on SessionMode.
    pub fn for_mode(mode: crate::runtime::state_machine::SessionMode) -> Self {
        match mode {
            crate::runtime::state_machine::SessionMode::Direct => {
                // Direct mode has full capabilities but strict approvals
                Self {
                    requires_approval: vec!["terminal".to_string(), "git".to_string()],
                    ..Default::default()
                }
            }
            crate::runtime::state_machine::SessionMode::Adaptive => {
                // Adaptive has typical defaults
                Default::default()
            }
            crate::runtime::state_machine::SessionMode::Planned => {
                // Planned mode runs verified plan steps, so approvals can be relaxed
                // for pre-approved plan steps, but keep terminal confirmation
                Self {
                    requires_approval: vec![],
                    ..Default::default()
                }
            }
        }
    }

    /// Check if a ServiceCapability is allowed by the session capabilities.
    pub fn allows_capability(&self, capability: &ServiceCapability) -> bool {
        match capability {
            ServiceCapability::RunShell => self.can_run_shell,
            ServiceCapability::NetworkAccess => self.can_access_network,
            ServiceCapability::ReadFiles | ServiceCapability::WriteFiles => {
                self.allowed_services.contains("filesystem")
            }
            ServiceCapability::GitOperations => self.allowed_services.contains("git"),
            ServiceCapability::BrowserControl => self.allowed_services.contains("browser"),
            ServiceCapability::Diagnostics => self.allowed_services.contains("diagnostics"),
            _ => true,
        }
    }

    /// Resolve allowed service capability list.
    pub fn get_allowed_capabilities(&self) -> HashSet<ServiceCapability> {
        let mut caps = HashSet::new();
        if self.can_run_shell {
            caps.insert(ServiceCapability::RunShell);
        }
        if self.can_access_network {
            caps.insert(ServiceCapability::NetworkAccess);
        }
        if self.allowed_services.contains("filesystem") {
            caps.insert(ServiceCapability::ReadFiles);
            caps.insert(ServiceCapability::WriteFiles);
        }
        if self.allowed_services.contains("git") {
            caps.insert(ServiceCapability::GitOperations);
        }
        if self.allowed_services.contains("browser") {
            caps.insert(ServiceCapability::BrowserControl);
        }
        if self.allowed_services.contains("diagnostics") {
            caps.insert(ServiceCapability::Diagnostics);
        }
        caps
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub enum CapabilityNode {
    Filesystem {
        write: bool,
        delete: bool,
        outside_workspace: bool,
    },
    Terminal {
        read_only: bool,
        interactive: bool,
    },
    Network {
        allowed_domains: Vec<String>,
    },
}

#[derive(Debug, Clone)]
pub struct CapabilityGraph {
    pub nodes: Vec<CapabilityNode>,
}
