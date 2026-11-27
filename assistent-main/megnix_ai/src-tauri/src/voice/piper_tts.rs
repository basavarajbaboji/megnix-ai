// Piper TTS implementation
// Uses per-utterance Piper processes and device-aware resampling.

use crate::audio::AudioPlayback;
use crate::tts_prosody::TtsProsody;
use anyhow::{Context, Result};
use rubato::{
    Resampler, SincFixedIn, SincInterpolationParameters, SincInterpolationType, WindowFunction,
};
use std::io::{BufRead, BufReader, Read, Write};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::thread;
use tauri::{AppHandle, Emitter};

#[derive(Debug)]
enum PiperMessage {
    Speak(u64, String, f32, TtsProsody),
    Stop(u64),
    StartPersistent,
    StopPersistent,
}

pub struct PiperTts {
    tx: std::sync::mpsc::Sender<PiperMessage>,
    is_speaking: Arc<AtomicBool>,
    last_valid_session: Arc<AtomicU64>,
    active_speech_session: Arc<AtomicU64>,
}

impl PiperTts {
    pub fn new(app: Option<AppHandle>, audio: Arc<AudioPlayback>) -> Result<Self> {
        let (tx, rx) = std::sync::mpsc::channel::<PiperMessage>();
        let is_speaking = Arc::new(AtomicBool::new(false));
        let last_valid_session = Arc::new(AtomicU64::new(0));
        let active_speech_session = Arc::new(AtomicU64::new(0));

        let is_speaking_clone = is_speaking.clone();
        let last_valid_session_clone = last_valid_session.clone();
        let active_speech_session_clone = active_speech_session.clone();
        let app_clone = app.clone();

        thread::spawn(move || {
            if let Err(e) = Self::worker_loop(
                rx,
                is_speaking_clone,
                last_valid_session_clone,
                active_speech_session_clone,
                app_clone,
                audio,
            ) {
                eprintln!("[PIPER] Worker loop error: {}", e);
            }
        });

        Ok(Self {
            tx,
            is_speaking,
            last_valid_session,
            active_speech_session,
        })
    }

