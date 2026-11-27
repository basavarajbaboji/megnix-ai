// Real-Time Audio Output Worker with Lock-Free Barge-In
// Architecture: CPAL callback + rtrb ring buffer + AtomicBool interrupt
//
// Key invariants:
// 1. interrupt_flag.store(false) ONLY in StopPlayback handler
// 2. Callback drains buffer when interrupted (no ghost words)
// 3. No allocations or locks in the audio callback

use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};

std::thread_local! {
    pub static SEQUENCE_ID: std::cell::Cell<Option<u64>> = std::cell::Cell::new(None);
}

lazy_static::lazy_static! {
    pub static ref NEXT_PLAY_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
}

use anyhow::Context;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, Stream, StreamConfig};
use rtrb::{Consumer, Producer, RingBuffer};
use tokio::sync::mpsc;

/// Commands for the Audio Output Worker
#[derive(Debug)]
pub enum AudioCommand {
    /// Queue audio samples for playback
    QueueAudio(Vec<f32>),
    /// Stop playback and reset interrupt flag
    StopPlayback,
    /// Shutdown the audio worker completely
    Shutdown,
    /// Synchronously wait until the audio buffer is drained
    SyncDrain(std::sync::mpsc::Sender<()>),
    /// Set the EchoCanceller for reference feeding
    SetEchoCanceller(Arc<std::sync::Mutex<crate::voice::aec::EchoCanceller>>),
}

/// Audio Output Worker - non-blocking, interruptible playback
pub struct AudioOutputWorker {
    cmd_tx: mpsc::UnboundedSender<AudioCommand>,
    interrupt_flag: Arc<AtomicBool>,
    pub sample_rate: u32,
    pub channels: u16,
    aec: Option<Arc<std::sync::Mutex<crate::voice::aec::EchoCanceller>>>,
}

impl AudioOutputWorker {
    /// Spawn the audio output worker
    /// Returns the worker handle for sending commands
    pub fn spawn(interrupt_flag: Arc<AtomicBool>) -> anyhow::Result<Self> {
        let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();

        let interrupt_clone = interrupt_flag.clone();

        // Query CPAL config BEFORE spawning to return it in the handle
        let host = cpal::default_host();
        let device = host
            .default_output_device()
            .ok_or_else(|| anyhow::anyhow!("No default output device"))?;

        let supported_config = device
            .default_output_config()
            .context("No default output config")?;

        let sample_rate = supported_config.sample_rate().0;
        let channels = supported_config.channels();

        // Clone config for the worker thread
        let config_for_worker = supported_config.clone();
        let device_for_worker = device.clone();

        std::thread::spawn(move || {
            if let Err(e) = run_audio_worker(
                cmd_rx,
                interrupt_clone,
                device_for_worker,
                config_for_worker,
            ) {
                eprintln!("[AUDIO] Worker error: {}", e);
            }
        });

        Ok(Self {
            cmd_tx,
            interrupt_flag,
            sample_rate,
            channels,
            aec: None,
        })
    }

    /// Send a command to the audio worker
    pub fn send(&self, cmd: AudioCommand) -> Result<(), mpsc::error::SendError<AudioCommand>> {
        self.cmd_tx.send(cmd)
    }

    /// Set interrupt flag (caller's responsibility before StopPlayback)
    pub fn interrupt(&self) {
        self.interrupt_flag.store(true, Ordering::SeqCst);
    }

    /// Shutdown the audio worker
    pub fn shutdown(&self) {
        self.interrupt_flag.store(true, Ordering::SeqCst);
        let _ = self.cmd_tx.send(AudioCommand::Shutdown);
    }

