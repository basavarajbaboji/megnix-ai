// src-tauri/src/workflows.rs
// Productivity Flows / Workspace Mode
// Chain multiple system actions into one-shot triggers

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::time::Duration;

/// Individual action in a workflow
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum WorkflowAction {
    OpenApp { target: String },
    OpenUrl { url: String },
    OpenFolder { path: String },
    SetVolume { level: u32 },
    SetBrightness { level: u32 },
    ToggleWifi { enable: bool },
    ToggleBluetooth { enable: bool },
    ToggleMute,
    OpenSettings { page: String },
    Wait { ms: u64 },
    // Future: CloseApp, SendNotification, etc.
}

/// A workflow is a named sequence of actions
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Workflow {
    pub name: String,
    pub description: String,
    pub trigger_phrases: Vec<String>,
    pub actions: Vec<WorkflowAction>,
    #[serde(default)]
    pub is_default: bool,
}

/// Result of executing an action
#[derive(Debug, Clone, Serialize)]
pub struct ActionResult {
    pub action_type: String,
    pub success: bool,
    pub message: String,
}

/// Result of executing a workflow
#[derive(Debug, Clone, Serialize)]
pub struct WorkflowResult {
    pub workflow_name: String,
    pub success: bool,
    pub actions_completed: usize,
    pub actions_total: usize,
    pub results: Vec<ActionResult>,
}

/// Workflow storage manager
pub struct WorkflowEngine {
    workflows: Vec<Workflow>,
    config_path: PathBuf,
}

impl WorkflowEngine {
    /// Load workflows from JSON or create defaults
    pub fn load() -> Self {
        let config_path = Self::get_config_path();

        if config_path.exists() {
            if let Ok(content) = fs::read_to_string(&config_path) {
                if let Ok(workflows) = serde_json::from_str::<Vec<Workflow>>(&content) {
                    println!("[WORKFLOWS] Loaded {} workflows", workflows.len());
                    return Self {
                        workflows,
                        config_path,
                    };
                }
            }
        }

        // Create defaults
        let defaults = Self::create_defaults();
        let engine = Self {
            workflows: defaults,
            config_path,
        };
        let _ = engine.save();
        engine
    }

    fn get_config_path() -> PathBuf {
        dirs_next::data_local_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("DesktopAssistant")
            .join("workflows.json")
    }

