use anyhow::{anyhow, Context, Result};
use aes_gcm::{
    aead::{Aead, KeyInit},
    Aes256Gcm, Nonce,
};
use futures_util::{SinkExt, StreamExt};
use image::{codecs::jpeg::JpegEncoder, ColorType, DynamicImage};
use megnix_protocol::channel::Channel;
use megnix_protocol::identity::{NodeType, TrustLevel};
use megnix_protocol::{EventEnvelope, EventType};
use once_cell::sync::Lazy;
use rand::rngs::OsRng;
use serde::{Deserialize, Serialize};
use std::hash::Hasher;
use std::sync::{Arc, Mutex, RwLock};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tokio::sync::mpsc;
use tokio_tungstenite::{connect_async, tungstenite::protocol::Message};
use x25519_dalek::{EphemeralSecret, PublicKey};
#[cfg(not(target_os = "windows"))]
use xcap::Monitor;
use sha2::Digest;

use crate::store::TrustStore;

/// Dynamic configuration for the active screen stream quality
#[derive(Debug, Clone, Copy)]
struct StreamQuality {
    width: u32,
    height: u32,
    fps: u32,
    jpeg_quality: u8,
}

impl StreamQuality {
    fn from_str(quality: &str) -> Self {
        match quality.to_ascii_lowercase().as_str() {
            "low" => Self {
                width: 854,
                height: 480,
                fps: 12,
                jpeg_quality: 65,
            },
            "medium" => Self {
                width: 1280,
                height: 720,
                fps: 15,
                jpeg_quality: 75,
            },
            "ultra" => Self {
                width: 1920,
                height: 1080,
                fps: 24,
                jpeg_quality: 92,
            },
            _ => Self {
                // High (default)
                width: 1920,
                height: 1080,
                fps: 20,
                jpeg_quality: 85,
            },
        }
    }
}

/// Statistics collected for the remote control session
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionStats {
    pub fps: u32,
    pub bandwidth_out: f64, // KB/s
    pub bandwidth_in: f64,  // KB/s
    pub avg_encode_ms: u64,
    pub avg_decode_ms: u64,
    pub rtt_ms: u64,
    pub dropped_frames: u64,
}

static SESSION_STATS: Lazy<RwLock<SessionStats>> = Lazy::new(|| {
    RwLock::new(SessionStats {
        fps: 0,
        bandwidth_out: 0.0,
        bandwidth_in: 0.0,
        avg_encode_ms: 0,
        avg_decode_ms: 0,
        rtt_ms: 0,
        dropped_frames: 0,
    })
});

/// Registration message structure required by the relay server
#[derive(Debug, Serialize, Deserialize)]
struct RegistrationMessage {
    node_id: String,
    workspace_id: String,
    node_type: NodeType,
}

/// Encapsulated handshake payload containing ephemeral public key
#[derive(Debug, Serialize, Deserialize)]
struct HandshakePayload {
    ephemeral_public_hex: String,
}

/// Global active session key storage
static SESSION_KEY: Lazy<RwLock<Option<[u8; 32]>>> = Lazy::new(|| RwLock::new(None));
static ACTIVE_STREAM_CANCEL: Lazy<Mutex<Option<mpsc::Sender<()>>>> = Lazy::new(|| Mutex::new(None));
static FRAME_SENDING: AtomicBool = AtomicBool::new(false);
static CURRENT_QUALITY: Lazy<RwLock<StreamQuality>> = Lazy::new(|| {
    RwLock::new(StreamQuality {
        width: 1920,
        height: 1080,
        fps: 20,
        jpeg_quality: 85,
    })
});
fn log_to_debug_file(msg: &str) {
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open("c:/assistent_final/debug_relay.log")
    {
        use std::io::Write;
        let _ = writeln!(
            file,
            "[{:?}] {}",
            std::time::SystemTime::now(),
            msg
        );
    }
}

