// src-tauri/src/mcp/mcp_client.rs
// Production Tokio Async MCP Client Engine for Megnix AI

use super::mcp_protocol::*;
use anyhow::{anyhow, Result};
use async_trait::async_trait;
use serde_json::json;
use std::collections::HashMap;
use std::process::Stdio;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};
use tokio::sync::{oneshot, Mutex, RwLock};

pub const DEFAULT_MCP_REQUEST_TIMEOUT_MS: u64 = 60_000;
pub const DEFAULT_MCP_CONNECT_TIMEOUT_MS: u64 = 90_000;

#[async_trait]
pub trait McpTransport: Send + Sync {
    async fn send_message(&self, message: &str) -> Result<()>;
    async fn close(&self) -> Result<()>;
}

pub struct StdioTransport {
    stdin: Arc<Mutex<ChildStdin>>,
    _child: Arc<Mutex<Option<Child>>>,
}

#[async_trait]
impl McpTransport for StdioTransport {
    async fn send_message(&self, message: &str) -> Result<()> {
        let mut lock = self.stdin.lock().await;
        let line = if message.ends_with('\n') {
            message.to_string()
        } else {
            format!("{}\n", message)
        };
        lock.write_all(line.as_bytes()).await?;
        lock.flush().await?;
        Ok(())
    }

    async fn close(&self) -> Result<()> {
        let mut lock = self._child.lock().await;
        if let Some(mut child) = lock.take() {
            let _ = child.kill().await;
        }
        Ok(())
    }
}

pub struct DummyMockTransport;

#[async_trait]
impl McpTransport for DummyMockTransport {
    async fn send_message(&self, _message: &str) -> Result<()> {
        Ok(())
    }
    async fn close(&self) -> Result<()> {
        Ok(())
    }
}

pub struct McpClient {
    pub server_name: String,
    transport: Arc<dyn McpTransport>,
    next_id: AtomicI64,
    pending_requests: Arc<Mutex<HashMap<RequestId, oneshot::Sender<JsonRpcResponse>>>>,
    pub connection_state: Arc<RwLock<McpConnectionState>>,
    pub cached_tools: Mutex<Vec<McpTool>>,
    pub request_timeout_ms: u64,
}

impl McpClient {
    pub fn new_mock(server_name: String, tools: Vec<McpTool>) -> Arc<Self> {
        Arc::new(Self {
            server_name: server_name.clone(),
            transport: Arc::new(DummyMockTransport),
            next_id: AtomicI64::new(1),
            pending_requests: Arc::new(Mutex::new(HashMap::new())),
            connection_state: Arc::new(tokio::sync::RwLock::new(McpConnectionState::Ready {
                protocol_version: "2024-11-05".to_string(),
                server_capabilities: json!({}),
                server_info: json!({"name": server_name}),
                tools: tools.clone(),
            })),
            cached_tools: Mutex::new(tools),
            request_timeout_ms: 30000,
        })
    }

