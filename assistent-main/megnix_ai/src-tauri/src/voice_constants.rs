// src-tauri/src/voice_constants.rs
// Centralized duration and threshold constants for full-duplex voice pipeline
// No scattered magic numbers — single source of truth

use std::time::Duration;

// ——— Whisper STT ———
pub const WHISPER_TIMEOUT: Duration = Duration::from_secs(5);
pub const STT_MAX_BUFFER: usize = 16000 * 30; // 30s @ 16kHz mono = 480k samples ≈ 1.8MB
pub const STT_KEEP_SECONDS: f32 = 0.1; // 100ms padding is enough for phoneme context
pub const STT_MIN_DURATION: f32 = 0.3; // Minimum audio for reliable transcription
pub const HALLUCINATION_REPEAT_LIMIT: u8 = 3; // Identical transcript 3x = suppress

pub const AEC_WARMUP: Duration = Duration::from_millis(300); // Fast 300ms filter convergence
pub const AEC_MAX_DELAY_SAMPLES: usize = 14400; // 300ms @ 48kHz — absolute cap
pub const AEC_DIVERGENCE_DB: f32 = 8.0; // Below this = filter diverged
pub const AEC_DIVERGENCE_FRAMES: u8 = 3; // Consecutive frames before reset (hysteresis)
pub const AEC_MAX_BUFFER: usize = 48000 * 5; // 5s @ 48kHz for ref/mic VecDeques
pub const AEC_FRAME_SIZE: usize = 480; // 10ms @ 48kHz

// ——— VAD ———
pub const VAD_MODEL_PATH: &str = "silero_vad.onnx";

// ——— Smart Live ———
pub const STT_MIN_SPEECH_FRAMES: u32 = 2; // 100ms @ 50ms polling — faster detection gate
pub const SMART_LIVE_POLL_MS: u64 = 50; // 50ms is production-safe for WASAPI/CPU jitter
pub const LOG_THROTTLE_FRAMES: u32 = 20; // Log every 20 frames (~1s)

// ——— Event Queue ———
pub const CONTROL_QUEUE_CAPACITY: usize = 64; // High-priority: StopSession, UserInterrupt
pub const DATA_QUEUE_CAPACITY: usize = 256; // Low-priority: AudioData, TTSStart

// ——— Watchdog ———
pub const WATCHDOG_STALE_MS: u64 = 5000; // Thread considered dead after 5s