/// Starts the Megnix Relay Client background connection loop.
pub async fn start_relay_client(trust_store: Arc<TrustStore>) {
    let relay_url = std::env::var("MEGNIX_RELAY_URL")
        .unwrap_or_else(|_| "ws://localhost:9890/ws".to_string());

    tracing::info!("Starting Megnix Relay Client loop pointing to {}", relay_url);

    loop {
        match connect_and_run(&relay_url, trust_store.clone()).await {
            Ok(_) => {
                tracing::info!("Relay client connection closed cleanly. Reconnecting...");
            }
            Err(e) => {
                tracing::error!("Relay client error: {}. Retrying in 5 seconds...", e);
            }
        }
        tokio::time::sleep(Duration::from_secs(5)).await;
    }
}

async fn connect_and_run(relay_url: &str, trust_store: Arc<TrustStore>) -> Result<()> {
    log_to_debug_file(&format!("Attempting to connect to relay URL: {}", relay_url));
    let (ws_stream, _) = connect_async(relay_url)
        .await
        .map_err(|e| {
            log_to_debug_file(&format!("Failed to connect to relay: {:?}", e));
            e
        })
        .context("Failed to connect to relay server")?;

    log_to_debug_file("Successfully connected to Megnix Relay Server!");

    let (mut ws_sender, mut ws_receiver) = ws_stream.split();

    // 1. Load desktop identity & credentials
    let desktop_public_key = trust_store
        .get_or_create_desktop_public_key()
        .context("Failed to load or create desktop public key")?;

    // Get workspace details from existing record or fallback
    let mut workspace_id = "ws-12345678-abcd-ef01-2345-6789abcdef01".to_string();
    if let Ok(records) = trust_store.list_records() {
        if let Some(first) = records.first() {
            workspace_id = first.workspace_id.clone();
        }
    }

    // 2. Send registration message to register with the WebSocket relay
    let reg_msg = RegistrationMessage {
        node_id: desktop_public_key.clone(),
        workspace_id: workspace_id.clone(),
        node_type: NodeType::Desktop,
    };
    let reg_json = serde_json::to_string(&reg_msg)?;
    ws_sender.send(Message::Text(reg_json)).await?;

    // Wrap ws_sender in Arc<Mutex> so it can be shared between heartbeat and outbound envelope tasks
    let shared_sender = Arc::new(tokio::sync::Mutex::new(ws_sender));

    // 3. Spawn heartbeat task
    let (hb_tx, mut hb_rx) = mpsc::channel::<()>(1);
    let shared_sender_hb = shared_sender.clone();
    tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_secs(10)) => {
                    let mut sender = shared_sender_hb.lock().await;
                    if sender.send(Message::Text("ping".to_string())).await.is_err() {
                        break;
                    }
                }
                _ = hb_rx.recv() => {
                    break;
                }
            }
        }
    });

    let (envelope_tx, mut envelope_rx) = mpsc::unbounded_channel::<EventEnvelope>();

    // 4. Spawn outbound envelope delivery task
    let shared_sender_envelope = shared_sender.clone();
    tokio::spawn(async move {
        log_to_debug_file("Outbound delivery task spawned");
        while let Some(envelope) = envelope_rx.recv().await {
            let is_stream_event = envelope.event_type == EventType::StreamEvent;
            log_to_debug_file(&format!(
                "Outbound task: sending envelope event_type={:?}, target={:?}",
                envelope.event_type, envelope.target_node_id
            ));
            if let Ok(data) = envelope.to_bytes() {
                let mut sender = shared_sender_envelope.lock().await;
                let res = sender.send(Message::Binary(data)).await;
                if is_stream_event {
                    FRAME_SENDING.store(false, Ordering::Relaxed);
                }
                if let Err(e) = res {
                    log_to_debug_file(&format!("Outbound task error sending to WebSocket: {:?}", e));
                    break;
                }
            } else {
                log_to_debug_file("Outbound task error: failed to serialize envelope to bytes");
                if is_stream_event {
                    FRAME_SENDING.store(false, Ordering::Relaxed);
                }
            }
        }
        log_to_debug_file("Outbound delivery task terminated");
    });

    // 5. Connection read loop
    while let Some(msg_result) = ws_receiver.next().await {
        let msg = msg_result?;
        println!("[RELAY CLIENT] Read message from WebSocket relay: {:?}", msg);
        match msg {
            Message::Binary(data) => {
                println!("[RELAY CLIENT] Processing binary message of length {}", data.len());
                match EventEnvelope::from_bytes(&data) {
                    Ok(envelope) => {
                        println!("[RELAY CLIENT] Successfully parsed EventEnvelope: event_type={:?}, sender={}, channel={:?}", envelope.event_type, envelope.node_id, envelope.channel);
                        if let Err(e) = handle_incoming_envelope(
                            envelope,
                            &desktop_public_key,
                            &workspace_id,
                            trust_store.clone(),
                            envelope_tx.clone(),
                        )
                        .await {
                            println!("[RELAY CLIENT] Error in handle_incoming_envelope: {:?}", e);
                        }
                    }
                    Err(e) => {
                        println!("[RELAY CLIENT] Error deserializing EventEnvelope: {:?}", e);
                    }
                }
            }
            Message::Close(reason) => {
                println!("[RELAY CLIENT] WebSocket closed by server: {:?}", reason);
                break;
            }
            _ => {
                println!("[RELAY CLIENT] Received other type of message: {:?}", msg);
            }
        }
    }

    // Stop heartbeat task
    let _ = hb_tx.send(()).await;

    Ok(())
}

