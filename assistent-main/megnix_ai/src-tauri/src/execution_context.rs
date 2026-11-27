// src-tauri/src/execution_context.rs
// ExecutionContext — Deterministic ID Hierarchy for AI OS Pipeline
//
// Every action carries four IDs:
//   chat_id    → conversation lifetime (one user conversation)
//   session_id → execution session (one automation run / tool chain)
//   trace_id   → pipeline trace (one dispatch run, audit logging)
//   action_id  → atomic action (one executor call)
//
// IDs are UUID v7: monotonic, sortable, timestamp-embedded, thread-safe.

use crate::process_capability::CommandSource;
use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use uuid::Uuid;

// ============================================================================
// EXECUTION CONTEXT — Flows through the entire pipeline
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExecutionContext {
    /// Conversation lifetime (one user conversation / AI reasoning thread)
    pub chat_id: String,
    /// Execution session (one automation run / multi-step workflow / tool chain)
    pub session_id: String,
    /// Pipeline trace (one dispatch run — generated fresh per dispatch)
    pub trace_id: String,
    /// Atomic action (one executor call — generated fresh per action)
    pub action_id: String,
    /// Who initiated this action
    pub source: CommandSource,
    /// Computed trust score (filled by trust engine)
    #[serde(default)]
    pub trust_score: f64,
    /// Rollback checkpoint ID (filled by rollback engine)
    #[serde(default)]
    pub checkpoint_id: Option<String>,
}

impl ExecutionContext {
    /// Generate a new trace_id and action_id for a dispatch pipeline run.
    /// chat_id and session_id are inherited from the caller.
    pub fn new_dispatch(chat_id: &str, session_id: &str, source: CommandSource) -> Self {
        Self {
            chat_id: chat_id.to_string(),
            session_id: session_id.to_string(),
            trace_id: generate_trace_id(),
            action_id: generate_action_id(),
            source,
            trust_score: 0.0,
            checkpoint_id: None,
        }
    }

    /// Create a child context for recursive dispatch (same chat + session + trace, new action_id)
    pub fn child(&self) -> Self {
        Self {
            chat_id: self.chat_id.clone(),
            session_id: self.session_id.clone(),
            trace_id: self.trace_id.clone(),
            action_id: generate_action_id(),
            source: self.source.clone(),
            trust_score: 0.0,
            checkpoint_id: None,
        }
    }

    /// Compact log string for audit/debug
    pub fn log_prefix(&self) -> String {
        format!(
            "[chat={} sess={} trace={} act={}]",
            crate::safe_truncate_str(&self.chat_id, 8),
            crate::safe_truncate_str(&self.session_id, 8),
            crate::safe_truncate_str(&self.trace_id, 8),
            crate::safe_truncate_str(&self.action_id, 8),
        )
    }
}

// ============================================================================
// ID GENERATORS — UUID v7 (monotonic, sortable, thread-safe)
// ============================================================================

/// Generate a chat_id (UUID v7 with "chat_" prefix)
pub fn generate_chat_id() -> String {
    format!("chat_{}", short_v7())
}

/// Generate a session_id (UUID v7 with "sess_" prefix)  
pub fn generate_session_id() -> String {
    format!("sess_{}", short_v7())
}

/// Generate a trace_id (UUID v7 with "trace_" prefix)
pub fn generate_trace_id() -> String {
    format!("trace_{}", short_v7())
}

/// Generate an action_id (monotonic counter with "act_" prefix)
/// Uses atomic counter for maximum performance — no UUID overhead per action.
pub fn generate_action_id() -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(1);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("act_{:05}", n)
}

/// Short UUID v7 (first 12 hex chars — enough entropy, human-readable)
fn short_v7() -> String {
    let id = Uuid::now_v7();
    id.simple().to_string()[..12].to_string()
}

// ============================================================================
// SESSION MANAGER — Tracks active chat and session
// ============================================================================

struct SessionState {
    active_chat_id: String,
    active_session_id: String,
}

static SESSION_STATE: Lazy<Mutex<SessionState>> = Lazy::new(|| {
    Mutex::new(SessionState {
        active_chat_id: generate_chat_id(),
        active_session_id: generate_session_id(),
    })
});

/// Get the current active chat_id. Creates one if none exists.
pub fn current_chat_id() -> String {
    SESSION_STATE.lock().unwrap().active_chat_id.clone()
}

/// Get the current active session_id. Creates one if none exists.
pub fn current_session_id() -> String {
    SESSION_STATE.lock().unwrap().active_session_id.clone()
}

/// Start a new chat (new conversation). Resets session too.
pub fn new_chat() -> String {
    let mut state = SESSION_STATE.lock().unwrap();
    state.active_chat_id = generate_chat_id();
    state.active_session_id = generate_session_id();
    eprintln!(
        "[ID] New chat: {} | New session: {}",
        state.active_chat_id, state.active_session_id
    );
    state.active_chat_id.clone()
}

/// Start a new session within the current chat (new workflow/automation run).
pub fn new_session() -> String {
    let mut state = SESSION_STATE.lock().unwrap();
    state.active_session_id = generate_session_id();
    eprintln!(
        "[ID] New session: {} (chat: {})",
        state.active_session_id, state.active_chat_id
    );
    state.active_session_id.clone()
}

/// Set the chat_id explicitly (used when switching conversations in UI)
pub fn set_chat_id(chat_id: &str) {
    let mut state = SESSION_STATE.lock().unwrap();
    state.active_chat_id = chat_id.to_string();
    // New session for new chat context
    state.active_session_id = generate_session_id();
    eprintln!(
        "[ID] Set chat: {} | New session: {}",
        state.active_chat_id, state.active_session_id
    );
}

/// Set the chat_id explicitly in live mode (reusing the existing session ID)
pub fn set_chat_id_live(chat_id: &str) {
    let mut state = SESSION_STATE.lock().unwrap();
    state.active_chat_id = chat_id.to_string();
    eprintln!(
        "[ID] Set chat (live): {} | Existing session: {}",
        state.active_chat_id, state.active_session_id
    );
}

/// Build an ExecutionContext from current state for a dispatch call
pub fn context_for_dispatch(source: CommandSource) -> ExecutionContext {
    let state = SESSION_STATE.lock().unwrap();
    ExecutionContext::new_dispatch(&state.active_chat_id, &state.active_session_id, source)
}