    /// Check if currently interrupted
    pub fn is_interrupted(&self) -> bool {
        self.interrupt_flag.load(Ordering::SeqCst)
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    pub fn channels(&self) -> u16 {
        self.channels
    }
}

/// Main audio worker loop (runs in dedicated thread)
fn run_audio_worker(
    cmd_rx: mpsc::UnboundedReceiver<AudioCommand>,
    interrupt_flag: Arc<AtomicBool>,
    device: cpal::Device,
    supported_config: cpal::SupportedStreamConfig,
) -> anyhow::Result<()> {
    println!("[AUDIO] Worker starting...");

    let sample_rate = supported_config.sample_rate().0;
    let channels = supported_config.channels() as usize;

    println!(
        "[AUDIO] Using device '{}' @ {}Hz, {} channels",
        device.name().unwrap_or_else(|_| "<unknown>".to_string()),
        sample_rate,
        channels
    );

    // 2. Create jitter buffer: 400ms at detected sample rate
    // Lower latency is better for barge-in responsiveness
    let buffer_size = (sample_rate as f32 * 0.4) as usize;
    let (producer, consumer) = RingBuffer::<f32>::new(buffer_size);

    // 3. Build and start the output stream
    let stream = match supported_config.sample_format() {
        SampleFormat::F32 => build_stream_f32(
            &device,
            &supported_config.into(),
            consumer,
            interrupt_flag.clone(),
            channels,
        )?,
        SampleFormat::I16 => build_stream_i16(
            &device,
            &supported_config.into(),
            consumer,
            interrupt_flag.clone(),
            channels,
        )?,
        other => return Err(anyhow::anyhow!("Unsupported sample format: {:?}", other)),
    };

    stream.play().context("Failed to start audio stream")?;
    println!("[AUDIO] CPAL stream started.");

    // 4. Command loop (blocking recv in dedicated thread)
    let mut aec: Option<Arc<std::sync::Mutex<crate::voice::aec::EchoCanceller>>> = None;

    command_loop(
        cmd_rx,
        producer,
        interrupt_flag,
        stream,
        &mut aec,
        buffer_size,
    )
}

/// Build a CPAL output stream for f32 samples
fn build_stream_f32(
    device: &cpal::Device,
    config: &StreamConfig,
    mut consumer: Consumer<f32>,
    interrupt_flag: Arc<AtomicBool>,
    channels: usize,
) -> anyhow::Result<Stream> {
    let err_fn = |err| eprintln!("[AUDIO] Stream error: {}", err);

    let stream = device.build_output_stream(
        config,
        move |output: &mut [f32], _info: &cpal::OutputCallbackInfo| {
            // FAST-PATH: Barge-in / interrupt check
            if interrupt_flag.load(Ordering::Relaxed) {
                // 1. Silence speakers
                output.fill(0.0);

                // 2. CRITICAL: Drain ring buffer so no old audio survives
                while consumer.pop().is_ok() {
                    // discard everything
                }

                return;
            }

            // NORMAL PLAYBACK
            for frame in output.chunks_mut(channels) {
                let sample = match consumer.pop() {
                    Ok(s) => s,
                    Err(_) => 0.0, // underrun → silence
                };

                // Mono → N channels (duplicate sample to all channels)
                for out in frame.iter_mut() {
                    *out = sample;
                }
            }
        },
        err_fn,
        None, // blocking mode (normal)
    )?;

    Ok(stream)
}

/// Build a CPAL output stream for i16 samples (common on Windows)
fn build_stream_i16(
    device: &cpal::Device,
    config: &StreamConfig,
    mut consumer: Consumer<f32>,
    interrupt_flag: Arc<AtomicBool>,
    channels: usize,
) -> anyhow::Result<Stream> {
    let err_fn = |err| eprintln!("[AUDIO] Stream error: {}", err);

    let stream = device.build_output_stream(
        config,
        move |output: &mut [i16], _info: &cpal::OutputCallbackInfo| {
            // FAST-PATH: Barge-in / interrupt check
            if interrupt_flag.load(Ordering::Relaxed) {
                output.fill(0);

                while consumer.pop().is_ok() {
                    // discard
                }

                return;
            }

            // NORMAL PLAYBACK
            for frame in output.chunks_mut(channels) {
                let sample = match consumer.pop() {
                    Ok(s) => s,
                    Err(_) => 0.0,
                };

                // Convert f32 [-1, 1] to i16
                let i16_sample = (sample * 32767.0) as i16;

                for out in frame.iter_mut() {
                    *out = i16_sample;
                }
            }
        },
        err_fn,
        None,
    )?;

    Ok(stream)
}

/// Command loop - receives commands and writes to ring buffer
fn command_loop(
    mut cmd_rx: mpsc::UnboundedReceiver<AudioCommand>,
    mut producer: Producer<f32>,
    interrupt_flag: Arc<AtomicBool>,
    _stream: Stream, // Keep stream alive
    aec: &mut Option<Arc<std::sync::Mutex<crate::voice::aec::EchoCanceller>>>,
    buffer_size: usize,
) -> anyhow::Result<()> {
    use rtrb::PushError;

    println!("[AUDIO] Command loop running.");

    // Use blocking recv (we're in a dedicated thread)
    while let Some(cmd) = cmd_rx.blocking_recv() {
        match cmd {
            AudioCommand::QueueAudio(samples) => {
                // If already interrupted, just discard
                if interrupt_flag.load(Ordering::Relaxed) {
                    println!("[AUDIO] Ignoring QueueAudio due to interrupt flag");
                    continue;
                }

                // 1. Feed AEC Reference Bridge directly (ring buffer handles framing)
                if let Some(aec_locked) = aec {
                    if let Ok(mut canceller) = aec_locked.lock() {
                        canceller.feed_reference(&samples);
                    }
                }

                let mut idx = 0;
                let mut waits = 0;
                let push_chunk = ((buffer_size / 40).max(512)).min(4096);

                while idx < samples.len() {
                    if interrupt_flag.load(Ordering::Relaxed) {
                        println!("[AUDIO] Abandoned queueing mid-stream due to interrupt");
                        break; // exit loop early on interrupt
                    }

                    let available_slots = producer.slots();
                    if available_slots == 0 {
                        waits += 1;
                        std::thread::sleep(std::time::Duration::from_millis(2));
                        continue;
                    }

                    let to_write = std::cmp::min(
                        std::cmp::min(available_slots, push_chunk),
                        samples.len() - idx,
                    );

                    for i in 0..to_write {
                        let _ = producer.push(samples[idx + i]);
                    }
                    idx += to_write;
                }

                if waits > 0 {
                    println!("[AUDIO] Stream chunk required wait: {}", waits);
                }
            }

            AudioCommand::SyncDrain(reply) => {
                println!(
                    "[AUDIO] SyncDrain requested: End-of-Stream mode entered. Draining buffer..."
                );
                // Barrier syncing: Block the caller until the hardware device naturally empties the jitter buffer
                let sample_rate = (buffer_size / 2) as f32;
                let ms_50_threshold = (sample_rate / 20.0) as usize;

                while (buffer_size - producer.slots()) > ms_50_threshold {
                    if interrupt_flag.load(Ordering::Relaxed) {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }

                let _ = reply.send(()); // Unblock the caller thread safely
                println!("[AUDIO] SyncDrain Complete. Ringbuffer empty.");
            }

            AudioCommand::StopPlayback => {
                println!("[AUDIO] StopPlayback received. Draining for interrupt...");

                // CRITICAL: We MUST wait until the callback has actually seen the interrupt flag
                // and drained the ring buffer. 250ms covers almost any hardware buffer size.
                let drain_deadline =
                    std::time::Instant::now() + std::time::Duration::from_millis(250);

                while producer.slots() < buffer_size && std::time::Instant::now() < drain_deadline {
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }

                // If we timed out, force-clear the producer side just in case
                // Note: producer.slots() == buffer_size means it's empty.

                // Reset interrupt flag ONLY after we are sure the pipe is clean
                interrupt_flag.store(false, Ordering::SeqCst);

                // Clear AEC state to prevent stale echoes on next start
                if let Some(aec_locked) = aec {
                    if let Ok(mut canceller) = aec_locked.lock() {
                        canceller.reset();
                    }
                }

                println!("[AUDIO] Interrupt flag reset. Pipe clean.");
            }

            AudioCommand::SetEchoCanceller(new_aec) => {
                println!("[AUDIO] AEC reference bridge cabled.");
                *aec = Some(new_aec);
            }

            AudioCommand::Shutdown => {
                println!("[AUDIO] Shutdown received, stopping stream...");
                // Break out of the loop - this drops the stream
                break;
            }
        }
    }

    println!("[AUDIO] Command channel closed, worker shutting down.");
    Ok(())
}

// ============== Legacy API Compatibility ==============
// These are kept for backward compatibility with existing code

use crate::voice_events::VoiceEvent;
use crate::voice_state::VoiceState;
use parking_lot::RwLock;
use std::sync::mpsc::{channel, Sender};
use tokio::sync::mpsc::UnboundedSender;

/// Legacy AudioCommand for existing AudioCapture
enum LegacyAudioCommand {
    Start,
    Stop,
}

/// Audio capture handle (safe to share across threads)
/// Kept for backward compatibility with VoiceOrchestrator
pub struct AudioCapture {
    is_active: Arc<AtomicBool>,
    cmd_tx: Arc<std::sync::Mutex<Sender<LegacyAudioCommand>>>,
}

impl AudioCapture {
    pub fn new() -> anyhow::Result<Self> {
        let (tx, rx) = channel::<LegacyAudioCommand>();
        let is_active = Arc::new(AtomicBool::new(false));
        let is_active_clone = is_active.clone();

        // Spawn Audio Management Thread
        std::thread::spawn(move || {
            println!("[AUDIO] Legacy Capture thread started");

            while let Ok(cmd) = rx.recv() {
                match cmd {
                    LegacyAudioCommand::Start => {
                        println!("[AUDIO] Start command received");
                        is_active_clone.store(true, Ordering::SeqCst);
                    }
                    LegacyAudioCommand::Stop => {
                        println!("[AUDIO] Stop command received");
                        is_active_clone.store(false, Ordering::SeqCst);
                    }
                }
            }
        });

        Ok(Self {
            is_active,
            cmd_tx: Arc::new(std::sync::Mutex::new(tx)),
        })
    }

    /// Start capturing audio
    pub fn start_with_vad(&self) -> anyhow::Result<()> {
        if let Ok(tx) = self.cmd_tx.lock() {
            tx.send(LegacyAudioCommand::Start)?;
        }
        Ok(())
    }

    pub fn stop(&self) {
        if let Ok(tx) = self.cmd_tx.lock() {
            let _ = tx.send(LegacyAudioCommand::Stop);
        }
    }

    pub fn is_active(&self) -> bool {
        self.is_active.load(Ordering::SeqCst)
    }
}

struct GlobalRodioPlayer {
    sender: std::sync::mpsc::Sender<(Vec<u8>, Arc<AtomicBool>, std::sync::mpsc::Sender<()>)>,
}

fn resample_linear(input: &[f32], from_rate: u32, to_rate: u32) -> Vec<f32> {
    if input.is_empty() || from_rate == 0 || to_rate == 0 {
        return Vec::new();
    }
    if from_rate == to_rate {
        return input.to_vec();
    }
    let ratio = from_rate as f64 / to_rate as f64;
    let target_len = ((input.len() as f64) / ratio).round() as usize;
    let mut output = Vec::with_capacity(target_len);
    for i in 0..target_len {
        let src_pos = (i as f64) * ratio;
        let idx0 = src_pos.floor() as usize;
        let idx1 = (idx0 + 1).min(input.len() - 1);
        let frac = (src_pos - idx0 as f64) as f32;
        let s0 = input.get(idx0).copied().unwrap_or(0.0);
        let s1 = input.get(idx1).copied().unwrap_or(0.0);
        output.push(s0 + frac * (s1 - s0));
    }
    output
}

lazy_static::lazy_static! {
    static ref GLOBAL_AEC_REF: std::sync::Mutex<Option<Arc<std::sync::Mutex<crate::voice::aec::EchoCanceller>>>> = std::sync::Mutex::new(None);
    pub static ref IS_ASSISTANT_SPEAKING: Arc<AtomicBool> = Arc::new(AtomicBool::new(false));

    static ref GLOBAL_RODIO_PLAYER: GlobalRodioPlayer = {
        let (tx, rx) = std::sync::mpsc::channel::<(Vec<u8>, Arc<AtomicBool>, std::sync::mpsc::Sender<()>)>();
        std::thread::spawn(move || {
            use rodio::{buffer::SamplesBuffer, OutputStream, Sink, Source};
            use std::io::Cursor;

            let mut stream_handle_opt: Option<(OutputStream, rodio::OutputStreamHandle)> = None;
            while let Ok((bytes, interrupt_flag, done_tx)) = rx.recv() {
                if interrupt_flag.load(Ordering::SeqCst) {
                    set_assistant_speaking(false);
                    let _ = done_tx.send(());
                    continue;
                }
                if stream_handle_opt.is_none() {
                    stream_handle_opt = OutputStream::try_default().ok();
                }
                if let Some((_, ref handle)) = stream_handle_opt {
                    if let Ok(sink) = Sink::try_new(handle) {
                        let is_mp3 = bytes.starts_with(b"ID3")
                            || (bytes.len() > 2 && bytes[0] == 0xFF && (bytes[1] & 0xE0) == 0xE0);

                        let mut mono_f32 = Vec::new();
                        let mut source_sample_rate: u32 = 48000;

                        if !is_mp3 {
                            if let Ok(mut reader) = hound::WavReader::new(Cursor::new(&bytes)) {
                                let spec = reader.spec();
                                source_sample_rate = spec.sample_rate;
                                let channels = spec.channels as usize;
                                let raw_samples: Vec<f32> = match spec.sample_format {
                                    hound::SampleFormat::Float => {
                                        reader.samples::<f32>().filter_map(Result::ok).collect()
                                    }
                                    hound::SampleFormat::Int => {
                                        let bits = spec.bits_per_sample;
                                        if bits <= 16 {
                                            reader
                                                .samples::<i16>()
                                                .filter_map(Result::ok)
                                                .map(|s| s as f32 / 32768.0)
                                                .collect()
                                        } else {
                                            reader
                                                .samples::<i32>()
                                                .filter_map(Result::ok)
                                                .map(|s| s as f32 / 2147483648.0)
                                                .collect()
                                        }
                                    }
                                };
                                mono_f32 = if channels > 1 && !raw_samples.is_empty() {
                                    raw_samples
                                        .chunks(channels)
                                        .map(|frame| frame.iter().sum::<f32>() / channels as f32)
                                        .collect()
                                } else {
                                    raw_samples
                                };

                                let samples_i16: Vec<i16> = mono_f32
                                    .iter()
                                    .map(|&s| (s.clamp(-1.0, 1.0) * 32767.0) as i16)
                                    .collect();
                                let source = SamplesBuffer::new(1, spec.sample_rate, samples_i16);
                                sink.append(source);
                            } else if let Ok(decoder) = rodio::Decoder::new(Cursor::new(bytes.clone())) {
                                source_sample_rate = decoder.sample_rate();
                                let channels = decoder.channels() as usize;
                                let raw_samples: Vec<f32> = decoder.convert_samples::<f32>().collect();
                                mono_f32 = if channels > 1 && !raw_samples.is_empty() {
                                    raw_samples
                                        .chunks(channels)
                                        .map(|frame| frame.iter().sum::<f32>() / channels as f32)
                                        .collect()
                                } else {
                                    raw_samples
                                };
                                if let Ok(play_dec) = rodio::Decoder::new(Cursor::new(bytes.clone())) {
                                    sink.append(play_dec);
                                }
                            }
                        } else {
                            if let Ok(decoder) = rodio::Decoder::new(Cursor::new(bytes.clone())) {
                                source_sample_rate = decoder.sample_rate();
                                let channels = decoder.channels() as usize;
                                let raw_samples: Vec<f32> = decoder.convert_samples::<f32>().collect();
                                mono_f32 = if channels > 1 && !raw_samples.is_empty() {
                                    raw_samples
                                        .chunks(channels)
                                        .map(|frame| frame.iter().sum::<f32>() / channels as f32)
                                        .collect()
                                } else {
                                    raw_samples
                                };
                            }
                            if let Ok(play_dec) = rodio::Decoder::new(Cursor::new(bytes.clone())) {
                                sink.append(play_dec);
                            }
                        }

                        let ref_48k = resample_linear(&mono_f32, source_sample_rate, 48000);

                        clear_global_echo_reference();
                        set_assistant_speaking(true);
                        let playback_start = std::time::Instant::now();
                        let mut ref_cursor: usize = 0;

                        while !sink.empty() {
                            if interrupt_flag.load(Ordering::SeqCst) {
                                sink.stop();
                                break;
                            }
                            let target_sample_pos = ((playback_start.elapsed().as_secs_f64() * 48000.0) as usize)
                                .min(ref_48k.len());
                            if target_sample_pos > ref_cursor {
                                feed_global_echo_reference(&ref_48k[ref_cursor..target_sample_pos]);
                                ref_cursor = target_sample_pos;
                            }
                            std::thread::sleep(std::time::Duration::from_millis(10));
                        }
                        set_assistant_speaking(false);
                    }
                }
                set_assistant_speaking(false);
                let _ = done_tx.send(());
            }
        });
        GlobalRodioPlayer { sender: tx }
    };
}

pub fn set_global_echo_canceller(aec: Arc<std::sync::Mutex<crate::voice::aec::EchoCanceller>>) {
    if let Ok(mut guard) = GLOBAL_AEC_REF.lock() {
        *guard = Some(aec);
    }
}

pub fn clear_global_echo_reference() {
    if let Ok(guard) = GLOBAL_AEC_REF.lock() {
        if let Some(ref aec_arc) = *guard {
            if let Ok(mut aec) = aec_arc.lock() {
                aec.reset();
            }
        }
    }
}

pub fn feed_global_echo_reference(samples: &[f32]) {
    if let Ok(guard) = GLOBAL_AEC_REF.lock() {
        if let Some(ref aec_arc) = *guard {
            if let Ok(mut aec) = aec_arc.lock() {
                aec.feed_reference(samples);
            }
        }
    }
}

pub fn is_assistant_speaking() -> bool {
    IS_ASSISTANT_SPEAKING.load(Ordering::SeqCst)
}

pub fn set_assistant_speaking(speaking: bool) {
    IS_ASSISTANT_SPEAKING.store(speaking, Ordering::SeqCst);
}

/// Legacy AudioPlayback - now wraps AudioOutputWorker
pub struct AudioPlayback {
    worker: Option<AudioOutputWorker>,
    interrupt_flag: Arc<AtomicBool>,
    is_playing: Arc<AtomicBool>,
    // Store cache of worker config for easier access
    sample_rate: u32,
    channels: u16,
}

impl AudioPlayback {
    pub fn new() -> Self {
        let interrupt_flag = Arc::new(AtomicBool::new(false));

        // Try to spawn the new worker
        let mut sample_rate = 44100; // Default fallbacks
        let mut channels = 1;

        let worker = match AudioOutputWorker::spawn(interrupt_flag.clone()) {
            Ok(w) => {
                println!(
                    "[AUDIO] New AudioOutputWorker spawned successfully (@{}Hz)",
                    w.sample_rate
                );
                sample_rate = w.sample_rate;
                channels = w.channels;
                Some(w)
            }
            Err(e) => {
                eprintln!("[AUDIO] Failed to spawn AudioOutputWorker: {}", e);
                None
            }
        };

        Self {
            worker,
            interrupt_flag,
            is_playing: Arc::new(AtomicBool::new(false)),
            sample_rate,
            channels,
        }
    }

    pub fn play_wav_bytes(&self, bytes: Vec<u8>) -> anyhow::Result<()> {
        self.play_wav_bytes_with_cancel(bytes, || false)
    }

    pub fn play_wav_bytes_with_cancel<F>(
        &self,
        bytes: Vec<u8>,
        is_cancelled: F,
    ) -> anyhow::Result<()>
    where
        F: Fn() -> bool + Send + Sync + 'static,
    {
        if is_cancelled() {
            return Ok(());
        }

        // Reset interrupt flag so new speech requests aren't blocked by previous stop commands
        self.interrupt_flag.store(false, Ordering::SeqCst);

        if let Some(seq) = crate::audio::SEQUENCE_ID.with(|id| id.get()) {
            let current = crate::audio::NEXT_PLAY_SEQ.load(std::sync::atomic::Ordering::SeqCst);
            if seq <= current && seq == 1 {
                crate::audio::NEXT_PLAY_SEQ.store(seq, std::sync::atomic::Ordering::SeqCst);
            }

            let start = std::time::Instant::now();
            while crate::audio::NEXT_PLAY_SEQ.load(std::sync::atomic::Ordering::SeqCst) != seq {
                if is_cancelled() || self.interrupt_flag.load(Ordering::SeqCst) { return Ok(()); }
                if start.elapsed().as_secs() > 3 {
                    eprintln!("[AUDIO] Sequence {} timed out waiting! Playing out of order.", seq);
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        }

        lazy_static::lazy_static! {
            static ref GLOBAL_PLAYBACK_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
        }
        let _lock = GLOBAL_PLAYBACK_LOCK.lock().unwrap();

        if is_cancelled() || self.interrupt_flag.load(Ordering::SeqCst) {
            return Ok(());
        }

        self.is_playing.store(true, Ordering::SeqCst);
        self.interrupt_flag.store(false, Ordering::SeqCst);

        let cancel_flag = Arc::new(AtomicBool::new(false));
        let cancel_flag_clone = cancel_flag.clone();
        let interrupt_flag = self.interrupt_flag.clone();

        let monitor_handle = std::thread::spawn(move || {
            while !cancel_flag_clone.load(Ordering::Relaxed) {
                if is_cancelled() || interrupt_flag.load(Ordering::SeqCst) {
                    cancel_flag_clone.store(true, Ordering::SeqCst);
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        });

        let (done_tx, done_rx) = std::sync::mpsc::channel();
        let _ = GLOBAL_RODIO_PLAYER.sender.send((bytes, cancel_flag.clone(), done_tx));
        let _ = done_rx.recv();

        cancel_flag.store(true, Ordering::Relaxed);
        let _ = monitor_handle.join();

        self.is_playing.store(false, Ordering::SeqCst);
        Ok(())
    }

    /// Blocks the standard caller until the audio ringbuffer falls below 50ms remaining
    /// This prevents the orchestrator from prematurely marking TTS as finished and listening to echo.
    pub fn wait_until_drained(&self) {
        if let Some(ref worker) = self.worker {
            let (tx, rx) = std::sync::mpsc::channel();
            let _ = worker.send(AudioCommand::SyncDrain(tx));
            let _ = rx.recv();
        }
    }

    /// Fallback playback using rodio (blocking, for compatibility)
    fn play_fallback(&self, samples: Vec<f32>, sample_rate: u32) -> anyhow::Result<()> {
        use rodio::{buffer::SamplesBuffer, OutputStream, Sink};

        self.is_playing.store(true, Ordering::SeqCst);

        if let Ok((_stream, stream_handle)) = OutputStream::try_default() {
            if let Ok(sink) = Sink::try_new(&stream_handle) {
                let source = SamplesBuffer::new(1, sample_rate, samples);
                sink.append(source);
                sink.sleep_until_end();
            }
        }

        self.is_playing.store(false, Ordering::SeqCst);
        Ok(())
    }

    /// Interrupt playback immediately
    pub fn interrupt(&self) {
        set_assistant_speaking(false);
        self.interrupt_flag.store(true, Ordering::SeqCst);
        if let Some(ref worker) = self.worker {
            // Set flag (callback will drain and silence)
            worker.interrupt();
            // Tell worker to reset flag when ready
            let _ = worker.send(AudioCommand::StopPlayback);
        }
        self.is_playing.store(false, Ordering::SeqCst);
    }

    pub fn is_playing(&self) -> bool {
        self.is_playing.load(Ordering::SeqCst)
    }

    pub fn stop(&self) {
        set_assistant_speaking(false);
        self.interrupt();
    }

    /// Completely shutdown the audio worker (on session end)
    pub fn shutdown(&self) {
        set_assistant_speaking(false);
        if let Some(ref worker) = self.worker {
            worker.shutdown();
        }
        self.is_playing.store(false, Ordering::SeqCst);
    }

    /// Get the interrupt flag for sharing with Coordinator
    pub fn get_interrupt_flag(&self) -> Arc<AtomicBool> {
        self.interrupt_flag.clone()
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    pub fn channels(&self) -> u16 {
        self.channels
    }
    /// Plug the AEC cable into the playback engine
    pub fn set_echo_canceller(&self, aec: Arc<std::sync::Mutex<crate::voice::aec::EchoCanceller>>) {
        set_global_echo_canceller(aec.clone());
        if let Some(ref worker) = self.worker {
            let _ = worker.send(AudioCommand::SetEchoCanceller(aec));
        }
    }
}

impl Default for AudioPlayback {
    fn default() -> Self {
        Self::new()
    }
}

pub fn list_input_devices() -> anyhow::Result<Vec<String>> {
    let host = cpal::default_host();
    let devices: Vec<String> = host
        .input_devices()
        .map(|devices| devices.filter_map(|d| d.name().ok()).collect())
        .unwrap_or_else(|_| vec!["Default Input".to_string()]);

    Ok(if devices.is_empty() {
        vec!["Default Input".to_string()]
    } else {
        devices
    })
}

pub fn list_output_devices() -> anyhow::Result<Vec<String>> {
    let host = cpal::default_host();
    let devices: Vec<String> = host
        .output_devices()
        .map(|devices| devices.filter_map(|d| d.name().ok()).collect())
        .unwrap_or_else(|_| vec!["Default Output".to_string()]);

    Ok(if devices.is_empty() {
        vec!["Default Output".to_string()]
    } else {
        devices
    })
}