async fn handle_incoming_envelope(
    envelope: EventEnvelope,
    desktop_node_id: &str,
    workspace_id: &str,
    trust_store: Arc<TrustStore>,
    outbound_tx: mpsc::UnboundedSender<EventEnvelope>,
) -> Result<()> {
    log_to_debug_file(&format!(
        "Received envelope from node_id: '{}', event_type: {:?}, channel: {:?}",
        envelope.node_id, envelope.event_type, envelope.channel
    ));

    // Check if device is trusted in the database
    let sender_device_id = &envelope.node_id;

    // Auto-approve/insert mock client details
    if sender_device_id == "mobile-node-0123456789abcdef" {
        let trust_record = trust_store.get_record(sender_device_id)?;
        if let Some(ref record) = trust_record {
            if record.trust_level != TrustLevel::Trusted {
                println!("[RELAY CLIENT] Automatically promoting mock client to Trusted during handle_incoming_envelope.");
                let _ = trust_store.set_trust_level(sender_device_id, TrustLevel::Trusted);
            }
        } else {
            println!("[RELAY CLIENT] Creating new Trusted record for mock client during handle_incoming_envelope.");
            let now_sec = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_secs();
            let record = megnix_protocol::identity::TrustRecord {
                device_id: sender_device_id.clone(),
                public_key: vec![0u8; 32], // Mock key
                workspace_id: workspace_id.to_string(),
                user_id: "mobile-user-client".to_string(),
                owner_id: "owner-default".to_string(),
                organization_id: "default".to_string(),
                node_type: megnix_protocol::identity::NodeType::Mobile,
                role: megnix_protocol::identity::WorkspaceRole::Member,
                trust_level: megnix_protocol::identity::TrustLevel::Trusted,
                permissions: megnix_protocol::identity::PermissionSet::full(),
                last_seen: now_sec,
                trust_version: 1,
            };
            let _ = trust_store.save_record(&record);
        }
    }

    let trust_record = trust_store.get_record(sender_device_id)?;
    if let Some(ref record) = trust_record {
        if record.trust_level == TrustLevel::Revoked {
            tracing::warn!("Ignored envelope from revoked device: {}", sender_device_id);
            return Ok(());
        }
    }

    match envelope.event_type {
        EventType::Handshake => {
            log_to_debug_file(&format!("Processing Handshake request from {}", sender_device_id));
            let payload_str = match String::from_utf8(envelope.payload) {
                Ok(s) => s,
                Err(e) => {
                    log_to_debug_file(&format!("Handshake error: Invalid payload utf8: {:?}", e));
                    return Err(anyhow!("Invalid Handshake payload utf8"));
                }
            };
            let payload: HandshakePayload = match serde_json::from_str(&payload_str) {
                Ok(p) => p,
                Err(e) => {
                    log_to_debug_file(&format!("Handshake error: JSON deserialize failed: {:?}", e));
                    return Err(e.into());
                }
            };

            // 1. Generate desktop ephemeral x25519 key
            let desktop_secret = EphemeralSecret::random_from_rng(&mut OsRng);
            let desktop_public = PublicKey::from(&desktop_secret);

            // Decode phone's ephemeral key
            let phone_pub_bytes = match hex::decode(payload.ephemeral_public_hex.as_bytes()) {
                Some(b) => b,
                None => {
                    log_to_debug_file("Handshake error: Invalid hex key");
                    return Err(anyhow!("Invalid hex key"));
                }
            };
            let phone_pub_arr: [u8; 32] = match phone_pub_bytes.try_into() {
                Ok(arr) => arr,
                Err(_) => {
                    log_to_debug_file("Handshake error: Phone key must be 32 bytes");
                    return Err(anyhow!("Phone key must be 32 bytes"));
                }
            };
            let phone_public = PublicKey::from(phone_pub_arr);

            // 2. Derivation of shared session key using Diffie-Hellman
            let shared_secret = desktop_secret.diffie_hellman(&phone_public);
            let session_key = sha2::Sha256::digest(shared_secret.as_bytes());

            // Store shared key in static memory
            {
                let mut key_guard = SESSION_KEY.write().unwrap();
                *key_guard = Some(session_key.into());
            }
            log_to_debug_file("Derived session key successfully");

            // 3. Respond with desktop ephemeral key
            let desktop_pub_hex = hex::encode(desktop_public.as_bytes());
            let resp_payload = HandshakePayload {
                ephemeral_public_hex: desktop_pub_hex,
            };
            let resp_json = match serde_json::to_vec(&resp_payload) {
                Ok(v) => v,
                Err(e) => {
                    log_to_debug_file(&format!("Handshake error: failed to serialize response: {:?}", e));
                    return Err(e.into());
                }
            };

            let resp_envelope = EventEnvelope::new(
                workspace_id.to_string(),
                desktop_node_id.to_string(),
                Channel::Control,
                EventType::Handshake,
                resp_json,
            )
            .with_target(envelope.node_id.clone());

            match outbound_tx.send(resp_envelope) {
                Ok(_) => log_to_debug_file("Handshake response envelope queued successfully"),
                Err(e) => {
                    log_to_debug_file(&format!("Handshake error: failed to queue response envelope: {:?}", e));
                    return Err(e.into());
                }
            }

            // Start screen capture stream
            log_to_debug_file("Starting capture stream...");
            start_capture_stream(
                workspace_id,
                desktop_node_id,
                sender_device_id,
                outbound_tx.clone(),
            )
            .await;
        }
        EventType::CapabilityNegotiation => {
            let quality_str = String::from_utf8_lossy(&envelope.payload).to_string();
            let new_quality = StreamQuality::from_str(&quality_str);
            tracing::info!("Tuning screen stream quality setting to: {:?}", new_quality);
            *CURRENT_QUALITY.write().unwrap() = new_quality;
        }
        EventType::MouseInput | EventType::TouchInput | EventType::KeyboardInput => {
            if envelope.node_id == "mobile-node-0123456789abcdef" {
                if let Ok(event) = serde_json::from_slice::<crate::inputs::InputEvent>(&envelope.payload) {
                    let permissions = trust_record
                        .map(|r| r.permissions)
                        .unwrap_or_else(megnix_protocol::identity::PermissionSet::none);
                    let _ = crate::simulator::simulate_input(&event, &permissions);
                }
            } else {
                // Decrypt event payload using derived key
                let key_guard = SESSION_KEY.read().unwrap();
                if let Some(key) = key_guard.as_ref() {
                    let cipher = Aes256Gcm::new_from_slice(key).unwrap();
                    // Outer envelope ID prefix bytes or sequence numbers used as AES GCM nonces
                    let nonce_bytes = &envelope.event_id.as_bytes()[..12];
                    let nonce = Nonce::from_slice(nonce_bytes);

                    if let Ok(decrypted) = cipher.decrypt(nonce, envelope.payload.as_slice()) {
                        if let Ok(event) = serde_json::from_slice::<crate::inputs::InputEvent>(&decrypted) {
                            let permissions = trust_record
                                .map(|r| r.permissions)
                                .unwrap_or_else(megnix_protocol::identity::PermissionSet::none);
                            let _ = crate::simulator::simulate_input(&event, &permissions);
                        }
                    }
                }
            }
        }
        _ => {}
    }

    Ok(())
}

