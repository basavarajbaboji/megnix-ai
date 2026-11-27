// src-tauri/src/circuit_breaker.rs
// Circuit Breaker - Provider Resilience with Deduplication & Storm Protection
// Prevents cascading failures and protects against provider overload

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tokio::sync::oneshot;

use crate::providers::ProviderId;

// ============== Configuration ==============

/// Circuit breaker configuration
#[derive(Debug, Clone)]
pub struct CircuitConfig {
    /// Number of failures before circuit opens
    pub failure_threshold: u32,
    /// Number of successes in half-open to close
    pub success_threshold: u32,
    /// Request timeout in milliseconds
    pub timeout_ms: u64,
    /// Time before transitioning to half-open
    pub recovery_timeout_ms: u64,
    /// Exponential backoff base in milliseconds
    pub backoff_base_ms: u64,
    /// Maximum backoff in milliseconds
    pub backoff_max_ms: u64,
}

impl Default for CircuitConfig {
    fn default() -> Self {
        Self {
            failure_threshold: 5,
            success_threshold: 2,
            timeout_ms: 30_000,
            recovery_timeout_ms: 30_000,
            backoff_base_ms: 1_000,
            backoff_max_ms: 16_000,
        }
    }
}

// ============== Circuit State ==============

/// Circuit breaker state
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum CircuitState {
    /// Normal operation, requests allowed
    Closed,
    /// Too many failures, requests blocked
    Open,
    /// Testing recovery, limited requests allowed
    HalfOpen,
}

impl From<u8> for CircuitState {
    fn from(val: u8) -> Self {
        match val {
            0 => CircuitState::Closed,
            1 => CircuitState::Open,
            2 => CircuitState::HalfOpen,
            _ => CircuitState::Closed,
        }
    }
}

impl From<CircuitState> for u8 {
    fn from(state: CircuitState) -> Self {
        match state {
            CircuitState::Closed => 0,
            CircuitState::Open => 1,
            CircuitState::HalfOpen => 2,
        }
    }
}

// ============== Circuit Breaker ==============

/// Per-provider circuit breaker
pub struct CircuitBreaker {
    provider_id: ProviderId,
    state: AtomicU32,
    failure_count: AtomicU32,
    success_count: AtomicU32,
    last_failure_time: Mutex<Option<Instant>>,
    last_state_change: Mutex<Instant>,
    config: CircuitConfig,
}

impl CircuitBreaker {
    pub fn new(provider_id: ProviderId) -> Self {
        Self::with_config(provider_id, CircuitConfig::default())
    }

    pub fn with_config(provider_id: ProviderId, config: CircuitConfig) -> Self {
        Self {
            provider_id,
            state: AtomicU32::new(CircuitState::Closed as u32),
            failure_count: AtomicU32::new(0),
            success_count: AtomicU32::new(0),
            last_failure_time: Mutex::new(None),
            last_state_change: Mutex::new(Instant::now()),
            config,
        }
    }

    /// Get current circuit state
    pub fn get_state(&self) -> CircuitState {
        CircuitState::from(self.state.load(Ordering::SeqCst) as u8)
    }

    /// Check if request should be allowed
    pub fn allow_request(&self) -> bool {
        match self.get_state() {
            CircuitState::Closed => true,
            CircuitState::Open => {
                // Check if recovery timeout has elapsed
                if self.recovery_timeout_elapsed() {
                    self.transition_to(CircuitState::HalfOpen);
                    true
                } else {
                    false
                }
            }
            CircuitState::HalfOpen => true,
        }
    }

    /// Record successful request
    pub fn record_success(&self) {
        let current_state = self.get_state();

        // Reset failure count
        self.failure_count.store(0, Ordering::SeqCst);

        // Increment success count
        let successes = self.success_count.fetch_add(1, Ordering::SeqCst) + 1;

        // In half-open, check if we should close
        if current_state == CircuitState::HalfOpen {
            if successes >= self.config.success_threshold {
                self.transition_to(CircuitState::Closed);
                self.emit_event(CircuitEvent::Closed);
            }
        }
    }

