// src-tauri/src/runtime/orchestrator.rs
// Central Orchestrator — drives the agent FSM through deterministic phases.
//
// The Orchestrator is the "fat platform" that wraps the LLM (a thin policy oracle).
// It manages: phase transitions, plan execution, tool dispatch, validation,
// guardrail enforcement, and event emission.
//
// Core loop for Planned mode:
//   Intake → Plan → (Act → Validate)* → Done | Failed
//
// For Direct mode, it's a single: Intake → Act → Validate → Done
// For Adaptive mode: Intake → (Act → Validate)* → Done  (LLM decides next action each turn)

use crate::actions::{ActionCall, ActionResult};
use crate::planner::plan_ir::{PlanIR, PlanStatus, StepStatus};
use crate::runtime::event_bus::{EventBus, RuntimeEvent};
use crate::runtime::guardrails::{LoopDetector, RetryTracker};
use crate::runtime::state_machine::{
    AgentExecutionState, ExecutionPhase, ExecutionValidator, SessionMode, ValidationDecision,
    ValidationError,
};
use crate::workspace::ContextRegistry;
use std::time::Instant;

// ── Configuration ───────────────────────────────────────────────────────────

/// Configuration knobs for the orchestrator.
/// These replace prompt-based guardrails with code-enforced limits.
#[derive(Debug, Clone)]
pub struct OrchestratorConfig {
    /// Maximum number of LLM turns per session (prevents infinite loops).
    pub max_llm_turns: u32,
    /// Maximum retries per individual plan step before halting.
    pub max_retries_per_step: u32,
    /// Hard session timeout in seconds.
    pub session_timeout_secs: u64,
    /// Maximum identical (action, args) pairs before detecting a loop.
    pub max_identical_tool_calls: u32,
}

impl Default for OrchestratorConfig {
    fn default() -> Self {
        Self {
            max_llm_turns: 25,
            max_retries_per_step: 2,
            session_timeout_secs: 300,
            max_identical_tool_calls: 2,
        }
    }
}

// ── Result Types ────────────────────────────────────────────────────────────

/// The outcome of an orchestrated session.
#[derive(Debug, Clone)]
pub enum OrchestratorOutcome {
    /// All plan steps succeeded; the session is complete.
    Completed {
        session_id: String,
        total_steps: usize,
        duration_ms: u64,
    },
    /// The session was halted due to a validation error or guardrail.
    Halted {
        session_id: String,
        reason: String,
        completed_steps: usize,
        phase: ExecutionPhase,
    },
    /// A single direct action was executed.
    DirectResult(ActionResult),
}

// ── Orchestrator ────────────────────────────────────────────────────────────

/// The central orchestrator that drives the agent FSM.
///
/// Owns the `AgentExecutionState`, `ContextRegistry`, and `EventBus`.
/// External callers use `run_plan()`, `run_direct()`, or `run_adaptive()`
/// to drive execution.
pub struct Orchestrator {
    pub state: AgentExecutionState,
    pub context: ContextRegistry,
    pub event_bus: EventBus,
    pub config: OrchestratorConfig,
    pub loop_detector: LoopDetector,
    pub retry_tracker: RetryTracker,
    started_at: Instant,
    llm_turn_count: u32,
}

impl Orchestrator {
    /// Create a new orchestrator for the given session.
    pub fn new(
        session_id: impl Into<String>,
        mode: SessionMode,
        event_bus: EventBus,
        config: OrchestratorConfig,
    ) -> Self {
        Self {
            state: AgentExecutionState::new(session_id, mode),
            context: ContextRegistry::new(),
            event_bus,
            config,
            loop_detector: LoopDetector::new(),
            retry_tracker: RetryTracker::new(),
            started_at: Instant::now(),
            llm_turn_count: 0,
        }
    }

    /// Create an orchestrator with an existing context registry (for cache reuse).
    pub fn with_context(
        session_id: impl Into<String>,
        mode: SessionMode,
        event_bus: EventBus,
        config: OrchestratorConfig,
        context: ContextRegistry,
    ) -> Self {
        Self {
            state: AgentExecutionState::new(session_id, mode),
            context,
            event_bus,
            config,
            loop_detector: LoopDetector::new(),
            retry_tracker: RetryTracker::new(),
            started_at: Instant::now(),
            llm_turn_count: 0,
        }
    }

    // ── Phase Transition ────────────────────────────────────────────────

    /// Transition to a new phase, emitting an event.
    fn transition_to(&mut self, new_phase: ExecutionPhase) {
        let old_phase = self.state.phase;
        self.state.phase = new_phase;
        self.event_bus.emit(RuntimeEvent::PhaseTransition {
            from: old_phase,
            to: new_phase,
            session_id: self.state.session_id.clone(),
        });
    }