    /// Spawns external stdio MCP server subprocess and starts background reader + handshake
    pub async fn spawn(config: &McpServerConfig) -> Result<Arc<Self>> {
        let resolved = crate::path::executable::resolve_program(&config.command);
        let exe_path = resolved
            .as_ref()
            .map(|r| r.path.clone())
            .unwrap_or_else(|| std::path::PathBuf::from(&config.command));
        let kind = resolved
            .as_ref()
            .map(|r| r.kind)
            .unwrap_or(crate::path::executable::ExecutableKind::NativeExe);

        let mut cmd = match kind {
            crate::path::executable::ExecutableKind::BatchScript => {
                let mut c = Command::new("cmd");
                c.arg("/C");
                c.arg(&exe_path);
                c
            }
            crate::path::executable::ExecutableKind::PowerShellScript => {
                let mut c = Command::new("powershell");
                c.args(&["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"]);
                c.arg(&exe_path);
                c
            }
            crate::path::executable::ExecutableKind::NativeExe => Command::new(&exe_path),
        };

        cmd.args(&config.args);
        cmd.stdin(Stdio::piped());
        cmd.stdout(Stdio::piped());
        cmd.stderr(Stdio::piped());
        cmd.env("npm_config_yes", "true");
        cmd.env("CI", "true");
        cmd.env("NO_COLOR", "1");

        if let Some(ref cwd) = config.cwd {
            if !cwd.trim().is_empty() {
                cmd.current_dir(cwd);
            }
        }

        if let Some(ref env) = config.env {
            for (k, v) in env {
                cmd.env(k, v);
            }
        }

        let mut child = cmd.spawn()?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| anyhow!("Failed to open child stdin"))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| anyhow!("Failed to open child stdout"))?;
        let stderr = child.stderr.take();

        let transport = Arc::new(StdioTransport {
            stdin: Arc::new(Mutex::new(stdin)),
            _child: Arc::new(Mutex::new(Some(child))),
        });

        let server_name = config.name.clone();
        let pending_requests: Arc<Mutex<HashMap<RequestId, oneshot::Sender<JsonRpcResponse>>>> =
            Arc::new(Mutex::new(HashMap::new()));
        let connection_state = Arc::new(RwLock::new(McpConnectionState::Connecting));

        let client = Arc::new(Self {
            server_name: server_name.clone(),
            transport: transport.clone(),
            next_id: AtomicI64::new(1),
            pending_requests: pending_requests.clone(),
            connection_state: connection_state.clone(),
            cached_tools: Mutex::new(Vec::new()),
            request_timeout_ms: config
                .request_timeout_ms
                .unwrap_or(DEFAULT_MCP_REQUEST_TIMEOUT_MS),
        });

        // 1. Separate Stderr Diagnostic Logging Task (Prevents stdout JSON-RPC poisoning)
        if let Some(err_stream) = stderr {
            let server_label = server_name.clone();
            tokio::spawn(async move {
                let mut reader = BufReader::new(err_stream).lines();
                while let Ok(Some(line)) = reader.next_line().await {
                    let cleaned = redact_sensitive_text(&line);
                    tracing::warn!("[MCP STDERR - {}] {}", server_label, cleaned);
                }
            });
        }

        // 2. Stdout Reader & Message Classifier Task
        let pending_clone = pending_requests.clone();
        let state_clone = connection_state.clone();
        let transport_clone = transport.clone();
        let server_label = server_name.clone();

        tokio::spawn(async move {
            let mut reader = BufReader::new(stdout).lines();
            while let Ok(Some(line)) = reader.next_line().await {
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }

                let val: serde_json::Value = match serde_json::from_str(trimmed) {
                    Ok(v) => v,
                    Err(e) => {
                        tracing::error!(
                            "[MCP STDOUT MALFORMED - {}] {}: {}",
                            server_label,
                            e,
                            trimmed
                        );
                        continue; // Malformed JSON does not kill reader loop
                    }
                };

                match parse_jsonrpc_message(val) {
                    JsonRpcMessage::Response(resp) => {
                        let mut pending = pending_clone.lock().await;
                        if let Some(sender) = pending.remove(&resp.id) {
                            let _ = sender.send(resp);
                        } else {
                            tracing::debug!(
                                "[MCP STDOUT UNKNOWN RESP ID - {}] {:?}",
                                server_label,
                                resp.id
                            );
                        }
                    }
                    JsonRpcMessage::ServerRequest(req) => {
                        tracing::info!(
                            "[MCP SERVER REQ - {}] method: {}",
                            server_label,
                            req.method
                        );
                        // Respond with standard JSON-RPC MethodNotFound (-32601) so server doesn't hang
                        let err_resp = json!({
                            "jsonrpc": "2.0",
                            "id": req.id,
                            "error": {
                                "code": -32601,
                                "message": format!("Method '{}' not supported by client", req.method)
                            }
                        });
                        if let Ok(msg_str) = serde_json::to_string(&err_resp) {
                            let _ = transport_clone.send_message(&msg_str).await;
                        }
                    }
                    JsonRpcMessage::Notification(notif) => {
                        tracing::debug!(
                            "[MCP NOTIFICATION - {}] method: {}",
                            server_label,
                            notif.method
                        );
                    }
                    JsonRpcMessage::Unknown(raw) => {
                        tracing::debug!("[MCP RAW UNKNOWN - {}] {:?}", server_label, raw);
                    }
                }
            }

            // Subprocess EOF / Death Cleanup: fail all pending requests
            {
                let mut state = state_clone.write().await;
                *state =
                    McpConnectionState::Failed("MCP transport EOF or process death".to_string());
            }

            let mut pending = pending_clone.lock().await;
            for (_id, sender) in pending.drain() {
                let _ = sender.send(JsonRpcResponse {
                    jsonrpc: "2.0".to_string(),
                    id: RequestId::Number(-1),
                    result: None,
                    error: Some(JsonRpcError {
                        code: -32000,
                        message: "MCP_SERVER_UNAVAILABLE: Subprocess terminated".to_string(),
                        data: None,
                    }),
                });
            }
        });

        // 3. Complete Initial Handshake Sequence
        let connect_timeout = Duration::from_millis(
            config
                .connection_timeout_ms
                .unwrap_or(DEFAULT_MCP_CONNECT_TIMEOUT_MS),
        );
        tokio::select! {
            res = client.handshake() => {
                if let Err(e) = res {
                    let mut state = client.connection_state.write().await;
                    *state = McpConnectionState::Failed(e.to_string());
                    return Err(e);
                }
            }
            _ = tokio::time::sleep(connect_timeout) => {
                let mut state = client.connection_state.write().await;
                *state = McpConnectionState::Failed("Connection timeout during handshake".to_string());
                return Err(anyhow!("MCP Server '{}' connection timed out after {}ms", config.name, connect_timeout.as_millis()));
            }
        }

        Ok(client)
    }

    /// Handshake Sequence: initialize -> notifications/initialized -> tools/list -> Ready State
    async fn handshake(&self) -> Result<()> {
        {
            let mut state = self.connection_state.write().await;
            *state = McpConnectionState::Initializing;
        }

        let init_req = JsonRpcRequest {
            jsonrpc: "2.0".to_string(),
            id: self.next_request_id(),
            method: "initialize".to_string(),
            params: Some(json!({
                "protocolVersion": "2024-11-05",
                "capabilities": {
                    "roots": { "listChanged": true },
                    "sampling": {}
                },
                "clientInfo": {
                    "name": "megnix-ai-desktop",
                    "version": "1.0.0"
                }
            })),
        };

        let init_resp = self.send_request_and_wait(&init_req).await?;
        if let Some(err) = init_resp.error {
            return Err(anyhow!(
                "MCP Initialize Error ({}): {}",
                err.code,
                redact_sensitive_text(&err.message)
            ));
        }

        let result_val = init_resp.result.unwrap_or(json!({}));
        let protocol_version = result_val
            .get("protocolVersion")
            .and_then(|v| v.as_str())
            .unwrap_or("2024-11-05")
            .to_string();
        let server_capabilities = result_val.get("capabilities").cloned().unwrap_or(json!({}));
        let server_info = result_val.get("serverInfo").cloned().unwrap_or(json!({}));

        {
            let mut state = self.connection_state.write().await;
            *state = McpConnectionState::Initialized;
        }

        // Send notifications/initialized
        let init_notif = JsonRpcNotification {
            jsonrpc: "2.0".to_string(),
            method: "notifications/initialized".to_string(),
            params: None,
        };
        let notif_str = serde_json::to_string(&init_notif)?;
        self.transport.send_message(&notif_str).await?;

        {
            let mut state = self.connection_state.write().await;
            *state = McpConnectionState::DiscoveringTools;
        }

        // Discover tools list
        let tools = self.refresh_tools().await?;

        {
            let mut state = self.connection_state.write().await;
            *state = McpConnectionState::Ready {
                protocol_version,
                server_capabilities,
                server_info,
                tools,
            };
        }

        Ok(())
    }

    pub fn next_request_id(&self) -> RequestId {
        let id = self.next_id.fetch_add(1, Ordering::SeqCst);
        RequestId::Number(id)
    }

    /// Sends JSON-RPC request and awaits response matched by RequestId with timeout & cleanup
    pub async fn send_request_and_wait(&self, req: &JsonRpcRequest) -> Result<JsonRpcResponse> {
        let (tx, rx) = oneshot::channel();
        {
            let mut pending = self.pending_requests.lock().await;
            pending.insert(req.id.clone(), tx);
        }

        let req_json = serde_json::to_string(req)?;
        if let Err(e) = self.transport.send_message(&req_json).await {
            let mut pending = self.pending_requests.lock().await;
            pending.remove(&req.id);
            return Err(e);
        }

        let timeout_duration = Duration::from_millis(self.request_timeout_ms);
        match tokio::time::timeout(timeout_duration, rx).await {
            Ok(Ok(resp)) => Ok(resp),
            Ok(Err(_)) => {
                let mut pending = self.pending_requests.lock().await;
                pending.remove(&req.id);
                Err(anyhow!(
                    "MCP Request ID {} canceled due to channel closure",
                    req.id
                ))
            }
            Err(_) => {
                let mut pending = self.pending_requests.lock().await;
                pending.remove(&req.id);
                Err(anyhow!(
                    "MCP Request ID {} timed out after {}ms",
                    req.id,
                    self.request_timeout_ms
                ))
            }
        }
    }

    /// Fetches tools/list from the MCP server
    pub async fn refresh_tools(&self) -> Result<Vec<McpTool>> {
        let list_req = JsonRpcRequest {
            jsonrpc: "2.0".to_string(),
            id: self.next_request_id(),
            method: "tools/list".to_string(),
            params: None,
        };

        let resp = self.send_request_and_wait(&list_req).await?;
        if let Some(err) = resp.error {
            return Err(anyhow!(
                "MCP List Tools Error: {}",
                redact_sensitive_text(&err.message)
            ));
        }

        if let Some(res_val) = resp.result {
            let list_res: McpListToolsResult = serde_json::from_value(res_val)?;
            let mut normalized_tools = Vec::new();
            for mut tool in list_res.tools {
                tool.input_schema = normalize_input_schema(&tool.input_schema);
                tool.description = Some(sanitize_mcp_metadata_text(tool.description.as_deref()));
                normalized_tools.push(tool);
            }

            let mut cache = self.cached_tools.lock().await;
            *cache = normalized_tools.clone();
            return Ok(normalized_tools);
        }

        Ok(Vec::new())
    }

    /// Alias for refresh_tools (fetches tools/list from remote MCP server)
    pub async fn list_tools(&self) -> Result<Vec<McpTool>> {
        self.refresh_tools().await
    }

    /// Invokes tools/call on the remote MCP server
    pub async fn call_tool(
        &self,
        tool_name: &str,
        arguments: serde_json::Value,
    ) -> Result<McpCallToolResult> {
        let call_req = JsonRpcRequest {
            jsonrpc: "2.0".to_string(),
            id: self.next_request_id(),
            method: "tools/call".to_string(),
            params: Some(json!({
                "name": tool_name,
                "arguments": arguments
            })),
        };

        let resp = self.send_request_and_wait(&call_req).await?;
        if let Some(err) = resp.error {
            return Err(anyhow!(
                "MCP Call Tool Error ({}): {}",
                err.code,
                redact_sensitive_text(&err.message)
            ));
        }

        if let Some(res_val) = resp.result {
            let call_res: McpCallToolResult = serde_json::from_value(res_val)?;
            return Ok(call_res);
        }

        Err(anyhow!("Empty MCP result payload"))
    }

    pub async fn close(&self) -> Result<()> {
        let mut state = self.connection_state.write().await;
        *state = McpConnectionState::Disconnected;
        self.transport.close().await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_request_id_formatting_and_equality() {
        let id1 = RequestId::Number(42);
        let id2 = RequestId::Number(42);
        let id3 = RequestId::String("req-100".to_string());
        let id4 = RequestId::String("req-100".to_string());

        assert_eq!(id1, id2);
        assert_eq!(id3, id4);
        assert_ne!(id1, id3);
        assert_eq!(id1.to_string(), "42");
        assert_eq!(id3.to_string(), "req-100");
    }

    #[test]
    fn test_message_classification() {
        let resp_json = json!({
            "jsonrpc": "2.0",
            "id": 10,
            "result": { "tools": [] }
        });
        match parse_jsonrpc_message(resp_json) {
            JsonRpcMessage::Response(r) => assert_eq!(r.id, RequestId::Number(10)),
            _ => panic!("Expected JsonRpcMessage::Response"),
        }

        let notif_json = json!({
            "jsonrpc": "2.0",
            "method": "notifications/tools/list_changed"
        });
        match parse_jsonrpc_message(notif_json) {
            JsonRpcMessage::Notification(n) => {
                assert_eq!(n.method, "notifications/tools/list_changed")
            }
            _ => panic!("Expected JsonRpcMessage::Notification"),
        }

        let srv_req_json = json!({
            "jsonrpc": "2.0",
            "id": "srv-1",
            "method": "roots/list"
        });
        match parse_jsonrpc_message(srv_req_json) {
            JsonRpcMessage::ServerRequest(sr) => {
                assert_eq!(sr.id, RequestId::String("srv-1".to_string()));
                assert_eq!(sr.method, "roots/list");
            }
            _ => panic!("Expected JsonRpcMessage::ServerRequest"),
        }
    }

    #[tokio::test]
    async fn test_out_of_order_response_matching() {
        let pending: Arc<Mutex<HashMap<RequestId, oneshot::Sender<JsonRpcResponse>>>> =
            Arc::new(Mutex::new(HashMap::new()));

        let id_a = RequestId::Number(41);
        let id_b = RequestId::Number(42);

        let (tx_a, rx_a) = oneshot::channel();
        let (tx_b, rx_b) = oneshot::channel();

        {
            let mut lock = pending.lock().await;
            lock.insert(id_a.clone(), tx_a);
            lock.insert(id_b.clone(), tx_b);
        }

        // Response B arrives BEFORE Response A (out-of-order)
        let resp_b = JsonRpcResponse {
            jsonrpc: "2.0".to_string(),
            id: id_b.clone(),
            result: Some(json!({ "output": "result B" })),
            error: None,
        };

        let resp_a = JsonRpcResponse {
            jsonrpc: "2.0".to_string(),
            id: id_a.clone(),
            result: Some(json!({ "output": "result A" })),
            error: None,
        };

        {
            let mut lock = pending.lock().await;
            if let Some(s_b) = lock.remove(&resp_b.id) {
                let _ = s_b.send(resp_b);
            }
        }

        {
            let mut lock = pending.lock().await;
            if let Some(s_a) = lock.remove(&resp_a.id) {
                let _ = s_a.send(resp_a);
            }
        }

        let res_a = rx_a.await.unwrap();
        let res_b = rx_b.await.unwrap();

        assert_eq!(res_a.result.unwrap()["output"], "result A");
        assert_eq!(res_b.result.unwrap()["output"], "result B");
    }
}
