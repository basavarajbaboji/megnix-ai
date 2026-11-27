// src-tauri/src/runtime/event_bus.rs
// Typed Event Bus for the state-driven agent runtime.
//
// Publishes runtime events (tool invocations, state changes, metrics)
// via `tokio::broadcast`. Components subscribe to events for logging,
// telemetry, and UI updates.

use crate::runtime::state_machine::ExecutionPhase;
use std::fmt;
use tokio::sync::broadcast;

/// All events emitted by the agent runtime.
/// Each variant carries the minimum data needed for subscribers
/// to react without coupling to internal state.
#[derive(Debug, Clone)]
pub enum RuntimeEvent {
    /// The orchestrator transitioned between execution phases.
    PhaseTransition {
        from: ExecutionPhase,
        to: ExecutionPhase,
        session_id: String,
    },

    /// A plan step is about to execute.
    StepStarted {
        step_id: String,
        description: String,
    },

    /// A plan step completed (success or failure).
    StepCompleted {
        step_id: String,
        success: bool,
        duration_ms: u64,
    },

    /// A plan step failed and may be retried.
    StepFailed {
        step_id: String,
        error: String,
        retries_left: u32,
    },

    /// A tool/service was invoked through the dispatch pipeline.
    ToolInvoked {
        tool_name: String,
        args_summary: String,
    },

    /// The file cache returned a hit (file unchanged on disk).
    CacheHit { path: String },

    /// The file cache had a miss (file read from disk).
    CacheMiss { path: String },

    /// A structured plan was attached to the execution state.
    PlanAttached { plan_id: String, step_count: usize },

    /// The session completed all planned work.
    SessionCompleted {
        session_id: String,
        total_steps: usize,
        duration_ms: u64,
    },

    /// A code-enforced guardrail was triggered.
    GuardrailTriggered { reason: String },

    /// A tool output was recorded in the context registry.
    ToolOutputRecorded { step_id: String, success: bool },
}

impl fmt::Display for RuntimeEvent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RuntimeEvent::PhaseTransition {
                from,
                to,
                session_id,
            } => write!(
                f,
                "[PHASE] {} {:?} → {:?}",
                crate::safe_truncate_str(session_id, 8),
                from,
                to
            ),
            RuntimeEvent::StepStarted {
                step_id,
                description,
            } => write!(f, "[STEP_START] {} — {}", step_id, description),
            RuntimeEvent::StepCompleted {
                step_id,
                success,
                duration_ms,
            } => write!(
                f,
                "[STEP_DONE] {} success={} ({}ms)",
                step_id, success, duration_ms
            ),
            RuntimeEvent::StepFailed {
                step_id,
                error,
                retries_left,
            } => write!(
                f,
                "[STEP_FAIL] {} err={} retries_left={}",
                step_id, error, retries_left
            ),
            RuntimeEvent::ToolInvoked {
                tool_name,
                args_summary,
            } => write!(f, "[TOOL] {} args={}", tool_name, args_summary),
            RuntimeEvent::CacheHit { path } => write!(f, "[CACHE_HIT] {}", path),
            RuntimeEvent::CacheMiss { path } => write!(f, "[CACHE_MISS] {}", path),
            RuntimeEvent::PlanAttached {
                plan_id,
                step_count,
            } => write!(f, "[PLAN] {} ({} steps)", plan_id, step_count),
            RuntimeEvent::SessionCompleted {
                session_id,
                total_steps,
                duration_ms,
            } => write!(
                f,
                "[SESSION_DONE] {} steps={} ({}ms)",
                crate::safe_truncate_str(session_id, 8),
                total_steps,
                duration_ms
            ),
            RuntimeEvent::GuardrailTriggered { reason } => {
                write!(f, "[GUARDRAIL] {}", reason)
            }
            RuntimeEvent::ToolOutputRecorded { step_id, success } => {
                write!(f, "[TOOL_OUTPUT] {} success={}", step_id, success)
            }
        }
    }
}

/// The event bus. Wraps a `tokio::broadcast` channel.
///
/// - **Producers** call `emit()` to publish events.
/// - **Consumers** call `subscribe()` to receive a `Receiver`.
///
/// The bus uses a bounded buffer (default 256). If a slow consumer
/// falls behind, older events are dropped (lagged). This is acceptable
/// for telemetry and logging — no event is critical for correctness.
#[derive(Clone)]
pub struct EventBus {
    sender: broadcast::Sender<RuntimeEvent>,
}

impl EventBus {
    /// Create a new EventBus with the given channel capacity.
    pub fn new(capacity: usize) -> Self {
        let (sender, _) = broadcast::channel(capacity);
        Self { sender }
    }

    /// Emit an event to all subscribers.
    /// Returns the number of active subscribers that will receive the event.
    /// If there are no subscribers, the event is silently dropped.
    pub fn emit(&self, event: RuntimeEvent) -> usize {
        // Log to stderr for debugging (lightweight, always available)
        eprintln!("{}", event);
        // broadcast::send returns Err only if there are no receivers,
        // which is fine — events are best-effort.
        self.sender.send(event).unwrap_or(0)
    }

    /// Subscribe to the event stream. Returns a broadcast Receiver.
    pub fn subscribe(&self) -> broadcast::Receiver<RuntimeEvent> {
        self.sender.subscribe()
    }

    /// Get the current number of active subscribers.
    pub fn subscriber_count(&self) -> usize {
        self.sender.receiver_count()
    }
}

impl Default for EventBus {
    fn default() -> Self {
        Self::new(256)
    }
}

impl std::fmt::Debug for EventBus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EventBus")
            .field("subscribers", &self.sender.receiver_count())
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn event_bus_emits_and_receives() {
        let bus = EventBus::new(16);
        let mut rx = bus.subscribe();

        bus.emit(RuntimeEvent::GuardrailTriggered {
            reason: "test".to_string(),
        });

        let event = rx.recv().await.unwrap();
        match event {
            RuntimeEvent::GuardrailTriggered { reason } => assert_eq!(reason, "test"),
            _ => panic!("unexpected event variant"),
        }
    }

    #[tokio::test]
    async fn event_bus_multiple_subscribers() {
        let bus = EventBus::new(16);
        let mut rx1 = bus.subscribe();
        let mut rx2 = bus.subscribe();

        assert_eq!(bus.subscriber_count(), 2);

        let count = bus.emit(RuntimeEvent::CacheHit {
            path: "/test".to_string(),
        });
        assert_eq!(count, 2);

        let e1 = rx1.recv().await.unwrap();
        let e2 = rx2.recv().await.unwrap();
        assert!(matches!(e1, RuntimeEvent::CacheHit { .. }));
        assert!(matches!(e2, RuntimeEvent::CacheHit { .. }));
    }

    #[test]
    fn event_bus_no_subscribers_does_not_panic() {
        let bus = EventBus::new(16);
        let count = bus.emit(RuntimeEvent::GuardrailTriggered {
            reason: "nobody listening".to_string(),
        });
        assert_eq!(count, 0);
    }

    #[test]
    fn event_display_formatting() {
        let event = RuntimeEvent::PhaseTransition {
            from: ExecutionPhase::Intake,
            to: ExecutionPhase::Plan,
            session_id: "sess_abc12345".to_string(),
        };
        let s = format!("{}", event);
        assert!(s.contains("PHASE"));
        assert!(s.contains("Intake"));
        assert!(s.contains("Plan"));
    }
}