    fn worker_loop(
        rx: std::sync::mpsc::Receiver<PiperMessage>,
        is_speaking: Arc<AtomicBool>,
        last_valid_session: Arc<AtomicU64>,
        active_speech_session: Arc<AtomicU64>,
        app: Option<AppHandle>,
        audio: Arc<AudioPlayback>,
    ) -> Result<()> {
        let config = crate::config::load_config().unwrap_or_default();
        let voice_name = if !config.settings.tts_piper_voice.trim().is_empty() {
            &config.settings.tts_piper_voice
        } else {
            &config.settings.tts_voice
        };
        let voice = crate::piper_support::resolve_voice(app.as_ref(), voice_name)?;
        let exe_path = voice.base_dir.join("piper.exe");

        println!(
            "[PIPER] Resolved runtime: exe={:?}, voice={}, source_rate={}Hz",
            exe_path, voice.name, voice.sample_rate
        );

        let mut persistent_child: Option<std::process::Child> = None;
        let mut persistent_stdin: Option<std::io::BufWriter<std::process::ChildStdin>> = None;
        let mut persistent_stdout: Option<std::io::BufReader<std::process::ChildStdout>> = None;

        while let Ok(msg) = rx.recv() {
            match msg {
                PiperMessage::StartPersistent => {
                    if persistent_child.is_some() {
                        println!("[PIPER] Persistent process already running.");
                        continue;
                    }
                    println!("[PIPER] Starting persistent process...");
                    let mut command = std::process::Command::new(&exe_path);
                    command
                        .current_dir(&voice.base_dir)
                        .args([
                            "--model",
                            voice.model_path.to_str().unwrap_or_default(),
                            "--json-input",
                        ])
                        .stdin(std::process::Stdio::piped())
                        .stdout(std::process::Stdio::piped())
                        .stderr(std::process::Stdio::piped());

                    #[cfg(target_os = "windows")]
                    {
                        use std::os::windows::process::CommandExt;
                        command.creation_flags(0x08000000); // CREATE_NO_WINDOW
                    }

                    match command.spawn() {
                        Ok(mut child) => {
                            let stdin = child.stdin.take().map(std::io::BufWriter::new);
                            let stdout = child.stdout.take().map(std::io::BufReader::new);

                            if let Some(stderr) = child.stderr.take() {
                                thread::spawn(move || {
                                    let reader = BufReader::new(stderr);
                                    for line in reader.lines().map_while(|line| line.ok()) {
                                        eprintln!("[PIPER_STDERR] {}", line);
                                    }
                                });
                            }

                            persistent_child = Some(child);
                            persistent_stdin = stdin;
                            persistent_stdout = stdout;
                            println!("[PIPER] Persistent process started successfully.");
                        }
                        Err(e) => {
                            eprintln!("[PIPER] Failed to spawn persistent process: {}", e);
                        }
                    }
                }
                PiperMessage::StopPersistent => {
                    if let Some(mut child) = persistent_child.take() {
                        println!("[PIPER] Stopping persistent process...");
                        drop(persistent_stdin.take());
                        drop(persistent_stdout.take());
                        let _ = child.kill();
                        let _ = child.wait();
                        println!("[PIPER] Persistent process stopped.");
                    }
                }
                PiperMessage::Speak(session_id, text, speed, prosody) => {
                    if session_id < last_valid_session.load(Ordering::SeqCst) {
                        println!("[PIPER] Ignoring stale session ID {}", session_id);
                        continue;
                    }

                    active_speech_session.store(session_id, Ordering::SeqCst);
                    is_speaking.store(true, Ordering::SeqCst);

                    if let Some(ref handle) = app {
                        let _ = handle.emit("tts-speech-start", serde_json::Value::Null);
                    }

                    let clean_text = sanitize_for_piper(&text);
                    if clean_text.trim().is_empty() {
                        is_speaking.store(false, Ordering::SeqCst);
                        if let Some(ref handle) = app {
                            let _ = handle.emit(
                                "tts-speech-done",
                                serde_json::json!({
                                    "session_id": session_id,
                                    "interrupted": false,
                                    "empty": true
                                }),
                            );
                        }
                        continue;
                    }

                    let length_scale = piper_length_scale(prosody);

                    if persistent_child.is_some()
                        && persistent_stdin.is_some()
                        && persistent_stdout.is_some()
                    {
                        let temp_dir = std::env::temp_dir();
                        let uniq_id = crate::NEXT_SEQUENCE_ID.fetch_add(1, Ordering::SeqCst);
                        let temp_wav =
                            temp_dir.join(format!("piper_temp_{}_{}.wav", session_id, uniq_id));

                        let stdin = persistent_stdin.as_mut().unwrap();
                        let stdout = persistent_stdout.as_mut().unwrap();

                        let payload = serde_json::json!({
                            "text": clean_text,
                            "output_file": temp_wav.to_str().unwrap_or_default()
                        });

                        let write_res = (|| -> Result<()> {
                            let payload_str = payload.to_string();
                            writeln!(stdin, "{}", payload_str)?;
                            stdin.flush()?;
                            Ok(())
                        })();

                        if let Err(e) = write_res {
                            eprintln!(
                                "[PIPER] Persistent write failed: {}, falling back to one-off",
                                e
                            );
                            let audio_clone = audio.clone();
                            let exe_path_clone = exe_path.clone();
                            let model_path = voice.model_path.clone();
                            let source_rate = voice.sample_rate;
                            let base_dir = voice.base_dir.clone();
                            let app_for_thread = app.clone();
                            let is_speaking_clone = is_speaking.clone();
                            let last_valid_session_clone = last_valid_session.clone();
                            let active_speech_session_clone = active_speech_session.clone();

                            thread::spawn(move || {
                                if let Err(e) = render_and_play(
                                    session_id,
                                    &clean_text,
                                    length_scale,
                                    exe_path_clone,
                                    base_dir,
                                    model_path,
                                    source_rate,
                                    audio_clone,
                                    app_for_thread.clone(),
                                    is_speaking_clone.clone(),
                                    last_valid_session_clone.clone(),
                                    active_speech_session_clone.clone(),
                                ) {
                                    eprintln!("[PIPER] Fallback render/play failed: {}", e);
                                    if active_speech_session_clone.load(Ordering::SeqCst)
                                        == session_id
                                    {
                                        is_speaking_clone.store(false, Ordering::SeqCst);
                                        if let Some(ref handle) = app_for_thread {
                                            let _ = handle.emit("tts-speech-error", e.to_string());
                                        }
                                    }
                                }
                            });
                        } else {
                            let mut line = String::new();
                            match stdout.read_line(&mut line) {
                                Ok(0) => {
                                    eprintln!("[PIPER] Persistent process EOF (crashed).");
                                    persistent_child = None;
                                    persistent_stdin = None;
                                    persistent_stdout = None;
                                }
                                Ok(_) => {
                                    let line_trimmed = line.trim();
                                    println!(
                                        "[PIPER] Persistent rendering completed: {}",
                                        line_trimmed
                                    );

                                    let audio_clone = audio.clone();
                                    let app_clone = app.clone();
                                    let is_speaking_clone = is_speaking.clone();
                                    let last_valid_session_clone = last_valid_session.clone();
                                    let active_speech_session_clone = active_speech_session.clone();
                                    let temp_wav_clone = temp_wav.clone();

                                    thread::spawn(move || {
                                        handle_generated_wav(
                                            session_id,
                                            &temp_wav_clone,
                                            audio_clone,
                                            app_clone,
                                            is_speaking_clone,
                                            last_valid_session_clone,
                                            active_speech_session_clone,
                                            true,
                                        );
                                    });
                                }
                                Err(e) => {
                                    eprintln!("[PIPER] Persistent read line failed: {}", e);
                                }
                            }
                        }
                    } else {
                        let audio_clone = audio.clone();
                        let exe_path_clone = exe_path.clone();
                        let model_path = voice.model_path.clone();
                        let source_rate = voice.sample_rate;
                        let base_dir = voice.base_dir.clone();
                        let app_for_thread = app.clone();
                        let is_speaking_clone = is_speaking.clone();
                        let last_valid_session_clone = last_valid_session.clone();
                        let active_speech_session_clone = active_speech_session.clone();

                        thread::spawn(move || {
                            if let Err(e) = render_and_play(
                                session_id,
                                &clean_text,
                                length_scale,
                                exe_path_clone,
                                base_dir,
                                model_path,
                                source_rate,
                                audio_clone,
                                app_for_thread.clone(),
                                is_speaking_clone.clone(),
                                last_valid_session_clone.clone(),
                                active_speech_session_clone.clone(),
                            ) {
                                eprintln!("[PIPER] Render/play failed: {}", e);
                                if active_speech_session_clone.load(Ordering::SeqCst) == session_id
                                {
                                    is_speaking_clone.store(false, Ordering::SeqCst);
                                    if let Some(ref handle) = app_for_thread {
                                        let _ = handle.emit("tts-speech-error", e.to_string());
                                    }
                                }
                            }
                        });
                    }
                }
                PiperMessage::Stop(session_id) => {
                    active_speech_session.store(session_id, Ordering::SeqCst);
                    last_valid_session.store(session_id, Ordering::SeqCst);
                    audio.interrupt();
                    is_speaking.store(false, Ordering::SeqCst);
                    if let Some(ref handle) = app {
                        let _ = handle.emit(
                            "tts-speech-done",
                            serde_json::json!({
                                "session_id": session_id,
                                "interrupted": true
                            }),
                        );
                    }
                }
            }
        }

        // Clean up persistent child on exit
        if let Some(mut child) = persistent_child.take() {
            drop(persistent_stdin.take());
            drop(persistent_stdout.take());
            let _ = child.kill();
            let _ = child.wait();
        }

        Ok(())
    }

