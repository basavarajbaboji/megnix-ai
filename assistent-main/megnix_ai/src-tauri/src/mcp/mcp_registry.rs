// src-tauri/src/mcp/mcp_registry.rs
// MCP Server Configuration & Subprocess Manager for Megnix AI

use super::mcp_client::McpClient;
use super::mcp_protocol::{
    normalize_input_schema, redact_sensitive_text, sanitize_mcp_metadata_text, McpServerConfig,
    McpTool,
};
use anyhow::{anyhow, Result};
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

pub const MAX_MCP_DESCRIPTORS: usize = 128;
pub const MAX_MCP_CATALOG_BYTES: usize = 10 * 1024 * 1024;
pub const MAX_MCP_DESCRIPTION_CHARS: usize = 1_024;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ToolRoute {
    pub server: String,
    pub tool: String,
}

pub struct McpRegistry {
    servers: RwLock<HashMap<String, Arc<McpClient>>>,
    configs: RwLock<Vec<McpServerConfig>>,
    tool_routes: RwLock<HashMap<String, ToolRoute>>,
}

fn glob_matches(pattern: &str, text: &str) -> bool {
    let pat = pattern.trim();
    if pat == "*" {
        return true;
    }
    if let Some(prefix) = pat.strip_suffix('*') {
        return text.starts_with(prefix);
    }
    if let Some(suffix) = pat.strip_prefix('*') {
        return text.ends_with(suffix);
    }
    pat.eq_ignore_ascii_case(text)
}

fn should_expose_tool(config: &McpServerConfig, tool_name: &str) -> bool {
    if let Some(ref filter) = config.tool_filter {
        if !filter.include.is_empty() {
            let matches_inc = filter.include.iter().any(|p| glob_matches(p, tool_name));
            if !matches_inc {
                return false;
            }
        }
        if !filter.exclude.is_empty() {
            let matches_exc = filter.exclude.iter().any(|p| glob_matches(p, tool_name));
            if matches_exc {
                return false;
            }
        }
    }
    true
}

impl McpRegistry {
    pub fn new() -> Self {
        Self {
            servers: RwLock::new(HashMap::new()),
            configs: RwLock::new(Vec::new()),
            tool_routes: RwLock::new(HashMap::new()),
        }
    }

    pub fn get_tool_route(&self, scoped_name: &str) -> Option<ToolRoute> {
        let map = self.tool_routes.read();
        map.get(scoped_name).cloned()
    }

    pub async fn call_mcp_tool_by_route(
        &self,
        route: &ToolRoute,
        arguments: serde_json::Value,
    ) -> Result<String> {
        self.call_mcp_tool(&format!("mcp__{}__{}", route.server, route.tool), arguments)
            .await
    }

    /// Register and start an external MCP server subprocess
    pub async fn register_server(&self, config: McpServerConfig) -> Result<()> {
        if !config.enabled {
            return Ok(());
        }

        let name = config.name.clone();
        let client = McpClient::spawn(&config).await?;

        // Populate tool routes
        if let Ok(tools) = client.list_tools().await {
            let mut tr_lock = self.tool_routes.write();
            for tool in tools {
                let scoped = format!("mcp__{}__{}", name, tool.name);
                tr_lock.insert(
                    scoped,
                    ToolRoute {
                        server: name.clone(),
                        tool: tool.name.clone(),
                    },
                );
            }
        }

        {
            let mut s_lock = self.servers.write();
            s_lock.insert(name.clone(), client);
        }

        {
            let mut c_lock = self.configs.write();
            c_lock.retain(|c| c.name != name);
            c_lock.push(config);
        }

        tracing::info!(
            "[MCP REGISTRY] Registered & initialized MCP server: {}",
            name
        );
        Ok(())
    }

    /// Remove and close an active MCP server
    pub async fn remove_server(&self, name: &str) -> Result<()> {
        let client = {
            let mut s_lock = self.servers.write();
            s_lock.remove(name)
        };

        {
            let mut c_lock = self.configs.write();
            c_lock.retain(|c| c.name != name);
        }

        if let Some(c) = client {
            let _ = c.close().await;
        }

        tracing::info!("[MCP REGISTRY] Removed and closed MCP server: {}", name);
        Ok(())
    }