    /// Record failed request
    pub fn record_failure(&self, error: &str) {
        *self.last_failure_time.lock().unwrap() = Some(Instant::now());

        let failures = self.failure_count.fetch_add(1, Ordering::SeqCst) + 1;

        // Reset success count
        self.success_count.store(0, Ordering::SeqCst);

        // Check if we should open the circuit
        if failures >= self.config.failure_threshold {
            let previous_state = self.get_state();
            self.transition_to(CircuitState::Open);

            if previous_state != CircuitState::Open {
                self.emit_event(CircuitEvent::Opened {
                    provider: self.provider_id,
                    failure_count: failures,
                    last_error: error.to_string(),
                });
            }
        }
    }

    /// Calculate backoff delay based on failure count
    pub fn get_backoff_delay(&self) -> Duration {
        let failures = self.failure_count.load(Ordering::SeqCst);
        let exponent = failures.min(4); // Cap at 2^4 = 16x
        let delay_ms = self.config.backoff_base_ms * 2u64.pow(exponent);
        Duration::from_millis(delay_ms.min(self.config.backoff_max_ms))
    }

    /// Get request timeout
    pub fn get_timeout(&self) -> Duration {
        Duration::from_millis(self.config.timeout_ms)
    }

    /// Check if recovery timeout has elapsed
    fn recovery_timeout_elapsed(&self) -> bool {
        let last_change = *self.last_state_change.lock().unwrap();
        last_change.elapsed() >= Duration::from_millis(self.config.recovery_timeout_ms)
    }

    /// Transition to new state
    fn transition_to(&self, new_state: CircuitState) {
        self.state.store(new_state as u32, Ordering::SeqCst);
        *self.last_state_change.lock().unwrap() = Instant::now();

        if new_state == CircuitState::Closed {
            self.failure_count.store(0, Ordering::SeqCst);
            self.success_count.store(0, Ordering::SeqCst);
        }
    }

    /// Emit circuit event for observability
    fn emit_event(&self, event: CircuitEvent) {
        // In production, log to observability system
        tracing::warn!(
            provider = ?self.provider_id,
            event = ?event,
            "Circuit breaker state change"
        );
    }

    /// Get health status for diagnostics
    pub fn get_health(&self) -> CircuitHealth {
        CircuitHealth {
            provider: self.provider_id,
            state: self.get_state(),
            failure_count: self.failure_count.load(Ordering::SeqCst),
            success_count: self.success_count.load(Ordering::SeqCst),
            last_failure: self
                .last_failure_time
                .lock()
                .unwrap()
                .map(|t| t.elapsed().as_secs()),
        }
    }
}

// ============== Circuit Events ==============

#[derive(Debug, Clone, Serialize)]
pub enum CircuitEvent {
    Opened {
        provider: ProviderId,
        failure_count: u32,
        last_error: String,
    },
    Closed,
    HalfOpen,
}

#[derive(Debug, Clone, Serialize)]
pub struct CircuitHealth {
    pub provider: ProviderId,
    pub state: CircuitState,
    pub failure_count: u32,
    pub success_count: u32,
    pub last_failure: Option<u64>, // seconds ago
}

// ============== Request Deduplication ==============

/// Request deduplication for identical concurrent requests
pub struct RequestDeduplicator {
    pending: Mutex<HashMap<String, PendingRequest>>,
    max_pending: usize,
}

struct PendingRequest {
    created_at: Instant,
    waiters: Vec<tokio::sync::oneshot::Sender<Result<String, String>>>,
}

impl RequestDeduplicator {
    pub fn new(max_pending: usize) -> Self {
        Self {
            pending: Mutex::new(HashMap::new()),
            max_pending,
        }
    }

    /// Try to deduplicate a request. Returns Some(receiver) if waiting on existing request.
    pub fn try_deduplicate(
        &self,
        request_hash: &str,
    ) -> Option<tokio::sync::oneshot::Receiver<Result<String, String>>> {
        let mut pending = self.pending.lock().unwrap();

        if let Some(existing) = pending.get_mut(request_hash) {
            let (tx, rx) = tokio::sync::oneshot::channel();
            existing.waiters.push(tx);
            return Some(rx);
        }

        None
    }

    /// Register a new pending request
    pub fn register(&self, request_hash: String) -> bool {
        let mut pending = self.pending.lock().unwrap();

        if pending.len() >= self.max_pending {
            return false;
        }

        pending.insert(
            request_hash,
            PendingRequest {
                created_at: Instant::now(),
                waiters: Vec::new(),
            },
        );

        true
    }

