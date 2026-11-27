// src-tauri/src/provider_resilience.rs
// Provider Resilience Layer - Health checks, retries, circuit breaker, metrics
// =============================================================================
//
// Features:
// 1. Provider health checks with latency tracking
// 2. Timeout + Retry + Exponential backoff
// 3. Circuit breaker for failing providers
// 4. Fallback routing to healthy providers
// 5. Provider-specific logging and metrics

use once_cell::sync::Lazy;
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use crate::providers::ProviderId;

// ============================================================================
// CONFIGURATION
// ============================================================================

/// Default configuration values
pub const DEFAULT_TIMEOUT_MS: u64 = 30000; // 30 seconds
pub const DEFAULT_MAX_RETRIES: u32 = 3;
pub const DEFAULT_INITIAL_BACKOFF_MS: u64 = 1000; // 1 second
pub const DEFAULT_MAX_BACKOFF_MS: u64 = 30000; // 30 seconds
pub const DEFAULT_BACKOFF_MULTIPLIER: f64 = 2.0;

/// Circuit breaker thresholds
pub const CIRCUIT_FAILURE_THRESHOLD: u32 = 5; // Open after 5 consecutive failures
pub const CIRCUIT_HALF_OPEN_TIMEOUT_MS: u64 = 30000; // Try again after 30 seconds
pub const CIRCUIT_SUCCESS_THRESHOLD: u32 = 2; // Close after 2 consecutive successes

/// Provider-specific configuration
#[derive(Clone, Debug)]
pub struct ProviderConfig {
    pub timeout_ms: u64,
    pub max_retries: u32,
    pub initial_backoff_ms: u64,
    pub max_backoff_ms: u64,
    pub backoff_multiplier: f64,
}

impl Default for ProviderConfig {
    fn default() -> Self {
        Self {
            timeout_ms: DEFAULT_TIMEOUT_MS,
            max_retries: DEFAULT_MAX_RETRIES,
            initial_backoff_ms: DEFAULT_INITIAL_BACKOFF_MS,
            max_backoff_ms: DEFAULT_MAX_BACKOFF_MS,
            backoff_multiplier: DEFAULT_BACKOFF_MULTIPLIER,
        }
    }
}

/// Provider-specific configurations
static PROVIDER_CONFIGS: Lazy<HashMap<ProviderId, ProviderConfig>> = Lazy::new(|| {
    let mut configs = HashMap::new();

    // Ollama - local, fast timeout, few retries
    configs.insert(
        ProviderId::Ollama,
        ProviderConfig {
            timeout_ms: 60000, // 60s for local inference
            max_retries: 2,
            initial_backoff_ms: 500,
            max_backoff_ms: 5000,
            backoff_multiplier: 2.0,
        },
    );

    // OpenAI - reliable, moderate timeout
    configs.insert(
        ProviderId::OpenAI,
        ProviderConfig {
            timeout_ms: 30000,
            max_retries: 3,
            initial_backoff_ms: 1000,
            max_backoff_ms: 15000,
            backoff_multiplier: 2.0,
        },
    );

    // Anthropic - reliable, moderate timeout
    configs.insert(
        ProviderId::Anthropic,
        ProviderConfig {
            timeout_ms: 30000,
            max_retries: 3,
            initial_backoff_ms: 1000,
            max_backoff_ms: 15000,
            backoff_multiplier: 2.0,
        },
    );

    // Gemini - moderate
    configs.insert(
        ProviderId::Gemini,
        ProviderConfig {
            timeout_ms: 30000,
            max_retries: 3,
            initial_backoff_ms: 1000,
            max_backoff_ms: 15000,
            backoff_multiplier: 2.0,
        },
    );

    // Mistral - moderate
    configs.insert(
        ProviderId::Mistral,
        ProviderConfig {
            timeout_ms: 30000,
            max_retries: 3,
            initial_backoff_ms: 1000,
            max_backoff_ms: 15000,
            backoff_multiplier: 2.0,
        },
    );

    configs.insert(
        ProviderId::ElevenLabs,
        ProviderConfig {
            timeout_ms: 30000,
            max_retries: 3,
            initial_backoff_ms: 1000,
            max_backoff_ms: 15000,
            backoff_multiplier: 2.0,
        },
    );

    // Custom - conservative
    configs.insert(
        ProviderId::Custom,
        ProviderConfig {
            timeout_ms: 60000,
            max_retries: 2,
            initial_backoff_ms: 2000,
            max_backoff_ms: 30000,
            backoff_multiplier: 2.0,
        },
    );

    configs
});