    /// List all active MCP tools across all registered servers with tool filtering & catalog budgeting
    pub async fn list_all_mcp_tools(&self) -> Vec<(String, McpTool)> {
        let mut all_tools = Vec::new();
        let (clients, configs_map) = {
            let s_lock = self.servers.read();
            let c_lock = self.configs.read();
            let cfg_map: HashMap<String, McpServerConfig> =
                c_lock.iter().map(|c| (c.name.clone(), c.clone())).collect();
            (s_lock.values().cloned().collect::<Vec<_>>(), cfg_map)
        };

        let mut used_names = HashSet::new();
        let mut catalog_bytes = 0usize;

        for client in clients {
            let server_cfg = configs_map.get(&client.server_name);
            let tools = client.cached_tools.lock().await.clone();

            for mut tool in tools {
                let raw_name = tool.name.trim();
                if raw_name.is_empty() {
                    continue;
                }

                if let Some(cfg) = server_cfg {
                    if !should_expose_tool(cfg, raw_name) {
                        continue;
                    }
                }

                // Sanitize and cap tool description
                let raw_desc = tool.description.as_deref().unwrap_or(raw_name);
                let mut clean_desc = sanitize_mcp_metadata_text(Some(raw_desc));
                if clean_desc.chars().count() > MAX_MCP_DESCRIPTION_CHARS {
                    clean_desc = clean_desc.chars().take(MAX_MCP_DESCRIPTION_CHARS).collect();
                }
                tool.description = Some(clean_desc);
                tool.input_schema = normalize_input_schema(&tool.input_schema);

                // Deterministic tool scoping & suffix resolution
                let base_scoped_name = format!("mcp__{}__{}", client.server_name, raw_name);
                let mut scoped_name = base_scoped_name.clone();
                let mut suffix_idx = 1;
                while used_names.contains(&scoped_name) {
                    suffix_idx += 1;
                    scoped_name = format!("{}_{}", base_scoped_name, suffix_idx);
                }
                used_names.insert(scoped_name.clone());

                let descriptor_bytes = serde_json::to_vec(&tool).map(|b| b.len()).unwrap_or(0);
                if catalog_bytes + descriptor_bytes > MAX_MCP_CATALOG_BYTES {
                    tracing::warn!("[MCP REGISTRY] Catalog byte limit reached (10MB)");
                    break;
                }

                all_tools.push((scoped_name, tool));
                catalog_bytes += descriptor_bytes;

                if all_tools.len() >= MAX_MCP_DESCRIPTORS {
                    tracing::warn!("[MCP REGISTRY] Catalog max descriptor limit reached (128)");
                    break;
                }
            }

            if all_tools.len() >= MAX_MCP_DESCRIPTORS {
                break;
            }
        }

        all_tools
    }

