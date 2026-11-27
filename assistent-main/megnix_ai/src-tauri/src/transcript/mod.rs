// src-tauri/src/transcript/mod.rs
// Dual-Ledger Transcript Engine: Canonical Step & Schema Definitions

pub mod engine;

pub use engine::TranscriptEngine;

use serde::{Deserialize, Serialize};

/// Source origin of the transcript step
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum StepSource {
    User,
    Model,
    System,
    Tool,
}

/// Precise structural type of the transcript step
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum StepType {
    UserInput,
    PlannerResponse,
    ToolExecution,
    EphemeralMessage,
    Observation,
    RunCommand,
    ViewFile,
    EditFile,
    ListDirectory,
    GrepSearch,
    WebSearch,
    Custom(String),
}

/// Lifecycle status of the transcript step
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum StepStatus {
    Pending,
    Running,
    Done,
    Error,
    Cancelled,
}

/// A structured tool call invocation emitted by the AI model
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolCallEntry {
    pub name: String,
    pub args: serde_json::Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_action: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_summary: Option<String>,
}

/// Single canonical entry in the Dual-Ledger transcript
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TranscriptEntry {
    pub step_index: u64,
    #[serde(default)]
    pub session_id: String,
    pub source: StepSource,
    pub step_type: StepType,
    pub status: StepStatus,
    pub created_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thinking: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_calls: Option<Vec<ToolCallEntry>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_truncated: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub truncated_fields: Option<Vec<String>>,
}

impl TranscriptEntry {
    /// Format current UTC time as ISO-8601 string
    pub fn now_iso() -> String {
        chrono::Utc::now().to_rfc3339()
    }
}