pub fn get_provider_config(provider: ProviderId) -> ProviderConfig {
    PROVIDER_CONFIGS.get(&provider).cloned().unwrap_or_default()
}

// ============================================================================
// CIRCUIT BREAKER
// ============================================================================

/// Circuit breaker state
#[derive(Clone, Debug, PartialEq)]
pub enum CircuitState {
    Closed,   // Normal operation
    Open,     // Blocking requests
    HalfOpen, // Testing if recovered
}

/// Circuit breaker for a provider
#[derive(Debug)]
struct CircuitBreaker {
    state: CircuitState,
    failure_count: u32,
    success_count: u32,
    last_failure: Option<Instant>,
    last_state_change: Instant,
}

impl CircuitBreaker {
    fn new() -> Self {
        Self {
            state: CircuitState::Closed,
            failure_count: 0,
            success_count: 0,
            last_failure: None,
            last_state_change: Instant::now(),
        }
    }

    fn record_success(&mut self) {
        self.failure_count = 0;

        match self.state {
            CircuitState::HalfOpen => {
                self.success_count += 1;
                if self.success_count >= CIRCUIT_SUCCESS_THRESHOLD {
                    println!(
                        "[CIRCUIT_BREAKER] Closing circuit after {} consecutive successes",
                        self.success_count
                    );
                    self.state = CircuitState::Closed;
                    self.success_count = 0;
                    self.last_state_change = Instant::now();
                }
            }
            CircuitState::Open => {
                // Shouldn't happen, but handle gracefully
                self.state = CircuitState::HalfOpen;
                self.success_count = 1;
                self.last_state_change = Instant::now();
            }
            CircuitState::Closed => {
                // Normal operation, nothing to do
            }
        }
    }

    fn record_failure(&mut self) {
        self.last_failure = Some(Instant::now());
        self.success_count = 0;

        match self.state {
            CircuitState::Closed => {
                self.failure_count += 1;
                if self.failure_count >= CIRCUIT_FAILURE_THRESHOLD {
                    println!(
                        "[CIRCUIT_BREAKER] Opening circuit after {} consecutive failures",
                        self.failure_count
                    );
                    self.state = CircuitState::Open;
                    self.last_state_change = Instant::now();
                }
            }
            CircuitState::HalfOpen => {
                println!("[CIRCUIT_BREAKER] Reopening circuit after failure in half-open state");
                self.state = CircuitState::Open;
                self.failure_count = 0;
                self.last_state_change = Instant::now();
            }
            CircuitState::Open => {
                // Already open, just update last failure
            }
        }
    }

    fn can_proceed(&mut self) -> bool {
        match self.state {
            CircuitState::Closed => true,
            CircuitState::Open => {
                // Check if we should transition to half-open
                let elapsed = self.last_state_change.elapsed();
                if elapsed > Duration::from_millis(CIRCUIT_HALF_OPEN_TIMEOUT_MS) {
                    println!(
                        "[CIRCUIT_BREAKER] Transitioning to half-open after {:?}",
                        elapsed
                    );
                    self.state = CircuitState::HalfOpen;
                    self.last_state_change = Instant::now();
                    true // Allow one request through
                } else {
                    false
                }
            }
            CircuitState::HalfOpen => true,
        }
    }

    fn get_state(&self) -> CircuitState {
        self.state.clone()
    }
}

/// Global circuit breakers per provider
static CIRCUIT_BREAKERS: Lazy<RwLock<HashMap<ProviderId, CircuitBreaker>>> =
    Lazy::new(|| RwLock::new(HashMap::new()));

/// Check if provider circuit allows request
pub fn circuit_allows_request(provider: ProviderId) -> bool {
    let mut breakers = CIRCUIT_BREAKERS.write();
    let breaker = breakers.entry(provider).or_insert_with(CircuitBreaker::new);
    breaker.can_proceed()
}

/// Record successful request
pub fn circuit_record_success(provider: ProviderId) {
    let mut breakers = CIRCUIT_BREAKERS.write();
    if let Some(breaker) = breakers.get_mut(&provider) {
        breaker.record_success();
    }
}

