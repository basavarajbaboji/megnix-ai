// src-tauri/src/aec.rs
// Elite Acoustic Echo Cancellation (AEC) using Pure-Rust AEC3
// Architecture: Strict 10ms framing + Adaptive Delay Line + Hysteresis
// This implementation uses a pure Rust port of WebRTC AEC3, eliminating external C++ dependencies.

use aec3::voip::VoipAec3;
use std::cmp::min;

/// Universal constants for the elite audio pipeline
const SAMPLE_RATE: usize = 48000;
const FRAME_SIZE_MS: usize = 10;
const FRAME_SIZE_SAMPLES: usize = SAMPLE_RATE / 1000 * FRAME_SIZE_MS; // 480 samples
const MAX_DELAY_MS: usize = 400; // Increased to cover high-latency wireless/HDMI speakers
const MAX_DELAY_SAMPLES: usize = (SAMPLE_RATE / 1000) * MAX_DELAY_MS; // 19200 samples

/// Simple flat delay buffer (ring buffer) for reference audio
pub struct DelayBuffer {
    data: Vec<f32>,
    write_pos: usize,
}

impl DelayBuffer {
    pub fn new(size: usize) -> Self {
        Self {
            data: vec![0.0; size],
            write_pos: 0,
        }
    }

    pub fn push(&mut self, samples: &[f32]) {
        for &s in samples {
            self.data[self.write_pos] = s;
            self.write_pos = (self.write_pos + 1) % self.data.len();
        }
    }

    /// Pull delayed reference window for the current AEC frame
    pub fn get_delayed(&self, delay_samples: usize, out: &mut [f32]) {
        let len = self.data.len();
        // Index Safety: (write_pos + len - delay - out_len) ensures we don't underflow
        // and pull precisely the 'delayed' window matching the microphone's current time.
        let mut read_pos = (self.write_pos + len - delay_samples - out.len()) % len;

        for o in out.iter_mut() {
            *o = self.data[read_pos];
            read_pos = (read_pos + 1) % len;
        }
    }

    pub fn clear(&mut self) {
        self.data.fill(0.0);
        self.write_pos = 0;
    }
}

/// Helper to accumulate samples into strict 10ms chunks
struct FrameAccumulator {
    buffer: Vec<f32>,
}

impl FrameAccumulator {
    fn new() -> Self {
        Self {
            buffer: Vec::with_capacity(FRAME_SIZE_SAMPLES * 2),
        }
    }

    fn push(&mut self, samples: &[f32]) {
        self.buffer.extend_from_slice(samples);
    }

    fn pop_frame(&mut self) -> Option<Vec<f32>> {
        if self.buffer.len() >= FRAME_SIZE_SAMPLES {
            let frame = self.buffer.drain(..FRAME_SIZE_SAMPLES).collect();
            Some(frame)
        } else {
            None
        }
    }

    fn clear(&mut self) {
        self.buffer.clear();
    }
}

pub struct EchoCanceller {
    pipeline: VoipAec3,
    /// Accumulator for Microphone audio (handles jittery hardware buffer sizes)
    mic_accumulator: FrameAccumulator,
    /// Reference delay buffer (ring buffer) - shared between playback and capture
    delay_buffer: DelayBuffer,
    /// Current delay in samples (smoothed)
    current_delay_samples: usize,
    /// Target delay for smoothing logic
    target_delay_samples: usize,

    // --- Production Hardening: Reusable scratch buffers to avoid per-frame allocations ---
    scratch_reference: [f32; FRAME_SIZE_SAMPLES],
    scratch_output: [f32; FRAME_SIZE_SAMPLES],

    telemetry: Option<crate::voice_telemetry::VoiceTelemetry>,
}

// These are required for sharing the canceller across thread boundaries (AudioWorker vs SmartLive)
unsafe impl Send for EchoCanceller {}
unsafe impl Sync for EchoCanceller {}

