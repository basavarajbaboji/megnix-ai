use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// A robust RMS-based Voice Activity Detector
/// Replaces Neural VAD due to dependency build issues with ort-sys.
pub struct EnergyVAD {
    threshold: f32,
    sample_rate: u32,
    is_speech: bool,
    min_speech_duration_ms: u32,
    min_silence_duration_ms: u32,
    speech_counter: u32,
    silence_counter: u32,
    is_speech_atomic: Arc<AtomicBool>,
}

impl EnergyVAD {
    /// Note: model_path is ignored in this implementation but kept for API compatibility
    pub fn new(_model_path: &str) -> Result<Self, String> {
        Ok(Self {
            threshold: 0.005, // 0.5% energy threshold (highly sensitive for soft/distant voice)
            sample_rate: 16000,
            is_speech: false,
            min_speech_duration_ms: 100,  // 100ms of speech to trigger
            min_silence_duration_ms: 300, // Snappy 300ms trailing silence cutoff
            speech_counter: 0,
            silence_counter: 0,
            is_speech_atomic: Arc::new(AtomicBool::new(false)),
        })
    }

    /// Process a frame of audio. Returns true if speech is detected.
    pub fn process_frame(&mut self, samples: &[f32]) -> bool {
        if samples.is_empty() {
            return self.is_speech;
        }

        let rms = (samples.iter().map(|&s| s * s).sum::<f32>() / samples.len() as f32).sqrt();
        let ms_in_frame = (samples.len() as f32 / self.sample_rate as f32 * 1000.0) as u32;

        if rms > self.threshold {
            self.speech_counter += ms_in_frame;
            self.silence_counter = 0;
            if self.speech_counter >= self.min_speech_duration_ms {
                self.is_speech = true;
            }
        } else {
            self.silence_counter += ms_in_frame;
            // Fixed, fast cutoff instead of sluggish dynamic scaling based on speech length
            if self.silence_counter >= self.min_silence_duration_ms {
                self.is_speech = false;
                self.speech_counter = 0;
            }
        }

        self.is_speech_atomic
            .store(self.is_speech, Ordering::SeqCst);
        self.is_speech
    }

    pub fn is_speech_active(&self) -> bool {
        self.is_speech_atomic.load(Ordering::SeqCst)
    }

    pub fn get_speech_flag(&self) -> Arc<AtomicBool> {
        self.is_speech_atomic.clone()
    }
}

/// Legacy wrapper for existing code that might use the old VadProcessor name
pub struct VadProcessor {
    inner: EnergyVAD,
}

impl VadProcessor {
    pub fn new(_mode: i32) -> anyhow::Result<Self> {
        Ok(Self {
            inner: EnergyVAD::new("").map_err(|e| anyhow::anyhow!(e))?,
        })
    }

    pub fn process(&mut self, samples: &[f32]) -> bool {
        self.inner.process_frame(samples)
    }
}