/// Record failed request
pub fn circuit_record_failure(provider: ProviderId) {
    let mut breakers = CIRCUIT_BREAKERS.write();
    let breaker = breakers.entry(provider).or_insert_with(CircuitBreaker::new);
    breaker.record_failure();
}

/// Get circuit state for a provider
pub fn get_circuit_state(provider: ProviderId) -> CircuitState {
    let breakers = CIRCUIT_BREAKERS.read();
    breakers
        .get(&provider)
        .map(|b| b.get_state())
        .unwrap_or(CircuitState::Closed)
}

// ============================================================================
// HEALTH CHECK
// ============================================================================

/// Health check result
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HealthStatus {
    pub provider: String,
    pub healthy: bool,
    pub latency_ms: Option<u64>,
    pub last_check: u64, // Unix timestamp
    pub error: Option<String>,
    pub circuit_state: String,
}

/// Provider health state
#[derive(Debug)]
struct HealthState {
    healthy: bool,
    latency_ms: Option<u64>,
    last_check: Instant,
    last_error: Option<String>,
}

/// Global health states
static HEALTH_STATES: Lazy<RwLock<HashMap<ProviderId, HealthState>>> =
    Lazy::new(|| RwLock::new(HashMap::new()));

/// Update health state after a request
pub fn update_health(provider: ProviderId, success: bool, latency_ms: u64, error: Option<String>) {
    let mut states = HEALTH_STATES.write();
    let state = states.entry(provider).or_insert(HealthState {
        healthy: true,
        latency_ms: None,
        last_check: Instant::now(),
        last_error: None,
    });

    state.healthy = success;
    state.latency_ms = Some(latency_ms);
    state.last_check = Instant::now();
    state.last_error = error;

    // Also update circuit breaker
    if success {
        circuit_record_success(provider);
    } else {
        circuit_record_failure(provider);
    }
}

/// Get health status for a provider
pub fn get_health_status(provider: ProviderId) -> HealthStatus {
    let states = HEALTH_STATES.read();
    let circuit_state = get_circuit_state(provider);

    if let Some(state) = states.get(&provider) {
        HealthStatus {
            provider: provider.as_str().to_string(),
            healthy: state.healthy && circuit_state == CircuitState::Closed,
            latency_ms: state.latency_ms,
            last_check: state.last_check.elapsed().as_secs(),
            error: state.last_error.clone(),
            circuit_state: format!("{:?}", circuit_state),
        }
    } else {
        HealthStatus {
            provider: provider.as_str().to_string(),
            healthy: circuit_state == CircuitState::Closed,
            latency_ms: None,
            last_check: 0,
            error: None,
            circuit_state: format!("{:?}", circuit_state),
        }
    }
}

/// Get all provider health statuses
pub fn get_all_health_statuses() -> Vec<HealthStatus> {
    let providers = vec![
        ProviderId::Ollama,
        ProviderId::OpenAI,
        ProviderId::Anthropic,
        ProviderId::Gemini,
        ProviderId::Mistral,
        ProviderId::ElevenLabs,
        ProviderId::Custom,
    ];

    providers.into_iter().map(get_health_status).collect()
}

// ============================================================================
// METRICS
// ============================================================================

/// Metrics for a provider
#[derive(Debug, Default)]
struct ProviderMetrics {
    total_requests: AtomicU64,
    successful_requests: AtomicU64,
    failed_requests: AtomicU64,
    total_latency_ms: AtomicU64,
    retries: AtomicU64,
    circuit_opens: AtomicU64,
}

/// Global metrics store
static PROVIDER_METRICS: Lazy<RwLock<HashMap<ProviderId, ProviderMetrics>>> =
    Lazy::new(|| RwLock::new(HashMap::new()));

