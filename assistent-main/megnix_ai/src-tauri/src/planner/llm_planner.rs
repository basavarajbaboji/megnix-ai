// src-tauri/src/planner/llm_planner.rs
// LLM-Driven Planner — generates structured execution plans from natural language goals.
//
// The planner takes a high-level goal (e.g., "add a login page") and produces
// a PlanIR (intermediate representation) with typed steps and dependency tracking.
//
// In Planned mode, the plan is presented to the user for review before execution.
// In Adaptive mode, the planner can generate single-step plans iteratively.
//
// The planner uses the LLM as a policy oracle — it generates structured JSON
// plans, not free-text commands. The runtime then executes the plan deterministically.

use crate::actions::{Action, ActionCall, ActionCategory};
use crate::planner::plan_ir::{PlanIR, PlanStep, StepStatus};
use crate::runtime::service_trait::ServiceCapability;
use serde::{Deserialize, Serialize};

// ── Plan Schema (LLM Output Format) ────────────────────────────────────────

/// The JSON schema that the LLM should output when generating a plan.
/// This is a simplified, validated intermediate format before conversion to PlanIR.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlanSchema {
    /// A short title for the plan.
    pub title: String,
    /// The ordered list of steps.
    pub steps: Vec<PlanStepSchema>,
}

/// A single step in the LLM-generated plan schema.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlanStepSchema {
    /// Human-readable step ID (e.g., "step_1", "create_file").
    pub id: String,
    /// Description of what this step does.
    pub description: String,
    /// The service to invoke (e.g., "terminal", "filesystem", "git").
    pub service: String,
    /// The operation to perform (service-specific).
    pub operation: String,
    /// Arguments for the operation (freeform JSON).
    #[serde(default)]
    pub args: serde_json::Value,
    /// IDs of steps that must complete before this one.
    #[serde(default)]
    pub depends_on: Vec<String>,
}

// ── Plan Errors ─────────────────────────────────────────────────────────────

#[derive(Debug, Clone)]
pub enum PlanError {
    /// The LLM output could not be parsed as valid JSON.
    ParseError(String),
    /// The plan schema is invalid (e.g., circular dependencies, missing step IDs).
    ValidationError(String),
    /// The LLM did not produce a plan (empty output or refusal).
    EmptyPlan,
    /// An LLM API call failed.
    LlmError(String),
}

impl std::fmt::Display for PlanError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PlanError::ParseError(msg) => write!(f, "Plan parse error: {}", msg),
            PlanError::ValidationError(msg) => write!(f, "Plan validation error: {}", msg),
            PlanError::EmptyPlan => write!(f, "LLM returned an empty plan"),
            PlanError::LlmError(msg) => write!(f, "LLM error: {}", msg),
        }
    }
}

// ── LLM Planner ─────────────────────────────────────────────────────────────

/// The LLM-driven planner. Generates structured plans from natural language goals.
pub struct LlmPlanner;

impl LlmPlanner {
    /// Build the planning prompt that instructs the LLM to output structured JSON.
    ///
    /// The prompt includes:
    /// - The goal/task description
    /// - Available service schemas (so the LLM knows what tools it can use)
    /// - The expected output JSON format
    /// - Workspace context summary
    pub fn build_planning_prompt(
        goal: &str,
        available_services: &[serde_json::Value],
        context_summary: &str,
    ) -> String {
        let services_json =
            serde_json::to_string_pretty(available_services).unwrap_or_else(|_| "[]".to_string());

        format!(
            r#"You are a task planner. Given the user's goal, produce a structured execution plan as JSON.

## Available Services
{services_json}

## Current Context
{context_summary}

## User Goal
{goal}

## Output Format
Respond with ONLY a JSON object matching this schema (no markdown, no explanation):
{{
  "title": "Short plan title",
  "steps": [
    {{
      "id": "step_1",
      "description": "What this step does",
      "service": "service_name",
      "operation": "operation_name",
      "args": {{}},
      "depends_on": []
    }}
  ]
}}

Rules:
- Each step must have a unique `id`.
- Use `depends_on` to express ordering constraints (reference other step IDs).
- Steps without dependencies can run in any order.
- Only use services from the Available Services list.
- Keep the plan minimal — use the fewest steps needed."#
        )
    }

    /// Parse raw LLM output into a PlanSchema.
    /// Handles common LLM output quirks (markdown code fences, extra whitespace).
    pub fn parse_plan_output(raw: &str) -> Result<PlanSchema, PlanError> {
        let trimmed = raw.trim();

        // Strip markdown code fences if present
        let json_str = if trimmed.starts_with("```json") {
            trimmed
                .strip_prefix("```json")
                .unwrap_or(trimmed)
                .strip_suffix("```")
                .unwrap_or(trimmed)
                .trim()
        } else if trimmed.starts_with("```") {
            trimmed
                .strip_prefix("```")
                .unwrap_or(trimmed)
                .strip_suffix("```")
                .unwrap_or(trimmed)
                .trim()
        } else {
            trimmed
        };

        if json_str.is_empty() {
            return Err(PlanError::EmptyPlan);
        }

        serde_json::from_str::<PlanSchema>(json_str).map_err(|e| {
            PlanError::ParseError(format!(
                "{}: input was: {}",
                e,
                crate::safe_truncate_str(json_str, 200)
            ))
        })
    }

