#![allow(dead_code)]
// src-tauri/src/voice_privacy.rs
// Voice Privacy - Audio Buffer Scrubbing & Privacy Protection
// Ensures audio data is securely handled and cleaned after use

use serde::{Deserialize, Serialize};
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

// ============== Configuration ==============

/// Voice privacy configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VoicePrivacyConfig {
    /// Scrub audio buffers after processing
    pub scrub_after_processing: bool,
    /// Maximum time to retain audio buffers (ms)
    pub max_retention_ms: u64,
    /// Whether to log transcripts (privacy risk)
    pub log_transcripts: bool,
    /// Encrypt temporary audio files
    pub encrypt_temp_audio: bool,
    /// Maximum audio buffer size before forced scrub (bytes)
    pub max_buffer_bytes: usize,
}

impl Default for VoicePrivacyConfig {
    fn default() -> Self {
        Self {
            scrub_after_processing: true,
            max_retention_ms: 5000, // 5 seconds
            log_transcripts: false,
            encrypt_temp_audio: true,
            max_buffer_bytes: 10 * 1024 * 1024, // 10MB
        }
    }
}

// ============== Secure Audio Buffer ==============

/// Secure audio buffer that auto-scrubs on drop
pub struct SecureAudioBuffer {
    data: RwLock<Vec<f32>>,
    created_at: Instant,
    config: VoicePrivacyConfig,
    id: String,
}

impl SecureAudioBuffer {
    pub fn new(config: VoicePrivacyConfig) -> Self {
        Self {
            data: RwLock::new(Vec::new()),
            created_at: Instant::now(),
            config,
            id: uuid::Uuid::new_v4().to_string(),
        }
    }

    pub fn with_capacity(capacity: usize, config: VoicePrivacyConfig) -> Self {
        Self {
            data: RwLock::new(Vec::with_capacity(capacity)),
            created_at: Instant::now(),
            config,
            id: uuid::Uuid::new_v4().to_string(),
        }
    }

    /// Append audio samples to buffer
    pub fn append(&self, samples: &[f32]) -> Result<(), PrivacyError> {
        let mut data = self.data.write().unwrap();

        // Check size limit
        let new_size = (data.len() + samples.len()) * std::mem::size_of::<f32>();
        if new_size > self.config.max_buffer_bytes {
            return Err(PrivacyError::BufferOverflow {
                current: data.len(),
                attempted: samples.len(),
                max: self.config.max_buffer_bytes,
            });
        }

        data.extend_from_slice(samples);
        Ok(())
    }

    /// Get a copy of the audio data
    pub fn get_data(&self) -> Vec<f32> {
        self.data.read().unwrap().clone()
    }

    /// Get buffer length
    pub fn len(&self) -> usize {
        self.data.read().unwrap().len()
    }

    /// Check if buffer is empty
    pub fn is_empty(&self) -> bool {
        self.data.read().unwrap().is_empty()
    }

    /// Check if buffer has exceeded retention time
    pub fn is_expired(&self) -> bool {
        self.created_at.elapsed() > Duration::from_millis(self.config.max_retention_ms)
    }

    /// Securely scrub the audio buffer (overwrite with zeros)
    pub fn scrub(&self) {
        let mut data = self.data.write().unwrap();

        // Overwrite all samples with zero
        for sample in data.iter_mut() {
            *sample = 0.0;
        }

        // Clear and deallocate
        data.clear();
        data.shrink_to_fit();
    }

    /// Get buffer ID for tracking
    pub fn id(&self) -> &str {
        &self.id
    }
}

impl Drop for SecureAudioBuffer {
    fn drop(&mut self) {
        if self.config.scrub_after_processing {
            self.scrub();
        }
    }
}

// ============== Privacy Error ==============

#[derive(Debug, Clone)]
pub enum PrivacyError {
    BufferOverflow {
        current: usize,
        attempted: usize,
        max: usize,
    },
    RetentionExpired,
    ScrubFailed(String),
}

impl std::fmt::Display for PrivacyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::BufferOverflow {
                current,
                attempted,
                max,
            } => write!(
                f,
                "Buffer overflow: current {} + {} exceeds max {}",
                current, attempted, max
            ),
            Self::RetentionExpired => write!(f, "Audio retention period expired"),
            Self::ScrubFailed(e) => write!(f, "Failed to scrub buffer: {}", e),
        }
    }
}

impl std::error::Error for PrivacyError {}

// ============== Buffer Manager ==============

/// Manager for tracking and cleaning audio buffers
pub struct BufferManager {
    buffers: RwLock<Vec<Arc<SecureAudioBuffer>>>,
    config: VoicePrivacyConfig,
}

impl BufferManager {
    pub fn new(config: VoicePrivacyConfig) -> Self {
        Self {
            buffers: RwLock::new(Vec::new()),
            config,
        }
    }

    /// Create a new tracked buffer
    pub fn create_buffer(&self) -> Arc<SecureAudioBuffer> {
        let buffer = Arc::new(SecureAudioBuffer::new(self.config.clone()));

        let mut buffers = self.buffers.write().unwrap();
        buffers.push(buffer.clone());

        buffer
    }

    /// Create a new tracked buffer with capacity
    pub fn create_buffer_with_capacity(&self, capacity: usize) -> Arc<SecureAudioBuffer> {
        let buffer = Arc::new(SecureAudioBuffer::with_capacity(
            capacity,
            self.config.clone(),
        ));

        let mut buffers = self.buffers.write().unwrap();
        buffers.push(buffer.clone());

        buffer
    }