/// Record a request
pub fn record_request(provider: ProviderId, success: bool, latency_ms: u64, retries: u32) {
    let mut metrics = PROVIDER_METRICS.write();
    let m = metrics
        .entry(provider)
        .or_insert_with(ProviderMetrics::default);

    m.total_requests.fetch_add(1, Ordering::Relaxed);
    m.total_latency_ms.fetch_add(latency_ms, Ordering::Relaxed);
    m.retries.fetch_add(retries as u64, Ordering::Relaxed);

    if success {
        m.successful_requests.fetch_add(1, Ordering::Relaxed);
    } else {
        m.failed_requests.fetch_add(1, Ordering::Relaxed);
    }

    // Also update health
    update_health(provider, success, latency_ms, None);

    // Log metrics
    let total = m.total_requests.load(Ordering::Relaxed);
    let success_rate = if total > 0 {
        (m.successful_requests.load(Ordering::Relaxed) as f64 / total as f64) * 100.0
    } else {
        100.0
    };
    let avg_latency = if total > 0 {
        m.total_latency_ms.load(Ordering::Relaxed) / total
    } else {
        0
    };

    println!(
        "[METRICS] {} | requests: {} | success: {:.1}% | avg_latency: {}ms | retries: {}",
        provider.as_str(),
        total,
        success_rate,
        avg_latency,
        m.retries.load(Ordering::Relaxed)
    );
}

/// Provider metrics summary
#[derive(Debug, Serialize, Deserialize)]
pub struct MetricsSummary {
    pub provider: String,
    pub total_requests: u64,
    pub successful_requests: u64,
    pub failed_requests: u64,
    pub success_rate: f64,
    pub avg_latency_ms: u64,
    pub total_retries: u64,
}

/// Get metrics summary for a provider
pub fn get_metrics_summary(provider: ProviderId) -> MetricsSummary {
    let metrics = PROVIDER_METRICS.read();

    if let Some(m) = metrics.get(&provider) {
        let total = m.total_requests.load(Ordering::Relaxed);
        let successful = m.successful_requests.load(Ordering::Relaxed);
        let failed = m.failed_requests.load(Ordering::Relaxed);
        let latency = m.total_latency_ms.load(Ordering::Relaxed);
        let retries = m.retries.load(Ordering::Relaxed);

        MetricsSummary {
            provider: provider.as_str().to_string(),
            total_requests: total,
            successful_requests: successful,
            failed_requests: failed,
            success_rate: if total > 0 {
                (successful as f64 / total as f64) * 100.0
            } else {
                100.0
            },
            avg_latency_ms: if total > 0 { latency / total } else { 0 },
            total_retries: retries,
        }
    } else {
        MetricsSummary {
            provider: provider.as_str().to_string(),
            total_requests: 0,
            successful_requests: 0,
            failed_requests: 0,
            success_rate: 100.0,
            avg_latency_ms: 0,
            total_retries: 0,
        }
    }
}

// ============================================================================
// RETRY WITH BACKOFF
// ============================================================================

/// Calculate backoff delay for retry attempt
pub fn calculate_backoff(config: &ProviderConfig, attempt: u32) -> Duration {
    let delay_ms =
        (config.initial_backoff_ms as f64 * config.backoff_multiplier.powi(attempt as i32)) as u64;
    let capped = delay_ms.min(config.max_backoff_ms);

    // Add jitter (±10%)
    let jitter = (capped as f64 * 0.1 * (rand_simple() * 2.0 - 1.0)) as i64;
    let with_jitter = (capped as i64 + jitter).max(0) as u64;

    Duration::from_millis(with_jitter)
}

/// Simple pseudo-random for jitter
fn rand_simple() -> f64 {
    use std::time::SystemTime;
    let nanos = SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .subsec_nanos();
    (nanos as f64 % 1000.0) / 1000.0
}

/// Retry context for tracking retry state
#[derive(Clone, Debug)]
pub struct RetryContext {
    pub attempt: u32,
    pub max_retries: u32,
    pub provider: ProviderId,
    pub start_time: Instant,
}

impl RetryContext {
    pub fn new(provider: ProviderId) -> Self {
        let config = get_provider_config(provider);
        Self {
            attempt: 0,
            max_retries: config.max_retries,
            provider,
            start_time: Instant::now(),
        }
    }

    pub fn should_retry(&self, error: &str) -> bool {
        // Don't retry if max attempts reached
        if self.attempt >= self.max_retries {
            return false;
        }

        // Don't retry certain error types
        let non_retryable = [
            "invalid_api_key",
            "authentication_error",
            "invalid_request",
            "model_not_found",
            "context_length_exceeded",
        ];

        let error_lower = error.to_lowercase();
        for pattern in non_retryable {
            if error_lower.contains(pattern) {
                return false;
            }
        }

        // Retry other errors (rate limits, server errors, network issues)
        true
    }

    pub fn next_attempt(&mut self) -> u32 {
        self.attempt += 1;
        self.attempt
    }