    pub fn speak(&self, text: &str, session_id: u64, speed: f32) -> Result<()> {
        if session_id >= self.last_valid_session.load(Ordering::SeqCst) {
            let _ = self.tx.send(PiperMessage::Speak(
                session_id,
                text.to_string(),
                speed,
                TtsProsody::from_text(text, speed),
            ));
        } else {
            println!(
                "[PIPER] speak() rejected: session {} < threshold {}",
                session_id,
                self.last_valid_session.load(Ordering::SeqCst)
            );
        }
        Ok(())
    }

    pub fn stop(&self, session_id: u64) -> Result<()> {
        self.active_speech_session
            .store(session_id, Ordering::SeqCst);
        let _ = self.tx.send(PiperMessage::Stop(session_id));
        Ok(())
    }

    pub fn is_speaking(&self) -> bool {
        self.is_speaking.load(Ordering::SeqCst)
    }

    pub fn start_persistent(&self) -> Result<()> {
        let _ = self.tx.send(PiperMessage::StartPersistent);
        Ok(())
    }

    pub fn stop_persistent(&self) {
        let _ = self.tx.send(PiperMessage::StopPersistent);
    }
}

impl Drop for PiperTts {
    fn drop(&mut self) {
        let _ = self.tx.send(PiperMessage::StopPersistent);
    }
}