    // ── Guardrail Checks ────────────────────────────────────────────────

    /// Check if the session has exceeded its time budget.
    pub fn is_timed_out(&self) -> bool {
        self.started_at.elapsed().as_secs() >= self.config.session_timeout_secs
    }

    /// Check if the LLM turn budget is exhausted.
    pub fn is_turn_budget_exhausted(&self) -> bool {
        self.llm_turn_count >= self.config.max_llm_turns
    }

    /// Increment the LLM turn counter. Returns `Err` if budget exceeded.
    pub fn consume_llm_turn(&mut self) -> Result<u32, String> {
        self.llm_turn_count += 1;
        if self.is_turn_budget_exhausted() {
            let reason = format!(
                "LLM turn budget exhausted ({}/{})",
                self.llm_turn_count, self.config.max_llm_turns
            );
            self.event_bus.emit(RuntimeEvent::GuardrailTriggered {
                reason: reason.clone(),
            });
            Err(reason)
        } else {
            Ok(self.llm_turn_count)
        }
    }

    /// Check all guardrails. Returns an error message if any are violated.
    pub fn check_guardrails(&self) -> Result<(), String> {
        if self.is_timed_out() {
            let reason = format!(
                "Session timeout ({}s >= {}s limit)",
                self.started_at.elapsed().as_secs(),
                self.config.session_timeout_secs
            );
            self.event_bus.emit(RuntimeEvent::GuardrailTriggered {
                reason: reason.clone(),
            });
            return Err(reason);
        }
        if self.is_turn_budget_exhausted() {
            let reason = format!(
                "LLM turn budget exhausted ({}/{})",
                self.llm_turn_count, self.config.max_llm_turns
            );
            self.event_bus.emit(RuntimeEvent::GuardrailTriggered {
                reason: reason.clone(),
            });
            return Err(reason);
        }
        Ok(())
    }

    // ── Plan Execution ──────────────────────────────────────────────────

    /// Attach a plan and transition to the Plan phase.
    pub fn attach_plan(&mut self, plan: PlanIR) {
        let step_count = plan.steps.len();
        let plan_id = plan.id.clone();
        self.state.attach_plan(plan);
        self.event_bus.emit(RuntimeEvent::PlanAttached {
            plan_id,
            step_count,
        });
    }

    /// Get the next executable step from the plan (respecting dependencies).
    /// Returns `None` if no step is ready or the plan is complete.
    pub fn next_step(&self) -> Option<(String, String, ActionCall)> {
        let step = self.state.next_executable_step()?;
        Some((
            step.id.clone(),
            step.description.clone(),
            step.action.clone(),
        ))
    }

    /// Begin executing a step. Validates preconditions and emits events.
    /// Returns `Err` if the step cannot be started (duplicate, missing dependency, etc.).
    pub fn begin_step(&mut self, step_id: &str, description: &str) -> Result<(), String> {
        // Check guardrails first
        self.check_guardrails()?;

        let decision = self.state.mark_running(step_id);
        match decision {
            ValidationDecision::Continue => {
                self.event_bus.emit(RuntimeEvent::StepStarted {
                    step_id: step_id.to_string(),
                    description: description.to_string(),
                });
                Ok(())
            }
            ValidationDecision::Complete => {
                // Shouldn't happen during mark_running, but handle gracefully
                Ok(())
            }
            ValidationDecision::Halt(err) => {
                let reason = format!("Cannot start step '{}': {:?}", step_id, err);
                self.event_bus.emit(RuntimeEvent::GuardrailTriggered {
                    reason: reason.clone(),
                });
                Err(reason)
            }
        }
    }

    /// Complete a step with its result. Updates state, context, and emits events.
    /// Returns the validation decision (Continue, Complete, or Halt).
    pub fn complete_step(
        &mut self,
        step_id: &str,
        result: ActionResult,
        duration_ms: u64,
    ) -> ValidationDecision {
        let success = result.success;

        // Record in context registry
        self.context.update_tool_output(step_id, result.clone());
        self.event_bus.emit(RuntimeEvent::ToolOutputRecorded {
            step_id: step_id.to_string(),
            success,
        });

        // Apply result to state machine
        let decision = self.state.apply_result(step_id, result);

        // Emit step completion event
        self.event_bus.emit(RuntimeEvent::StepCompleted {
            step_id: step_id.to_string(),
            success,
            duration_ms,
        });

        // If complete, emit session completion
        if matches!(decision, ValidationDecision::Complete) {
            let total_steps = self.state.executed_step_ids.len();
            self.event_bus.emit(RuntimeEvent::SessionCompleted {
                session_id: self.state.session_id.clone(),
                total_steps,
                duration_ms: self.started_at.elapsed().as_millis() as u64,
            });
        }

        // If halted due to failure, emit the failure event
        if let ValidationDecision::Halt(ValidationError::StepFailed {
            ref step_id,
            ref message,
        }) = decision
        {
            self.event_bus.emit(RuntimeEvent::StepFailed {
                step_id: step_id.clone(),
                error: message.clone(),
                retries_left: 0,
            });
        }

        decision
    }