impl std::fmt::Debug for EchoCanceller {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EchoCanceller")
            .field("current_delay_samples", &self.current_delay_samples)
            .finish()
    }
}

impl EchoCanceller {
    pub fn new() -> Self {
        // Initialize AEC3 pipeline
        let pipeline = VoipAec3::builder(SAMPLE_RATE, 1, 1)
            .enable_high_pass(true)
            .build()
            .expect("Failed to create VoipAec3 pipeline");

        Self {
            pipeline,
            mic_accumulator: FrameAccumulator::new(),
            delay_buffer: DelayBuffer::new(MAX_DELAY_SAMPLES),
            current_delay_samples: 3840, // ~80ms default (Better for Windows loopback)
            target_delay_samples: 3840,
            scratch_reference: [0.0; FRAME_SIZE_SAMPLES],
            scratch_output: [0.0; FRAME_SIZE_SAMPLES],
            telemetry: None,
        }
    }

    pub fn set_telemetry(&mut self, telemetry: crate::voice_telemetry::VoiceTelemetry) {
        self.telemetry = Some(telemetry);
    }

    /// Feed reference (speaker) audio for echo cancellation.
    /// This should be called by the audio output worker right before writing to hardware.
    pub fn feed_reference(&mut self, samples: &[f32]) {
        self.delay_buffer.push(samples);
    }

    /// Process microphone audio and subtract echo.
    /// This is the 'Near-End' capture step.
    pub fn process(&mut self, samples: &[f32]) -> Vec<f32> {
        self.mic_accumulator.push(samples);
        let mut clean_output = Vec::with_capacity(samples.len());

        while let Some(frame) = self.mic_accumulator.pop_frame() {
            // --- Hard Guard: Ensure strict 10ms framing for AEC3 ---
            if frame.len() != FRAME_SIZE_SAMPLES {
                clean_output.extend_from_slice(&frame);
                continue;
            }

            // 1. Sync AEC filter by feeding the delayed reference frame
            // We pull from the ring buffer using the current adaptive delay estimate.
            self.delay_buffer
                .get_delayed(self.current_delay_samples, &mut self.scratch_reference);

            // CRITICAL: Reference MUST be processed before the corresponding capture frame
            let _ = self.pipeline.handle_render_frame(&self.scratch_reference);

            // 2. Process capture (near-end) audio
            // false = high_confidence flag (not used here)
            if let Err(e) =
                self.pipeline
                    .process_capture_frame(&frame, false, &mut self.scratch_output)
            {
                eprintln!("[AEC] Process capture frame error: {:?}", e);
                clean_output.extend_from_slice(&frame); // Fallback to raw on filter failure
            } else {
                clean_output.extend_from_slice(&self.scratch_output);
            }
        }

        clean_output
    }

    /// Update the adaptive delay (smoothed to prevent jitter artifacts)
    pub fn update_delay(&mut self, measured_delay_samples: usize) {
        let measured = min(MAX_DELAY_SAMPLES, measured_delay_samples);

        // Hysteresis: Only shift target if change is significant (>10ms)
        // This prevents the filter from constantly hunting for a moving target.
        if (measured as isize - self.target_delay_samples as isize).abs()
            > (SAMPLE_RATE / 100) as isize
        {
            self.target_delay_samples = measured;
        }

        // Smoothing: 80% old / 20% new mix
        // This creates a calm transition during hardware clock drift or buffer shifts.
        self.current_delay_samples = ((self.current_delay_samples as f32 * 0.8)
            + (self.target_delay_samples as f32 * 0.2))
            as usize;
    }

    pub fn reset(&mut self) {
        self.mic_accumulator.clear();
        self.delay_buffer.clear();
        self.scratch_reference.fill(0.0);
        self.scratch_output.fill(0.0);
    }

    pub fn frame_size() -> usize {
        FRAME_SIZE_SAMPLES
    }
}

impl Default for EchoCanceller {
    fn default() -> Self {
        Self::new()
    }
}
