// src-tauri/src/telemetry/mod.rs
pub mod dashboard;
pub mod metrics;
pub mod snapshots;
pub mod timings;
pub mod tracing;

pub use dashboard::DashboardBatcher;
pub use metrics::{RuntimeMetrics, TelemetryController};
pub use snapshots::TelemetrySnapshot;
pub use timings::TimingScope;
pub use tracing::TraceScope;

pub mod system;
