// src-tauri/src/runtime/policy_engine.rs
// Governance Policy Engine.

use crate::actions::Action;
use crate::runtime::capability_scope::CapabilityNode;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PolicyVerdict {
    Allow,
    Deny { reason: String },
    RequireUserApproval { confirmation_message: String },
}

pub struct PolicyEngine {
    pub max_llm_turns: u32,
    pub max_cost_budget: f32,
    pub require_approval_actions: Vec<String>,
}

impl Default for PolicyEngine {
    fn default() -> Self {
        Self {
            max_llm_turns: 25,
            max_cost_budget: 10.0,
            require_approval_actions: vec!["terminal".to_string(), "git".to_string()],
        }
    }
}

impl PolicyEngine {
    pub fn authorize_action(
        &self,
        action: &Action,
        capabilities: &[CapabilityNode],
    ) -> PolicyVerdict {
        // Enforce governance checks independent of LLM prompts
        let action_name = match action {
            Action::ExecutePowerShell { .. } | Action::ExecuteBash { .. } => "terminal",
            Action::FileSystemOp { .. } => "filesystem",
            Action::BrowserControl { .. } => "browser",
            Action::WebSearch { .. } => "search",
            _ => "system",
        };

        // Check if cap contains terminal block or custom rule
        for node in capabilities {
            match (node, action_name) {
                (
                    CapabilityNode::Terminal {
                        read_only: true, ..
                    },
                    "terminal",
                ) => {
                    return PolicyVerdict::Deny {
                        reason: "Terminal is marked read-only in capabilities scope".to_string(),
                    };
                }
                _ => {}
            }
        }

        if self
            .require_approval_actions
            .contains(&action_name.to_string())
        {
            PolicyVerdict::RequireUserApproval {
                confirmation_message: format!("Authorize execution of action '{}'?", action_name),
            }
        } else {
            PolicyVerdict::Allow
        }
    }
}
