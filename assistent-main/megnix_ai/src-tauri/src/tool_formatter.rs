// src-tauri/src/tool_formatter.rs
// Token-Efficient Tool Result Formatter for LLM Context History

use serde_json::Value;

/// Formats raw ActionResult JSON strings into token-efficient Markdown/plain-text representations
/// for the LLM conversation history while preserving full structured data in tools_db for the UI.
pub fn format_action_result_for_llm(tool_name: &str, _tool_args: &str, raw_result_json: &str) -> String {
    let parsed: Result<Value, _> = serde_json::from_str(raw_result_json);
    let val = match parsed {
        Ok(v) => v,
        Err(_) => return raw_result_json.to_string(),
    };

    if !val.is_object() {
        return raw_result_json.to_string();
    }

    let success = val.get("success").and_then(|s| s.as_bool()).unwrap_or(true);
    let message = val.get("message").and_then(|m| m.as_str()).unwrap_or("");
    let error = val.get("error").and_then(|e| e.as_str());
    let data = val.get("data");

    if !success {
        let err_msg = error.unwrap_or(if !message.is_empty() { message } else { "Unknown error" });
        return format!("[TOOL ERROR: {}] {}", tool_name, err_msg);
    }

    // Process tool-specific clean output formats
    let name_lower = tool_name.to_lowercase();

    if let Some(d) = data {
        if !d.is_null() {
            // 1. WebSearch / Sources List
            if let Some(sources) = d.get("sources").and_then(|s| s.as_array()) {
                if sources.is_empty() {
                    let q = d.get("query").and_then(|q| q.as_str()).unwrap_or("");
                    return format!("[TOOL RESULT: WebSearch] 0 results found for '{}'", q);
                }
                let formatted: Vec<String> = sources
                    .iter()
                    .enumerate()
                    .map(|(idx, s)| {
                        let title = s.get("title").and_then(|t| t.as_str()).unwrap_or("Untitled");
                        let url = s.get("url").and_then(|u| u.as_str()).unwrap_or("N/A");
                        let snippet = s.get("snippet").and_then(|sn| sn.as_str()).unwrap_or("");
                        format!("[{}] {}\nURL: {}\nSnippet: {}", idx + 1, title, url, snippet)
                    })
                    .collect();
                return format!("[TOOL RESULT: WebSearch]\n{}", formatted.join("\n\n"));
            }

            // 2. Terminal & PowerShell (stdout/stderr)
            if d.get("stdout").is_some() || d.get("stderr").is_some() {
                let stdout = d.get("stdout").and_then(|s| s.as_str()).unwrap_or("");
                let stderr = d.get("stderr").and_then(|s| s.as_str()).unwrap_or("");
                let mut out = String::new();
                if !stdout.is_empty() {
                    out.push_str(stdout);
                }
                if !stderr.is_empty() {
                    if !out.is_empty() {
                        out.push_str("\n[STDERR]\n");
                    }
                    out.push_str(stderr);
                }
                if out.trim().is_empty() {
                    return format!("[TOOL RESULT: {}] (Command executed successfully with no output)", tool_name);
                }
                return format!("[TOOL RESULT: {}]\n{}", tool_name, out.trim());
            }

            // 3. Process Lists
            if let Some(processes) = d.get("processes").and_then(|p| p.as_array()) {
                if processes.is_empty() {
                    return format!("[TOOL RESULT: {}] 0 processes found.", tool_name);
                }
                let lines: Vec<String> = processes
                    .iter()
                    .take(30)
                    .map(|p| {
                        let pid = p.get("pid").and_then(|v| v.as_u64()).unwrap_or(0);
                        let name = p.get("name").and_then(|v| v.as_str()).unwrap_or("unknown");
                        let cpu = p.get("cpu").and_then(|v| v.as_f64()).unwrap_or(0.0);
                        let mem = p.get("mem_mb").and_then(|v| v.as_f64()).unwrap_or(0.0);
                        format!("PID: {:<6} | Name: {:<20} | CPU: {:<5.1}% | Mem: {:.1}MB", pid, name, cpu, mem)
                    })
                    .collect();
                return format!("[TOOL RESULT: ProcessOp]\n{}", lines.join("\n"));
            }

            // 4. Memory List / Key-Values
            if let Some(memories) = d.get("memories").and_then(|m| m.as_array()) {
                if memories.is_empty() {
                    return "[TOOL RESULT: MemoryOp] Memory store is empty.".to_string();
                }
                let lines: Vec<String> = memories
                    .iter()
                    .map(|m| {
                        let k = m.get("key").and_then(|v| v.as_str()).unwrap_or("");
                        let v = m.get("value").and_then(|v| v.as_str()).unwrap_or("");
                        format!("{}: {}", k, v)
                    })
                    .collect();
                return format!("[TOOL RESULT: MemoryOp]\n{}", lines.join("\n"));
            }

            // 5. System Info
            if name_lower.contains("systeminfo") {
                if let Ok(pretty) = serde_json::to_string_pretty(d) {
                    return format!("[TOOL RESULT: SystemInfo]\n{}", pretty);
                }
            }

            // 6. Direct Text or File Content (unquoted raw multi-line strings)
            if let Some(s) = d.as_str() {
                return format!("[TOOL RESULT: {}]\n{}", tool_name, s);
            }
            if let Some(content) = d.get("content").and_then(|c| c.as_str()) {
                return format!("[TOOL RESULT: {}]\n{}", tool_name, content);
            }

            // 7. Generic Data Output (pretty JSON without outer ActionResult metadata wrapper)
            if let Ok(json_str) = serde_json::to_string_pretty(d) {
                return format!("[TOOL RESULT: {}]\n{}", tool_name, json_str);
            }
        }
    }

    if !message.is_empty() {
        return format!("[TOOL RESULT: {}] {}", tool_name, message);
    }

    format!("[TOOL RESULT: {}] Completed.", tool_name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_format_web_search() {
        let raw = serde_json::json!({
            "success": true,
            "message": "Search done",
            "data": {
                "query": "vulkan",
                "sources": [
                    { "title": "Vulkan Spec", "url": "https://vulkan.org", "snippet": "Vulkan graphics API" }
                ]
            }
        }).to_string();

        let formatted = format_action_result_for_llm("WebSearch", "", &raw);
        assert!(formatted.contains("[TOOL RESULT: WebSearch]"));
        assert!(formatted.contains("Vulkan Spec"));
        assert!(formatted.contains("https://vulkan.org"));
        assert!(!formatted.contains("\"success\": true")); // Structural JSON wrapper stripped!
    }

    #[test]
    fn test_format_powershell_output() {
        let raw = serde_json::json!({
            "success": true,
            "message": "Success",
            "data": {
                "stdout": "Directory of C:\\\n  File1.txt\n  File2.txt",
                "stderr": ""
            }
        }).to_string();

        let formatted = format_action_result_for_llm("ExecutePowerShell", "", &raw);
        assert!(formatted.contains("[TOOL RESULT: ExecutePowerShell]"));
        assert!(formatted.contains("Directory of C:\\"));
        assert!(!formatted.contains("\"stdout\":"));
    }

    #[test]
    fn test_format_error() {
        let raw = serde_json::json!({
            "success": false,
            "error": "File not found: secret.txt",
            "data": null
        }).to_string();

        let formatted = format_action_result_for_llm("FileSystemOp", "", &raw);
        assert_eq!(formatted, "[TOOL ERROR: FileSystemOp] File not found: secret.txt");
    }
}