    /// Save workflows to JSON
    pub fn save(&self) -> anyhow::Result<()> {
        if let Some(parent) = self.config_path.parent() {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(&self.workflows)?;
        fs::write(&self.config_path, json)?;
        println!("[WORKFLOWS] Saved {} workflows", self.workflows.len());
        Ok(())
    }

    /// Get all workflows
    pub fn get_all(&self) -> &Vec<Workflow> {
        &self.workflows
    }

    /// Find workflow by name or trigger phrase
    pub fn find(&self, query: &str) -> Option<&Workflow> {
        let query_lower = query.to_lowercase();

        // Exact name match
        if let Some(w) = self
            .workflows
            .iter()
            .find(|w| w.name.to_lowercase() == query_lower)
        {
            return Some(w);
        }

        // Trigger phrase match
        self.workflows.iter().find(|w| {
            w.trigger_phrases.iter().any(|t| {
                query_lower.contains(&t.to_lowercase()) || t.to_lowercase().contains(&query_lower)
            })
        })
    }

    /// Add or update a workflow
    pub fn upsert(&mut self, workflow: Workflow) {
        if let Some(idx) = self.workflows.iter().position(|w| w.name == workflow.name) {
            self.workflows[idx] = workflow;
        } else {
            self.workflows.push(workflow);
        }
        let _ = self.save();
    }

    /// Delete a workflow by name
    pub fn delete(&mut self, name: &str) -> bool {
        let len_before = self.workflows.len();
        self.workflows.retain(|w| w.name != name);
        let deleted = self.workflows.len() < len_before;
        if deleted {
            let _ = self.save();
        }
        deleted
    }

    /// Create default workflows
    fn create_defaults() -> Vec<Workflow> {
        vec![
            Workflow {
                name: "Coding".to_string(),
                description: "Development environment setup".to_string(),
                trigger_phrases: vec![
                    "coding".to_string(),
                    "coding session".to_string(),
                    "dev mode".to_string(),
                    "programming".to_string(),
                    "development".to_string(),
                ],
                actions: vec![
                    WorkflowAction::OpenApp {
                        target: "vscode".to_string(),
                    },
                    WorkflowAction::Wait { ms: 500 },
                    WorkflowAction::OpenApp {
                        target: "chrome".to_string(),
                    },
                    WorkflowAction::Wait { ms: 300 },
                    WorkflowAction::OpenApp {
                        target: "spotify".to_string(),
                    },
                    WorkflowAction::SetVolume { level: 30 },
                    WorkflowAction::SetBrightness { level: 80 },
                ],
                is_default: true,
            },
            Workflow {
                name: "Gaming".to_string(),
                description: "Gaming mode with performance settings".to_string(),
                trigger_phrases: vec![
                    "gaming".to_string(),
                    "gaming mode".to_string(),
                    "game time".to_string(),
                    "play games".to_string(),
                ],
                actions: vec![
                    WorkflowAction::OpenApp {
                        target: "steam".to_string(),
                    },
                    WorkflowAction::Wait { ms: 500 },
                    WorkflowAction::OpenApp {
                        target: "discord".to_string(),
                    },
                    WorkflowAction::SetVolume { level: 80 },
                    WorkflowAction::SetBrightness { level: 100 },
                ],
                is_default: true,
            },
            Workflow {
                name: "Relax".to_string(),
                description: "Relaxation mode with ambient settings".to_string(),
                trigger_phrases: vec![
                    "relax".to_string(),
                    "relax mode".to_string(),
                    "chill".to_string(),
                    "chill mode".to_string(),
                    "wind down".to_string(),
                ],
                actions: vec![
                    WorkflowAction::OpenApp {
                        target: "spotify".to_string(),
                    },
                    WorkflowAction::SetVolume { level: 50 },
                    WorkflowAction::SetBrightness { level: 40 },
                ],
                is_default: true,
            },
            Workflow {
                name: "Focus".to_string(),
                description: "Deep work mode - minimal distractions".to_string(),
                trigger_phrases: vec![
                    "focus".to_string(),
                    "focus mode".to_string(),
                    "study".to_string(),
                    "study mode".to_string(),
                    "deep work".to_string(),
                    "concentrate".to_string(),
                ],
                actions: vec![
                    WorkflowAction::ToggleMute,
                    WorkflowAction::SetBrightness { level: 70 },
                ],
                is_default: true,
            },
            Workflow {
                name: "Meeting".to_string(),
                description: "Prepare for video calls".to_string(),
                trigger_phrases: vec![
                    "meeting".to_string(),
                    "meeting mode".to_string(),
                    "video call".to_string(),
                    "zoom call".to_string(),
                ],
                actions: vec![
                    WorkflowAction::SetVolume { level: 60 },
                    WorkflowAction::SetBrightness { level: 80 },
                    WorkflowAction::OpenApp {
                        target: "chrome".to_string(),
                    },
                ],
                is_default: true,
            },
        ]
    }
}

/// Execute a single workflow action
pub async fn execute_action(action: &WorkflowAction) -> ActionResult {
    use crate::app_registry::APP_REGISTRY;

    match action {
        WorkflowAction::OpenApp { target } => {
            println!("[WORKFLOW] Opening app: {}", target);
            let mut registry = APP_REGISTRY.lock().unwrap();
            let result = registry.resolve_and_validate(target);

            if result.found {
                match registry.launch(&result.resolved_path) {
                    Ok(_) => ActionResult {
                        action_type: "OpenApp".to_string(),
                        success: true,
                        message: format!("Opened {}", result.app_name),
                    },
                    Err(e) => ActionResult {
                        action_type: "OpenApp".to_string(),
                        success: false,
                        message: format!("Failed to open {}: {}", target, e),
                    },
                }
            } else {
                ActionResult {
                    action_type: "OpenApp".to_string(),
                    success: false,
                    message: format!("App not found: {}", target),
                }
            }
        }

        WorkflowAction::OpenUrl { url } => {
            println!("[WORKFLOW] Opening URL: {}", url);
            let full_url = if url.starts_with("http") {
                url.clone()
            } else {
                format!("https://{}", url)
            };

            match std::process::Command::new("cmd")
                .args(["/C", "start", "", &full_url])
                .spawn()
            {
                Ok(_) => ActionResult {
                    action_type: "OpenUrl".to_string(),
                    success: true,
                    message: format!("Opened {}", url),
                },
                Err(e) => ActionResult {
                    action_type: "OpenUrl".to_string(),
                    success: false,
                    message: format!("Failed: {}", e),
                },
            }
        }

        WorkflowAction::OpenFolder { path } => {
            println!("[WORKFLOW] Opening folder: {}", path);
            match std::process::Command::new("explorer").arg(path).spawn() {
                Ok(_) => ActionResult {
                    action_type: "OpenFolder".to_string(),
                    success: true,
                    message: format!("Opened {}", path),
                },
                Err(e) => ActionResult {
                    action_type: "OpenFolder".to_string(),
                    success: false,
                    message: format!("Failed: {}", e),
                },
            }
        }

        WorkflowAction::SetVolume { level } => {
            println!("[WORKFLOW] Setting volume: {}% (Not implemented)", level);
            ActionResult {
                action_type: "SetVolume".to_string(),
                success: false,
                message: "System control not available".to_string(),
            }
        }

        WorkflowAction::SetBrightness { level } => {
            println!(
                "[WORKFLOW] Setting brightness: {}% (Not implemented)",
                level
            );
            ActionResult {
                action_type: "SetBrightness".to_string(),
                success: false,
                message: "System control not available".to_string(),
            }
        }

        WorkflowAction::ToggleWifi { enable } => {
            println!(
                "[WORKFLOW] WiFi: {} (Not implemented)",
                if *enable { "on" } else { "off" }
            );
            ActionResult {
                action_type: "ToggleWifi".to_string(),
                success: false,
                message: "System control not available".to_string(),
            }
        }

        WorkflowAction::ToggleBluetooth { enable } => {
            println!(
                "[WORKFLOW] Bluetooth: {} (Not implemented)",
                if *enable { "on" } else { "off" }
            );
            ActionResult {
                action_type: "ToggleBluetooth".to_string(),
                success: false,
                message: "System control not available".to_string(),
            }
        }

        WorkflowAction::ToggleMute => {
            println!("[WORKFLOW] Toggling mute (Not implemented)");
            ActionResult {
                action_type: "ToggleMute".to_string(),
                success: false,
                message: "System control not available".to_string(),
            }
        }

        WorkflowAction::OpenSettings { page } => {
            println!("[WORKFLOW] Opening settings: {} (Not implemented)", page);
            ActionResult {
                action_type: "OpenSettings".to_string(),
                success: false,
                message: "System control not available".to_string(),
            }
        }

        WorkflowAction::Wait { ms } => {
            println!("[WORKFLOW] Waiting {}ms", ms);
            tokio::time::sleep(Duration::from_millis(*ms)).await;
            ActionResult {
                action_type: "Wait".to_string(),
                success: true,
                message: format!("Waited {}ms", ms),
            }
        }
    }
}

/// Execute a complete workflow
pub async fn execute_workflow(workflow: &Workflow) -> WorkflowResult {
    println!(
        "[WORKFLOW] Starting: {} ({} actions)",
        workflow.name,
        workflow.actions.len()
    );

    let mut results = Vec::new();
    let mut success_count = 0;

    for (i, action) in workflow.actions.iter().enumerate() {
        println!(
            "[WORKFLOW] Action {}/{}: {:?}",
            i + 1,
            workflow.actions.len(),
            action
        );

        let result = execute_action(action).await;

        if result.success {
            success_count += 1;
        }

        results.push(result);

        // Small delay between actions (except Wait which has its own)
        if !matches!(action, WorkflowAction::Wait { .. }) {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    let overall_success = success_count == workflow.actions.len();
    println!(
        "[WORKFLOW] Completed: {} ({}/{} succeeded)",
        workflow.name,
        success_count,
        workflow.actions.len()
    );

    WorkflowResult {
        workflow_name: workflow.name.clone(),
        success: overall_success,
        actions_completed: success_count,
        actions_total: workflow.actions.len(),
        results,
    }
}

// Singleton for global access
use once_cell::sync::Lazy;
use std::sync::Mutex;

pub static WORKFLOW_ENGINE: Lazy<Mutex<WorkflowEngine>> =
    Lazy::new(|| Mutex::new(WorkflowEngine::load()));

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_workflow_find_and_execute() {
        let test_wf = Workflow {
            name: "TestWaitWorkflow".to_string(),
            description: "Test wait action".to_string(),
            trigger_phrases: vec!["test wait".to_string()],
            actions: vec![WorkflowAction::Wait { ms: 10 }],
            is_default: false,
        };

        let result = execute_workflow(&test_wf).await;
        assert!(result.success);
        assert_eq!(result.actions_completed, 1);
        assert_eq!(result.workflow_name, "TestWaitWorkflow");
    }

    #[test]
    fn test_workflow_engine_upsert_and_find() {
        let mut engine = WorkflowEngine {
            workflows: Vec::new(),
            config_path: std::path::PathBuf::from("dummy_test_path.json"),
        };
        let test_wf = Workflow {
            name: "CustomFlow".to_string(),
            description: "Test workflow".to_string(),
            trigger_phrases: vec!["custom flow trigger".to_string()],
            actions: vec![WorkflowAction::Wait { ms: 5 }],
            is_default: false,
        };
        engine.upsert(test_wf);
        assert!(engine.find("CustomFlow").is_some());
        assert!(engine.find("custom flow trigger").is_some());
        assert!(engine.delete("CustomFlow"));
        assert!(engine.find("CustomFlow").is_none());
    }
}
