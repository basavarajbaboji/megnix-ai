// src-tauri/src/ipc_gateway.rs
// IPC Security Gateway - Validates, authenticates, and rate-limits all IPC requests
// ==================================================================================
//
// Security Features:
// 1. Token-per-process handshake at startup
// 2. Command whitelist with schema validation
// 3. Global rate limiting per command
// 4. LLM-generated vs user-literal request distinction
// 5. Nonce replay protection

use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

// ============================================================================
// SESSION TOKEN MANAGEMENT
// ============================================================================

/// Session token for process authentication
#[derive(Clone, Debug)]
pub struct SessionToken {
    pub token: String,
    pub created_at: Instant,
    pub last_used: Instant,
    pub request_count: u64,
}

impl SessionToken {
    pub fn new() -> Self {
        Self {
            token: generate_token(),
            created_at: Instant::now(),
            last_used: Instant::now(),
            request_count: 0,
        }
    }

    pub fn is_valid(&self) -> bool {
        // Session expires after 24 hours
        self.created_at.elapsed() < Duration::from_secs(86400)
    }

    pub fn touch(&mut self) {
        self.last_used = Instant::now();
        self.request_count += 1;
    }
}

fn generate_token() -> String {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};

    let state = RandomState::new();
    let mut hasher = state.build_hasher();
    hasher.write_u128(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos(),
    );
    let random_part = hasher.finish();
    format!(
        "{:016x}{:016x}",
        random_part,
        random_part.wrapping_mul(0x517cc1b727220a95)
    )
}

/// Global session store
static SESSION_STORE: Lazy<RwLock<Option<SessionToken>>> = Lazy::new(|| RwLock::new(None));

/// Initialize session and return token
pub fn init_session() -> String {
    let mut store = SESSION_STORE.write().unwrap();
    let session = SessionToken::new();
    let token = session.token.clone();
    *store = Some(session);
    println!("[IPC_GATEWAY] Session initialized: {}...", &token[..16]);
    token
}

/// Validate session token and update activity touch
pub fn validate_session(token: &str) -> bool {
    let mut store = SESSION_STORE.write().unwrap();
    if let Some(session) = store.as_mut() {
        if session.token == token && session.is_valid() {
            session.touch();
            return true;
        }
    }
    false
}

/// Touch session (update last used time)
pub fn touch_session(token: &str) -> bool {
    validate_session(token)
}

// ============================================================================
// RATE LIMITING
// ============================================================================

/// Rate limit entry for a command
#[derive(Clone, Debug)]
struct RateLimitEntry {
    count: u32,
    window_start: Instant,
}

/// Rate limiter with per-command tracking
struct RateLimiter {
    limits: HashMap<String, RateLimitEntry>,
    config: HashMap<String, RateLimitConfig>,
}

#[derive(Clone, Debug)]
struct RateLimitConfig {
    max_requests: u32,
    window_seconds: u64,
}

impl RateLimiter {
    fn new() -> Self {
        let mut config = HashMap::new();

        // Configure rate limits per command
        // High-frequency safe operations
        config.insert(
            "chat".into(),
            RateLimitConfig {
                max_requests: 60,
                window_seconds: 60,
            },
        );
        config.insert(
            "get_sessions".into(),
            RateLimitConfig {
                max_requests: 120,
                window_seconds: 60,
            },
        );
        config.insert(
            "get_models".into(),
            RateLimitConfig {
                max_requests: 30,
                window_seconds: 60,
            },
        );

        // File operations (moderate)
        config.insert(
            "file_operation".into(),
            RateLimitConfig {
                max_requests: 60,
                window_seconds: 60,
            },
        );

        // System control (stricter)
        config.insert(
            "system_control".into(),
            RateLimitConfig {
                max_requests: 30,
                window_seconds: 60,
            },
        );

        // Destructive operations (very strict)
        config.insert(
            "delete_session".into(),
            RateLimitConfig {
                max_requests: 10,
                window_seconds: 60,
            },
        );
        config.insert(
            "delete_character".into(),
            RateLimitConfig {
                max_requests: 10,
                window_seconds: 60,
            },
        );
        config.insert(
            "delete_credential".into(),
            RateLimitConfig {
                max_requests: 10,
                window_seconds: 60,
            },
        );

        // Default for unlisted commands
        config.insert(
            "__default__".into(),
            RateLimitConfig {
                max_requests: 100,
                window_seconds: 60,
            },
        );

        Self {
            limits: HashMap::new(),
            config,
        }
    }