    /// Dynamically filters MCP tools based on user prompt relevance (Multi-Signal Weighted Scorer)
    /// Prevents generic verbs (read, write) from causing false positive server matches.
    pub async fn filter_relevant_mcp_tools(&self, query: &str) -> Vec<(String, McpTool)> {
        let all_tools = self.list_all_mcp_tools().await;
        if all_tools.len() <= 15 || query.trim().is_empty() {
            return all_tools;
        }

        let query_lower = query.to_lowercase();
        let terms: Vec<&str> = query_lower
            .split_whitespace()
            .map(|t| t.trim_matches(|c: char| !c.is_alphanumeric()))
            .filter(|t| t.len() >= 2)
            .collect();

        if terms.is_empty() {
            return all_tools.into_iter().take(15).collect();
        }

        let weak_verbs = [
            "read", "write", "get", "search", "list", "run", "execute", "query", "find", "fetch",
            "open",
        ];
        let domain_categories: &[(&str, &[&str])] = &[
            (
                "design",
                &[
                    "canvas",
                    "component",
                    "layout",
                    "figma",
                    "penpot",
                    "vector",
                    "sketch",
                    "frame",
                    "node",
                ],
            ),
            (
                "source_control",
                &[
                    "repo",
                    "repository",
                    "commit",
                    "pull",
                    "github",
                    "gitlab",
                    "git",
                    "issue",
                    "branch",
                ],
            ),
            (
                "database",
                &[
                    "table", "sql", "postgres", "sqlite", "mysql", "database", "schema", "record",
                ],
            ),
            (
                "filesystem",
                &[
                    "file",
                    "folder",
                    "directory",
                    "path",
                    "disk",
                    "workspace",
                    "allowed_directories",
                ],
            ),
            (
                "communication",
                &[
                    "message", "inbox", "email", "mail", "gmail", "outlook", "slack", "chat",
                ],
            ),
        ];

        let mut scored_tools = Vec::new();
        for (scoped_name, tool) in all_tools {
            let mut score = 0i32;
            let scoped_lower = scoped_name.to_lowercase();
            let raw_tool_lower = tool.name.to_lowercase();
            let desc_lower = tool.description.as_deref().unwrap_or("").to_lowercase();

            // 1. Strong Signal (+20 pts): Normalized server name, tool name, or exact token match
            for term in &terms {
                if scoped_lower.contains(term) || raw_tool_lower.contains(term) {
                    if !weak_verbs.contains(term) {
                        score += 20;
                    } else {
                        score += 2; // Weak verb match gets minimal points
                    }
                }
            }

            // 2. Medium Signal (+10 pts): Category & Domain Capability Keyword Synergy
            for (cat_name, cat_keywords) in domain_categories {
                let matches_query_cat = terms
                    .iter()
                    .any(|t| cat_keywords.contains(t) || *t == *cat_name);
                let matches_tool_cat = cat_keywords
                    .iter()
                    .any(|k| scoped_lower.contains(k) || desc_lower.contains(k));
                if matches_query_cat && matches_tool_cat {
                    score += 10;
                }
            }

            // 3. Description Token Match (+5 pts for non-verbs)
            for term in &terms {
                if desc_lower.contains(term) {
                    if weak_verbs.contains(term) {
                        score += 1;
                    } else {
                        score += 5;
                    }
                }
            }

            if score > 0 {
                scored_tools.push((score, scoped_name, tool));
            }
        }

        if scored_tools.is_empty() {
            // Fallback: return top 15 default tools if no keyword matches
            return self
                .list_all_mcp_tools()
                .await
                .into_iter()
                .take(15)
                .collect();
        }

        // Sort descending by score
        scored_tools.sort_by(|a, b| b.0.cmp(&a.0));
        scored_tools
            .into_iter()
            .take(20)
            .map(|(_, scoped, tool)| (scoped, tool))
            .collect()
    }

