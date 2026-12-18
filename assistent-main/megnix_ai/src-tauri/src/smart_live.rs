// src-tauri/src/smart_live.rs
// Smart Live Mode with Text Filtering for Barge-In Detection
// STT runs continuously, filters expected TTS text, triggers barge-in on non-matching words
// Industrial: panic guard, warmup, try_lock, silence guard, watchdog, device hot-swap

use std::path::{Path, PathBuf};
use std::sync::{
    atomic::{AtomicBool, AtomicU64, Ordering},
    Arc, Mutex,
};
use std::thread;
use rtrb::RingBuffer;
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::SampleFormat;
use tauri::{AppHandle, Emitter};

use crate::audio_resampler::AudioResampler;
use crate::voice::aec::EchoCanceller;
use crate::voice_constants;

/// Smart Live Mode Manager
/// Supports pause/resume to avoid costly re-initialization across live mode toggles.
pub struct SmartLiveMode {
    is_running: Arc<AtomicBool>,
    /// When true, the processing loop sleeps instead of processing audio.
    /// The cpal stream, VAD, STT worker, and resamplers stay alive.
    is_paused: Arc<AtomicBool>,
    handle: Option<thread::JoinHandle<()>>,
    /// Watchdog: epoch millis of last loop iteration
    last_heartbeat: Arc<AtomicU64>,
    /// V4 Telemetry
    telemetry: crate::voice_telemetry::VoiceTelemetry,
    /// The STT engine this session was initialized with
    active_engine: String,
}

impl SmartLiveMode {
    /// Start smart live mode
    pub async fn start(
        app_handle: AppHandle,
        echo_canceller: Arc<Mutex<EchoCanceller>>,
        telemetry: crate::voice_telemetry::VoiceTelemetry,
    ) -> anyhow::Result<Self> {
        let active_engine = crate::voice::stt_engine::get_active_engine_name();
        let is_running = Arc::new(AtomicBool::new(true));
        let is_paused = Arc::new(AtomicBool::new(false));

        // Record new session
        telemetry.record_session();

        let is_running_clone = is_running.clone();
        let is_paused_clone = is_paused.clone();
        let last_heartbeat = Arc::new(AtomicU64::new(0));
        let heartbeat_clone = last_heartbeat.clone();
        let tel_clone = telemetry.clone();

        // Inject telemetry into existing engines
        {
            if let Ok(mut aec) = echo_canceller.lock() {
                aec.set_telemetry(telemetry.clone());
            }
        }

        // Panic guard: thread panic → recovered, not process crash
        let handle = thread::spawn(move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                if let Err(e) = smart_live_loop(
                    app_handle,
                    echo_canceller,
                    is_running_clone,
                    is_paused_clone,
                    heartbeat_clone,
                    tel_clone,
                ) {
                    tracing::error!(error = %e, "[SMART_LIVE] Error");
                }
            }));
            if let Err(panic) = result {
                tracing::error!("[SMART_LIVE] Thread panicked — recovered: {:?}", panic);
            }
        });

        Ok(Self {
            is_running,
            is_paused,
            handle: Some(handle),
            last_heartbeat,
            telemetry,
            active_engine,
        })
    }

    /// The STT engine this session was initialized with
    pub fn active_engine(&self) -> &str {
        &self.active_engine
    }

    /// Stop smart live mode (full shutdown — kills thread, cpal stream, VAD, STT)
    pub fn stop(&mut self) {
        // Release ordering: ensures all state changes visible to audio thread
        self.is_paused.store(false, Ordering::Release);
        self.is_running.store(false, Ordering::Release);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }

    /// Pause processing — audio loop sleeps, all resources stay alive.
    /// The cpal stream, STT worker, VAD, and resamplers are preserved.
    pub fn pause(&self) {
        println!("[SMART_LIVE] Pausing (resources stay alive)...");
        self.is_paused.store(true, Ordering::Release);
    }

    /// Resume processing — audio loop wakes up and continues.
    /// No re-initialization needed.
    pub fn resume(&self) {
        println!("[SMART_LIVE] Resuming (instant restart)...");
        self.is_paused.store(false, Ordering::Release);
    }

    pub fn is_running(&self) -> bool {
        self.is_running.load(Ordering::Acquire)
    }

    pub fn is_paused(&self) -> bool {
        self.is_paused.load(Ordering::Acquire)
    }

    /// Watchdog: check if thread is still alive (heartbeat within 5s)
    pub fn is_alive(&self) -> bool {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;
        let last = self.last_heartbeat.load(Ordering::Relaxed);
        // Thread not started yet or heartbeat within threshold
        last == 0 || now.saturating_sub(last) < voice_constants::WATCHDOG_STALE_MS
    }

    /// Watchdog: auto-restart if thread is stale
    /// Returns true if restart was performed
    pub async fn check_and_restart(
        &mut self,
        app: AppHandle,
        aec: Arc<Mutex<EchoCanceller>>,
    ) -> bool {
        if self.is_alive() {
            return false;
        }
        tracing::warn!("[SMART_LIVE] Watchdog: thread stale — restarting");
        self.stop(); // Join dead thread

        // V4-2: Invalidate session context before restart
        match SmartLiveMode::start(app, aec, self.telemetry.clone()).await {
            Ok(new) => {
                *self = new;
                true
            }
            Err(e) => {
                tracing::error!(error = %e, "[SMART_LIVE] Restart failed");
                false
            }
        }
    }
}