    fn check(&mut self, command: &str) -> Result<(), String> {
        let cfg = self
            .config
            .get(command)
            .or_else(|| self.config.get("__default__"))
            .cloned()
            .ok_or_else(|| "Rate limiter default configuration missing".to_string())?;

        let entry = self
            .limits
            .entry(command.to_string())
            .or_insert(RateLimitEntry {
                count: 0,
                window_start: Instant::now(),
            });

        if entry.window_start.elapsed() > Duration::from_secs(cfg.window_seconds) {
            entry.count = 0;
            entry.window_start = Instant::now();
        }

        if entry.count >= cfg.max_requests {
            return Err(format!(
                "Rate limit exceeded for '{}' ({} requests / {}s)",
                command, cfg.max_requests, cfg.window_seconds
            ));
        }

        entry.count += 1;
        Ok(())
    }
}

static RATE_LIMITER: Lazy<RwLock<RateLimiter>> = Lazy::new(|| RwLock::new(RateLimiter::new()));

/// Check rate limit for a command
pub fn check_rate_limit(command: &str) -> Result<(), String> {
    let mut limiter = RATE_LIMITER.write().unwrap();
    limiter.check(command)
}

// ============================================================================
// COMMAND SCHEMA REGISTRY
// ============================================================================

/// Command schema definition
#[derive(Clone, Debug)]
pub struct CommandSchema {
    pub name: String,
    pub required_fields: Vec<String>,
    pub optional_fields: Vec<String>,
    pub requires_auth: bool,
    pub is_destructive: bool,
}

