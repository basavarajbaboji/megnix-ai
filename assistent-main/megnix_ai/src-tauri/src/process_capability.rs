//! Process Capability System
//! ===================================================================
//!
//! Broker-facing adapter for the unified security engine. Static command
//! classification lives in `security_rules`; connector permissions remain
//! dynamic and are enforced by connector registries/provider scopes.

use crate::actions::Action;
use crate::policy::Decision;
use crate::security::security_rules::PolicyClass;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Capability {
    FsRead,
    FsWrite,
    FsDelete,
    FsListDirectory,
    UiInspect,
    UiClick,
    SystemVolume,
    SystemMute,
    SystemBrightness,
    SystemNetworkToggle,
    SystemPowerControl,
    LlmQuery,
    LlmStreamResponse,
    LlmLocalLoad,
    LlmLocalUnload,
    DbRead,
    DbWrite,
    SystemHealthRead,
    HealingLogsRead,
    SystemRepair,
    BrowserAutomation,
    NetworkAccess,
    AppLaunch,
    ProcessExecution,
    HardwareControl,
    BrokerBypass,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RiskClass {
    ReadOnly,
    Moderate,
    Destructive,
    SystemCritical,
}

impl Capability {
    pub fn risk_class(&self) -> RiskClass {
        RiskClass::Moderate
    }
    pub fn requires_confirmation(&self) -> bool {
        true
    }
    pub fn blocked_from_llm(&self) -> bool {
        false
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CommandSource {
    User,
    Llm,
    System,
    VoiceConfirmed,
}

impl CommandSource {
    pub fn is_untrusted(&self) -> bool {
        matches!(self, CommandSource::Llm)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ValidatedCommand {
    pub action: String,
    pub args: serde_json::Value,
    pub capabilities_required: Vec<Capability>,
    pub source: CommandSource,
    pub nonce: String,
    pub timestamp_ms: u64,
    pub session_id: String,
    pub risk_level: RiskClass,
    pub confirmation_required: bool,
    pub confirmed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrokerDecision {
    pub allowed: bool,
    pub reason: String,
    pub command: Option<ValidatedCommand>,
    pub audit_id: u64,
}

/// Validates an action against the unified policy engine.
pub fn broker_validate(
    action: &Action,
    args: serde_json::Value,
    source: CommandSource,
    session_id: &str,
    nonce: &str,
) -> BrokerDecision {
    let decision = crate::security::security_policy::check(action);
    let policy_class = crate::security::security_policy::action_class(action);
    let confirmation_required = matches!(decision, Decision::Ask(_));
    let allowed = !matches!(decision, Decision::Block(_));
    let reason = match decision {
        Decision::Pass => "OK".to_string(),
        Decision::Ask(msg) => msg,
        Decision::Block(msg) => msg,
    };

    BrokerDecision {
        allowed,
        reason,
        command: allowed.then(|| ValidatedCommand {
            action: "hub_action".into(),
            args,
            capabilities_required: vec![],
            source,
            nonce: nonce.to_string(),
            timestamp_ms: 0,
            session_id: session_id.to_string(),
            risk_level: match policy_class {
                PolicyClass::Safe | PolicyClass::Dynamic => RiskClass::ReadOnly,
                PolicyClass::Moderate => RiskClass::Moderate,
                PolicyClass::Confirm => RiskClass::Destructive,
                PolicyClass::HardBlock => RiskClass::SystemCritical,
            },
            confirmation_required,
            confirmed: !confirmation_required,
        }),
        audit_id: 0,
    }
}

pub fn create_session(_session_id: &str) {
    // Reserved for future per-session capability grants.
}
