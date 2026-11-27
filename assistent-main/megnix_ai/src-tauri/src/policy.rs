// src-tauri/src/policy.rs
// Compatibility policy types. Authoritative command classification lives in
// security_rules.rs and is enforced by security_policy.rs.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Decision {
    Pass,
    Block(String),
    Ask(String), // Restored Ask variant for UI compatibility
}

#[derive(Debug, Clone, Copy, PartialEq, PartialOrd, Serialize, Deserialize)]
pub enum RiskClass {
    Low = 0,
    Medium = 1,
    High = 2,
    Critical = 3,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommandPolicy {
    pub decision: Decision,
    pub risk: RiskClass,
}

impl Default for CommandPolicy {
    fn default() -> Self {
        CommandPolicy {
            decision: Decision::Pass,
            risk: RiskClass::Low,
        }
    }
}

pub fn classify_action(action: &crate::actions::Action) -> RiskClass {
    match crate::security::security_policy::action_class(action) {
        crate::security::security_rules::PolicyClass::Safe
        | crate::security::security_rules::PolicyClass::Dynamic => RiskClass::Low,
        crate::security::security_rules::PolicyClass::Moderate => RiskClass::Medium,
        crate::security::security_rules::PolicyClass::Confirm => RiskClass::High,
        crate::security::security_rules::PolicyClass::HardBlock => RiskClass::Critical,
    }
}

pub fn evaluate_policy(action: &crate::actions::Action) -> CommandPolicy {
    let decision = crate::security::security_policy::check(action);
    let risk = classify_action(action);
    CommandPolicy { decision, risk }
}