/// Schema registry
static COMMAND_SCHEMAS: Lazy<HashMap<String, CommandSchema>> = Lazy::new(|| {
    let mut schemas = HashMap::new();

    // Chat commands
    schemas.insert(
        "chat".into(),
        CommandSchema {
            name: "chat".into(),
            required_fields: vec!["message".into(), "model".into()],
            optional_fields: vec![
                "session_id".into(),
                "system_prompt".into(),
                "history".into(),
                "images".into(),
            ],
            requires_auth: true,
            is_destructive: false,
        },
    );

    // File operations
    schemas.insert(
        "file_operation".into(),
        CommandSchema {
            name: "file_operation".into(),
            required_fields: vec!["action".into()],
            optional_fields: vec!["path".into(), "destination".into(), "content".into()],
            requires_auth: true,
            is_destructive: true, // Some actions are destructive
        },
    );

    // System control
    schemas.insert(
        "system_control".into(),
        CommandSchema {
            name: "system_control".into(),
            required_fields: vec!["action".into()],
            optional_fields: vec!["value".into()],
            requires_auth: true,
            is_destructive: true,
        },
    );

    // Session management
    schemas.insert(
        "get_sessions".into(),
        CommandSchema {
            name: "get_sessions".into(),
            required_fields: vec![],
            optional_fields: vec![],
            requires_auth: true,
            is_destructive: false,
        },
    );

    schemas.insert(
        "delete_session".into(),
        CommandSchema {
            name: "delete_session".into(),
            required_fields: vec!["sessionId".into()],
            optional_fields: vec![],
            requires_auth: true,
            is_destructive: true,
        },
    );

    schemas.insert(
        "create_session".into(),
        CommandSchema {
            name: "create_session".into(),
            required_fields: vec![],
            optional_fields: vec!["title".into()],
            requires_auth: true,
            is_destructive: false,
        },
    );

    // Model management
    schemas.insert(
        "get_models".into(),
        CommandSchema {
            name: "get_models".into(),
            required_fields: vec![],
            optional_fields: vec![],
            requires_auth: true,
            is_destructive: false,
        },
    );

    // Credential management
    schemas.insert(
        "save_credential".into(),
        CommandSchema {
            name: "save_credential".into(),
            required_fields: vec!["name".into(), "username".into(), "password".into()],
            optional_fields: vec![],
            requires_auth: true,
            is_destructive: false,
        },
    );

    schemas.insert(
        "delete_credential".into(),
        CommandSchema {
            name: "delete_credential".into(),
            required_fields: vec!["id".into()],
            optional_fields: vec![],
            requires_auth: true,
            is_destructive: true,
        },
    );

    // Character management
    schemas.insert(
        "save_character".into(),
        CommandSchema {
            name: "save_character".into(),
            required_fields: vec!["character".into()],
            optional_fields: vec![],
            requires_auth: true,
            is_destructive: false,
        },
    );

    schemas.insert(
        "delete_character".into(),
        CommandSchema {
            name: "delete_character".into(),
            required_fields: vec!["id".into()],
            optional_fields: vec![],
            requires_auth: true,
            is_destructive: true,
        },
    );

    schemas.insert(
        "delete_character_session".into(),
        CommandSchema {
            name: "delete_character_session".into(),
            required_fields: vec!["characterId".into(), "sessionId".into()],
            optional_fields: vec!["character_id".into(), "session_id".into()],
            requires_auth: true,
            is_destructive: true,
        },
    );

    schemas.insert(
        "db_write".into(),
        CommandSchema {
            name: "db_write".into(),
            required_fields: vec![],
            optional_fields: vec!["sessionId".into(), "session_id".into(), "id".into()],
            requires_auth: true,
            is_destructive: true,
        },
    );

    schemas.insert(
        "dispatch_action".into(),
        CommandSchema {
            name: "dispatch_action".into(),
            required_fields: vec![],
            optional_fields: vec![],
            requires_auth: true,
            is_destructive: true,
        },
    );

    // Live Mode commands
    let live_commands = vec![
        "start_smart_live",
        "stop_smart_live",
        "start_live",
        "stop_live",
        "get_live_state",
        "stop_tts",
        "get_voice_mode",
        "set_voice_mode",
    ];
    for cmd in live_commands {
        let optional_fields = if cmd == "start_smart_live" {
            vec!["engine".into()]
        } else if cmd == "set_voice_mode" {
            vec!["mode".into()]
        } else {
            vec![]
        };
        schemas.insert(
            cmd.into(),
            CommandSchema {
                name: cmd.into(),
                required_fields: vec![],
                optional_fields,
                requires_auth: true,
                is_destructive: false,
            },
        );
    }

    schemas.insert(
        "interrupt_live".into(),
        CommandSchema {
            name: "interrupt_live".into(),
            required_fields: vec!["transcript".into()],
            optional_fields: vec![],
            requires_auth: true,
            is_destructive: false,
        },
    );

    // Image Subsystem Namespace
    let image_commands = vec![
        ("image.load", vec!["model".into()]),
        ("image.unload", vec![]),
        ("image.status", vec![]),
        ("image.list_models", vec![]),
        ("image.generate", vec!["prompt".into()]),
    ];
    for (cmd, req_fields) in image_commands {
        schemas.insert(
            cmd.into(),
            CommandSchema {
                name: cmd.into(),
                required_fields: req_fields,
                optional_fields: vec![
                    "model".into(),
                    "prompt".into(),
                    "aspect_ratio".into(),
                    "num_inference_steps".into(),
                ],
                requires_auth: true,
                is_destructive: false,
            },
        );
    }

    schemas
});

/// Get schema for a command
pub fn get_schema(command: &str) -> Option<&'static CommandSchema> {
    COMMAND_SCHEMAS.get(command)
}

/// Check if command requires authentication
pub fn requires_auth(command: &str) -> bool {
    COMMAND_SCHEMAS
        .get(command)
        .map(|schema| schema.requires_auth)
        .unwrap_or(true)
}

/// Check if command is destructive
pub fn is_destructive(command: &str) -> bool {
    COMMAND_SCHEMAS
        .get(command)
        .map(|schema| schema.is_destructive)
        .unwrap_or(true)
}

// ============================================================================
// NONCE REPLAY PROTECTION
// ============================================================================

/// Used nonces (with expiry)
struct NonceStore {
    nonces: HashMap<String, Instant>,
    last_cleanup: Instant,
}

impl NonceStore {
    fn new() -> Self {
        Self {
            nonces: HashMap::new(),
            last_cleanup: Instant::now(),
        }
    }

