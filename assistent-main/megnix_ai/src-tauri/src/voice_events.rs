// Voice Events - Central Event System for Voice Pipeline
// All subsystems communicate through these events

/// Events that flow through the voice orchestration system
#[derive(Debug, Clone)]
pub enum VoiceEvent {
    // ============ Session Control ============
    /// Start a live voice session
    StartSession,
    /// Stop the voice session
    StopSession,

    // ============ From STT (Audio → Text) ============
    /// VAD detected user started speaking
    UserSpeechStart,
    /// STT completed transcription
    UserSpeechEnd(String),
    /// STT incremental/partial result (replace mode)
    UserSpeechPartial(String),
    /// Raw audio data for STT (Stage 4)
    AudioData(Vec<i16>),

    // ============ From LLM ============
    /// Streaming chunk from LLM
    LLMReplyChunk(String),
    /// LLM finished generating response
    LLMReplyDone(String), // full response text

    // ============ From TTS ============
    /// TTS started speaking
    TTSStart,
    /// TTS finished speaking
    TTSDone,

    // ============ Interruption (Stage 2) ============
    /// VAD detected user speech during AI speaking (barge-in)
    UserInterrupt,

    // ============ Errors ============
    /// Something went wrong
    Error(String),
}

impl VoiceEvent {
    /// Get a short description for logging
    pub fn name(&self) -> &'static str {
        match self {
            VoiceEvent::StartSession => "StartSession",
            VoiceEvent::StopSession => "StopSession",
            VoiceEvent::UserSpeechStart => "UserSpeechStart",
            VoiceEvent::UserSpeechEnd(_) => "UserSpeechEnd",
            VoiceEvent::UserSpeechPartial(_) => "UserSpeechPartial",
            VoiceEvent::AudioData(_) => "AudioData",
            VoiceEvent::LLMReplyChunk(_) => "LLMReplyChunk",
            VoiceEvent::LLMReplyDone(_) => "LLMReplyDone",
            VoiceEvent::TTSStart => "TTSStart",
            VoiceEvent::TTSDone => "TTSDone",
            VoiceEvent::UserInterrupt => "UserInterrupt",
            VoiceEvent::Error(_) => "Error",
        }
    }
}
