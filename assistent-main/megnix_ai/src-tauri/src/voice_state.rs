// Voice State Machine for Full-Duplex Voice Control & Unified TTS Lifecycle
// States: IDLE → LISTENING → THINKING → PREPARING → SYNTHESIZING → PLAYING / SPEAKING → INTERRUPTED / FINISHED → LISTENING

use std::fmt;

/// Voice assistant & TTS lifecycle states
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VoiceState {
    /// Session not active
    Idle,
    /// Listening to user (STT active, TTS inactive)
    Listening,
    /// Processing user input (LLM thinking)
    Thinking,
    /// Preparing TTS session/voice context
    Preparing,
    /// Synthesizing audio chunk/sentence
    Synthesizing,
    /// Playing response (TTS active, STT monitors for interrupt)
    Playing,
    /// Alias for Playing (backward compatibility)
    Speaking,
    /// Interrupted by user input or stop command
    Interrupted,
    /// Utterance playback complete
    Finished,
}

impl VoiceState {
    pub fn as_str(&self) -> &'static str {
        match self {
            VoiceState::Idle => "IDLE",
            VoiceState::Listening => "LISTENING",
            VoiceState::Thinking => "THINKING",
            VoiceState::Preparing => "PREPARING",
            VoiceState::Synthesizing => "SYNTHESIZING",
            VoiceState::Playing | VoiceState::Speaking => "SPEAKING",
            VoiceState::Interrupted => "INTERRUPTED",
            VoiceState::Finished => "FINISHED",
        }
    }

    pub fn should_capture_audio(&self) -> bool {
        matches!(
            self,
            VoiceState::Listening
                | VoiceState::Thinking
                | VoiceState::Preparing
                | VoiceState::Synthesizing
                | VoiceState::Playing
                | VoiceState::Speaking
        )
    }

    pub fn should_process_stt(&self) -> bool {
        matches!(
            self,
            VoiceState::Listening | VoiceState::Playing | VoiceState::Speaking
        )
    }

    pub fn should_detect_interrupt(&self) -> bool {
        matches!(self, VoiceState::Playing | VoiceState::Speaking)
    }

    pub fn is_valid_transition(from: VoiceState, to: VoiceState) -> bool {
        matches!(
            (from, to),
            // Normal flow
            (VoiceState::Idle, VoiceState::Listening) |
            (VoiceState::Listening, VoiceState::Thinking) |
            (VoiceState::Thinking, VoiceState::Preparing) |
            (VoiceState::Thinking, VoiceState::Synthesizing) |
            (VoiceState::Thinking, VoiceState::Speaking) |
            (VoiceState::Thinking, VoiceState::Playing) |
            (VoiceState::Preparing, VoiceState::Synthesizing) |
            (VoiceState::Synthesizing, VoiceState::Playing) |
            (VoiceState::Synthesizing, VoiceState::Speaking) |
            (VoiceState::Playing, VoiceState::Finished) |
            (VoiceState::Speaking, VoiceState::Finished) |
            (VoiceState::Playing, VoiceState::Listening) |
            (VoiceState::Speaking, VoiceState::Listening) |
            (VoiceState::Finished, VoiceState::Listening) |
            (VoiceState::Interrupted, VoiceState::Listening) |
            // Self transitions
            (VoiceState::Speaking, VoiceState::Speaking) |
            (VoiceState::Playing, VoiceState::Playing) |
            (VoiceState::Synthesizing, VoiceState::Synthesizing) |
            // Interrupt transitions
            (VoiceState::Speaking, VoiceState::Interrupted) |
            (VoiceState::Playing, VoiceState::Interrupted) |
            (VoiceState::Synthesizing, VoiceState::Interrupted) |
            (VoiceState::Preparing, VoiceState::Interrupted) |
            // Recovery to Idle
            (VoiceState::Speaking, VoiceState::Idle) |
            (VoiceState::Playing, VoiceState::Idle) |
            (VoiceState::Listening, VoiceState::Idle) |
            (VoiceState::Thinking, VoiceState::Idle) |
            (VoiceState::Preparing, VoiceState::Idle) |
            (VoiceState::Synthesizing, VoiceState::Idle) |
            (VoiceState::Interrupted, VoiceState::Idle) |
            (VoiceState::Finished, VoiceState::Idle) |
            (VoiceState::Thinking, VoiceState::Listening) |
            (VoiceState::Idle, VoiceState::Idle)
        )
    }
}

impl fmt::Display for VoiceState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.as_str())
    }
}