    /// Run the validation pass on current state.
    /// Returns the validator's decision about what to do next.
    pub fn validate(&self) -> ValidationDecision {
        ExecutionValidator::validate_next(&self.state)
    }

    // ── Direct Execution ────────────────────────────────────────────────

    /// Execute a single action in Direct mode.
    /// This wraps the action as a 1-step plan and runs it through the same
    /// validation and event-emission machinery.
    pub fn prepare_direct_execution(
        &mut self,
        action: ActionCall,
    ) -> Result<(String, ActionCall), String> {
        self.transition_to(ExecutionPhase::Act);
        let step_id = format!("direct_{}", action.id);
        // We don't use the plan system for direct mode — just track the step ID
        Ok((step_id, action))
    }

    /// Record the result of a direct execution.
    pub fn record_direct_result(
        &mut self,
        step_id: &str,
        result: ActionResult,
        duration_ms: u64,
    ) -> OrchestratorOutcome {
        let success = result.success;
        self.context.update_tool_output(step_id, result.clone());
        self.event_bus.emit(RuntimeEvent::StepCompleted {
            step_id: step_id.to_string(),
            success,
            duration_ms,
        });

        if success {
            self.transition_to(ExecutionPhase::Done);
        } else {
            self.transition_to(ExecutionPhase::Failed);
        }

        OrchestratorOutcome::DirectResult(result)
    }

    // ── Completion ──────────────────────────────────────────────────────

    /// Build the final outcome from the current state.
    pub fn finalize(&self) -> OrchestratorOutcome {
        let duration_ms = self.started_at.elapsed().as_millis() as u64;
        match self.state.phase {
            ExecutionPhase::Done => OrchestratorOutcome::Completed {
                session_id: self.state.session_id.clone(),
                total_steps: self.state.executed_step_ids.len(),
                duration_ms,
            },
            phase => OrchestratorOutcome::Halted {
                session_id: self.state.session_id.clone(),
                reason: format!("Session ended in phase {:?}", phase),
                completed_steps: self.state.executed_step_ids.len(),
                phase,
            },
        }
    }

    // ── Accessors ───────────────────────────────────────────────────────

    /// Get the current execution phase.
    pub fn phase(&self) -> ExecutionPhase {
        self.state.phase
    }

    /// Get the session mode.
    pub fn mode(&self) -> SessionMode {
        self.state.mode
    }

    /// Get a reference to the context registry.
    pub fn context(&self) -> &ContextRegistry {
        &self.context
    }

    /// Get a mutable reference to the context registry.
    pub fn context_mut(&mut self) -> &mut ContextRegistry {
        &mut self.context
    }

    /// Get the elapsed time since the orchestrator was created.
    pub fn elapsed_ms(&self) -> u64 {
        self.started_at.elapsed().as_millis() as u64
    }