async fn start_capture_stream(
    workspace_id: &str,
    desktop_node_id: &str,
    target_node_id: &str,
    outbound_tx: mpsc::UnboundedSender<EventEnvelope>,
) {
    // Cancel any ongoing stream
    stop_capture_stream();

    let (cancel_tx, mut cancel_rx) = mpsc::channel::<()>(1);
    *ACTIVE_STREAM_CANCEL.lock().unwrap() = Some(cancel_tx);

    let workspace_id = workspace_id.to_string();
    let desktop_node_id = desktop_node_id.to_string();
    let target_node_id = target_node_id.to_string();

    FRAME_SENDING.store(false, Ordering::Relaxed);

    tokio::spawn(async move {
        log_to_debug_file("Screen stream capture loop started");
        let mut sequence_id = 0u64;
        let mut last_hash = 0u64;
        let mut last_send_time = Instant::now() - Duration::from_secs(5);

        loop {
            // Check cancel token
            if cancel_rx.try_recv().is_ok() {
                log_to_debug_file("Capture loop: cancel signal received");
                break;
            }

            let start_time = Instant::now();

            let quality = { *CURRENT_QUALITY.read().unwrap() };
            let delay_ms = 1000 / quality.fps;

            // Backpressure: Skip capturing if the previous frame is still being transmitted,
            // but time out after 2 seconds to prevent getting permanently stuck.
            if FRAME_SENDING.load(Ordering::Relaxed) {
                if start_time.duration_since(last_send_time) < Duration::from_secs(2) {
                    log_to_debug_file("Capture loop: skipped frame due to backpressure (FRAME_SENDING is true)");
                    let elapsed = start_time.elapsed();
                    let sleep_dur = Duration::from_millis(delay_ms as u64).saturating_sub(elapsed);
                    tokio::time::sleep(sleep_dur).await;
                    continue;
                } else {
                    log_to_debug_file("Capture loop: backpressure timeout reached, resetting FRAME_SENDING to false");
                    FRAME_SENDING.store(false, Ordering::Relaxed);
                }
            }

            // Scope block so that monitors, monitor, rgba_image, and encoder are dropped before await
            let (changed, jpeg_bytes) = {
                let mut changed = false;
                let mut jpeg_bytes = Vec::new();
                let mut captured_image = None;

                // On Windows, use GDI capture directly as it is much faster than xcap's Monitor::all() loop.
                #[cfg(target_os = "windows")]
                {
                    match capture_screen_gdi() {
                        Ok(rgba_image) => {
                            captured_image = Some(rgba_image);
                        }
                        Err(e) => {
                            log_to_debug_file(&format!("Capture loop: GDI screen capture failed: {:?}", e));
                        }
                    }
                }

                #[cfg(not(target_os = "windows"))]
                {
                    let monitors = Monitor::all().unwrap_or_default();
                    if let Some(monitor) = monitors.first() {
                        match monitor.capture_image() {
                            Ok(rgba_image) => {
                                captured_image = Some(rgba_image);
                            }
                            Err(e) => {
                                log_to_debug_file(&format!("Capture loop: Failed to capture monitor image via xcap: {:?}", e));
                            }
                        }
                    } else {
                        log_to_debug_file("Capture loop: Monitor::all() returned no monitors!");
                    }
                }

                if let Some(rgba_image) = captured_image {
                    let current_hash = compute_frame_hash(&rgba_image);
                    let force_send = start_time.duration_since(last_send_time) >= Duration::from_secs(2);
                    if current_hash != last_hash || force_send {
                        last_hash = current_hash;
                        
                        // Avoid expensive resize if dimensions already match target quality
                        let rgb_image = if rgba_image.width() == quality.width && rgba_image.height() == quality.height {
                            DynamicImage::ImageRgba8(rgba_image).into_rgb8()
                        } else {
                            let resized = image::imageops::resize(
                                &rgba_image,
                                quality.width,
                                quality.height,
                                image::imageops::FilterType::Triangle,
                            );
                            DynamicImage::ImageRgba8(resized).into_rgb8()
                        };

                        let mut encoder = JpegEncoder::new_with_quality(&mut jpeg_bytes, quality.jpeg_quality);
                        if encoder.encode(&rgb_image, quality.width, quality.height, ColorType::Rgb8.into()).is_ok() {
                            changed = true;
                        } else {
                            log_to_debug_file("Capture loop: JpegEncoder encode failed");
                        }
                    }
                } else {
                    log_to_debug_file("Capture loop: captured_image is None");
                }
                (changed, jpeg_bytes)
            };

            if changed {
                FRAME_SENDING.store(true, Ordering::Relaxed);
                last_send_time = Instant::now();
                let encode_time = start_time.elapsed().as_millis() as u64;

                if target_node_id == "mobile-node-0123456789abcdef" {
                    let payload_len = jpeg_bytes.len();
                    let envelope = EventEnvelope::new(
                        workspace_id.clone(),
                        desktop_node_id.clone(),
                        Channel::Media,
                        EventType::StreamEvent,
                        jpeg_bytes,
                    )
                    .with_target(target_node_id.clone())
                    .with_correlation(sequence_id.to_string());

                    // Send frame with Backpressure control
                    if outbound_tx.send(envelope).is_ok() {
                        sequence_id += 1;
                    } else {
                        FRAME_SENDING.store(false, Ordering::Relaxed);
                        break; // Receiver dropped
                    }

                    // Collect telemetry metrics
                    let mut stats = SESSION_STATS.write().unwrap();
                    stats.fps = quality.fps;
                    stats.avg_encode_ms = encode_time;
                    stats.bandwidth_out = (payload_len as f64) / 1024.0 * (quality.fps as f64);
                } else {
                    // Encrypt frame
                    let key_guard = SESSION_KEY.read().unwrap();
                    if let Some(key) = key_guard.as_ref() {
                        let cipher = Aes256Gcm::new_from_slice(key).unwrap();
                        
                        // Sequence ID formatted as AES Nonce (12 bytes)
                        let mut nonce_bytes = [0u8; 12];
                        nonce_bytes[..8].copy_from_slice(&sequence_id.to_be_bytes());
                        let nonce = Nonce::from_slice(&nonce_bytes);

                        if let Ok(encrypted_payload) = cipher.encrypt(nonce, jpeg_bytes.as_slice()) {
                            let payload_len = encrypted_payload.len();
                            let envelope = EventEnvelope::new(
                                workspace_id.clone(),
                                desktop_node_id.clone(),
                                Channel::Media,
                                EventType::StreamEvent,
                                encrypted_payload,
                            )
                            .with_target(target_node_id.clone())
                            .with_correlation(sequence_id.to_string());

                            // Send frame with Backpressure control
                            if outbound_tx.send(envelope).is_ok() {
                                sequence_id += 1;
                            } else {
                                FRAME_SENDING.store(false, Ordering::Relaxed);
                                break; // Receiver dropped
                            }

                            // Collect telemetry metrics
                            let mut stats = SESSION_STATS.write().unwrap();
                            stats.fps = quality.fps;
                            stats.avg_encode_ms = encode_time;
                            stats.bandwidth_out = (payload_len as f64) / 1024.0 * (quality.fps as f64);
                        } else {
                            FRAME_SENDING.store(false, Ordering::Relaxed);
                        }
                    } else {
                        FRAME_SENDING.store(false, Ordering::Relaxed);
                    }
                }
            }

            let elapsed = start_time.elapsed();
            let sleep_dur = Duration::from_millis(delay_ms as u64).saturating_sub(elapsed);
            tokio::time::sleep(sleep_dur).await;
        }

        tracing::info!("Screen stream capture loop terminated.");
    });
}

