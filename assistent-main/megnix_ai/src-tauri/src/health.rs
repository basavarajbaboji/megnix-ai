// src-tauri/src/health.rs
// System Health & Healing Registry
// Tracks automated repairs and component status for user visibility

use chrono::{DateTime, Utc};
use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HealingSeverity {
    Info,
    Warning,
    Critical,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HealingEvent {
    pub id: String,
    pub timestamp: DateTime<Utc>,
    pub component: String,
    pub action: String,
    pub severity: HealingSeverity,
    pub details: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ComponentStatus {
    Healthy,
    Degraded,
    Unhealthy,
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemHealth {
    pub database: ComponentStatus,
    pub model_registry: ComponentStatus,
    pub provider_resilience: ComponentStatus,
    pub storage: ComponentStatus,
    pub last_update: DateTime<Utc>,
}

pub struct HealingRegistry {
    events: Vec<HealingEvent>,
    max_events: usize,
}

impl HealingRegistry {
    pub fn new(max_events: usize) -> Self {
        Self {
            events: Vec::with_capacity(max_events),
            max_events,
        }
    }

    pub fn log(&mut self, component: &str, action: &str, severity: HealingSeverity, details: &str) {
        let event = HealingEvent {
            id: uuid::Uuid::new_v4().to_string(),
            timestamp: Utc::now(),
            component: component.to_string(),
            action: action.to_string(),
            severity,
            details: details.to_string(),
        };

        if self.events.len() >= self.max_events {
            self.events.remove(0);
        }
        self.events.push(event);

        println!("[HEALING] {}: {} ({:?})", component, action, Utc::now());
    }

    pub fn get_recent_events(&self) -> Vec<HealingEvent> {
        let mut events = self.events.clone();
        events.reverse();
        events
    }
}

pub static HEALING_REGISTRY: Lazy<Arc<Mutex<HealingRegistry>>> =
    Lazy::new(|| Arc::new(Mutex::new(HealingRegistry::new(50))));

/// Log a healing event globally
pub fn log_healing(component: &str, action: &str, severity: HealingSeverity, details: &str) {
    if let Ok(mut registry) = HEALING_REGISTRY.lock() {
        registry.log(component, action, severity, details);
    }
}

/// Get the current system health status
pub fn get_health_status() -> SystemHealth {
    // This is a simplified check for now
    SystemHealth {
        database: ComponentStatus::Healthy, // TODO: Real checks
        model_registry: ComponentStatus::Healthy,
        provider_resilience: ComponentStatus::Healthy,
        storage: ComponentStatus::Healthy,
        last_update: Utc::now(),
    }
}
