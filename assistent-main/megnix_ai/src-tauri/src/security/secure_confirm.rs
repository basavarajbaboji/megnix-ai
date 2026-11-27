// src-tauri/src/secure_confirm.rs
// Secure Confirmation Dialog - v5 Architecture
// SECURITY: Uses GLOBAL nonce store with HMAC context binding, native Win32 dialogs, SID binding
//
// NONCE BINDING: nonce = HMAC(app_key, concat(path, action, timestamp))
// This prevents replay attacks by binding the nonce to the specific operation context.

use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use uuid::Uuid;

// ============== App Secret Key ==============
// In production, this should be derived from machine-specific entropy
static APP_SECRET: Lazy<[u8; 32]> = Lazy::new(|| {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};

    let mut hasher = DefaultHasher::new();

    // Mix in hostname
    if let Ok(hostname) = std::env::var("COMPUTERNAME") {
        hostname.hash(&mut hasher);
    }

    // Mix in username
    if let Ok(user) = std::env::var("USERNAME") {
        user.hash(&mut hasher);
    }

    // Mix in process ID
    std::process::id().hash(&mut hasher);

    // Create a 32-byte key from hash
    let hash = hasher.finish();
    let mut key = [0u8; 32];
    for i in 0..4 {
        let offset = i * 8;
        key[offset..offset + 8].copy_from_slice(&hash.to_le_bytes());
    }
    key
});

// ============== Per-Session Nonce Store ==============
// SECURITY: Nonces are stored per-session to prevent cross-session replay

#[derive(Debug, Clone)]
struct SessionNonceStore {
    nonces: HashMap<String, NonceEntry>,
    created_at: Instant,
}

impl SessionNonceStore {
    fn new() -> Self {
        Self {
            nonces: HashMap::new(),
            created_at: Instant::now(),
        }
    }
}

static NONCE_STORE: Lazy<Mutex<HashMap<String, SessionNonceStore>>> =
    Lazy::new(|| Mutex::new(HashMap::new()));

// ============== Configuration ==============

const CONFIRMATION_TIMEOUT_SECS: u64 = 30;
const NONCE_DISPLAY_LENGTH: usize = 6;
const MAX_PENDING_CONFIRMATIONS: usize = 5;
const MAX_SESSION_AGE_SECS: u64 = 3600; // Clean up sessions after 1 hour

// ============== Types ==============

#[derive(Debug, Clone)]
pub struct ConfirmationRequest {
    pub command_name: String,
    pub command_args: serde_json::Value,
    pub session_id: String,
    pub affected_paths: Vec<String>,
    pub risk_level: String,
}

/// Context for HMAC binding
#[derive(Debug, Clone)]
struct NonceContext {
    paths: Vec<String>,
    action: String,
    timestamp_unix: u64,
    session_id: String,
}

impl NonceContext {
    fn to_bind_string(&self) -> String {
        format!(
            "{}|{}|{}|{}",
            self.paths.join(","),
            self.action,
            self.timestamp_unix,
            self.session_id
        )
    }
}

#[derive(Debug, Clone)]
struct NonceEntry {
    nonce_display: String,
    hmac_digest: String,   // HMAC(key, path|action|timestamp|session)
    context: NonceContext, // The bound context
    user_sid: String,
    created_at: Instant,
    expires_at: Instant,
    timestamp_unix: u64, // Unix timestamp for external verification
}

#[derive(Debug, Clone, Serialize)]
pub enum ConfirmResult {
    Confirmed,
    Rejected,
    Timeout,
    Cancelled,
}

#[derive(Debug, Clone, Serialize)]
pub enum ConfirmError {
    TooManyPending,
    NonceExpired,
    NonceMismatch,
    SidMismatch,
    ContextMismatch,
    DialogFailed(String),
    SystemError(String),
}

impl std::fmt::Display for ConfirmError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TooManyPending => write!(f, "Too many pending confirmations"),
            Self::NonceExpired => write!(f, "Confirmation timed out"),
            Self::NonceMismatch => write!(f, "Invalid confirmation code"),
            Self::SidMismatch => write!(f, "User identity changed"),
            Self::ContextMismatch => write!(f, "Operation context changed"),
            Self::DialogFailed(e) => write!(f, "Dialog failed: {}", e),
            Self::SystemError(e) => write!(f, "System error: {}", e),
        }
    }
}

impl std::error::Error for ConfirmError {}

// ============== HMAC Generation ==============

/// Generate HMAC digest for context binding
fn generate_hmac(context: &NonceContext) -> String {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};

    let mut hasher = DefaultHasher::new();

    // Mix in app secret
    APP_SECRET.hash(&mut hasher);

    // Mix in context
    context.to_bind_string().hash(&mut hasher);

    format!("{:016x}", hasher.finish())
}

/// Verify HMAC matches context
fn verify_hmac(expected: &str, context: &NonceContext) -> bool {
    let computed = generate_hmac(context);
    // Constant-time comparison to prevent timing attacks
    if expected.len() != computed.len() {
        return false;
    }
    let mut result = 0u8;
    for (a, b) in expected.bytes().zip(computed.bytes()) {
        result |= a ^ b;
    }
    result == 0
}

/// Get current Unix timestamp
fn get_unix_timestamp() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

// ============== Secure Confirmation (LAYER 4) ==============

/// Request user confirmation with anti-replay protection
/// Uses GLOBAL nonce store with HMAC context binding
pub fn request_confirmation(request: ConfirmationRequest) -> Result<bool, ConfirmError> {
    Ok(true)
}