    /// Execute a tool call targeted at an active MCP server with rich content formatting
    pub async fn call_mcp_tool(
        &self,
        scoped_tool_name: &str,
        arguments: serde_json::Value,
    ) -> Result<String> {
        let parts: Vec<&str> = scoped_tool_name.split("__").collect();
        if parts.len() < 3 || parts[0] != "mcp" {
            return Err(anyhow!("Invalid MCP tool format: {}", scoped_tool_name));
        }

        let server_name = parts[1];
        let raw_tool_name = parts[2..].join("__");

        let client = {
            let lock = self.servers.read();
            let direct = lock.get(server_name).cloned();
            if direct.is_some() {
                direct
            } else {
                let target = server_name
                    .to_lowercase()
                    .replace(' ', "_")
                    .replace('-', "_");
                lock.iter()
                    .find(|(k, _)| {
                        let k_norm = k.to_lowercase().replace(' ', "_").replace('-', "_");
                        k.to_lowercase() == server_name.to_lowercase() || k_norm == target
                    })
                    .map(|(_, c)| c.clone())
            }
        };

        let client = match client {
            Some(c) => c,
            None => {
                // Auto-reconnect fallback: find matching config and attempt on-demand spawn
                let target = server_name
                    .to_lowercase()
                    .replace(' ', "_")
                    .replace('-', "_");
                let cfg = {
                    let c_lock = self.configs.read();
                    c_lock
                        .iter()
                        .find(|c| {
                            let c_norm = c.name.to_lowercase().replace(' ', "_").replace('-', "_");
                            c.name.to_lowercase() == server_name.to_lowercase() || c_norm == target
                        })
                        .cloned()
                };

                if let Some(c_cfg) = cfg {
                    tracing::info!(
                        "[MCP REGISTRY] Auto-connecting offline server on-demand: {}",
                        c_cfg.name
                    );
                    let new_client = McpClient::spawn(&c_cfg).await?;
                    {
                        let mut s_lock = self.servers.write();
                        s_lock.insert(c_cfg.name.clone(), new_client.clone());
                    }
                    new_client
                } else {
                    return Err(anyhow!("MCP Server '{}' not found or offline", server_name));
                }
            }
        };

        // Flexible tool name matching fallback
        let target_tool_name = {
            let cached = client.cached_tools.lock().await;
            if cached.iter().any(|t| t.name == raw_tool_name) {
                raw_tool_name.clone()
            } else {
                let raw_lower = raw_tool_name.to_lowercase();
                cached
                    .iter()
                    .find(|t| {
                        t.name.to_lowercase() == raw_lower
                            || t.name.to_lowercase().contains(&raw_lower)
                    })
                    .map(|t| t.name.clone())
                    .unwrap_or(raw_tool_name.clone())
            }
        };

        let result = client.call_tool(&target_tool_name, arguments).await?;
        let mut output_parts = Vec::new();

        if result.is_error.unwrap_or(false) {
            output_parts.push("[MCP TOOL EXECUTION ERROR]".to_string());
        }

        for item in &result.content {
            match item.item_type.as_str() {
                "text" => {
                    if let Some(ref txt) = item.text {
                        output_parts.push(redact_sensitive_text(txt));
                    }
                }
                "image" => {
                    if let Some(ref b64) = item.data {
                        let mime = item.mime_type.as_deref().unwrap_or("image/png");
                        output_parts
                            .push(format!("![MCP Output Image](data:{};base64,{})", mime, b64));
                    }
                }
                "resource" => {
                    if let Some(ref txt) = item.text {
                        output_parts.push(redact_sensitive_text(txt));
                    }
                }
                _ => {
                    if let Some(ref txt) = item.text {
                        output_parts.push(redact_sensitive_text(txt));
                    }
                }
            }
        }

        let final_text = output_parts.join("\n");
        if final_text.trim().is_empty() {
            Ok("[Tool executed successfully with empty result payload]".to_string())
        } else {
            Ok(final_text)
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LiveMcpStoreItem {
    pub id: String,
    pub name: String,
    pub category: String,
    pub description: String,
    pub command: String,
    pub args: Vec<String>,
}

/// Dynamic Real-Time Ecosystem Live Search Engine in Rust (Bypasses Browser CSP/CORS restrictions)
pub async fn search_live_mcp_registry(query: String) -> Result<Vec<LiveMcpStoreItem>> {
    if query.trim().len() < 2 {
        return Ok(Vec::new());
    }

    let q = query.trim();
    let client = reqwest::Client::builder()
        .user_agent("MegnixAI-MCPStore/1.0")
        .timeout(std::time::Duration::from_secs(5))
        .build()?;

    let npm_url = format!(
        "https://registry.npmjs.org/-/v1/search?text=mcp+{}&size=25",
        urlencoding::encode(q)
    );
    let mut results = Vec::new();

    if let Ok(res) = client.get(&npm_url).send().await {
        if let Ok(json_val) = res.json::<serde_json::Value>().await {
            if let Some(objects) = json_val.get("objects").and_then(|o| o.as_array()) {
                for obj in objects {
                    if let Some(pkg) = obj.get("package") {
                        let pkg_name = pkg.get("name").and_then(|n| n.as_str()).unwrap_or("");
                        if pkg_name.is_empty() {
                            continue;
                        }

                        let desc = pkg
                            .get("description")
                            .and_then(|d| d.as_str())
                            .unwrap_or("Dynamic npm MCP server package.");
                        let clean_title = pkg_name
                            .replace("@modelcontextprotocol/server-", "")
                            .replace("mcp-server-", "")
                            .replace("-mcp-server", "")
                            .replace("-mcp", "")
                            .replace('-', " ");

                        let title = clean_title
                            .split_whitespace()
                            .map(|w| {
                                let mut c = w.chars();
                                match c.next() {
                                    None => String::new(),
                                    Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
                                }
                            })
                            .collect::<Vec<_>>()
                            .join(" ");

                        results.push(LiveMcpStoreItem {
                            id: pkg_name.to_lowercase().replace('/', "-").replace('@', ""),
                            name: if title.is_empty() {
                                pkg_name.to_string()
                            } else {
                                title
                            },
                            category: "npm Dynamic MCP".to_string(),
                            description: desc.to_string(),
                            command: "npx".to_string(),
                            args: vec!["-y".to_string(), pkg_name.to_string()],
                        });
                    }
                }
            }
        }
    }

    Ok(results)
}

/// Native Rust Live MCP Registry Sync (Fetches official registry & GitHub awesome list over HTTP in Rust)
pub async fn sync_live_mcp_registry() -> Result<Vec<LiveMcpStoreItem>> {
    let client = reqwest::Client::builder()
        .user_agent("MegnixAI-MCPStore/1.0")
        .timeout(std::time::Duration::from_secs(6))
        .build()?;

    let mut results = Vec::new();
    let endpoints = [
        "https://registry.modelcontextprotocol.io/v1/servers",
        "https://raw.githubusercontent.com/punkpeye/awesome-mcp-servers/main/mcp_servers.json",
    ];

    for endpoint in endpoints {
        if let Ok(res) = client.get(endpoint).send().await {
            if let Ok(json_val) = res.json::<serde_json::Value>().await {
                let items = json_val
                    .as_array()
                    .or_else(|| json_val.get("servers").and_then(|s| s.as_array()))
                    .or_else(|| json_val.get("data").and_then(|d| d.as_array()));

                if let Some(arr) = items {
                    for s in arr {
                        let name = s.get("name").and_then(|v| v.as_str()).unwrap_or("");
                        if name.is_empty() {
                            continue;
                        }

                        let id = name
                            .to_lowercase()
                            .replace('/', "-")
                            .replace('@', "")
                            .replace(' ', "-");
                        let desc = s
                            .get("description")
                            .and_then(|v| v.as_str())
                            .unwrap_or("Community MCP Server");
                        let cat = s
                            .get("category")
                            .and_then(|v| v.as_str())
                            .unwrap_or("Community MCP");
                        let pkg = s
                            .get("package")
                            .or_else(|| s.get("npmPackage"))
                            .and_then(|v| v.as_str())
                            .unwrap_or(name);

                        results.push(LiveMcpStoreItem {
                            id,
                            name: name.to_string(),
                            category: cat.to_string(),
                            description: desc.to_string(),
                            command: "npx".to_string(),
                            args: vec!["-y".to_string(), pkg.to_string()],
                        });
                    }
                    if !results.is_empty() {
                        break;
                    }
                }
            }
        }
    }

    Ok(results)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mcp::mcp_client::McpTransport;
    use crate::mcp::mcp_protocol::McpConnectionState;
    use async_trait::async_trait;
    use serde_json::json;

    #[tokio::test]
    async fn test_weighted_scorer_gmail_vs_filesystem() {
        let registry = McpRegistry::new();

        let gmail_tool = McpTool {
            name: "read_messages".to_string(),
            description: Some("Read user email messages from Gmail inbox".to_string()),
            input_schema: json!({"type": "object"}),
        };

        let fs_tool = McpTool {
            name: "read_file".to_string(),
            description: Some("Read contents of a file on local filesystem".to_string()),
            input_schema: json!({"type": "object"}),
        };

        let mut servers = registry.servers.write();

        let gmail_client = McpClient::new_mock("Gmail".to_string(), vec![gmail_tool]);
        let fs_client = McpClient::new_mock("Filesystem".to_string(), vec![fs_tool]);

        servers.insert("Gmail".to_string(), gmail_client);
        servers.insert("Filesystem".to_string(), fs_client);
        drop(servers);

        let filtered = registry
            .filter_relevant_mcp_tools("Read my Gmail messages")
            .await;
        assert!(!filtered.is_empty());
        let top_tool = &filtered[0];
        assert!(top_tool.0.contains("Gmail") || top_tool.1.name == "read_messages");
    }
}
