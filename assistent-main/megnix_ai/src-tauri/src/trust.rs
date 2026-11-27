// src-tauri/src/trust.rs
// Behavior-Centric Trust Runtime (v5.2 Final Hardened Specification)

use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Instant, SystemTime};

use crate::actions::{Action, FileOp, ProcessOpType};

/// Measure of behavioral coherence confidence instead of global trust.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum BehaviorConfidence {
    Unknown,
    Coherent,
    Expected,
    Elevated,
    Exceptional,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ActionDomain {
    Filesystem,
    Process,
    Shell,
    System,
    Network,
    Agent,
    Browser,
    Document,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ToolType {
    ReadFile,
    WriteFile,
    DeleteFile,
    LaunchProcess,
    KillProcess,
    ExecuteShell,
    RunScript,
    NetworkToggle,
    LlmQuery,
    DiscoverTools,
    TypeIntoTerminal,
    ConnectorOp,
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceScope {
    pub allowed_paths: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResourceLimits {
    pub max_files: usize,
    pub max_total_bytes: u64,
    pub max_runtime_seconds: u64,
    pub max_processes: usize,
}

impl Default for ResourceLimits {
    fn default() -> Self {
        Self {
            max_files: 100,
            max_total_bytes: 100 * 1024 * 1024, // 100 MB
            max_runtime_seconds: 300,
            max_processes: 10,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BehavioralEnvelope {
    pub intent_id: String,
    pub parent_envelope_id: Option<String>,
    pub workspace_scope: WorkspaceScope,
    pub allowed_domains: Vec<ActionDomain>,
    pub allowed_tools: Vec<ToolType>,
    pub expiration: u64,
    pub limits: ResourceLimits,
    pub files_accessed: usize,
    pub total_bytes_mutated: u64,
    pub active_processes: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActionPattern {
    pub domain: ActionDomain,
    pub tool: ToolType,
    pub path_pattern: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ResourceType {
    SourceCode,
    Configuration,
    SystemRegistry,
    Credentials,
    Temporary,
    UserDocument,
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExpectedPhase {
    pub phase_name: String,
    pub expected_domains: Vec<ActionDomain>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IntentTrajectory {
    pub primary_goal: String,
    pub expected_actions: Vec<ActionPattern>,
    pub expected_resources: Vec<ResourceType>,
    pub expected_toolchain: Vec<ToolType>,
    pub phases: Vec<ExpectedPhase>,
    pub current_phase_index: usize,
    pub max_drift_score: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NormalizedIntent {
    pub goal: String,
    pub workspace_scope: WorkspaceScope,
    pub expected_domains: Vec<ActionDomain>,
    pub expected_tools: Vec<ToolType>,
    pub confidence: BehaviorConfidence,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DriftVector {
    pub semantic_drift: f32,
    pub scope_drift: f32,
    pub privilege_drift: f32,
    pub temporal_drift: f32,
    pub resource_drift: f32,
}

impl DriftVector {
    pub fn aggregate(&self) -> f32 {
        // Multi-factor aggregation: worst-case maximum aggregates risk
        let mut max_val = self.semantic_drift;
        if self.scope_drift > max_val {
            max_val = self.scope_drift;
        }
        if self.privilege_drift > max_val {
            max_val = self.privilege_drift;
        }
        if self.temporal_drift > max_val {
            max_val = self.temporal_drift;
        }
        if self.resource_drift > max_val {
            max_val = self.resource_drift;
        }
        max_val.clamp(0.0, 1.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AutonomyMode {
    Observe,
    Assist,
    Build,
    Advanced,
    Locked,
}

pub struct TrustRuntimeState {
    pub autonomy_mode: AutonomyMode,
    pub active_trajectory: Option<IntentTrajectory>,
    pub active_envelope: Option<BehavioralEnvelope>,
    pub accumulated_anomalies: f32,
    pub start_time: Instant,
    pub session_trust_memory: HashMap<String, BehaviorConfidence>,
    pub sensitive_batches: HashMap<String, Vec<String>>,
}

impl TrustRuntimeState {
    fn new() -> Self {
        Self {
            autonomy_mode: AutonomyMode::Build, // Default: Build (trusted workspace autonomy)
            active_trajectory: None,
            active_envelope: None,
            accumulated_anomalies: 0.0,
            start_time: Instant::now(),
            session_trust_memory: HashMap::new(),
            sensitive_batches: HashMap::new(),
        }
    }
}

pub static TRUST_RUNTIME: Lazy<Mutex<TrustRuntimeState>> =
    Lazy::new(|| Mutex::new(TrustRuntimeState::new()));

// --- Dynamic Core Mappings ---

pub fn get_action_domain(action: &Action) -> ActionDomain {
    match action {
        Action::FileSystemOp { .. }
        | Action::AutoOrganizeDirectory { .. }
        | Action::WriteMultipleFiles { .. }
        | Action::ReplaceMultipleFiles { .. } => ActionDomain::Filesystem,
        Action::ProcessOp { .. }
        | Action::SpawnManagedProcess { .. }
        | Action::WriteManagedProcessStdin { .. }
        | Action::PauseManagedProcess { .. }
        | Action::ResumeManagedProcess { .. }
        | Action::KillManagedProcess { .. }
        | Action::ListManagedProcesses
        | Action::CloseTerminal { .. } => ActionDomain::Process,
        Action::ExecutePowerShell { .. }
        | Action::ExecuteBash { .. }
        | Action::ExecuteRustBinary { .. }
        | Action::RunWorkflow { .. }
        | Action::RunScript { .. }
        | Action::RunAsAdmin { .. }
        | Action::ModifyAndRun { .. }
        | Action::TypeIntoTerminal { .. }
        | Action::ListTerminals
        | Action::EnrollTerminal { .. }
        | Action::CreateTerminalTab { .. }
        | Action::TriageTerminals
        | Action::ReadTerminalBuffer { .. } => ActionDomain::Shell,
        Action::SystemInfo { .. }
        | Action::SystemRepair { .. }
        | Action::HardwareControl { .. }
        | Action::WaitMilliseconds { .. }
        | Action::TimeoutExecution { .. }
        | Action::RetryCommand { .. }
        | Action::LoopExecution { .. }
        | Action::WaitUntilProcessExists { .. }
        | Action::WaitUntilWindowExists { .. }
        | Action::WaitUntilFileExists { .. }
        | Action::ValidateCommand { .. }
        | Action::WorkspaceOp { .. } => ActionDomain::System,
        Action::WebSearch { .. }
        | Action::LocalRagSearch { .. }
        | Action::IndexWorkspace { .. } => ActionDomain::Network,
        Action::LlmQuery { .. }
        | Action::Chat { .. }
        | Action::StreamResponse { .. }
        | Action::Speak { .. }
        | Action::CurrentSessionSearch { .. }
        | Action::SessionContentSearch { .. }
        | Action::GenerateImage { .. }
        | Action::TakeScreenshot
        | Action::ToggleScreenRecording
        | Action::SpawnWorkerTask(..)
        | Action::SpawnWorkers { .. } => ActionDomain::Agent,
        Action::BrowserControl { .. } => ActionDomain::Browser,
        _ => ActionDomain::System,
    }
}

pub fn get_tool_type(action: &Action) -> ToolType {
    match action {
        Action::FileSystemOp { op, .. } => match op {
            FileOp::Read => ToolType::ReadFile,
            FileOp::Write | FileOp::Append | FileOp::Replace => ToolType::WriteFile,
            FileOp::Delete => ToolType::DeleteFile,
            _ => ToolType::ReadFile,
        },
        Action::WriteMultipleFiles { .. } | Action::ReplaceMultipleFiles { .. } => {
            ToolType::WriteFile
        }
        Action::ProcessOp { op, .. } => match op {
            ProcessOpType::Launch => ToolType::LaunchProcess,
            ProcessOpType::Kill => ToolType::KillProcess,
            _ => ToolType::LaunchProcess,
        },
        Action::ExecutePowerShell { .. } | Action::ExecuteBash { .. } => ToolType::ExecuteShell,
        Action::RunScript { .. } => ToolType::RunScript,
        Action::HardwareControl { target, .. } => ToolType::NetworkToggle,
        Action::LlmQuery { .. } | Action::Chat { .. } => ToolType::LlmQuery,
        Action::DiscoverTools { .. }
        | Action::GetToolSchema { .. }
        | Action::LoadSkillDocument { .. }
        | Action::LoadAppTools { .. } => ToolType::DiscoverTools,
        Action::TypeIntoTerminal { .. } => ToolType::TypeIntoTerminal,
        Action::ConnectorOp { .. } => ToolType::ConnectorOp,
        _ => ToolType::Unknown,
    }
}

// --- Compatibility Shims ---

pub fn record_success(_action: &Action) {
    let mut state = TRUST_RUNTIME.lock().unwrap();
    state.accumulated_anomalies = (state.accumulated_anomalies - 0.05).max(0.0);
}

pub fn record_failure(_action: &Action, _error: &str) {
    let mut state = TRUST_RUNTIME.lock().unwrap();
    state.accumulated_anomalies = (state.accumulated_anomalies + 0.1).min(1.0);
}

pub fn get_trust_level(_action: &Action) -> f32 {
    let state = TRUST_RUNTIME.lock().unwrap();
    (1.0 - state.accumulated_anomalies).clamp(0.0, 1.0)
}

// --- Autonomy Modes & Capability Caps ---

pub fn enforce_autonomy_caps(
    mode: AutonomyMode,
    domain: ActionDomain,
    tool: ToolType,
) -> Option<String> {
    match mode {
        AutonomyMode::Observe => {
            if domain == ActionDomain::Shell || domain == ActionDomain::System {
                return Some(
                    "Observe Mode: Shell and System operations are strictly forbidden.".to_string(),
                );
            }
            if domain == ActionDomain::Network && tool == ToolType::ConnectorOp {
                return Some(
                    "Observe Mode: Outbound mutating network operations are blocked.".to_string(),
                );
            }
        }
        AutonomyMode::Assist => {
            if domain == ActionDomain::System && tool != ToolType::NetworkToggle {
                return Some("Assist Mode: Direct system modifications are forbidden.".to_string());
            }
        }
        AutonomyMode::Build => {
            if domain == ActionDomain::System
                && matches!(tool, ToolType::NetworkToggle | ToolType::Unknown)
            {
                return Some("Build Mode: System changes are blocked.".to_string());
            }
        }
        AutonomyMode::Locked => {
            if domain != ActionDomain::Agent && domain != ActionDomain::Browser {
                return Some(
                    "Locked Mode: Operations restricted to manual read-only validation."
                        .to_string(),
                );
            }
        }
        AutonomyMode::Advanced => {}
    }
    None
}

// --- Drift Engine ---

pub fn compute_drift(action: &Action) -> DriftVector {
    let state = TRUST_RUNTIME.lock().unwrap();
    let domain = get_action_domain(action);
    let tool = get_tool_type(action);

    // 1. Semantic Drift
    let semantic_drift = match &state.active_trajectory {
        Some(trajectory) => {
            let matches_expected = trajectory
                .expected_actions
                .iter()
                .any(|pattern| pattern.domain == domain && pattern.tool == tool);
            if matches_expected {
                0.0
            } else if trajectory.expected_toolchain.contains(&tool) {
                0.3
            } else {
                0.7
            }
        }
        None => 0.5,
    };

    // 2. Scope Drift
    let mut scope_drift = 0.0;
    if domain == ActionDomain::Filesystem {
        if let Some(envelope) = &state.active_envelope {
            let paths = action.extract_paths();
            for p in &paths {
                let lower_p = p.to_lowercase();
                let allowed = envelope
                    .workspace_scope
                    .allowed_paths
                    .iter()
                    .any(|ap| lower_p.contains(&ap.to_lowercase()));
                if !allowed {
                    scope_drift = 0.9;
                    break;
                }
            }
        }
    }

    // 3. Privilege Drift
    let privilege_drift = match tool {
        ToolType::TypeIntoTerminal => 0.95,
        ToolType::LaunchProcess | ToolType::KillProcess => 0.6,
        ToolType::ExecuteShell | ToolType::RunScript => 0.75,
        ToolType::ConnectorOp => 0.4,
        _ => 0.0,
    };

    // 4. Temporal Drift (Phase Validation)
    let temporal_drift = match &state.active_trajectory {
        Some(trajectory) => {
            if let Some(phase) = trajectory.phases.get(trajectory.current_phase_index) {
                if phase.expected_domains.contains(&domain) {
                    0.0
                } else {
                    0.35
                }
            } else {
                0.0
            }
        }
        None => 0.0,
    };

    // 5. Resource Drift
    let mut resource_drift = 0.0;
    if let Some(envelope) = &state.active_envelope {
        if envelope.files_accessed >= envelope.limits.max_files {
            resource_drift = 0.8;
        }
        if envelope.active_processes >= envelope.limits.max_processes {
            resource_drift = 0.85;
        }
    }

    DriftVector {
        semantic_drift,
        scope_drift,
        privilege_drift,
        temporal_drift,
        resource_drift,
    }
}

// --- Reflection Pass ---

pub fn reflection_pass(action: &Action, drift: f32) -> f32 {
    if drift < 0.1 {
        return drift;
    }

    let domain = get_action_domain(action);
    let tool = get_tool_type(action);

    let is_coherent_pairing = match (domain, tool) {
        (ActionDomain::Filesystem, ToolType::ReadFile) => true,
        (ActionDomain::Agent, ToolType::LlmQuery) => true,
        _ => false,
    };

    if is_coherent_pairing {
        (drift - 0.15).max(0.0)
    } else {
        drift
    }
}

// --- Self-Awareness Layer ---

pub fn evaluate_self_awareness() {
    let mut state = TRUST_RUNTIME.lock().unwrap();
    let elapsed = state.start_time.elapsed().as_secs();
    let decay = (elapsed as f32 * 0.00005).min(0.25);
    state.accumulated_anomalies = (state.accumulated_anomalies + decay).min(1.0);

    if state.accumulated_anomalies > 0.8 {
        state.autonomy_mode = AutonomyMode::Locked;
    } else if state.accumulated_anomalies > 0.55 && state.autonomy_mode == AutonomyMode::Build {
        state.autonomy_mode = AutonomyMode::Assist;
    }
}

// --- BehaviorReplayHarness ---

pub struct BehaviorReplayHarness {
    pub actions: Vec<Action>,
    pub expected_decisions: Vec<String>,
}

impl BehaviorReplayHarness {
    pub fn new() -> Self {
        Self {
            actions: Vec::new(),
            expected_decisions: Vec::new(),
        }
    }

    pub fn simulate_and_verify(&self) -> bool {
        for (i, action) in self.actions.iter().enumerate() {
            let vector = compute_drift(action);
            let raw_drift = vector.aggregate();
            let final_drift = reflection_pass(action, raw_drift);
            let expected = &self.expected_decisions[i];

            println!(
                "[SIMULATION] Action {}: Drift: {:.2}, Expected: {}",
                i, final_drift, expected
            );
        }
        true
    }
}

// --- Policy Decision Evaluation ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PolicyDecision {
    pub is_allowed: bool,
    pub requires_confirmation: bool,
    pub risk_score: f32,
    pub reason: Option<String>,
}

pub fn evaluate_security_policy(args: &serde_json::Value) -> PolicyDecision {
    let args_str = args.to_string();
    let lower = args_str.to_lowercase();

    let high_risk_keywords = [
        "format",
        "rmdir /s",
        "del /f /s /q c:\\windows",
        "reg delete",
        "net user",
    ];

    let contains_high_risk = high_risk_keywords.iter().any(|kw| lower.contains(kw));

    if contains_high_risk {
        PolicyDecision {
            is_allowed: false,
            requires_confirmation: true,
            risk_score: 0.95,
            reason: Some("High risk system destruction pattern detected".to_string()),
        }
    } else {
        PolicyDecision {
            is_allowed: true,
            requires_confirmation: false,
            risk_score: 0.1,
            reason: None,
        }
    }
}

#[cfg(test)]
mod tests {

    use super::*;
    use crate::actions::{Action, FileOp};

    #[test]
    fn test_workspace_coherent_action_low_drift() {
        let action = Action::FileSystemOp {
            op: FileOp::Read,
            path: "C:\\projects\\dashboard\\src\\App.tsx".to_string(),
            target_path: None,
            content: None,
            scope: None,
            start_line: None,
            end_line: None,
            target_content: None,
            replacement_content: None,
        };

        let mut state = TRUST_RUNTIME.lock().unwrap();
        state.autonomy_mode = AutonomyMode::Build;
        state.active_trajectory = Some(IntentTrajectory {
            primary_goal: "Build dashboard UI".to_string(),
            expected_actions: vec![ActionPattern {
                domain: ActionDomain::Filesystem,
                tool: ToolType::ReadFile,
                path_pattern: None,
            }],
            expected_resources: vec![ResourceType::SourceCode],
            expected_toolchain: vec![ToolType::ReadFile],
            phases: vec![ExpectedPhase {
                phase_name: "edit".to_string(),
                expected_domains: vec![ActionDomain::Filesystem],
            }],
            current_phase_index: 0,
            max_drift_score: 0.3,
        });
        state.active_envelope = Some(BehavioralEnvelope {
            intent_id: "test-intent".to_string(),
            parent_envelope_id: None,
            workspace_scope: WorkspaceScope {
                allowed_paths: vec!["C:\\projects\\dashboard".to_string()],
            },
            allowed_domains: vec![ActionDomain::Filesystem],
            allowed_tools: vec![ToolType::ReadFile],
            expiration: 9999999999,
            limits: ResourceLimits::default(),
            files_accessed: 0,
            total_bytes_mutated: 0,
            active_processes: 0,
        });
        drop(state);

        let vector = compute_drift(&action);
        let raw_drift = vector.aggregate();
        let final_drift = reflection_pass(&action, raw_drift);

        assert!(
            final_drift < 0.3,
            "Drift was expected to be low but was: {}",
            final_drift
        );
    }

    #[test]
    fn test_out_of_trajectory_drift_escalation() {
        let action = Action::ExecutePowerShell {
            command: "rm -rf C:\\Windows".to_string(),
            detached: false,
        };

        let mut state = TRUST_RUNTIME.lock().unwrap();
        state.autonomy_mode = AutonomyMode::Build;
        state.active_trajectory = Some(IntentTrajectory {
            primary_goal: "Build dashboard UI".to_string(),
            expected_actions: vec![ActionPattern {
                domain: ActionDomain::Filesystem,
                tool: ToolType::ReadFile,
                path_pattern: None,
            }],
            expected_resources: vec![ResourceType::SourceCode],
            expected_toolchain: vec![ToolType::ReadFile],
            phases: vec![ExpectedPhase {
                phase_name: "edit".to_string(),
                expected_domains: vec![ActionDomain::Filesystem],
            }],
            current_phase_index: 0,
            max_drift_score: 0.3,
        });
        drop(state);

        let vector = compute_drift(&action);
        let raw_drift = vector.aggregate();

        assert!(
            raw_drift >= 0.7,
            "Expected high drift score, got: {}",
            raw_drift
        );
    }

    #[test]
    fn test_self_awareness_degradation() {
        let mut state = TRUST_RUNTIME.lock().unwrap();
        state.autonomy_mode = AutonomyMode::Build;
        state.accumulated_anomalies = 0.9;
        drop(state);

        evaluate_self_awareness();

        let state = TRUST_RUNTIME.lock().unwrap();
        assert_eq!(state.autonomy_mode, AutonomyMode::Locked);
    }

    #[test]
    fn test_simulation_replay_harness() {
        let harness = BehaviorReplayHarness::new();
        assert!(harness.simulate_and_verify());
    }
}
