// src-tauri/src/executor/sandbox_policy.rs
// Deterministic Sandbox Policy Classification for Megnix Execution Kernel

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProfileCategory {
    StrictUntrusted,
    Light,
    Build,
    DevServer,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResourceProfile {
    pub category: ProfileCategory,
    pub memory_limit_mb: usize,
    pub max_processes: u32,
    pub cpu_rate_percent: u32,
    pub timeout_ms: u64,
}

impl ResourceProfile {
    pub fn strict_untrusted() -> Self {
        Self {
            category: ProfileCategory::StrictUntrusted,
            memory_limit_mb: 512,
            max_processes: 10,
            cpu_rate_percent: 50,
            timeout_ms: 120_000,
        }
    }

    pub fn light() -> Self {
        Self {
            category: ProfileCategory::Light,
            memory_limit_mb: 256,
            max_processes: 5,
            cpu_rate_percent: 30,
            timeout_ms: 30_000,
        }
    }

    pub fn build() -> Self {
        Self {
            category: ProfileCategory::Build,
            memory_limit_mb: 4096,
            max_processes: 32,
            cpu_rate_percent: 100,
            timeout_ms: 600_000,
        }
    }

    pub fn dev_server() -> Self {
        Self {
            category: ProfileCategory::DevServer,
            memory_limit_mb: 2048,
            max_processes: 16,
            cpu_rate_percent: 80,
            timeout_ms: 3_600_000,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SecurityContext {
    pub restrict_tokens: bool,
    pub workspace_jail_only: bool,
    pub allow_network: bool,
    pub strip_admin_privileges: bool,
}

impl SecurityContext {
    pub fn strict() -> Self {
        Self {
            restrict_tokens: true,
            workspace_jail_only: true,
            allow_network: false,
            strip_admin_privileges: true,
        }
    }

    pub fn build_tools() -> Self {
        Self {
            restrict_tokens: true,
            workspace_jail_only: true,
            allow_network: true,
            strip_admin_privileges: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExecutionPolicy {
    pub security: SecurityContext,
    pub resource: ResourceProfile,
}

pub struct SandboxPolicyEngine;

impl SandboxPolicyEngine {
    /// Deterministically resolves the execution policy based on executable and command string.
    /// The LLM NEVER selects the policy directly.
    pub fn classify(executable: &str, command_str: Option<&str>) -> ExecutionPolicy {
        let exe_lower = executable.to_lowercase();
        let cmd_lower = command_str.unwrap_or("").to_lowercase();

        // 1. Build Tools & Compilers
        if exe_lower.contains("cargo")
            || exe_lower.contains("rustc")
            || exe_lower.contains("tsc")
            || exe_lower.contains("vite")
            || exe_lower.contains("webpack")
            || cmd_lower.contains("cargo build")
            || cmd_lower.contains("npm run build")
            || cmd_lower.contains("npm install")
            || cmd_lower.contains("pnpm install")
            || cmd_lower.contains("yarn install")
        {
            return ExecutionPolicy {
                security: SecurityContext::build_tools(),
                resource: ResourceProfile::build(),
            };
        }

        // 2. Dev Servers
        if cmd_lower.contains("npm run dev")
            || cmd_lower.contains("npm start")
            || cmd_lower.contains("cargo run")
            || cmd_lower.contains("python -m http.server")
        {
            return ExecutionPolicy {
                security: SecurityContext::build_tools(),
                resource: ResourceProfile::dev_server(),
            };
        }

        // 3. Light CLI tools
        if exe_lower.ends_with("git.exe")
            || exe_lower == "git"
            || exe_lower == "whoami"
            || exe_lower == "where"
            || cmd_lower.starts_with("git status")
            || cmd_lower.starts_with("git log")
            || cmd_lower.starts_with("git diff")
        {
            return ExecutionPolicy {
                security: SecurityContext::strict(),
                resource: ResourceProfile::light(),
            };
        }

        // 4. Default: Untrusted Arbitrary AI Shell Execution
        ExecutionPolicy {
            security: SecurityContext::strict(),
            resource: ResourceProfile::strict_untrusted(),
        }
    }
}