    /// Complete a pending request and notify waiters
    pub fn complete(&self, request_hash: &str, result: Result<String, String>) {
        let mut pending = self.pending.lock().unwrap();

        if let Some(request) = pending.remove(request_hash) {
            for waiter in request.waiters {
                let _ = waiter.send(result.clone());
            }
        }
    }

    /// Clean up old pending requests
    pub fn cleanup(&self, max_age: Duration) {
        let mut pending = self.pending.lock().unwrap();
        pending.retain(|_, req| req.created_at.elapsed() < max_age);
    }
}

impl Default for RequestDeduplicator {
    fn default() -> Self {
        Self::new(100)
    }
}

// ============== Storm Protection ==============

/// Global storm protection to prevent provider overload
pub struct StormProtection {
    request_count: AtomicU32,
    window_start: Mutex<Instant>,
    max_rps: u32,
    queue_length: AtomicU32,
    max_queue: u32,
}

impl StormProtection {
    pub fn new(max_rps: u32, max_queue: u32) -> Self {
        Self {
            request_count: AtomicU32::new(0),
            window_start: Mutex::new(Instant::now()),
            max_rps,
            queue_length: AtomicU32::new(0),
            max_queue,
        }
    }

    /// Check if request should be allowed
    pub fn allow_request(&self) -> bool {
        // Check queue length
        if self.queue_length.load(Ordering::SeqCst) >= self.max_queue {
            return false;
        }

        // Check rate
        let mut window_start = self.window_start.lock().unwrap();
        let now = Instant::now();

        if now.duration_since(*window_start) >= Duration::from_secs(1) {
            // New window
            *window_start = now;
            self.request_count.store(1, Ordering::SeqCst);
            true
        } else {
            let count = self.request_count.fetch_add(1, Ordering::SeqCst) + 1;
            count <= self.max_rps
        }
    }

    /// Enter queue (increment queue length)
    pub fn enter_queue(&self) -> bool {
        let current = self.queue_length.fetch_add(1, Ordering::SeqCst);
        if current >= self.max_queue {
            self.queue_length.fetch_sub(1, Ordering::SeqCst);
            false
        } else {
            true
        }
    }

    /// Leave queue (decrement queue length)
    pub fn leave_queue(&self) {
        self.queue_length.fetch_sub(1, Ordering::SeqCst);
    }

    /// Get current stats
    pub fn get_stats(&self) -> StormStats {
        StormStats {
            current_rps: self.request_count.load(Ordering::SeqCst),
            max_rps: self.max_rps,
            queue_length: self.queue_length.load(Ordering::SeqCst),
            max_queue: self.max_queue,
        }
    }
}

impl Default for StormProtection {
    fn default() -> Self {
        Self::new(100, 50) // 100 RPS, 50 queue depth
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct StormStats {
    pub current_rps: u32,
    pub max_rps: u32,
    pub queue_length: u32,
    pub max_queue: u32,
}

// ============== Circuit Breaker Manager ==============

/// Manager for all provider circuit breakers
pub struct CircuitBreakerManager {
    breakers: HashMap<ProviderId, CircuitBreaker>,
    deduplicator: RequestDeduplicator,
    storm_protection: StormProtection,
}

impl CircuitBreakerManager {
    pub fn new() -> Self {
        let mut breakers = HashMap::new();

        // Create breakers for all providers
        for provider in &[
            ProviderId::Ollama,
            ProviderId::OpenAI,
            ProviderId::Anthropic,
            ProviderId::Gemini,
            ProviderId::Mistral,
            ProviderId::Custom,
        ] {
            breakers.insert(*provider, CircuitBreaker::new(*provider));
        }

        Self {
            breakers,
            deduplicator: RequestDeduplicator::default(),
            storm_protection: StormProtection::default(),
        }
    }

    /// Get circuit breaker for provider
    pub fn get(&self, provider: ProviderId) -> Option<&CircuitBreaker> {
        self.breakers.get(&provider)
    }

    /// Check if request should be allowed (circuit + storm)
    pub fn allow_request(&self, provider: ProviderId) -> Result<(), CircuitError> {
        // Check storm protection first
        if !self.storm_protection.allow_request() {
            return Err(CircuitError::StormProtection);
        }

        // Check circuit breaker
        if let Some(breaker) = self.breakers.get(&provider) {
            if !breaker.allow_request() {
                return Err(CircuitError::CircuitOpen(provider));
            }
        }

        Ok(())
    }

    /// Record success for provider
    pub fn record_success(&self, provider: ProviderId) {
        if let Some(breaker) = self.breakers.get(&provider) {
            breaker.record_success();
        }
    }

    /// Record failure for provider
    pub fn record_failure(&self, provider: ProviderId, error: &str) {
        if let Some(breaker) = self.breakers.get(&provider) {
            breaker.record_failure(error);
        }
    }

    /// Get health status for all providers
    pub fn get_all_health(&self) -> Vec<CircuitHealth> {
        self.breakers.values().map(|b| b.get_health()).collect()
    }

    /// Get deduplicator reference
    pub fn deduplicator(&self) -> &RequestDeduplicator {
        &self.deduplicator
    }

    /// Get storm protection reference
    pub fn storm_protection(&self) -> &StormProtection {
        &self.storm_protection
    }
}

impl Default for CircuitBreakerManager {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Clone)]
pub enum CircuitError {
    CircuitOpen(ProviderId),
    StormProtection,
    Timeout,
}

impl std::fmt::Display for CircuitError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::CircuitOpen(p) => write!(f, "Circuit open for provider {:?}", p),
            Self::StormProtection => write!(f, "Request blocked by storm protection"),
            Self::Timeout => write!(f, "Request timed out"),
        }
    }
}

