// src-tauri/src/mic_capture.rs
// Microphone Capture pipeline for Voice Agent
// Handles device access via CPAL and pipes to STT/AEC
// Industrial: panic guard, priority, no-block locks, Acquire/Release ordering

use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};
use std::thread;
use std::time::Duration;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::SampleFormat;
use parking_lot::RwLock;

use crate::voice::aec::EchoCanceller;
use crate::voice_events::VoiceEvent;
use crate::voice_state::VoiceState;
// Removed WhisperStt import for local-only stack

/// Unused legacy sender (for backward compatibility if needed)
type VoiceEventSender = tokio::sync::mpsc::UnboundedSender<VoiceEvent>;

/// Microphone Capture Handle
pub struct MicCapture {
    is_running: Arc<AtomicBool>,
    handle: Option<thread::JoinHandle<()>>,
}

impl MicCapture {
    /// Start microphone capture
    /// Note: Caller (lib.rs) must ensure no existing instance is running
    pub fn start(
        echo_canceller: Arc<Mutex<EchoCanceller>>,
        on_transcription: impl Fn(String) + Send + Sync + 'static,
    ) -> anyhow::Result<Self> {
        let is_running = Arc::new(AtomicBool::new(true));
        let is_running_clone = is_running.clone();

        // Panic guard: thread panic → recovered
        let handle = thread::spawn(move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                if let Err(e) = run_mic_capture(echo_canceller, on_transcription, is_running_clone)
                {
                    tracing::error!(error = %e, "[MIC_CAPTURE] Error");
                }
            }));
            if let Err(panic) = result {
                tracing::error!("[MIC_CAPTURE] Thread panicked — recovered: {:?}", panic);
            }
        });

        Ok(Self {
            is_running,
            handle: Some(handle),
        })
    }

    /// Stop capture
    pub fn stop(&mut self) {
        // Release ordering: ensures all state changes visible to capture thread
        self.is_running.store(false, Ordering::Release);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }

    /// Legacy support: start with VAD (mapping to start)
    pub fn start_with_vad(
        &self,
        _event_tx: VoiceEventSender,
        _state: Arc<RwLock<VoiceState>>,
    ) -> anyhow::Result<()> {
        // This is a no-op as the orchestrator now manages the thread lifecycle directly
        Ok(())
    }

    pub fn is_running(&self) -> bool {
        self.is_running.load(Ordering::Acquire)
    }
}

fn run_mic_capture(
    echo_canceller: Arc<Mutex<EchoCanceller>>,
    on_transcription: impl Fn(String) + Send + Sync + 'static,
    is_running: Arc<AtomicBool>,
) -> anyhow::Result<()> {
    println!("[MIC_CAPTURE] Starting...");

    // Raise thread priority for real-time audio
    #[cfg(target_os = "windows")]
    {
        use windows::Win32::System::Threading::{
            GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_HIGHEST,
        };
        unsafe {
            let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
        }
        println!("[MIC_CAPTURE] Thread priority raised to HIGHEST");
    }

    let host = cpal::default_host();
    let device = host
        .default_input_device()
        .ok_or_else(|| anyhow::anyhow!("No default input device"))?;

    let config = device.default_input_config()?;
    let sample_rate = config.sample_rate().0;
    let channels = config.channels() as usize;

    let audio_buffer: Arc<Mutex<Vec<f32>>> = Arc::new(Mutex::new(Vec::new()));
    let audio_buffer_clone = audio_buffer.clone();

    // Device hot-swap: on error, shutdown so orchestrator can restart
    let is_running_err = is_running.clone();

    let stream = match config.sample_format() {
        SampleFormat::F32 => device.build_input_stream(
            &config.into(),
            move |data: &[f32], _: &cpal::InputCallbackInfo| {
                let mono: Vec<f32> = if channels > 1 {
                    data.chunks(channels)
                        .map(|frame| frame.iter().sum::<f32>() / channels as f32)
                        .collect()
                } else {
                    data.to_vec()
                };

                if let Ok(mut buf) = audio_buffer_clone.lock() {
                    buf.extend_from_slice(&mono);
                }
            },
            move |err| {
                tracing::error!(error = %err, "[MIC_CAPTURE] Stream error — signaling shutdown");
                is_running_err.store(false, Ordering::Release);
            },
            None,
        )?,
        other => return Err(anyhow::anyhow!("Unsupported sample format: {:?}", other)),
    };

    stream.play()?;

    // Create runtime for STT
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;

    let cancel_token = tokio_util::sync::CancellationToken::new();

    let resampler = if sample_rate != 16000 {
        crate::audio_resampler::AudioResampler::new(sample_rate as usize, 16000, 480).ok()
    } else {
        None
    };

    // Acquire ordering: sees stop() signal
    while is_running.load(Ordering::Acquire) {
        thread::sleep(Duration::from_millis(10));

        // Get audio — try_lock: no blocking
        let samples = match audio_buffer.try_lock() {
            Ok(mut buf) => std::mem::take(&mut *buf),
            Err(_) => continue,
        };

        if samples.is_empty() {
            continue;
        }

        // Pass through AEC if available
        let clean_samples = {
            if let Ok(mut aec) = echo_canceller.lock() {
                aec.process(&samples)
            } else {
                samples
            }
        };

        // Legacy STT processing removed for 100% local industrial stack
        // Future: Pipe to local_stt_tx if needed for half-duplex mode
        /*
        rt.block_on(async {
            // ...
        });
        */
    }

    Ok(())
}