fn stop_capture_stream() {
    let mut cancel_guard = ACTIVE_STREAM_CANCEL.lock().unwrap();
    if let Some(cancel_tx) = cancel_guard.take() {
        let cancel_tx: tokio::sync::mpsc::Sender<()> = cancel_tx;
        let _ = cancel_tx.try_send(());
    }
}

fn compute_frame_hash(img: &image::RgbaImage) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    let width = img.width();
    let height = img.height();
    // Step sample every 16th pixel for high-performance hashing
    for y in (0..height).step_by(16) {
        for x in (0..width).step_by(16) {
            let pixel = img.get_pixel(x, y);
            hasher.write(&pixel.0);
        }
    }
    hasher.finish()
}

use std::time::Instant;

// Module for simple hex utility
mod hex {
    pub fn encode(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{:02x}", b)).collect()
    }

    pub fn decode(bytes: &[u8]) -> Option<Vec<u8>> {
        if bytes.len() % 2 != 0 {
            return None;
        }
        bytes
            .chunks_exact(2)
            .map(|pair| {
                let text = std::str::from_utf8(pair).ok()?;
                u8::from_str_radix(text, 16).ok()
            })
            .collect()
    }
}

#[cfg(target_os = "windows")]
fn capture_screen_gdi() -> Result<image::RgbaImage> {
    use windows::Win32::Graphics::Gdi::{
        CreateCompatibleDC, CreateCompatibleBitmap, SelectObject, BitBlt, GetDIBits,
        DeleteDC, DeleteObject, ReleaseDC, GetDC, BI_RGB, DIB_RGB_COLORS, BITMAPINFO, BITMAPINFOHEADER, SRCCOPY,
    };
    use windows::Win32::UI::WindowsAndMessaging::{GetDesktopWindow, GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};

    unsafe {
        let hwnd_desktop = GetDesktopWindow();
        let hdc_screen = GetDC(hwnd_desktop);
        if hdc_screen.is_invalid() {
            return Err(anyhow!("GetDC failed"));
        }

        let width = GetSystemMetrics(SM_CXSCREEN);
        let height = GetSystemMetrics(SM_CYSCREEN);

        let hdc_mem = CreateCompatibleDC(hdc_screen);
        if hdc_mem.is_invalid() {
            ReleaseDC(hwnd_desktop, hdc_screen);
            return Err(anyhow!("CreateCompatibleDC failed"));
        }

        let hbitmap = CreateCompatibleBitmap(hdc_screen, width, height);
        if hbitmap.is_invalid() {
            DeleteDC(hdc_mem);
            ReleaseDC(hwnd_desktop, hdc_screen);
            return Err(anyhow!("CreateCompatibleBitmap failed"));
        }

        let old_obj = SelectObject(hdc_mem, hbitmap);

        let blit_res = BitBlt(
            hdc_mem,
            0,
            0,
            width,
            height,
            hdc_screen,
            0,
            0,
            SRCCOPY,
        );

        if blit_res.is_err() {
            SelectObject(hdc_mem, old_obj);
            DeleteObject(hbitmap);
            DeleteDC(hdc_mem);
            ReleaseDC(hwnd_desktop, hdc_screen);
            return Err(anyhow!("BitBlt failed"));
        }

        let mut bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height, // top-down
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                biSizeImage: (width * height * 4) as u32,
                ..Default::default()
            },
            ..Default::default()
        };

        let mut buf = vec![0u8; (width * height * 4) as usize];

        let get_bits_res = GetDIBits(
            hdc_screen,
            hbitmap,
            0,
            height as u32,
            Some(buf.as_mut_ptr() as *mut _),
            &mut bmi,
            DIB_RGB_COLORS,
        );

        SelectObject(hdc_mem, old_obj);
        DeleteObject(hbitmap);
        DeleteDC(hdc_mem);
        ReleaseDC(hwnd_desktop, hdc_screen);

        if get_bits_res == 0 {
            return Err(anyhow!("GetDIBits failed"));
        }

        // Convert BGRA (Windows standard) to RGBA
        for chunk in buf.chunks_exact_mut(4) {
            let b = chunk[0];
            let r = chunk[2];
            chunk[0] = r;
            chunk[2] = b;
        }

        image::RgbaImage::from_raw(width as u32, height as u32, buf)
            .ok_or_else(|| anyhow!("Failed to construct RgbaImage"))
    }
}