fn piper_length_scale(_prosody: TtsProsody) -> f32 {
    // Keep Piper timing neutral. In this app's Hindi/Indic voices, altering
    // length_scale damages pronunciation, so emotion is handled by engines
    // with native prosody support.
    1.0
}

fn sanitize_for_piper(text: &str) -> String {
    text.replace('\n', " ")
        .replace('\r', " ")
        .chars()
        .filter(|c| !c.is_control() || c.is_whitespace())
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn handle_generated_wav(
    session_id: u64,
    temp_wav: &std::path::Path,
    audio: Arc<AudioPlayback>,
    app: Option<AppHandle>,
    is_speaking: Arc<AtomicBool>,
    last_valid_session: Arc<AtomicU64>,
    active_speech_session: Arc<AtomicU64>,
    is_last: bool,
) {
    if session_id < last_valid_session.load(Ordering::SeqCst) {
        let _ = std::fs::remove_file(temp_wav);
        return;
    }

    // Read the flawless WAV file into memory
    let pcm_bytes = std::fs::read(temp_wav).unwrap_or_default();
    let _ = std::fs::remove_file(temp_wav);

    if pcm_bytes.is_empty() {
        eprintln!("[PIPER] Error: Generated WAV file is empty! Piper likely crashed (Corrupted model or missing JSON).");
        return;
    }

    if session_id < last_valid_session.load(Ordering::SeqCst) {
        return;
    }

    if session_id < last_valid_session.load(Ordering::SeqCst) {
        return;
    }

    let last_valid = last_valid_session.clone();
    let is_cancelled = move || session_id < last_valid.load(Ordering::SeqCst);

    if let Err(e) = audio.play_wav_bytes_with_cancel(pcm_bytes, is_cancelled) {
        eprintln!("[PIPER] Failed to play WAV bytes: {}", e);
    }

    if session_id >= last_valid_session.load(Ordering::SeqCst) {
        audio.wait_until_drained();
    }

    if is_last && active_speech_session.load(Ordering::SeqCst) == session_id {
        is_speaking.store(false, Ordering::SeqCst);
        if let Some(ref handle) = app {
            let _ = handle.emit(
                "tts-speech-done",
                serde_json::json!({
                    "session_id": session_id,
                    "interrupted": false
                }),
            );
        }
    }
}

fn render_and_play(
    session_id: u64,
    clean_text: &str,
    length_scale: f32,
    exe_path: std::path::PathBuf,
    base_dir: std::path::PathBuf,
    model_path: std::path::PathBuf,
    source_rate: u32,
    audio: Arc<AudioPlayback>,
    app: Option<AppHandle>,
    is_speaking: Arc<AtomicBool>,
    last_valid_session: Arc<AtomicU64>,
    active_speech_session: Arc<AtomicU64>,
) -> Result<()> {
    let sentences = split_into_sentences(clean_text);
    let total = sentences.len();

    // Channel to pass synthesized WAV paths to the playback thread
    let (tx, rx) = std::sync::mpsc::channel::<(std::path::PathBuf, bool)>(); // (path, is_last)

    // Spawn playback thread to run in parallel with synthesis
    let audio_clone = audio.clone();
    let app_clone = app.clone();
    let is_speaking_clone = is_speaking.clone();
    let last_valid_session_clone = last_valid_session.clone();
    let active_speech_session_clone = active_speech_session.clone();

    let playback_handle = std::thread::spawn(move || {
        while let Ok((temp_wav, is_last)) = rx.recv() {
            if session_id < last_valid_session_clone.load(Ordering::SeqCst) {
                let _ = std::fs::remove_file(temp_wav);
                break;
            }

            handle_generated_wav(
                session_id,
                &temp_wav,
                audio_clone.clone(),
                app_clone.clone(),
                is_speaking_clone.clone(),
                last_valid_session_clone.clone(),
                active_speech_session_clone.clone(),
                is_last,
            );
        }
    });

    // Run synthesis loop
    for (i, sentence) in sentences.iter().enumerate() {
        if session_id < last_valid_session.load(Ordering::SeqCst) {
            break;
        }

        // Create a temporary file path for flawless WAV generation
        let temp_dir = std::env::temp_dir();
        let uniq_id = crate::NEXT_SEQUENCE_ID.fetch_add(1, Ordering::SeqCst);
        let temp_wav = temp_dir.join(format!("piper_temp_{}_{}.wav", session_id, uniq_id));

        let mut command = std::process::Command::new(&exe_path);
        command
            .current_dir(&base_dir)
            .args([
                "--model",
                model_path.to_str().unwrap_or_default(),
                "--length_scale",
                &length_scale.to_string(),
                "--output_file",
                temp_wav.to_str().unwrap_or("-"),
            ])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());

        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x08000000); // CREATE_NO_WINDOW
        }

        let mut child = command
            .spawn()
            .with_context(|| format!("Failed to spawn Piper at {:?}", exe_path))?;

        if let Some(stderr) = child.stderr.take() {
            thread::spawn(move || {
                let reader = BufReader::new(stderr);
                for line in reader.lines().map_while(|line| line.ok()) {
                    eprintln!("[PIPER_STDERR] {}", line);
                }
            });
        }

        {
            let mut stdin = child.stdin.take().context("Failed to open Piper stdin")?;

            // DEBUG: Write the exact text to a file so we can see what Piper receives
            let _ = std::fs::write(
                base_dir.join("debug_text.txt"),
                format!("Length Scale: {}\nText:\n{}", length_scale, sentence),
            );

            writeln!(stdin, "{}", sentence).context("Failed to write Piper input")?;
        }

        // Wait for Piper to finish writing the WAV file
        let _ = child.wait();

        if session_id < last_valid_session.load(Ordering::SeqCst) {
            let _ = std::fs::remove_file(&temp_wav);
            break;
        }

        let is_last = i + 1 == total;
        if tx.send((temp_wav, is_last)).is_err() {
            break; // Playback channel closed/cancelled
        }
    }

    // Close the synthesis channel and wait for the playback thread to drain and finish
    drop(tx);
    let _ = playback_handle.join();

    Ok(())
}