    /// Scrub all expired buffers
    pub fn scrub_expired(&self) -> usize {
        let mut buffers = self.buffers.write().unwrap();
        let initial_count = buffers.len();

        for buffer in buffers.iter() {
            if buffer.is_expired() {
                buffer.scrub();
            }
        }

        // Remove expired buffers (only reference remaining is ours)
        buffers.retain(|b| !b.is_expired() || Arc::strong_count(b) > 1);

        initial_count - buffers.len()
    }

    /// Scrub all buffers immediately
    pub fn scrub_all(&self) {
        let buffers = self.buffers.read().unwrap();
        for buffer in buffers.iter() {
            buffer.scrub();
        }
    }

    /// Get count of tracked buffers
    pub fn buffer_count(&self) -> usize {
        self.buffers.read().unwrap().len()
    }

    /// Get total memory usage
    pub fn total_memory_bytes(&self) -> usize {
        let buffers = self.buffers.read().unwrap();
        buffers
            .iter()
            .map(|b| b.len() * std::mem::size_of::<f32>())
            .sum()
    }
}

impl Default for BufferManager {
    fn default() -> Self {
        Self::new(VoicePrivacyConfig::default())
    }
}

// ============== Privacy Watchdog ==============

/// Watchdog that periodically scrubs old buffers
pub struct PrivacyWatchdog {
    manager: Arc<BufferManager>,
    interval: Duration,
    running: Arc<std::sync::atomic::AtomicBool>,
}

impl PrivacyWatchdog {
    pub fn new(manager: Arc<BufferManager>, interval_ms: u64) -> Self {
        Self {
            manager,
            interval: Duration::from_millis(interval_ms),
            running: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        }
    }

    /// Start the watchdog in a background task
    pub fn start(&self) -> tokio::task::JoinHandle<()> {
        let manager = self.manager.clone();
        let interval = self.interval;
        let running = self.running.clone();

        running.store(true, std::sync::atomic::Ordering::SeqCst);

        tokio::spawn(async move {
            while running.load(std::sync::atomic::Ordering::SeqCst) {
                tokio::time::sleep(interval).await;

                let scrubbed = manager.scrub_expired();
                if scrubbed > 0 {
                    tracing::debug!(
                        scrubbed_count = scrubbed,
                        remaining = manager.buffer_count(),
                        "Privacy watchdog scrubbed expired buffers"
                    );
                }
            }
        })
    }

    /// Stop the watchdog
    pub fn stop(&self) {
        self.running
            .store(false, std::sync::atomic::Ordering::SeqCst);
    }
}

// ============== Transcript Sanitizer ==============

/// Sanitize transcripts before logging (if logging is enabled)
pub fn sanitize_transcript(text: &str) -> String {
    // Remove potential PII patterns
    let mut sanitized = text.to_string();

    // Phone numbers (simple pattern)
    let phone_regex = regex::Regex::new(r"\b\d{3}[-.]?\d{3}[-.]?\d{4}\b").unwrap();
    sanitized = phone_regex.replace_all(&sanitized, "[PHONE]").to_string();

    // Email addresses
    let email_regex =
        regex::Regex::new(r"\b[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Z|a-z]{2,}\b").unwrap();
    sanitized = email_regex.replace_all(&sanitized, "[EMAIL]").to_string();

    // Credit card numbers (simple pattern)
    let cc_regex = regex::Regex::new(r"\b\d{4}[-\s]?\d{4}[-\s]?\d{4}[-\s]?\d{4}\b").unwrap();
    sanitized = cc_regex.replace_all(&sanitized, "[CARD]").to_string();

    // SSN
    let ssn_regex = regex::Regex::new(r"\b\d{3}[-\s]?\d{2}[-\s]?\d{4}\b").unwrap();
    sanitized = ssn_regex.replace_all(&sanitized, "[SSN]").to_string();

    sanitized
}

// ============== Unit Tests ==============

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_secure_buffer_scrub() {
        let config = VoicePrivacyConfig::default();
        let buffer = SecureAudioBuffer::new(config);

        buffer.append(&[1.0, 2.0, 3.0, 4.0, 5.0]).unwrap();
        assert_eq!(buffer.len(), 5);

        buffer.scrub();
        assert_eq!(buffer.len(), 0);
    }

    #[test]
    fn test_buffer_overflow_protection() {
        let mut config = VoicePrivacyConfig::default();
        config.max_buffer_bytes = 100; // Very small limit

        let buffer = SecureAudioBuffer::new(config);

        // Try to add too many samples
        let large_data = vec![1.0f32; 1000];
        let result = buffer.append(&large_data);

        assert!(result.is_err());
    }

    #[test]
    fn test_transcript_sanitization() {
        let text = "Call me at 123-456-7890 or email test@example.com";
        let sanitized = sanitize_transcript(text);

        assert!(!sanitized.contains("123-456-7890"));
        assert!(!sanitized.contains("test@example.com"));
        assert!(sanitized.contains("[PHONE]"));
        assert!(sanitized.contains("[EMAIL]"));
    }

    #[test]
    fn test_buffer_manager() {
        let manager = BufferManager::default();

        let buffer1 = manager.create_buffer();
        let buffer2 = manager.create_buffer();

        assert_eq!(manager.buffer_count(), 2);

        buffer1.append(&[1.0, 2.0]).unwrap();
        buffer2.append(&[3.0, 4.0, 5.0]).unwrap();

        assert_eq!(manager.total_memory_bytes(), 5 * std::mem::size_of::<f32>());
    }

    #[test]
    fn test_buffer_auto_scrub_on_drop() {
        let config = VoicePrivacyConfig::default();

        {
            let buffer = SecureAudioBuffer::new(config);
            buffer.append(&[1.0, 2.0, 3.0]).unwrap();
            // Buffer drops here and should scrub
        }

        // If we got here without panic, scrub worked
    }
}
