// src-tauri/src/mcp/mcp_protocol.rs
// Model Context Protocol (MCP) Specification Types & Utilities

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(untagged)]
pub enum RequestId {
    Number(i64),
    String(String),
}

impl fmt::Display for RequestId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RequestId::Number(n) => write!(f, "{}", n),
            RequestId::String(s) => write!(f, "{}", s),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JsonRpcRequest {
    pub jsonrpc: String,
    pub id: RequestId,
    pub method: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub params: Option<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JsonRpcNotification {
    pub jsonrpc: String,
    pub method: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub params: Option<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JsonRpcServerRequest {
    pub jsonrpc: String,
    pub id: RequestId,
    pub method: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub params: Option<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JsonRpcResponse {
    pub jsonrpc: String,
    pub id: RequestId,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<JsonRpcError>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JsonRpcError {
    pub code: i64,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
}

#[derive(Debug, Clone)]
pub enum JsonRpcMessage {
    Response(JsonRpcResponse),
    Notification(JsonRpcNotification),
    ServerRequest(JsonRpcServerRequest),
    Unknown(Value),
}

pub fn parse_jsonrpc_message(val: Value) -> JsonRpcMessage {
    if let Ok(resp) = serde_json::from_value::<JsonRpcResponse>(val.clone()) {
        if resp.result.is_some() || resp.error.is_some() {
            return JsonRpcMessage::Response(resp);
        }
    }

    if let Ok(req) = serde_json::from_value::<JsonRpcServerRequest>(val.clone()) {
        if !req.method.is_empty() {
            return JsonRpcMessage::ServerRequest(req);
        }
    }

    if let Ok(notif) = serde_json::from_value::<JsonRpcNotification>(val.clone()) {
        if !notif.method.is_empty() {
            return JsonRpcMessage::Notification(notif);
        }
    }

    JsonRpcMessage::Unknown(val)
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum McpTransportType {
    Stdio,
    Sse,
    StreamableHttp,
}

impl Default for McpTransportType {
    fn default() -> Self {
        McpTransportType::Stdio
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct McpServerToolFilterConfig {
    #[serde(default)]
    pub include: Vec<String>,
    #[serde(default)]
    pub exclude: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpServerConfig {
    pub name: String,
    #[serde(default)]
    pub transport: McpTransportType,
    #[serde(default)]
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: Option<HashMap<String, String>>,
    #[serde(default)]
    pub cwd: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub headers: Option<HashMap<String, String>>,
    #[serde(default)]
    pub connection_timeout_ms: Option<u64>,
    #[serde(default)]
    pub request_timeout_ms: Option<u64>,
    #[serde(default)]
    pub tool_filter: Option<McpServerToolFilterConfig>,
    #[serde(default = "default_enabled")]
    pub enabled: bool,
}

fn default_enabled() -> bool {
    true
}

#[derive(Debug, Clone)]
pub enum McpConnectionState {
    Disconnected,
    Connecting,
    Initializing,
    Initialized,
    DiscoveringTools,
    Ready {
        protocol_version: String,
        server_capabilities: Value,
        server_info: Value,
        tools: Vec<McpTool>,
    },
    Failed(String),
}

// MCP Specific Payloads

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpTool {
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(rename = "inputSchema")]
    pub input_schema: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpListToolsResult {
    #[serde(default)]
    pub tools: Vec<McpTool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpContentItem {
    #[serde(rename = "type")]
    pub item_type: String, // "text" | "image" | "resource"
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<String>,
    #[serde(rename = "mimeType", skip_serializing_if = "Option::is_none")]
    pub mime_type: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpCallToolResult {
    #[serde(default)]
    pub content: Vec<McpContentItem>,
    #[serde(default, rename = "isError")]
    pub is_error: Option<bool>,
}

// Utility Helper Functions

pub fn normalize_input_schema(val: &Value) -> Value {
    if val.is_object() {
        val.clone()
    } else {
        json!({
            "type": "object",
            "properties": {},
            "additionalProperties": true
        })
    }
}

pub fn sanitize_mcp_metadata_text(text: Option<&str>) -> String {
    let raw = text.unwrap_or("");
    raw.chars()
        .filter(|c| !c.is_control() || *c == '\n' || *c == '\t')
        .collect::<String>()
        .trim()
        .to_string()
}

pub fn redact_sensitive_text(text: &str) -> String {
    let mut cleaned = text.to_string();
    let keywords = ["bearer ", "token=", "password=", "secret="];
    for kw in &keywords {
        if let Some(idx) = cleaned.to_lowercase().find(kw) {
            let start = idx + kw.len();
            let mut end = (start + 20).min(cleaned.len());
            while end < cleaned.len() && !cleaned.is_char_boundary(end) {
                end += 1;
            }
            cleaned.replace_range(start..end, "[REDACTED]");
        }
    }
    cleaned
}
