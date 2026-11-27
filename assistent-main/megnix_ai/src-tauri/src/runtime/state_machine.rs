use std::collections::HashSet;

use crate::actions::ActionResult;
use crate::planner::plan_ir::{PlanIR, PlanStatus, PlanStep, StepStatus};

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SessionMode {
    Direct,
    Adaptive,
    Planned,
}

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ExecutionPhase {
    Intake,
    Plan,
    Act,
    Validate,
    Done,
    Failed,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
pub enum ValidationError {
    DuplicateStep(String),
    MissingStep(String),
    DependencyNotSatisfied {
        step_id: String,
        dependency_id: String,
    },
    StepFailed {
        step_id: String,
        message: String,
    },
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
pub enum ValidationDecision {
    Continue,
    Complete,
    Halt(ValidationError),
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct AgentExecutionState {
    pub session_id: String,
    pub mode: SessionMode,
    pub phase: ExecutionPhase,
    pub plan: Option<PlanIR>,
    pub executed_step_ids: HashSet<String>,
    pub max_retries: u32,
}

impl AgentExecutionState {
    pub fn new(session_id: impl Into<String>, mode: SessionMode) -> Self {
        Self {
            session_id: session_id.into(),
            mode,
            phase: ExecutionPhase::Intake,
            plan: None,
            executed_step_ids: HashSet::new(),
            max_retries: 2,
        }
    }

    pub fn attach_plan(&mut self, mut plan: PlanIR) {
        plan.status = PlanStatus::Pending;
        self.plan = Some(plan);
        self.phase = ExecutionPhase::Plan;
        self.executed_step_ids.clear();
    }

    pub fn next_executable_step(&self) -> Option<&PlanStep> {
        let plan = self.plan.as_ref()?;
        plan.steps.iter().find(|step| {
            step.status == StepStatus::Pending
                && step
                    .depends_on
                    .iter()
                    .all(|dep| self.executed_step_ids.contains(dep))
        })
    }

    pub fn mark_running(&mut self, step_id: &str) -> ValidationDecision {
        let Some(plan) = self.plan.as_mut() else {
            return ValidationDecision::Halt(ValidationError::MissingStep(step_id.to_string()));
        };

        if self.executed_step_ids.contains(step_id) {
            return ValidationDecision::Halt(ValidationError::DuplicateStep(step_id.to_string()));
        }

        let Some(step) = plan.steps.iter_mut().find(|step| step.id == step_id) else {
            return ValidationDecision::Halt(ValidationError::MissingStep(step_id.to_string()));
        };

        for dependency_id in &step.depends_on {
            if !self.executed_step_ids.contains(dependency_id) {
                return ValidationDecision::Halt(ValidationError::DependencyNotSatisfied {
                    step_id: step_id.to_string(),
                    dependency_id: dependency_id.clone(),
                });
            }
        }

        step.status = StepStatus::Running;
        plan.status = PlanStatus::Executing;
        self.phase = ExecutionPhase::Act;
        ValidationDecision::Continue
    }

    pub fn apply_result(&mut self, step_id: &str, result: ActionResult) -> ValidationDecision {
        let Some(plan) = self.plan.as_mut() else {
            return ValidationDecision::Halt(ValidationError::MissingStep(step_id.to_string()));
        };

        if self.executed_step_ids.contains(step_id) {
            return ValidationDecision::Halt(ValidationError::DuplicateStep(step_id.to_string()));
        }

        let Some(step) = plan.steps.iter_mut().find(|step| step.id == step_id) else {
            return ValidationDecision::Halt(ValidationError::MissingStep(step_id.to_string()));
        };

        if result.success {
            step.status = StepStatus::Succeeded;
            step.result = Some(result);
            self.executed_step_ids.insert(step_id.to_string());
            self.phase = ExecutionPhase::Validate;

            if plan.steps.iter().all(|step| {
                step.status == StepStatus::Succeeded || step.status == StepStatus::Skipped
            }) {
                plan.status = PlanStatus::Completed;
                self.phase = ExecutionPhase::Done;
                ValidationDecision::Complete
            } else {
                ValidationDecision::Continue
            }
        } else {
            let message = result
                .error
                .clone()
                .unwrap_or_else(|| result.message.clone());
            step.status = StepStatus::Failed;
            step.result = Some(result);
            plan.status = PlanStatus::Failed;
            self.phase = ExecutionPhase::Failed;
            ValidationDecision::Halt(ValidationError::StepFailed {
                step_id: step_id.to_string(),
                message,
            })
        }
    }
}

#[derive(Debug, Default, Clone, Copy)]
pub struct ExecutionValidator;

impl ExecutionValidator {
    pub fn validate_next(state: &AgentExecutionState) -> ValidationDecision {
        let Some(plan) = state.plan.as_ref() else {
            return ValidationDecision::Complete;
        };

        if plan
            .steps
            .iter()
            .all(|step| step.status == StepStatus::Succeeded || step.status == StepStatus::Skipped)
        {
            return ValidationDecision::Complete;
        }

        for step in &plan.steps {
            if state.executed_step_ids.contains(&step.id) && step.status != StepStatus::Succeeded {
                return ValidationDecision::Halt(ValidationError::DuplicateStep(step.id.clone()));
            }

            if step.status == StepStatus::Pending {
                for dependency_id in &step.depends_on {
                    let dependency_done = plan.steps.iter().any(|candidate| {
                        candidate.id == *dependency_id
                            && (candidate.status == StepStatus::Succeeded
                                || candidate.status == StepStatus::Skipped)
                    });
                    if !dependency_done {
                        return ValidationDecision::Continue;
                    }
                }
            }
        }

        ValidationDecision::Continue
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::{Action, ActionCall, ActionCategory};

    fn wait_step(id: &str, depends_on: Vec<String>) -> PlanStep {
        PlanStep {
            id: id.to_string(),
            description: format!("wait step {}", id),
            action: ActionCall {
                id: id.to_string(),
                category: ActionCategory::System,
                action: Action::WaitMilliseconds { ms: 1 },
                timestamp: 0,
                retry: None,
                auto_approve: true,
                is_confirmed: true,
                recovery_attempt: false,
            },
            status: StepStatus::Pending,
            result: None,
            depends_on,
            service: String::new(),
            operation: String::new(),
            args: serde_json::Value::Null,
        }
    }

    #[test]
    fn planned_state_executes_steps_once_and_completes() {
        let mut state = AgentExecutionState::new("session-1", SessionMode::Planned);
        state.attach_plan(PlanIR::new(
            "plan-1".to_string(),
            vec![
                wait_step("a", vec![]),
                wait_step("b", vec!["a".to_string()]),
            ],
        ));

        assert_eq!(state.next_executable_step().unwrap().id, "a");
        assert_eq!(state.mark_running("a"), ValidationDecision::Continue);
        assert_eq!(
            state.apply_result(
                "a",
                ActionResult::success("a".to_string(), "ok".to_string(), None)
            ),
            ValidationDecision::Continue
        );
        assert_eq!(state.next_executable_step().unwrap().id, "b");
        assert_eq!(state.mark_running("b"), ValidationDecision::Continue);
        assert_eq!(
            state.apply_result(
                "b",
                ActionResult::success("b".to_string(), "ok".to_string(), None)
            ),
            ValidationDecision::Complete
        );
        assert_eq!(state.phase, ExecutionPhase::Done);
    }

    #[test]
    fn validator_rejects_duplicate_result_application() {
        let mut state = AgentExecutionState::new("session-1", SessionMode::Planned);
        state.attach_plan(PlanIR::new(
            "plan-1".to_string(),
            vec![wait_step("a", vec![])],
        ));

        assert_eq!(state.mark_running("a"), ValidationDecision::Continue);
        assert_eq!(
            state.apply_result(
                "a",
                ActionResult::success("a".to_string(), "ok".to_string(), None)
            ),
            ValidationDecision::Complete
        );

        assert_eq!(
            state.apply_result(
                "a",
                ActionResult::success("a".to_string(), "again".to_string(), None)
            ),
            ValidationDecision::Halt(ValidationError::DuplicateStep("a".to_string()))
        );
    }

    #[test]
    fn validator_blocks_unsatisfied_dependencies() {
        let mut state = AgentExecutionState::new("session-1", SessionMode::Planned);
        state.attach_plan(PlanIR::new(
            "plan-1".to_string(),
            vec![wait_step("a", vec!["missing".to_string()])],
        ));

        assert_eq!(
            state.mark_running("a"),
            ValidationDecision::Halt(ValidationError::DependencyNotSatisfied {
                step_id: "a".to_string(),
                dependency_id: "missing".to_string(),
            })
        );
    }
}