fn resample_samples(samples: &[f32], source_rate: u32, target_rate: u32) -> Result<Vec<f32>> {
    if samples.is_empty() || source_rate == target_rate {
        return Ok(samples.to_vec());
    }

    let chunk_size = 1024usize;
    let params = SincInterpolationParameters {
        sinc_len: 256,
        f_cutoff: 0.95,
        interpolation: SincInterpolationType::Cubic,
        oversampling_factor: 160,
        window: WindowFunction::BlackmanHarris2,
    };
    let ratio = target_rate as f64 / source_rate as f64;
    let mut resampler = SincFixedIn::<f32>::new(ratio, 4.0, params, chunk_size, 1)
        .context("Failed to create Piper resampler")?;

    let mut output = Vec::new();
    let mut offset = 0usize;

    while offset < samples.len() {
        let end = (offset + chunk_size).min(samples.len());
        let mut chunk = samples[offset..end].to_vec();
        if chunk.len() < chunk_size {
            chunk.resize(chunk_size, 0.0);
        }

        let resampled = resampler
            .process(&[chunk], None)
            .context("Piper resampling failed")?;
        output.extend_from_slice(&resampled[0]);
        offset = end;
    }

    Ok(output)
}

fn split_into_sentences(text: &str) -> Vec<String> {
    let mut sentences = Vec::new();
    let mut current = String::new();
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;

    while i < chars.len() {
        let ch = chars[i];
        current.push(ch);

        let is_punctuation = ch == '.' || ch == '!' || ch == '?';
        let is_boundary = if is_punctuation {
            // Check if followed by whitespace or end of string
            if i + 1 >= chars.len() {
                true
            } else {
                chars[i + 1].is_whitespace()
            }
        } else {
            ch == '\n'
        };

        if is_boundary {
            let trimmed = current.trim().to_string();
            if !trimmed.is_empty() {
                sentences.push(trimmed);
            }
            current.clear();
        }
        i += 1;
    }

    let trimmed = current.trim().to_string();
    if !trimmed.is_empty() {
        sentences.push(trimmed);
    }

    if sentences.is_empty() && !text.trim().is_empty() {
        sentences.push(text.trim().to_string());
    }

    sentences
}