    /// Get the current LLM turn count.
    pub fn llm_turn_count(&self) -> u32 {
        self.llm_turn_count
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::{Action, ActionCall, ActionCategory};

    fn make_event_bus() -> EventBus {
        EventBus::new(64)
    }

    fn make_action_call(id: &str) -> ActionCall {
        ActionCall {
            id: id.to_string(),
            category: ActionCategory::System,
            action: Action::WaitMilliseconds { ms: 1 },
            timestamp: 0,
            retry: None,
            auto_approve: true,
            is_confirmed: true,
            recovery_attempt: false,
        }
    }

    fn make_plan_step(id: &str, depends_on: Vec<String>) -> crate::planner::plan_ir::PlanStep {
        crate::planner::plan_ir::PlanStep {
            id: id.to_string(),
            description: format!("Step {}", id),
            action: make_action_call(id),
            status: StepStatus::Pending,
            result: None,
            depends_on,
            service: String::new(),
            operation: String::new(),
            args: serde_json::Value::Null,
        }
    }

    #[test]
    fn orchestrator_plan_execution_lifecycle() {
        let bus = make_event_bus();
        let mut rx = bus.subscribe();

        let mut orch = Orchestrator::new(
            "test-session",
            SessionMode::Planned,
            bus,
            Default::default(),
        );

        // Attach a 2-step plan
        let plan = PlanIR::new(
            "plan-1".to_string(),
            vec![
                make_plan_step("a", vec![]),
                make_plan_step("b", vec!["a".to_string()]),
            ],
        );
        orch.attach_plan(plan);

        // Step A should be next
        let (step_id, desc, _action) = orch.next_step().unwrap();
        assert_eq!(step_id, "a");

        // Begin step A
        orch.begin_step(&step_id, &desc).unwrap();

        // Complete step A successfully
        let result_a = ActionResult::success("a".to_string(), "done".to_string(), None);
        let decision = orch.complete_step("a", result_a, 10);
        assert_eq!(decision, ValidationDecision::Continue);

        // Step B should be next
        let (step_id, desc, _action) = orch.next_step().unwrap();
        assert_eq!(step_id, "b");

        // Begin and complete step B
        orch.begin_step(&step_id, &desc).unwrap();
        let result_b = ActionResult::success("b".to_string(), "done".to_string(), None);
        let decision = orch.complete_step("b", result_b, 20);
        assert_eq!(decision, ValidationDecision::Complete);

        // Finalize
        let outcome = orch.finalize();
        assert!(matches!(
            outcome,
            OrchestratorOutcome::Completed { total_steps: 2, .. }
        ));
    }

    #[test]
    fn orchestrator_direct_execution() {
        let bus = make_event_bus();
        let mut orch =
            Orchestrator::new("test-direct", SessionMode::Direct, bus, Default::default());

        let action = make_action_call("direct-1");
        let (step_id, _action) = orch.prepare_direct_execution(action).unwrap();

        let result = ActionResult::success("direct-1".to_string(), "ok".to_string(), None);
        let outcome = orch.record_direct_result(&step_id, result, 5);

        assert!(matches!(outcome, OrchestratorOutcome::DirectResult(ref r) if r.success));
        assert_eq!(orch.phase(), ExecutionPhase::Done);
    }

    #[test]
    fn orchestrator_guardrail_turn_budget() {
        let config = OrchestratorConfig {
            max_llm_turns: 3,
            ..Default::default()
        };
        let bus = make_event_bus();
        let mut orch = Orchestrator::new("test-budget", SessionMode::Adaptive, bus, config);

        assert!(orch.consume_llm_turn().is_ok()); // 1
        assert!(orch.consume_llm_turn().is_ok()); // 2
        assert!(orch.consume_llm_turn().is_err()); // 3 — budget exhausted
        assert!(orch.is_turn_budget_exhausted());
    }

    #[test]
    fn orchestrator_step_failure_halts() {
        let bus = make_event_bus();
        let mut orch =
            Orchestrator::new("test-fail", SessionMode::Planned, bus, Default::default());

        let plan = PlanIR::new("plan-fail".to_string(), vec![make_plan_step("x", vec![])]);
        orch.attach_plan(plan);

        let (step_id, desc, _) = orch.next_step().unwrap();
        orch.begin_step(&step_id, &desc).unwrap();

        let fail_result = ActionResult::error(
            "x".to_string(),
            "crash".to_string(),
            Some("boom".to_string()),
        );
        let decision = orch.complete_step("x", fail_result, 100);

        assert!(matches!(
            decision,
            ValidationDecision::Halt(ValidationError::StepFailed { .. })
        ));
        assert_eq!(orch.phase(), ExecutionPhase::Failed);
    }

    #[test]
    fn orchestrator_context_registry_integration() {
        let bus = make_event_bus();
        let mut orch = Orchestrator::new("test-ctx", SessionMode::Direct, bus, Default::default());

        let result = ActionResult::success("step-1".to_string(), "hello".to_string(), None);
        orch.context_mut().update_tool_output("step-1", result);

        assert!(orch.context().has_executed("step-1"));
        assert_eq!(
            orch.context().tool_output("step-1").unwrap().message,
            "hello"
        );
    }

    #[test]
    fn orchestrator_duplicate_step_rejected() {
        let bus = make_event_bus();
        let mut orch = Orchestrator::new("test-dup", SessionMode::Planned, bus, Default::default());

        let plan = PlanIR::new("plan-dup".to_string(), vec![make_plan_step("a", vec![])]);
        orch.attach_plan(plan);

        // Execute step A successfully
        orch.begin_step("a", "Step a").unwrap();
        let result = ActionResult::success("a".to_string(), "ok".to_string(), None);
        orch.complete_step("a", result, 10);

        // Try to execute step A again — should be rejected
        let dup_result = orch.begin_step("a", "Step a again");
        assert!(dup_result.is_err());
    }
}
