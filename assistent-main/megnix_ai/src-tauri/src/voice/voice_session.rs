// Session-scoped voice session context with cancellation and metrics tracking

use crate::voice_state::VoiceState;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use tokio_util::sync::CancellationToken;

#[derive(Debug, Clone)]
pub struct VoiceSession {
    pub session_id: u64,
    pub state: VoiceState,
    pub cancel_token: CancellationToken,
    pub created_at_ms: u64,
}

impl VoiceSession {
    pub fn new(session_id: u64) -> Self {
        let created_at_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;

        Self {
            session_id,
            state: VoiceState::Idle,
            cancel_token: CancellationToken::new(),
            created_at_ms,
        }
    }

    pub fn cancel(&self) {
        self.cancel_token.cancel();
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancel_token.is_cancelled()
    }
}

pub struct SessionManager {
    current_session_id: Arc<AtomicU64>,
}

impl SessionManager {
    pub fn new(initial_id: Arc<AtomicU64>) -> Self {
        Self {
            current_session_id: initial_id,
        }
    }

    pub fn next_session(&self) -> VoiceSession {
        let id = self.current_session_id.fetch_add(1, Ordering::SeqCst) + 1;
        VoiceSession::new(id)
    }

    pub fn current_id(&self) -> u64 {
        self.current_session_id.load(Ordering::SeqCst)
    }
}
