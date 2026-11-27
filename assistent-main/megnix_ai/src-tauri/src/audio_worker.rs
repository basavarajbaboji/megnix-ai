// src/audio_worker.rs
// Non-blocking CPAL output with rtrb ring buffer and instant barge-in
// Uses std::thread because CPAL Stream is not Send

use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};

use anyhow::Context;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, Stream};
use rtrb::{Producer, RingBuffer};
use std::sync::mpsc;

use crate::worker_commands::AudioCommand;

/// The audio worker handle used by the orchestrator.
#[derive(Clone)]
pub struct AudioOutputWorker {
    cmd_tx: mpsc::Sender<AudioCommand>,
    pub interrupt_flag: Arc<AtomicBool>,
}

impl AudioOutputWorker {
    /// Spawn the background audio worker.
    pub fn spawn(interrupt_flag: Arc<AtomicBool>) -> Self {
        let (cmd_tx, cmd_rx) = mpsc::channel::<AudioCommand>();
        let flag_clone = interrupt_flag.clone();

        // Use std::thread because CPAL Stream is not Send
        std::thread::spawn(move || {
            if let Err(e) = run_audio_output_worker(cmd_rx, flag_clone) {
                eprintln!("[AUDIO_WORKER] Exited with error: {e}");
            }
        });

        Self {
            cmd_tx,
            interrupt_flag,
        }
    }

    /// Send a command to the audio worker (non-blocking).
    pub fn send(&self, cmd: AudioCommand) -> Result<(), mpsc::SendError<AudioCommand>> {
        self.cmd_tx.send(cmd)
    }

    /// Instant barge-in trigger: set flag = true.
    /// NOTE: flag is reset ONLY inside StopPlayback handler.
    pub fn interrupt(&self) {
        self.interrupt_flag.store(true, Ordering::SeqCst);
    }
}

/// Internal worker loop: sets up CPAL + ring buffer + command processing.
fn run_audio_output_worker(
    cmd_rx: mpsc::Receiver<AudioCommand>,
    interrupt_flag: Arc<AtomicBool>,
) -> Result<(), anyhow::Error> {
    println!("[AUDIO_WORKER] Starting...");

    // 1. CPAL host/device/config
    let host = cpal::default_host();
    let device = host
        .default_output_device()
        .ok_or_else(|| anyhow::anyhow!("No default output device"))?;

    let supported_config = device
        .default_output_config()
        .context("No default output config")?;

    println!(
        "[AUDIO_WORKER] Using device '{}' @ {}Hz, {} channels",
        device.name().unwrap_or_else(|_| "<unknown>".to_string()),
        supported_config.sample_rate().0,
        supported_config.channels()
    );

    // 2. Ring buffer between sync side and callback
    let buffer_size = 48_000 / 2; // ~0.5s at 48kHz mono
    let (producer, consumer) = RingBuffer::<f32>::new(buffer_size);

    // 3. Build audio stream
    let stream = match supported_config.sample_format() {
        SampleFormat::F32 => build_stream_f32(
            &device,
            &supported_config.into(),
            consumer,
            interrupt_flag.clone(),
        )?,
        SampleFormat::I16 => build_stream_i16(
            &device,
            &supported_config.into(),
            consumer,
            interrupt_flag.clone(),
        )?,
        other => return Err(anyhow::anyhow!("Unsupported sample format: {:?}", other)),
    };

    stream.play().context("Failed to start audio stream")?;
    println!("[AUDIO_WORKER] CPAL stream started.");

    // 4. Command loop (blocking recv in dedicated thread)
    command_loop(cmd_rx, producer, interrupt_flag, stream)
}

fn build_stream_f32(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    mut consumer: rtrb::Consumer<f32>,
    interrupt_flag: Arc<AtomicBool>,
) -> Result<Stream, anyhow::Error> {
    let channels = config.channels as usize;

    let err_fn = |err| eprintln!("[AUDIO_WORKER] Stream error: {err}");

    let stream = device.build_output_stream(
        config,
        move |output: &mut [f32], _info: &cpal::OutputCallbackInfo| {
            // BARGE-IN MODE: hard mute + drain
            if interrupt_flag.load(Ordering::Relaxed) {
                // 1) Silence speakers
                output.fill(0.0);

                // 2) DRAIN ring buffer so no old audio survives
                while consumer.pop().is_ok() {
                    // discard
                }

                return;
            }

            // NORMAL PLAYBACK: read from ring buffer
            for frame in output.chunks_mut(channels) {
                let sample = match consumer.pop() {
                    Ok(s) => s,
                    Err(_) => 0.0, // underrun → silence
                };

                for out in frame.iter_mut() {
                    *out = sample;
                }
            }
        },
        err_fn,
        None,
    )?;

    Ok(stream)
}

fn build_stream_i16(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    mut consumer: rtrb::Consumer<f32>,
    interrupt_flag: Arc<AtomicBool>,
) -> Result<Stream, anyhow::Error> {
    let channels = config.channels as usize;

    let err_fn = |err| eprintln!("[AUDIO_WORKER] Stream error: {err}");

    let stream = device.build_output_stream(
        config,
        move |output: &mut [i16], _info: &cpal::OutputCallbackInfo| {
            // BARGE-IN MODE: hard mute + drain
            if interrupt_flag.load(Ordering::Relaxed) {
                output.fill(0);
                while consumer.pop().is_ok() {}
                return;
            }

            // NORMAL PLAYBACK
            for frame in output.chunks_mut(channels) {
                let sample = match consumer.pop() {
                    Ok(s) => s,
                    Err(_) => 0.0,
                };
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

fn command_loop(
    cmd_rx: mpsc::Receiver<AudioCommand>,
    mut producer: Producer<f32>,
    interrupt_flag: Arc<AtomicBool>,
    _stream: Stream, // Keep stream alive
) -> Result<(), anyhow::Error> {
    use rtrb::PushError;

    println!("[AUDIO_WORKER] Command loop running.");

    // Blocking recv in dedicated thread
    while let Ok(cmd) = cmd_rx.recv() {
        match cmd {
            AudioCommand::QueueAudio(samples) => {
                for s in samples {
                    if let Err(PushError::Full(_)) = producer.push(s) {
                        // Drop the rest to avoid latency
                        break;
                    }
                }
            }

            AudioCommand::StopPlayback => {
                println!("[AUDIO_WORKER] StopPlayback received. Resetting interrupt flag.");
                // HARD RULE: this is the only place we set flag=false
                interrupt_flag.store(false, Ordering::SeqCst);
            }
        }
    }

    println!("[AUDIO_WORKER] Command channel closed, exiting.");
    Ok(())
}