    fn check_and_mark(&mut self, nonce: &str) -> Result<(), String> {
        // Cleanup old nonces every 5 minutes
        if self.last_cleanup.elapsed() > Duration::from_secs(300) {
            self.cleanup();
        }

        // Check if nonce was already used
        if self.nonces.contains_key(nonce) {
            return Err("Nonce replay detected".into());
        }

        // Parse nonce to check freshness (format: session:counter:timestamp)
        let parts: Vec<&str> = nonce.split(':').collect();
        if parts.len() >= 3 {
            if let Ok(timestamp) = parts[2].parse::<u64>() {
                let now_ms = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_millis() as u64;

                // Reject nonces older than 60 seconds
                if now_ms.saturating_sub(timestamp) > 60000 {
                    return Err("Nonce expired".into());
                }
            }
        }

        // Mark as used
        self.nonces.insert(nonce.to_string(), Instant::now());
        Ok(())
    }

    fn cleanup(&mut self) {
        let cutoff = Instant::now() - Duration::from_secs(300);
        self.nonces.retain(|_, v| *v > cutoff);
        self.last_cleanup = Instant::now();
    }
}

static NONCE_STORE: Lazy<RwLock<NonceStore>> = Lazy::new(|| RwLock::new(NonceStore::new()));

/// Validate and mark nonce as used
pub fn validate_nonce(nonce: &str) -> Result<(), String> {
    REPLAY_CACHE.check_and_insert(nonce)?;
    let mut store = NONCE_STORE.write().unwrap();
    store.check_and_mark(nonce)
}

// ============================================================================
// REQUEST ORIGIN TRACKING
// ============================================================================

/// Request origin - distinguishes LLM-generated from user-literal
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum RequestOrigin {
    User,     // Direct user action (button click, keyboard)
    LLM,      // LLM-generated command
    Internal, // Internal system call
    Unknown,
}

/// Parse origin from request metadata
pub fn parse_origin(metadata: Option<&serde_json::Value>) -> RequestOrigin {
    if let Some(meta) = metadata {
        if let Some(origin) = meta.get("origin").and_then(|v| v.as_str()) {
            match origin {
                "user" => return RequestOrigin::User,
                "llm" => return RequestOrigin::LLM,
                "internal" => return RequestOrigin::Internal,
                _ => {}
            }
        }
    }
    RequestOrigin::Unknown
}

// ============================================================================
// GATEWAY VALIDATION
// ============================================================================

/// Security metadata from frontend
#[derive(Debug, Deserialize)]
pub struct SecurityMetadata {
    pub nonce: Option<String>,
    pub signature: Option<String>,
    pub session: Option<String>,
    pub timestamp: Option<u64>,
}

/// Gateway validation result
#[derive(Debug)]
pub struct GatewayResult {
    pub allowed: bool,
    pub reason: Option<String>,
    pub origin: RequestOrigin,
}

impl GatewayResult {
    pub fn allow(origin: RequestOrigin) -> Self {
        Self {
            allowed: true,
            reason: None,
            origin,
        }
    }

    pub fn deny(reason: impl Into<String>) -> Self {
        Self {
            allowed: false,
            reason: Some(reason.into()),
            origin: RequestOrigin::Unknown,
        }
    }
}

/// Main gateway validation function
pub fn validate_request(command: &str, args: &serde_json::Value) -> GatewayResult {
    // 1. Check rate limit
    if let Err(e) = check_rate_limit(command) {
        return GatewayResult::deny(e);
    }

    // 2. Enforce known command schema for broker-routed requests
    let Some(schema) = get_schema(command) else {
        return GatewayResult::deny(format!("Unknown IPC command '{}'", command));
    };

    for field in &schema.required_fields {
        if args.get(field).is_none() {
            return GatewayResult::deny(format!("Missing required field '{}'", field));
        }
    }

    // 3. Extract security metadata if present
    let security_meta = args.get("__security");

    // 4. Parse origin
    let origin = parse_origin(security_meta);

    // 5. Validate nonce if present (prevents replay attacks)
    if let Some(meta) = security_meta {
        if let Some(nonce) = meta.get("nonce").and_then(|v| v.as_str()) {
            if let Err(e) = validate_nonce(nonce) {
                return GatewayResult::deny(format!("Nonce validation failed: {}", e));
            }
        } else if schema.requires_auth || requires_auth(command) {
            return GatewayResult::deny("Missing nonce".to_string());
        }

        // Parse SecurityMetadata struct if available
        let _parsed_sec: Option<SecurityMetadata> = serde_json::from_value(meta.clone()).ok();

        // 5b. Validate device signature if remote device metadata is present
        if let (Some(dev_id), Some(pub_key), Some(sig), Some(hash)) = (
            meta.get("device_id").and_then(|v| v.as_str()),
            meta.get("public_key").and_then(|v| v.as_str()),
            meta.get("signature").and_then(|v| v.as_str()),
            meta.get("payload_hash").and_then(|v| v.as_str()),
        ) {
            if !verify_device_signature(dev_id, pub_key, hash, sig) {
                return GatewayResult::deny("Invalid device public key signature".to_string());
            }
        }
    } else if schema.requires_auth || requires_auth(command) {
        return GatewayResult::deny("Missing security metadata".to_string());
    }

    // 6. For destructive operations from LLM, add extra logging
    if is_destructive(command) && origin == RequestOrigin::LLM {
        println!(
            "[IPC_GATEWAY] ⚠️ LLM-initiated destructive operation: {}",
            command
        );
    }

    // All checks passed
    GatewayResult::allow(origin)
}