    /// Validate a PlanSchema for structural correctness.
    ///
    /// Checks:
    /// - No duplicate step IDs
    /// - All dependency references point to existing steps
    /// - No circular dependencies (simple check: no step depends on itself)
    /// - At least one step exists
    pub fn validate_plan(plan: &PlanSchema) -> Result<(), PlanError> {
        if plan.steps.is_empty() {
            return Err(PlanError::ValidationError(
                "Plan must have at least one step".to_string(),
            ));
        }

        // Check for duplicate IDs
        let mut seen_ids = std::collections::HashSet::new();
        for step in &plan.steps {
            if !seen_ids.insert(&step.id) {
                return Err(PlanError::ValidationError(format!(
                    "Duplicate step ID: '{}'",
                    step.id
                )));
            }
        }

        // Check that all dependency references exist
        for step in &plan.steps {
            for dep in &step.depends_on {
                if !seen_ids.contains(dep) {
                    return Err(PlanError::ValidationError(format!(
                        "Step '{}' depends on '{}' which does not exist",
                        step.id, dep
                    )));
                }
                // Simple self-dependency check
                if dep == &step.id {
                    return Err(PlanError::ValidationError(format!(
                        "Step '{}' depends on itself",
                        step.id
                    )));
                }
            }
        }

        Ok(())
    }

    /// Convert a validated PlanSchema into a PlanIR that the Orchestrator can execute.
    ///
    /// Each PlanStepSchema is converted into a PlanStep with a generic ActionCall.
    /// The actual service dispatch happens at execution time via the ServiceRegistry,
    /// not at planning time.
    pub fn schema_to_plan_ir(plan_id: String, schema: PlanSchema) -> PlanIR {
        let steps = schema
            .steps
            .into_iter()
            .map(|step_schema| {
                // Create a generic ActionCall that carries the service/operation info.
                // The Orchestrator will use the service name and operation to dispatch
                // through the ServiceRegistry at execution time.
                let action = ActionCall {
                    id: step_schema.id.clone(),
                    category: ActionCategory::System,
                    action: Action::WaitMilliseconds { ms: 0 }, // Placeholder — actual dispatch uses ServiceRegistry
                    timestamp: chrono::Utc::now().timestamp_millis(),
                    retry: None,
                    auto_approve: false,
                    is_confirmed: false,
                    recovery_attempt: false,
                };

                PlanStep {
                    id: step_schema.id,
                    description: step_schema.description,
                    action,
                    status: StepStatus::Pending,
                    result: None,
                    depends_on: step_schema.depends_on,
                    service: step_schema.service,
                    operation: step_schema.operation,
                    args: step_schema.args,
                }
            })
            .collect();

        PlanIR::new(plan_id, steps)
    }

    /// Full pipeline: parse → validate → convert to PlanIR.
    pub fn process_llm_output(plan_id: String, raw_output: &str) -> Result<PlanIR, PlanError> {
        let schema = Self::parse_plan_output(raw_output)?;
        Self::validate_plan(&schema)?;
        Ok(Self::schema_to_plan_ir(plan_id, schema))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_valid_plan_json() {
        let raw = r#"{
            "title": "Test Plan",
            "steps": [
                {
                    "id": "step_1",
                    "description": "Read the file",
                    "service": "filesystem",
                    "operation": "read",
                    "args": {"path": "src/main.rs"},
                    "depends_on": []
                },
                {
                    "id": "step_2",
                    "description": "Run tests",
                    "service": "terminal",
                    "operation": "run",
                    "args": {"command": "cargo test"},
                    "depends_on": ["step_1"]
                }
            ]
        }"#;

        let schema = LlmPlanner::parse_plan_output(raw).unwrap();
        assert_eq!(schema.title, "Test Plan");
        assert_eq!(schema.steps.len(), 2);
        assert_eq!(schema.steps[1].depends_on, vec!["step_1"]);
    }

