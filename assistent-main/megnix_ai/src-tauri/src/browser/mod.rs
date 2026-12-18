// src-tauri/src/browser/mod.rs
// ── Browser Module ────────────────────────────────────────────────────
// PinchTab-powered browser runtime (replaced raw CDP)

pub mod actions;
pub mod bridge; // Default-browser extension bridge (text-only DOM snapshots + actions)
pub mod manager; // Server lifecycle (start/stop/restart/health)
pub mod pinchtab; // HTTP API client (navigate/snapshot/action) // High-level agentic actions (public API)

// Legacy CDP code archived for safety — remove after 2 stable releases
// See: src/browser/legacy/