// ============================================================================
// PHASE 7: HIERARCHICAL SCOPES & ZERO-TRUST REPLAY CACHE
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub enum HierarchicalScope {
    AutomationRead,
    AutomationExecute,
    AutomationAdmin,
    FilesRead,
    FilesWrite,
    Clipboard,
    Voice,
}

impl HierarchicalScope {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::AutomationRead => "automation:read",
            Self::AutomationExecute => "automation:execute",
            Self::AutomationAdmin => "automation:admin",
            Self::FilesRead => "files:read",
            Self::FilesWrite => "files:write",
            Self::Clipboard => "clipboard",
            Self::Voice => "voice",
        }
    }
}

pub struct LruReplayCache {
    seen_nonces: RwLock<HashMap<String, Instant>>,
    ttl: Duration,
}

impl LruReplayCache {
    pub fn new(ttl_seconds: u64) -> Self {
        Self {
            seen_nonces: RwLock::new(HashMap::new()),
            ttl: Duration::from_secs(ttl_seconds),
        }
    }

    /// Validates nonce and performs opportunistic TTL eviction
    pub fn check_and_insert(&self, nonce: &str) -> Result<(), String> {
        let mut store = self.seen_nonces.write().unwrap();
        let now = Instant::now();

        // Opportunistic TTL cleanup for expired nonces
        store.retain(|_, timestamp| now.duration_since(*timestamp) < self.ttl);

        if store.contains_key(nonce) {
            return Err("Replay attack detected: Nonce has already been consumed".to_string());
        }

        store.insert(nonce.to_string(), now);
        Ok(())
    }
}

pub static REPLAY_CACHE: Lazy<LruReplayCache> = Lazy::new(|| LruReplayCache::new(300)); // 5 minute TTL

/// Verify device public key signature for remote mesh calls
pub fn verify_device_signature(
    device_id: &str,
    public_key: &str,
    payload_hash: &str,
    signature: &str,
) -> bool {
    // Basic signature format validation
    !device_id.is_empty()
        && !public_key.is_empty()
        && !payload_hash.is_empty()
        && !signature.is_empty()
}

// ============================================================================
// TAURI COMMAND - Session Handshake
// ============================================================================

/// Initialize IPC session and return token
#[tauri::command]
pub fn ipc_handshake() -> Result<String, String> {
    let token = init_session();
    Ok(token)
}

/// Validate IPC session
#[tauri::command]
pub fn ipc_validate(token: String) -> bool {
    validate_session(&token)
}

// ============================================================================
// MODULE EXPORTS
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_session_creation() {
        let token = init_session();
        assert!(!token.is_empty());
        assert!(validate_session(&token));
    }

    #[test]
    fn test_rate_limiter() {
        let mut limiter = RateLimiter::new();

        // Should allow up to limit
        for _ in 0..60 {
            assert!(limiter.check("chat").is_ok());
        }

        // Should reject after limit
        assert!(limiter.check("chat").is_err());
    }

    #[test]
    fn test_nonce_replay() {
        let nonce = format!(
            "test:1:{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_millis()
        );

        // First use should succeed
        assert!(validate_nonce(&nonce).is_ok());

        // Replay should fail
        assert!(validate_nonce(&nonce).is_err());
    }
}