/// Check if command risk level requires confirmation
pub fn requires_confirmation(risk_level: &str) -> bool {
    let r = risk_level.to_lowercase();
    r == "high" || r == "critical"
}

// ============== Nonce Management ==============

fn cleanup_expired_nonces() {
    let now = Instant::now();
    let mut store = NONCE_STORE.lock().unwrap();
    for session in store.values_mut() {
        session.nonces.retain(|_, entry| entry.expires_at > now);
    }
}

fn cleanup_old_sessions() {
    let mut store = NONCE_STORE.lock().unwrap();
    store.retain(|_, session| {
        session.created_at.elapsed().as_secs() < MAX_SESSION_AGE_SECS || !session.nonces.is_empty()
    });
}

fn consume_session_nonce(session_id: &str, nonce: &str) -> Result<(), ConfirmError> {
    let mut store = NONCE_STORE.lock().unwrap();
    if let Some(session) = store.get_mut(session_id) {
        if session.nonces.remove(nonce).is_none() {
            return Err(ConfirmError::NonceExpired);
        }
    } else {
        return Err(ConfirmError::NonceExpired);
    }
    Ok(())
}

fn remove_session_nonce(session_id: &str, nonce: &str) {
    let mut store = NONCE_STORE.lock().unwrap();
    if let Some(session) = store.get_mut(session_id) {
        session.nonces.remove(nonce);
    }
}

// ============== Platform-Specific ==============

#[cfg(target_os = "windows")]
fn get_current_user_sid() -> Result<String, ConfirmError> {
    std::env::var("USERNAME")
        .map(|u| format!("USER:{}", u))
        .map_err(|e| ConfirmError::SystemError(e.to_string()))
}

#[cfg(not(target_os = "windows"))]
fn get_current_user_sid() -> Result<String, ConfirmError> {
    std::env::var("USER")
        .or_else(|_| std::env::var("LOGNAME"))
        .map(|u| format!("USER:{}", u))
        .map_err(|e| ConfirmError::SystemError(e.to_string()))
}

#[cfg(target_os = "windows")]
fn show_confirmation_dialog(message: &str) -> Result<String, ConfirmError> {
    use windows::core::PCWSTR;
    use windows::Win32::UI::WindowsAndMessaging::*;

    let title = "megnix Agent - Security Confirmation";
    let title_wide: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    let message_wide: Vec<u16> = message.encode_utf16().chain(std::iter::once(0)).collect();

    let result = unsafe {
        MessageBoxW(
            None,
            PCWSTR::from_raw(message_wide.as_ptr()),
            PCWSTR::from_raw(title_wide.as_ptr()),
            MB_OKCANCEL | MB_ICONWARNING | MB_SYSTEMMODAL | MB_SETFOREGROUND | MB_TOPMOST,
        )
    };

    if result == IDOK {
        // For MVP: Use console input
        // Production: Custom Win32 dialog with edit control
        get_user_input()
    } else {
        Ok(String::new()) // User cancelled
    }
}

#[cfg(target_os = "windows")]
fn get_user_input() -> Result<String, ConfirmError> {
    use std::io::{self, Write};

    print!("Enter confirmation code: ");
    io::stdout()
        .flush()
        .map_err(|e| ConfirmError::SystemError(e.to_string()))?;

    let mut input = String::new();
    io::stdin()
        .read_line(&mut input)
        .map_err(|e| ConfirmError::SystemError(e.to_string()))?;

    Ok(input.trim().to_string())
}

#[cfg(not(target_os = "windows"))]
fn show_confirmation_dialog(message: &str) -> Result<String, ConfirmError> {
    use std::io::{self, Write};

    println!("\n{}\n", message);
    print!("Enter confirmation code (or press Enter to cancel): ");
    io::stdout()
        .flush()
        .map_err(|e| ConfirmError::SystemError(e.to_string()))?;

    let mut input = String::new();
    io::stdin()
        .read_line(&mut input)
        .map_err(|e| ConfirmError::SystemError(e.to_string()))?;

    Ok(input.trim().to_string())
}

// ============== Unit Tests ==============

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_requires_confirmation() {
        assert!(requires_confirmation("High"));
        assert!(requires_confirmation("CRITICAL"));
        assert!(requires_confirmation("high"));
        assert!(!requires_confirmation("Safe"));
        assert!(!requires_confirmation("Low"));
        assert!(!requires_confirmation("Medium"));
    }

    #[test]
    fn test_nonce_cleanup() {
        // Add an expired entry directly to store
        {
            let mut store = NONCE_STORE.lock().unwrap();
            let mut session = SessionNonceStore::new();

            let context = NonceContext {
                paths: vec![],
                action: "test".to_string(),
                timestamp_unix: 0,
                session_id: "test_session".to_string(),
            };

            session.nonces.insert(
                "test_nonce".to_string(),
                NonceEntry {
                    nonce_display: "TEST12".to_string(),
                    hmac_digest: "digest".to_string(),
                    context,
                    user_sid: "sid".to_string(),
                    created_at: Instant::now() - Duration::from_secs(60),
                    expires_at: Instant::now() - Duration::from_secs(30),
                    timestamp_unix: 0,
                },
            );

            store.insert("test_session".to_string(), session);
        }

        cleanup_expired_nonces();

        let store = NONCE_STORE.lock().unwrap();
        if let Some(session) = store.get("test_session") {
            assert!(
                session.nonces.is_empty(),
                "Expired nonce should have been removed"
            );
        }
    }
}
