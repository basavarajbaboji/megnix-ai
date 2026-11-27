use megnix_ai_lib::mcp::mcp_client::McpClient;
use megnix_ai_lib::mcp::mcp_protocol::{McpConnectionState, McpServerConfig, McpTransportType};
use megnix_ai_lib::mcp::mcp_registry::McpRegistry;
use std::collections::HashMap;

#[tokio::test]
async fn test_mcp_stdio_real_execution_e2e() {
    // 1. Configure a real stdio MCP server (filesystem server pointing to current directory)
    let config = McpServerConfig {
        name: "test_fs".to_string(),
        transport: McpTransportType::Stdio,
        command: "npx".to_string(),
        args: vec![
            "-y".to_string(),
            "@modelcontextprotocol/server-filesystem".to_string(),
            ".".to_string(),
        ],
        env: Some(HashMap::new()),
        cwd: Some(".".to_string()),
        url: None,
        headers: None,
        connection_timeout_ms: Some(15_000),
        request_timeout_ms: Some(15_000),
        tool_filter: None,
        enabled: true,
    };

    println!("[MCP E2E TEST] Spawning real stdio MCP server process...");
    let client = match McpClient::spawn(&config).await {
        Ok(c) => c,
        Err(e) => {
            println!("[MCP E2E TEST SKIPPED] npx or @modelcontextprotocol/server-filesystem unavailable: {}", e);
            return;
        }
    };

    // 2. Verify state reached Ready
    {
        let state = client.connection_state.read().await;
        match &*state {
            McpConnectionState::Ready { tools, .. } => {
                println!(
                    "[MCP E2E TEST] State is READY. Discovered {} tools:",
                    tools.len()
                );
                for t in tools {
                    println!("  - Tool: {}", t.name);
                }
                assert!(
                    !tools.is_empty(),
                    "Discovered tools list should not be empty"
                );
            }
            other => panic!("Expected McpConnectionState::Ready, got {:?}", other),
        }
    }

    // 3. Register server in McpRegistry
    let registry = McpRegistry::new();
    registry.register_server(config.clone()).await.unwrap();

    let all_tools = registry.list_all_mcp_tools().await;
    println!("[MCP E2E TEST] Registry listed {} tools", all_tools.len());
    assert!(!all_tools.is_empty());

    // 4. Perform direct tool call on list_allowed_directories or list_directory
    let tool_to_call = all_tools.iter().find(|(name, _)| {
        name.contains("list_allowed_directories") || name.contains("list_directory")
    });
    if let Some((scoped_name, _)) = tool_to_call {
        println!("[MCP E2E TEST] Calling tool: {}", scoped_name);
        let result = registry
            .call_mcp_tool(scoped_name, serde_json::json!({}))
            .await;
        assert!(
            result.is_ok(),
            "Direct tool execution failed: {:?}",
            result.err()
        );
        let output = result.unwrap();
        println!("[MCP E2E TEST] Real tool execution output:\n{}", output);
        assert!(!output.trim().is_empty());
    }

    // 5. Close client
    client.close().await.unwrap();
    println!("[MCP E2E TEST PASSED] E2E runtime execution verified successfully.");
}