// ============== Unit Tests ==============

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_circuit_starts_closed() {
        let breaker = CircuitBreaker::new(ProviderId::OpenAI);
        assert_eq!(breaker.get_state(), CircuitState::Closed);
        assert!(breaker.allow_request());
    }

    #[test]
    fn test_circuit_opens_after_failures() {
        let config = CircuitConfig {
            failure_threshold: 3,
            ..Default::default()
        };
        let breaker = CircuitBreaker::with_config(ProviderId::OpenAI, config);

        // Record failures
        breaker.record_failure("error 1");
        breaker.record_failure("error 2");
        assert_eq!(breaker.get_state(), CircuitState::Closed); // Still closed

        breaker.record_failure("error 3");
        assert_eq!(breaker.get_state(), CircuitState::Open); // Now open
        assert!(!breaker.allow_request());
    }

    #[test]
    fn test_success_resets_failure_count() {
        let breaker = CircuitBreaker::new(ProviderId::OpenAI);

        breaker.record_failure("error 1");
        breaker.record_failure("error 2");
        assert_eq!(breaker.failure_count.load(Ordering::SeqCst), 2);

        breaker.record_success();
        assert_eq!(breaker.failure_count.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn test_backoff_calculation() {
        let breaker = CircuitBreaker::new(ProviderId::OpenAI);

        // 0 failures = base delay
        assert_eq!(breaker.get_backoff_delay(), Duration::from_millis(1000));

        breaker.record_failure("error");
        assert_eq!(breaker.get_backoff_delay(), Duration::from_millis(2000));

        breaker.record_failure("error");
        assert_eq!(breaker.get_backoff_delay(), Duration::from_millis(4000));

        breaker.record_failure("error");
        assert_eq!(breaker.get_backoff_delay(), Duration::from_millis(8000));

        breaker.record_failure("error");
        assert_eq!(breaker.get_backoff_delay(), Duration::from_millis(16000));

        // Should cap at max
        breaker.record_failure("error");
        assert_eq!(breaker.get_backoff_delay(), Duration::from_millis(16000));
    }

    #[test]
    fn test_storm_protection() {
        let storm = StormProtection::new(5, 3);

        // First 5 requests should be allowed
        for _ in 0..5 {
            assert!(storm.allow_request());
        }

        // 6th request should be blocked
        assert!(!storm.allow_request());
    }

    #[test]
    fn test_deduplicator() {
        let dedup = RequestDeduplicator::new(10);

        // First request registers
        assert!(dedup.register("hash1".to_string()));

        // Second same request gets receiver
        let rx = dedup.try_deduplicate("hash1");
        assert!(rx.is_some());

        // Different request doesn't match
        let rx2 = dedup.try_deduplicate("hash2");
        assert!(rx2.is_none());
    }
}