    #[test]
    fn parse_plan_with_markdown_fences() {
        let raw = r#"```json
{
    "title": "Fenced Plan",
    "steps": [{"id": "a", "description": "do a", "service": "terminal", "operation": "run", "args": {}}]
}
```"#;

        let schema = LlmPlanner::parse_plan_output(raw).unwrap();
        assert_eq!(schema.title, "Fenced Plan");
    }

    #[test]
    fn parse_empty_input_returns_error() {
        let result = LlmPlanner::parse_plan_output("");
        assert!(matches!(result, Err(PlanError::EmptyPlan)));
    }

    #[test]
    fn parse_invalid_json_returns_error() {
        let result = LlmPlanner::parse_plan_output("not json at all");
        assert!(matches!(result, Err(PlanError::ParseError(_))));
    }

    #[test]
    fn validate_rejects_empty_plan() {
        let schema = PlanSchema {
            title: "Empty".to_string(),
            steps: vec![],
        };
        let result = LlmPlanner::validate_plan(&schema);
        assert!(matches!(result, Err(PlanError::ValidationError(_))));
    }

    #[test]
    fn validate_rejects_duplicate_ids() {
        let schema = PlanSchema {
            title: "Dups".to_string(),
            steps: vec![
                PlanStepSchema {
                    id: "a".to_string(),
                    description: "first".to_string(),
                    service: "terminal".to_string(),
                    operation: "run".to_string(),
                    args: serde_json::json!({}),
                    depends_on: vec![],
                },
                PlanStepSchema {
                    id: "a".to_string(), // duplicate
                    description: "second".to_string(),
                    service: "terminal".to_string(),
                    operation: "run".to_string(),
                    args: serde_json::json!({}),
                    depends_on: vec![],
                },
            ],
        };
        let result = LlmPlanner::validate_plan(&schema);
        assert!(
            matches!(result, Err(PlanError::ValidationError(msg)) if msg.contains("Duplicate"))
        );
    }

    #[test]
    fn validate_rejects_missing_dependency() {
        let schema = PlanSchema {
            title: "Missing Dep".to_string(),
            steps: vec![PlanStepSchema {
                id: "a".to_string(),
                description: "depends on ghost".to_string(),
                service: "terminal".to_string(),
                operation: "run".to_string(),
                args: serde_json::json!({}),
                depends_on: vec!["nonexistent".to_string()],
            }],
        };
        let result = LlmPlanner::validate_plan(&schema);
        assert!(
            matches!(result, Err(PlanError::ValidationError(msg)) if msg.contains("does not exist"))
        );
    }

    #[test]
    fn validate_rejects_self_dependency() {
        let schema = PlanSchema {
            title: "Self Dep".to_string(),
            steps: vec![PlanStepSchema {
                id: "a".to_string(),
                description: "depends on itself".to_string(),
                service: "terminal".to_string(),
                operation: "run".to_string(),
                args: serde_json::json!({}),
                depends_on: vec!["a".to_string()],
            }],
        };
        let result = LlmPlanner::validate_plan(&schema);
        assert!(
            matches!(result, Err(PlanError::ValidationError(msg)) if msg.contains("depends on itself"))
        );
    }

    #[test]
    fn schema_converts_to_plan_ir() {
        let schema = PlanSchema {
            title: "Convert Test".to_string(),
            steps: vec![
                PlanStepSchema {
                    id: "s1".to_string(),
                    description: "Step 1".to_string(),
                    service: "filesystem".to_string(),
                    operation: "read".to_string(),
                    args: serde_json::json!({"path": "test.txt"}),
                    depends_on: vec![],
                },
                PlanStepSchema {
                    id: "s2".to_string(),
                    description: "Step 2".to_string(),
                    service: "terminal".to_string(),
                    operation: "run".to_string(),
                    args: serde_json::json!({"cmd": "echo hello"}),
                    depends_on: vec!["s1".to_string()],
                },
            ],
        };

        let plan = LlmPlanner::schema_to_plan_ir("test-plan".to_string(), schema);
        assert_eq!(plan.id, "test-plan");
        assert_eq!(plan.steps.len(), 2);
        assert_eq!(plan.steps[0].id, "s1");
        assert_eq!(plan.steps[1].depends_on, vec!["s1"]);
        assert_eq!(plan.steps[0].status, StepStatus::Pending);
    }

    #[test]
    fn full_pipeline_works() {
        let raw = r#"{
            "title": "Full Pipeline Test",
            "steps": [
                {"id": "a", "description": "do a", "service": "terminal", "operation": "run", "args": {"cmd": "echo hi"}}
            ]
        }"#;

        let plan = LlmPlanner::process_llm_output("plan-123".to_string(), raw).unwrap();
        assert_eq!(plan.id, "plan-123");
        assert_eq!(plan.steps.len(), 1);
        assert_eq!(plan.steps[0].id, "a");
    }

    #[test]
    fn planning_prompt_includes_goal_and_services() {
        let services = vec![serde_json::json!({
            "service": "terminal",
            "capabilities": ["run_shell"]
        })];

        let prompt =
            LlmPlanner::build_planning_prompt("build the project", &services, "workspace: /src");

        assert!(prompt.contains("build the project"));
        assert!(prompt.contains("terminal"));
        assert!(prompt.contains("workspace: /src"));
        assert!(prompt.contains("JSON"));
    }
}
