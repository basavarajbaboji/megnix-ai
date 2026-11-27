use crate::agent::event_bus::AgentEvent;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum VerificationStatus {
    Verified,
    Inferred,
    Stale,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum ConfidenceLevel {
    High,
    Medium,
    Low,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ObservedResource {
    pub entity_id: String,
    pub resource_type: String,
    pub observed_at: u64,
    pub ttl_seconds: u64,
    pub status: VerificationStatus,
    pub confidence: ConfidenceLevel,
    pub metadata: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct WorldModel {
    pub machine_info: MachineInfo,
    pub capabilities: CapabilityGraph,
    pub telemetry_history: TelemetryHistory,
    pub failure_log: HashMap<String, u32>, // Tool -> Failure Count

    // Unified Runtime Extensions
    pub job_registry: HashMap<String, JobInfo>, // UUID -> Job
    pub enrolled_sessions: HashMap<u32, EnrolledSession>, // PID -> Session
    pub last_used_terminal_pid: Option<u32>,
    pub execution_event_bus: Vec<SemanticEvent>,

    // Verification & Staleness Engine
    pub observed_files: HashMap<String, ObservedResource>,
    pub observed_processes: HashMap<u32, ObservedResource>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JobInfo {
    pub uuid: String,
    pub intent: String,
    pub pid_chain: Vec<u32>,
    pub spawn_signature: String,
    pub status: JobStatus,
    pub start_time: i64,
    pub last_update: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum JobStatus {
    Initializing,
    Running,
    Verifying,
    Completed,
    Failed(String),
    Detached,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SemanticEvent {
    pub job_uuid: String,
    pub timestamp: i64,
    pub payload: EventPayload,
    pub source_pid: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", content = "data")]
pub enum EventPayload {
    Progress(f32),
    Speed(String),
    Checkpoint(String),
    HealthCheck(bool),
    Error(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnrolledSession {
    pub pid: u32,
    pub shell_type: String,
    pub trust_level: TrustLevel,
    pub enrolled_at: i64,
    #[serde(default)]
    pub human_name: String,
    #[serde(default)]
    pub origin: String,
    #[serde(default)]
    pub parent_pid: Option<u32>,
    #[serde(default)]
    pub window_title: String,
    #[serde(default)]
    pub command_line: String,
    #[serde(default)]
    pub cwd: String,
    #[serde(default)]
    pub last_seen: i64,
    #[serde(default)]
    pub last_used: Option<i64>,
    #[serde(default)]
    pub last_buffer_tail: String,
    #[serde(default)]
    pub active: bool,
    #[serde(default)]
    pub working_score: u32,
    #[serde(default)]
    pub command_history: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum TrustLevel {
    Unenrolled, // Metadata only
    Enrolled,   // Semantic Read
    Trusted,    // Command Injection Allowed
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct MachineInfo {
    pub os_version: String,
    pub hostname: String,
    pub manufacturer: String,
    pub model: String,
    pub cpu: String,
    pub gpu: Vec<String>,
    pub installed_tools: Vec<String>, // e.g., ["LibreHardwareMonitor", "Lenovo Vantage"]
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CapabilityGraph {
    pub goals: HashMap<String, GoalDefinition>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GoalDefinition {
    pub providers: Vec<Provider>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Provider {
    pub name: String,
    pub confidence_profile: ConfidenceProfile,
    pub health: ProviderHealth,
    pub last_verified: Option<i64>,
    pub decay_rate: f32, // Rate at which confidence in health decay per turn
    pub requires_admin: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConfidenceProfile {
    pub accuracy: f32,
    pub latency: f32,
    pub stability: f32,
    pub hardware_coverage: f32,
}

impl Default for ConfidenceProfile {
    fn default() -> Self {
        Self {
            accuracy: 0.5,
            latency: 0.5,
            stability: 0.5,
            hardware_coverage: 0.5,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum ProviderHealth {
    Healthy,
    Degraded,
    Offline,
    Untested,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct TelemetryHistory {
    pub metrics: HashMap<String, Vec<MetricValue>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MetricValue {
    pub timestamp: i64,
    pub value: f64,
    pub unit: String,
}

impl WorldModel {
    pub fn new() -> Self {
        Self::default()
    }

    /// Mutate WorldModel from verified OS execution events.
    pub fn apply_event(&mut self, event: &AgentEvent) {
        match event {
            AgentEvent::FileObserved {
                path,
                exists,
                size_bytes,
                modified_at: _,
                timestamp,
            } => {
                if *exists {
                    self.observed_files.insert(
                        path.clone(),
                        ObservedResource {
                            entity_id: path.clone(),
                            resource_type: "file".to_string(),
                            observed_at: *timestamp,
                            ttl_seconds: 300, // 5 minutes freshness TTL
                            status: VerificationStatus::Verified,
                            confidence: ConfidenceLevel::High,
                            metadata: serde_json::json!({ "size_bytes": size_bytes }),
                        },
                    );
                } else {
                    self.observed_files.remove(path);
                }
            }
            AgentEvent::ProcessObserved {
                pid,
                status,
                cmd_line,
                timestamp,
            } => {
                if status == "RUNNING" || status == "ACTIVE" {
                    self.observed_processes.insert(
                        *pid,
                        ObservedResource {
                            entity_id: cmd_line.clone(),
                            resource_type: "process".to_string(),
                            observed_at: *timestamp,
                            ttl_seconds: 60, // 1 minute process TTL
                            status: VerificationStatus::Verified,
                            confidence: ConfidenceLevel::High,
                            metadata: serde_json::json!({ "cmd_line": cmd_line }),
                        },
                    );
                } else {
                    self.observed_processes.remove(pid);
                }
            }
            AgentEvent::ToolSucceeded {
                action_name,
                output,
                timestamp,
                ..
            } => {
                if action_name == "write_file"
                    || action_name == "edit_file"
                    || action_name == "create_document"
                {
                    if let Some(path) = output.get("path").and_then(|p| p.as_str()) {
                        self.observed_files.insert(
                            path.to_string(),
                            ObservedResource {
                                entity_id: path.to_string(),
                                resource_type: "file".to_string(),
                                observed_at: *timestamp,
                                ttl_seconds: 300,
                                status: VerificationStatus::Verified,
                                confidence: ConfidenceLevel::High,
                                metadata: output.clone(),
                            },
                        );
                    }
                }
            }
            _ => {}
        }
    }

    /// Render authoritative World Model OS snapshot for ContextBuilder
    pub fn render_world_snapshot(&self) -> String {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let mut out = String::from("<authoritative-world-state>\n");

        out.push_str("🖥️ OS MACHINE ENVIRONMENT:\n");
        if !self.machine_info.os_version.is_empty() {
            out.push_str(&format!("- OS: {}\n", self.machine_info.os_version));
        }
        if !self.machine_info.cpu.is_empty() {
            out.push_str(&format!("- CPU: {}\n", self.machine_info.cpu));
        }
        if !self.machine_info.gpu.is_empty() {
            out.push_str(&format!("- GPU: {}\n", self.machine_info.gpu.join(", ")));
        }

        if let Some(pid) = self.last_used_terminal_pid {
            if let Some(sess) = self.enrolled_sessions.get(&pid) {
                out.push_str(&format!(
                    "\n💻 ACTIVE TERMINAL:\n- PID: {} ({})\n- CWD: {}\n",
                    pid, sess.shell_type, sess.cwd
                ));
            }
        }

        out.push_str("\n📁 VERIFIED OBSERVED FILES:\n");
        if self.observed_files.is_empty() {
            out.push_str("- None recorded yet\n");
        } else {
            for (path, res) in &self.observed_files {
                let is_stale = now > res.observed_at + res.ttl_seconds;
                let status_str = if is_stale { "STALE" } else { "VERIFIED" };
                out.push_str(&format!("- [{}] {}\n", status_str, path));
            }
        }

        out.push_str("\n⚙️ RUNNING PROCESSES & JOBS:\n");
        if self.job_registry.is_empty() && self.observed_processes.is_empty() {
            out.push_str("- None active\n");
        } else {
            for (uuid, job) in &self.job_registry {
                out.push_str(&format!("- Job {}: {} ({:?})\n", uuid, job.intent, job.status));
            }
            for (pid, proc_res) in &self.observed_processes {
                let is_stale = now > proc_res.observed_at + proc_res.ttl_seconds;
                let status_str = if is_stale { "STALE" } else { "RUNNING" };
                out.push_str(&format!(
                    "- PID {} [{}]: {}\n",
                    pid, status_str, proc_res.entity_id
                ));
            }
        }

        out.push_str("</authoritative-world-state>");
        out
    }

    pub fn register_job(&mut self, job: JobInfo) {
        self.job_registry.insert(job.uuid.clone(), job);
    }

    pub fn add_event(&mut self, event: SemanticEvent) {
        self.execution_event_bus.push(event);
    }

    /// Automatically discovers initial capabilities based on machine info.
    pub fn discover_initial_capabilities(&mut self) {
        let mut temp_providers = vec![
            Provider {
                name: "PDH_PerformanceCounters".to_string(),
                confidence_profile: ConfidenceProfile {
                    accuracy: 0.9,
                    latency: 0.9,
                    stability: 0.95,
                    hardware_coverage: 0.99,
                },
                health: ProviderHealth::Untested,
                last_verified: None,
                decay_rate: 0.01,
                requires_admin: false,
            },
            Provider {
                name: "WMI_MSAcpi".to_string(),
                confidence_profile: ConfidenceProfile {
                    accuracy: 0.6,
                    latency: 0.3,
                    stability: 0.5,
                    hardware_coverage: 0.4,
                },
                health: ProviderHealth::Untested,
                last_verified: None,
                decay_rate: 0.05,
                requires_admin: true,
            },
        ];

        if self.machine_info.manufacturer.contains("Lenovo") {
            temp_providers.insert(
                0,
                Provider {
                    name: "Lenovo_Vantage_Telemetry".to_string(),
                    confidence_profile: ConfidenceProfile {
                        accuracy: 0.95,
                        latency: 0.9,
                        stability: 0.98,
                        hardware_coverage: 1.0,
                    },
                    health: ProviderHealth::Untested,
                    last_verified: None,
                    decay_rate: 0.02,
                    requires_admin: false,
                },
            );
        }

        self.capabilities.goals.insert(
            "read_cpu_temperature".to_string(),
            GoalDefinition {
                providers: temp_providers,
            },
        );

        self.capabilities.goals.insert(
            "optimize_performance".to_string(),
            GoalDefinition {
                providers: vec![
                    Provider {
                        name: "System_Power_Profiles".to_string(),
                        confidence_profile: ConfidenceProfile::default(),
                        health: ProviderHealth::Healthy,
                        last_verified: None,
                        decay_rate: 0.0,
                        requires_admin: false,
                    },
                    Provider {
                        name: "Process_Supervisor_Halt".to_string(),
                        confidence_profile: ConfidenceProfile::default(),
                        health: ProviderHealth::Healthy,
                        last_verified: None,
                        decay_rate: 0.0,
                        requires_admin: true,
                    },
                ],
            },
        );
    }

    /// Epistemic Decay: Ages beliefs to prevent "Learned Falsehood Persistence".
    pub fn apply_confidence_decay(&mut self) {
        for goal in self.capabilities.goals.values_mut() {
            for provider in &mut goal.providers {
                if provider.health == ProviderHealth::Offline
                    || provider.health == ProviderHealth::Degraded
                {
                    // Decay the accuracy metric specifically as a proxy for "trust in current health state"
                    provider.confidence_profile.accuracy -= provider.decay_rate;

                    // If trust drops low enough, reset to Untested to force revalidation
                    if provider.confidence_profile.accuracy < 0.2 {
                        provider.health = ProviderHealth::Untested;
                        provider.confidence_profile.accuracy = 0.5; // Reset to baseline
                    }
                }
            }
        }
    }

    /// Selective Cognitive Retrieval: Returns only context relevant to the user query.
    pub fn get_relevant_context(&self, query: &str) -> String {
        let lower = query.to_lowercase();
        let mut relevant_goals = Vec::new();
        let mut relevant_jobs = Vec::new();

        // 1. Cognitive Intent Routing (Basic Keyword Implementation)
        let is_job_query = lower.contains("status")
            || lower.contains("job")
            || lower.contains("download")
            || lower.contains("build")
            || lower.contains("background");
        let is_performance_query = lower.contains("optimize")
            || lower.contains("slow")
            || lower.contains("performance")
            || lower.contains("battery");
        let is_thermal_query = lower.contains("temp")
            || lower.contains("thermal")
            || lower.contains("heat")
            || lower.contains("cpu");

        // 2. Attention Routing: Pull relevant machine goals
        if is_thermal_query {
            if let Some(goal) = self.capabilities.goals.get("read_cpu_temperature") {
                relevant_goals.push(("read_cpu_temperature", goal));
            }
        }

        if is_performance_query {
            if let Some(goal) = self.capabilities.goals.get("optimize_performance") {
                relevant_goals.push(("optimize_performance", goal));
            }
        }

        // 3. Attention Routing: Pull relevant background jobs
        if is_job_query {
            for job in self.job_registry.values() {
                // Heuristic: If job intent matches query, or it's currently running
                if lower.contains(&job.intent.to_lowercase())
                    || job.status == JobStatus::Running
                    || job.status == JobStatus::Detached
                {
                    relevant_jobs.push(job);
                }
            }
        }

        if relevant_goals.is_empty() && relevant_jobs.is_empty() {
            return "No specific machine context identified for this query.".to_string();
        }

        let mut context = String::from("\n[COGNITIVE CAPABILITY RETRIEVAL]\n");

        if !relevant_goals.is_empty() {
            context.push_str("Verified execution pathways for your intent:\n");
            for (name, goal) in relevant_goals {
                context.push_str(&format!("\nGoal: {}\nProviders:\n", name));
                for p in &goal.providers {
                    let health_str = match p.health {
                        ProviderHealth::Healthy => "✅ Healthy",
                        ProviderHealth::Degraded => "⚠️ Degraded",
                        ProviderHealth::Offline => "❌ Offline",
                        ProviderHealth::Untested => "❓ Untested",
                    };
                    context.push_str(&format!(
                        "  - {} (Accuracy: {:.2}, Latency: {:.2}, Stability: {:.2}, Health: {})\n",
                        p.name,
                        p.confidence_profile.accuracy,
                        p.confidence_profile.latency,
                        p.confidence_profile.stability,
                        health_str
                    ));
                }
            }
        }

        if !relevant_jobs.is_empty() {
            context.push_str("\n[BACKGROUND JOB STATUS]\n");
            for job in relevant_jobs {
                context.push_str(&format!(
                    "- ID: {} (Intent: {})\n  Status: {:?}\n  Uptime: {}s\n",
                    job.uuid,
                    job.intent,
                    job.status,
                    (chrono::Utc::now().timestamp() - job.start_time)
                ));

                // Pull last 3 semantic events for this job
                let events: Vec<_> = self
                    .execution_event_bus
                    .iter()
                    .filter(|e| e.job_uuid == job.uuid)
                    .rev()
                    .take(3)
                    .collect();

                if !events.is_empty() {
                    context.push_str("  Recent Events:\n");
                    for e in events {
                        context.push_str(&format!("    - {:?}\n", e.payload));
                    }
                }
            }
        }

        // 4. Proactive Predictive Intelligence
        if let Some(prediction) = self.predict_system_state(&lower) {
            context.push_str(&format!(
                "\n[PREDICTIVE RUNTIME INTELLIGENCE]\n⚠️ {}\n",
                prediction
            ));
        }

        context
    }

    /// Predictive Intelligence Engine: Analyzes trends to prevent failures.
    fn predict_system_state(&self, context_query: &str) -> Option<String> {
        if context_query.contains("temp") || context_query.contains("thermal") {
            if let Some(temps) = self.telemetry_history.metrics.get("cpu_temp") {
                if temps.len() >= 3 {
                    let last_3: Vec<_> = temps.iter().rev().take(3).collect();
                    if last_3[0].value > last_3[1].value && last_3[1].value > last_3[2].value {
                        return Some("Thermal trend rising rapidly. Throttling likely within 5 minutes. Proactive intervention recommended.".to_string());
                    }
                }
            }
        }
        None
    }

    /// Dynamic Goal Expansion: Decomposes a high-level goal into context-aware sub-steps.
    pub fn dynamic_expand_goal(&self, goal_name: &str, context: &str) -> Vec<String> {
        let lower = context.to_lowercase();
        match goal_name {
            "optimize_performance" => {
                let mut steps =
                    vec!["Analyze CPU temperature and thermal throttling state.".to_string()];

                if lower.contains("battery") {
                    steps.push(
                        "Scan for high-energy background processes (Chrome, Electron, etc)."
                            .to_string(),
                    );
                    steps.push(
                        "Check active Power Profile and suggest 'Battery Saver' if on DC."
                            .to_string(),
                    );
                } else if lower.contains("game") || lower.contains("lag") {
                    steps.push(
                        "Identify high-impact background processes via Process Supervisor."
                            .to_string(),
                    );
                    steps.push(
                        "Check active Power Profile and suggest 'Best Performance'.".to_string(),
                    );
                    steps.push("Verify GPU utilization and VRAM pressure.".to_string());
                }

                steps.push("Verify disk I/O wait times for potential bottlenecks.".to_string());
                steps
            }
            _ => vec![format!("Execute standard pathway for {}.", goal_name)],
        }
    }
}