fn smart_live_loop(
    app: AppHandle,
    echo_canceller: Arc<Mutex<EchoCanceller>>,
    is_running: Arc<AtomicBool>,
    is_paused: Arc<AtomicBool>,
    heartbeat: Arc<AtomicU64>,
    telemetry: crate::voice_telemetry::VoiceTelemetry,
) -> anyhow::Result<()> {
    println!("[SMART_LIVE] Starting...");

    // Raise thread priority for real-time audio processing
    // THREAD_PRIORITY_HIGHEST (not TIME_CRITICAL — that starves OS)
    #[cfg(target_os = "windows")]
    {
        use windows::Win32::System::Threading::{
            GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_HIGHEST,
        };
        unsafe {
            let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
        }
        println!("[SMART_LIVE] Thread priority raised to HIGHEST");
    }

    // Get input device
    let host = cpal::default_host();
    let device = host
        .default_input_device()
        .ok_or_else(|| anyhow::anyhow!("No default input device"))?;

    let config = device.default_input_config()?;
    let sample_rate = config.sample_rate().0;
    let channels = config.channels() as usize;

    println!(
        "[SMART_LIVE] Device: '{}' @ {}Hz, {} channels",
        device.name().unwrap_or_else(|_| "<unknown>".to_string()),
        sample_rate,
        channels
    );

    // Lock-free ring buffer for accumulating samples (capacity ~3s of audio)
    let (mut audio_producer, mut audio_consumer) = RingBuffer::<f32>::new(163840);

    // Device hot-swap: on stream error, signal shutdown so watchdog can restart
    let is_running_err = is_running.clone();

    // Build input stream
    let stream = match config.sample_format() {
        SampleFormat::F32 => device.build_input_stream(
            &config.into(),
            move |data: &[f32], _: &cpal::InputCallbackInfo| {
                if channels > 1 {
                    for frame in data.chunks(channels) {
                        let _ = audio_producer.push(frame.iter().sum::<f32>() / channels as f32);
                    }
                } else {
                    for &s in data {
                        let _ = audio_producer.push(s);
                    }
                }
            },
            move |err| {
                tracing::error!(error = %err, "[SMART_LIVE] Stream error — signaling shutdown");
                is_running_err.store(false, Ordering::Release);
            },
            None,
        )?,
        SampleFormat::I16 => {
            let is_running_err_i16 = is_running.clone();
            device.build_input_stream(
                &config.into(),
                move |data: &[i16], _: &cpal::InputCallbackInfo| {
                    if channels > 1 {
                        for frame in data.chunks(channels) {
                            let sum: f32 = frame.iter().map(|&s| s as f32 / 32768.0).sum();
                            let _ = audio_producer.push(sum / channels as f32);
                        }
                    } else {
                        for &s in data {
                            let _ = audio_producer.push(s as f32 / 32768.0);
                        }
                    }
                },
                move |err| {
                    tracing::error!(error = %err, "[SMART_LIVE] Stream error — signaling shutdown");
                    is_running_err_i16.store(false, Ordering::Release);
                },
                None,
            )?
        }
        other => return Err(anyhow::anyhow!("Unsupported sample format: {:?}", other)),
    };

    stream.play()?;
    println!("[SMART_LIVE] Stream started.");

    // AEC warm-up: first 2s, let filter converge before processing
    let warmup_end = Instant::now() + voice_constants::AEC_WARMUP;

    // Silence commit guard: count consecutive speech frames
    let mut speech_frame_count: u32 = 0;
    let mut last_barge_emit = Instant::now() - Duration::from_millis(1000);

    // Stateful resamplers for high-quality audio routing.
    // VoipAec3 strictly requires 48,000 Hz framing. When microphone hardware runs at
    // other sample rates (e.g. 44.1 kHz, 16 kHz), resample capture to 48 kHz first.
    let mut mic_to_48k_resampler = if sample_rate != 48000 {
        match AudioResampler::new(
            sample_rate as usize,
            48000,
            (sample_rate as usize) / 100, // 10ms frame at device sample rate
        ) {
            Ok(r) => Some(r),
            Err(e) => {
                tracing::error!(error = %e, "[SMART_LIVE] Failed to create mic-to-48k resampler");
                None
            }
        }
    } else {
        None
    };
    let mut mic_48k_remainder: Vec<f32> = Vec::with_capacity(4800);

    // Downstream resamplers: Decimate 48 kHz (clean or raw) to 16 kHz for VAD and STT engines
    let mut stt_resampler = match AudioResampler::new(48000, 16000, voice_constants::AEC_FRAME_SIZE) {
        Ok(r) => Some(r),
        Err(e) => {
            tracing::error!(error = %e, "[SMART_LIVE] Failed to create STT resampler");
            None
        }
    };
    let mut vad_resampler = match AudioResampler::new(48000, 16000, voice_constants::AEC_FRAME_SIZE) {
        Ok(r) => Some(r),
        Err(e) => {
            tracing::error!(error = %e, "[SMART_LIVE] Failed to create VAD resampler");
            None
        }
    };
    let mut stt_resample_remainder: Vec<f32> =
        Vec::with_capacity(voice_constants::AEC_FRAME_SIZE * 2);
    let mut vad_resample_remainder: Vec<f32> =
        Vec::with_capacity(voice_constants::AEC_FRAME_SIZE * 2);
    let mut stt_hangover_polls: u8 = 0;
    let mut stt_preroll_buffer: std::collections::VecDeque<f32> =
        std::collections::VecDeque::with_capacity(4800); // 300ms @ 16kHz
    let preroll_capacity = 4800;

    // Pluggable STT Worker. Resolves from the global active engine preference.
    // The user can switch engines at runtime via Tauri commands — the next session
    // will automatically pick up the new engine. Falls back to placeholder on failure.
    let active_stt_engine = crate::voice::stt_engine::get_active_engine_name();
    let engine = crate::voice::stt_engine::create_active_engine();
    tracing::info!("[SMART_LIVE] STT engine: {}", engine.name());
    let stt_worker = match crate::voice::stt_worker::STTWorker::new(engine, app.clone()) {
        Ok(worker) => Some(worker),
        Err(e) => {
            let message = format!("STT Worker unavailable: {}", e);
            tracing::error!("[SMART_LIVE] {}", message);
            let _ = app.emit("smart-live-error", message);
            None
        }
    };

    // V5: Neural VAD (Silero). Missing model is non-fatal because the energy
    // VAD fallback keeps full-duplex interruption available.
    let exe_dir = std::env::current_exe()
        .map(|p| p.parent().unwrap_or(Path::new("")).to_path_buf())
        .unwrap_or_else(|_| PathBuf::from("."));

    let vad_path_candidates = [
        exe_dir
            .join("binaries")
            .join(voice_constants::VAD_MODEL_PATH),
        exe_dir.join(voice_constants::VAD_MODEL_PATH),
        PathBuf::from(voice_constants::VAD_MODEL_PATH),
    ];

    let mut final_vad_path = voice_constants::VAD_MODEL_PATH.to_string();
    for p in &vad_path_candidates {
        if p.exists() {
            final_vad_path = p.to_string_lossy().to_string();
            break;
        }
    }

    let mut vad_engine = match crate::vad::EnergyVAD::new(&final_vad_path) {
        Ok(vad) => Some(vad),
        Err(e) => {
            let message = format!("Energy VAD unavailable; using fallback: {}", e);
            tracing::warn!("[SMART_LIVE] {}", message);
            let _ = app.emit("smart-live-warning", message);
            None
        }
    };
    let mut vad_accumulator: Vec<f32> = Vec::with_capacity(480);

    // Process loop
    // Acquire ordering: sees all writes from stop() before checking flag
    while is_running.load(Ordering::Acquire) {
        let loop_start = Instant::now();
        thread::sleep(Duration::from_millis(voice_constants::SMART_LIVE_POLL_MS));

        // Watchdog heartbeat (even when paused, so watchdog doesn't restart us)
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;
        heartbeat.store(now_ms, Ordering::Relaxed);

        // PAUSE CHECK: When paused, drain audio buffer but skip all processing.
        // The cpal stream, VAD, STT worker, and resamplers all stay alive.
        if is_paused.load(Ordering::Acquire) {
            // Drain accumulated audio to prevent unbounded memory growth
            while audio_consumer.pop().is_ok() {}
            // Sleep a bit longer when paused to reduce CPU usage
            thread::sleep(Duration::from_millis(100));
            continue;
        }

        // Get accumulated audio from lock-free buffer
        let mut samples = Vec::with_capacity(16000);
        while let Ok(sample) = audio_consumer.pop() {
            samples.push(sample);
        }

        if samples.is_empty() {
            continue;
        }

        // 1. Ensure 48kHz mono input for VoipAec3
        let samples_48k = if let Some(r) = mic_to_48k_resampler.as_mut() {
            resample_streaming(
                r,
                &mut mic_48k_remainder,
                &samples,
                (sample_rate as usize) / 100, // 10ms frame at device sample rate
            )
        } else {
            samples
        };

        if samples_48k.is_empty() {
            continue;
        }

        // 2. Always feed AEC so filter state stays converged (including during warmup)
        let clean_samples_48k = {
            if let Ok(mut aec) = echo_canceller.lock() {
                aec.process(&samples_48k)
            } else {
                samples_48k.clone()
            }
        };

        // Skip downstream VAD/STT during initial 300ms convergence window
        if Instant::now() < warmup_end {
            continue;
        }

        let assistant_speaking = crate::audio::is_assistant_speaking();
        let target_stt_48k = if assistant_speaking {
            &clean_samples_48k
        } else {
            &samples_48k
        };

        // Resample audio for STT (48k -> 16k)
        let stt_16k = if let Some(r) = stt_resampler.as_mut() {
            resample_streaming(
                r,
                &mut stt_resample_remainder,
                target_stt_48k,
                voice_constants::AEC_FRAME_SIZE,
            )
        } else {
            target_stt_48k.to_vec()
        };

        // Resample AEC-cleaned audio for neural VAD (48k -> 16k)
        let vad_16k = if let Some(r) = vad_resampler.as_mut() {
            resample_streaming(
                r,
                &mut vad_resample_remainder,
                &clean_samples_48k,
                voice_constants::AEC_FRAME_SIZE,
            )
        } else {
            clean_samples_48k.clone()
        };

        // VAD Logic (Neural + Energy fallback)
        let rms: f32 =
            (clean_samples_48k.iter().map(|s| s * s).sum::<f32>() / clean_samples_48k.len() as f32).sqrt();

        // High-frequency volume update for the floating widget orb
        crate::assistant_state::update_volume(&app, rms);

        let is_speech = if let Some(vad) = vad_engine.as_mut() {
            vad_accumulator.extend_from_slice(&vad_16k);
            let mut speech_detected = false;
            while vad_accumulator.len() >= 480 {
                let frame: Vec<f32> = vad_accumulator.drain(..480).collect();
                if vad.process_frame(&frame) {
                    speech_detected = true;
                }
            }
            speech_detected
        } else {
            // Fallback to legacy RMS if model failed to load (lowered threshold for distant voice)
            rms > 0.008
        };

        if let Some(worker) = stt_worker.as_ref() {
            let stt_rms = if stt_16k.is_empty() {
                0.0
            } else {
                (stt_16k.iter().map(|s| s * s).sum::<f32>() / stt_16k.len() as f32).sqrt()
            };

            // Adaptive vocal activity detection:
            // target_stt_48k is already AEC3-cleaned during TTS, so normal speech RMS is ~0.006-0.015.
            let speech_active = if assistant_speaking {
                (is_speech && stt_rms > 0.006) || stt_rms > 0.015
            } else {
                is_speech || stt_rms > 0.002
            };

            if speech_active {
                // If transitioning from silence to speech, prepend pre-roll buffer
                // so initial consonants (P, T, C, S) are NEVER truncated!
                if stt_hangover_polls == 0 && !stt_preroll_buffer.is_empty() {
                    let mut audio_to_send: Vec<f32> = stt_preroll_buffer.drain(..).collect();
                    audio_to_send.extend_from_slice(&stt_16k);
                    worker.send_audio(audio_to_send);
                } else if !stt_16k.is_empty() {
                    worker.send_audio(stt_16k.clone());
                }
                stt_hangover_polls = 12; // 600ms trailing silence for snappy endpointing
            } else if stt_hangover_polls > 0 {
                if !stt_16k.is_empty() {
                    worker.send_audio(stt_16k.clone());
                }
                stt_hangover_polls = stt_hangover_polls.saturating_sub(1);
            } else {
                // Not speaking: maintain circular pre-roll buffer of last 300ms
                for &s in &stt_16k {
                    if stt_preroll_buffer.len() >= preroll_capacity {
                        stt_preroll_buffer.pop_front();
                    }
                    stt_preroll_buffer.push_back(s);
                }
            }
        }

        if !is_speech {
            speech_frame_count = 0;
            continue;
        }

        // Silence commit guard: require minimum continuous speech frames
        speech_frame_count += 1;

        // When assistant is actively speaking, require brief sustained AEC-cleaned vocal energy for barge-in
        let min_required_frames = if assistant_speaking { 2 } else { voice_constants::STT_MIN_SPEECH_FRAMES };
        let min_rms_gate = if assistant_speaking { 0.006 } else { 0.002 };

        if speech_frame_count == 2 && rms < min_rms_gate {
            speech_frame_count = 0;
            continue;
        }

        if speech_frame_count < min_required_frames {
            continue;
        }

        tracing::debug!(rms, assistant_speaking, "[SMART_LIVE] Verified speech detected");

        // Fast duplex interrupt path:
        // When assistant is actively speaking and user vocal energy breaks through the ducking threshold,
        // this is a verified talk-over barge-in.
        if last_barge_emit.elapsed() >= Duration::from_millis(150) {
            telemetry.record_barge_in();
            let _ = app.emit("smart-barge-in", serde_json::json!({
                "verified": assistant_speaking,
                "rms": rms
            }));
            last_barge_emit = Instant::now();
            speech_frame_count = 0;
        }

        // Performance trace
        let loop_elapsed = loop_start.elapsed().as_millis();
        if loop_elapsed > 100 {
            tracing::warn!(ms = loop_elapsed, "[SMART_LIVE] Performance warning");
        }
    }

    drop(stream);
    println!("[SMART_LIVE] Stopped.");
    Ok(())
}

fn resample_streaming(
    resampler: &mut AudioResampler,
    remainder: &mut Vec<f32>,
    input: &[f32],
    frame_size: usize,
) -> Vec<f32> {
    remainder.extend_from_slice(input);

    let complete_len = (remainder.len() / frame_size) * frame_size;
    if complete_len == 0 {
        return Vec::new();
    }

    let mut output = Vec::with_capacity(complete_len / 3 + frame_size);
    let mut offset = 0;
    while offset < complete_len {
        let chunk = &remainder[offset..offset + frame_size];
        if let Ok(resampled) = resampler.resample(chunk) {
            output.extend_from_slice(&resampled);
        }
        offset += frame_size;
    }

    remainder.drain(..complete_len);
    output
}

fn condition_stt_audio(samples: &[f32]) -> Vec<f32> {
    samples.to_vec()
}