    pub fn elapsed(&self) -> Duration {
        self.start_time.elapsed()
    }
}

// ============================================================================
// FALLBACK ROUTING
// ============================================================================

/// Fallback chain for providers
static FALLBACK_CHAINS: Lazy<HashMap<ProviderId, Vec<ProviderId>>> = Lazy::new(|| {
    let mut chains = HashMap::new();

    // OpenAI falls back to Anthropic
    chains.insert(ProviderId::OpenAI, vec![ProviderId::Anthropic]);

    // Anthropic falls back to OpenAI
    chains.insert(ProviderId::Anthropic, vec![ProviderId::OpenAI]);

    // Gemini falls back to OpenAI
    chains.insert(ProviderId::Gemini, vec![ProviderId::OpenAI]);

    // Mistral falls back to OpenAI
    chains.insert(ProviderId::Mistral, vec![ProviderId::OpenAI]);

    // Custom has no fallback
    chains.insert(ProviderId::Custom, vec![]);

    // Ollama has no fallback (local)
    chains.insert(ProviderId::Ollama, vec![]);

    chains
});

/// Get healthy fallback provider
pub fn get_fallback_provider(primary: ProviderId) -> Option<ProviderId> {
    if let Some(chain) = FALLBACK_CHAINS.get(&primary) {
        for fallback in chain {
            if circuit_allows_request(*fallback) {
                // Check if we have API key for this provider
                if has_api_key(*fallback) {
                    println!("[FALLBACK] {} -> {}", primary.as_str(), fallback.as_str());
                    return Some(*fallback);
                }
            }
        }
    }
    None
}

/// Get provider ordering (Primary -> Fallbacks) sorted by health and key availability
pub fn get_provider_order(primary: ProviderId) -> Vec<ProviderId> {
    let mut order = vec![primary];
    if let Some(chain) = FALLBACK_CHAINS.get(&primary) {
        for fallback in chain {
            if !order.contains(fallback) {
                order.push(*fallback);
            }
        }
    }
    // Filter by key availability and circuit health
    let filtered: Vec<ProviderId> = order
        .into_iter()
        .filter(|p| has_api_key(*p) && circuit_allows_request(*p))
        .collect();

    if filtered.is_empty() {
        vec![primary]
    } else {
        filtered
    }
}

/// Check if we have API key for provider
fn has_api_key(provider: ProviderId) -> bool {
    match provider {
        ProviderId::Ollama => true, // No key needed
        _ => crate::secrets::get_api_key(provider)
            .map(|k| !k.is_empty())
            .unwrap_or(false),
    }
}

// ============================================================================
// PUBLIC API
// ============================================================================

/// Pre-request check - returns error if provider is unhealthy
pub fn pre_request_check(provider: ProviderId) -> Result<(), String> {
    if !circuit_allows_request(provider) {
        return Err(format!(
            "Provider {} circuit is open (too many failures). Try again later.",
            provider.as_str()
        ));
    }
    Ok(())
}

/// Get timeout for provider
pub fn get_timeout(provider: ProviderId) -> Duration {
    let config = get_provider_config(provider);
    Duration::from_millis(config.timeout_ms)
}

// ============================================================================
// TESTS
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_circuit_breaker_opens() {
        let provider = ProviderId::Custom; // Use custom to avoid affecting others

        // Record failures
        for _ in 0..CIRCUIT_FAILURE_THRESHOLD {
            circuit_record_failure(provider);
        }

        assert_eq!(get_circuit_state(provider), CircuitState::Open);
    }

    #[test]
    fn test_backoff_calculation() {
        let config = ProviderConfig::default();

        let delay0 = calculate_backoff(&config, 0);
        let delay1 = calculate_backoff(&config, 1);
        let delay2 = calculate_backoff(&config, 2);

        // Each delay should be roughly double the previous (with jitter)
        assert!(delay1.as_millis() > delay0.as_millis());
        assert!(delay2.as_millis() > delay1.as_millis());
    }

    #[test]
    fn test_retry_context() {
        let mut ctx = RetryContext::new(ProviderId::OpenAI);

        assert!(ctx.should_retry("rate_limit_exceeded"));
        assert!(!ctx.should_retry("invalid_api_key"));

        ctx.next_attempt();
        ctx.next_attempt();
        ctx.next_attempt();

        assert!(!ctx.should_retry("any_error")); // Max retries reached
    }
}
