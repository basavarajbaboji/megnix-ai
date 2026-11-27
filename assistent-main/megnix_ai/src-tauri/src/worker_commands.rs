// src/commands.rs
// Per-worker command enums (Model B architecture)

#[derive(Debug)]
pub enum AudioCommand {
    QueueAudio(Vec<f32>),
    StopPlayback,
}

#[derive(Debug)]
pub enum LlmCommand {
    Generate { session: u64, prompt: String },
    Cancel { session: u64 },
}

#[derive(Debug)]
pub enum TtsCommand {
    Speak { session: u64, text: String },
    Cancel { session: u64 },
}
