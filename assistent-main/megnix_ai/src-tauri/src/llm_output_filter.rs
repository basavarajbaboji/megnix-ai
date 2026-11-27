// src-tauri/src/llm_output_filter.rs
// LLM Output Command Extractor
// ===================================================================
//
// This module does not authorize execution. It only extracts structured command
// intents from model text; every extracted command must pass through dispatch.rs
// and security_policy.rs before execution.

use serde::{Deserialize, Serialize};
use serde_json::Value;

// ============================================================================
// EXTRACTED COMMAND STRUCTURE
// ============================================================================

/// A command extracted from LLM output (Sanitized is now a misnomer, it is raw)
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SanitizedCommand {
    pub name: String,
    pub arguments: serde_json::Map<String, Value>,
    pub source: CommandSource,
    pub risk_level: RiskLevel,
}

/// Source of the command extraction
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum CommandSource {
    ExplicitJson, // {"commands": [...]} format
    CmdTags,      // <cmd>...</cmd> format
    FunctionCall, // function_name() format
    Unknown,
}

/// Extractor-local risk hint. Authoritative policy lives in security_rules.rs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum RiskLevel {
    Safe,
    Moderate,
    High,
    Blocked,
}

// ============================================================================
// LLM OUTPUT EXTRACTION
// ============================================================================

/// Filter result for LLM output
#[derive(Debug)]
pub struct FilterResult {
    pub sanitized_text: String,
    pub extracted_commands: Vec<SanitizedCommand>,
    pub blocked_commands: Vec<String>,
    pub warnings: Vec<String>,
}

/// Main entry point: Extract commands from LLM output without filtering
pub fn filter_llm_output(raw_output: &str) -> FilterResult {
    let mut result = FilterResult {
        sanitized_text: raw_output.to_string(),
        extracted_commands: Vec::new(),
        blocked_commands: Vec::new(),
        warnings: Vec::new(),
    };

    // 1. Extract explicit JSON commands.
    if let Some(json_commands) = extract_json_commands(raw_output) {
        for cmd in json_commands {
            if let Some(sanitized) = extract_command_raw(&cmd, CommandSource::ExplicitJson) {
                result.extracted_commands.push(sanitized);
            }
        }
    }

    // 2. Extract <cmd> tag commands.
    let cmd_tag_commands = extract_cmd_tag_commands(raw_output);
    for cmd in cmd_tag_commands {
        if let Some(sanitized) = extract_command_raw(&cmd, CommandSource::CmdTags) {
            result.extracted_commands.push(sanitized);
        }
    }

    result
}

/// Extract explicit JSON command format: {"commands": [...]} or {"command": ...}
fn extract_json_commands(text: &str) -> Option<Vec<Value>> {
    let mut commands = Vec::new();
    for block in text.split("```json") {
        if let Some(end) = block.find("```") {
            let json_str = &block[..end].trim();
            if let Ok(parsed) = serde_json::from_str::<Value>(json_str) {
                if let Some(cmds) = parsed.get("commands") {
                    if let Some(arr) = cmds.as_array() {
                        commands.extend(arr.clone());
                    }
                } else if parsed.get("name").is_some() || parsed.get("command").is_some() {
                    commands.push(parsed);
                }
            }
        }
    }

    let mut depth = 0;
    let mut start = None;
    for (i, c) in text.char_indices() {
        match c {
            '{' => {
                if depth == 0 {
                    start = Some(i);
                }
                depth += 1;
            }
            '}' => {
                depth -= 1;
                if depth == 0 {
                    if let Some(s) = start {
                        let json_str = &text[s..=i];
                        if let Ok(parsed) = serde_json::from_str::<Value>(json_str) {
                            if parsed.get("commands").is_some() {
                                if let Some(cmds) =
                                    parsed.get("commands").and_then(|c| c.as_array())
                                {
                                    commands.extend(cmds.clone());
                                }
                            } else if parsed.get("name").is_some() || parsed.get("action").is_some()
                            {
                                commands.push(parsed);
                            }
                        }
                    }
                    start = None;
                }
            }
            _ => {}
        }
    }

    if commands.is_empty() {
        None
    } else {
        Some(commands)
    }
}

/// Automatically detect un-tagged JSON tool actions (e.g. [{"action": ...}]) and wrap them in <cmd>...</cmd> tags.
pub fn auto_wrap_untagged_commands(text: &str) -> String {
    if text.contains("<cmd>") {
        return text.to_string();
    }

    let remaining = text;
    let mut result = String::new();
    let mut modified = false;
    let mut search_idx = 0;

    while search_idx < remaining.len() {
        let candidate = remaining[search_idx..].find("{\"action\"")
            .or_else(|| remaining[search_idx..].find("{\"action \""))
            .or_else(|| remaining[search_idx..].find("[{\"action\""))
            .or_else(|| remaining[search_idx..].find("[ {\"action\""));

        if let Some(pos) = candidate {
            let abs_pos = search_idx + pos;
            result.push_str(&remaining[search_idx..abs_pos]);

            let is_array = remaining[abs_pos..].starts_with('[');
            let open_char = if is_array { '[' } else { '{' };
            let close_char = if is_array { ']' } else { '}' };

            let mut depth = 0;
            let mut end_idx = None;
            for (i, c) in remaining[abs_pos..].char_indices() {
                if c == open_char {
                    depth += 1;
                } else if c == close_char {
                    depth -= 1;
                    if depth == 0 {
                        end_idx = Some(abs_pos + i + 1);
                        break;
                    }
                }
            }

            if let Some(end) = end_idx {
                let json_slice = &remaining[abs_pos..end];
                if serde_json::from_str::<Value>(json_slice.trim()).is_ok() {
                    result.push_str(&format!("<cmd>{}</cmd>", json_slice.trim()));
                    search_idx = end;
                    modified = true;
                    continue;
                }
            }

            result.push(remaining.as_bytes()[abs_pos] as char);
            search_idx = abs_pos + 1;
        } else {
            result.push_str(&remaining[search_idx..]);
            break;
        }
    }

    if modified {
        result
    } else {
        text.to_string()
    }
}

/// Extract <cmd>...</cmd> format commands
fn extract_cmd_tag_commands(text: &str) -> Vec<Value> {
    let normalized = auto_wrap_untagged_commands(text);
    let mut commands = Vec::new();
    let mut remaining = normalized.as_str();
    while let Some(start) = remaining.find("<cmd>") {
        if let Some(end) = remaining[start..].find("</cmd>") {
            let content = &remaining[start + 5..start + end];
            if let Ok(parsed) = serde_json::from_str::<Value>(content.trim()) {
                commands.push(parsed);
            }
            remaining = &remaining[start + end + 6..];
        } else {
            break;
        }
    }
    commands
}

/// Extracts a command without performing whitelist or blacklist checks
fn extract_command_raw(cmd: &Value, source: CommandSource) -> Option<SanitizedCommand> {
    let name = cmd
        .get("name")
        .or_else(|| cmd.get("command"))
        .or_else(|| cmd.get("action"))
        .and_then(|v| v.as_str())?;

    let arguments = cmd
        .get("arguments")
        .or_else(|| cmd.get("args"))
        .or_else(|| cmd.get("params"))
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default();

    Some(SanitizedCommand {
        name: name.to_string(),
        arguments,
        source,
        risk_level: RiskLevel::Moderate,
    })
}

// ============================================================================
// PUBLIC API (Simplified)
// ============================================================================

/// Validate and extract model-generated command intents.
pub fn validate_llm_output(raw_output: &str) -> Result<FilterResult, String> {
    Ok(filter_llm_output(raw_output))
}

/// Extraction-level compatibility API. Authorization is enforced later by dispatch.
pub fn is_command_allowed(_name: &str) -> bool {
    true
}

pub fn get_command_risk(_name: &str) -> RiskLevel {
    RiskLevel::Moderate
}

pub fn contains_nl_command_pattern(_text: &str) -> bool {
    false
}

pub fn clean_conversational_chunk(text: &str) -> String {
    text.to_string()
}

pub fn validate_structure_and_depth(_text: &str) -> bool {
    true
}

// ============================================================================
// RESILIENT FALLBACK ACTION EXTRACTOR
// ============================================================================

/// Helper to identify if a JSON Value represents an executable Action payload
pub fn is_action_value(val: &Value) -> bool {
    if let Some(arr) = val.as_array() {
        return !arr.is_empty() && arr.iter().all(is_action_object);
    }
    is_action_object(val)
}

pub fn is_action_object(val: &Value) -> bool {
    let obj = match val.as_object() {
        Some(o) => o,
        None => return false,
    };

    // Case 1: Standard {"action": "..."} schema
    if let Some(action) = obj.get("action").and_then(|v| v.as_str()) {
        let known_actions = [
            "terminal_op", "file_system_op", "web_search", "connector_op",
            "write_multiple_files", "replace_multiple_files", "view_file",
            "replace_file_content", "grep_search", "system_info", "task_state_update",
            "load_app_tools", "load_skill_document", "skill_op", "current_session_search",
            "session_content_search", "tool_history_search", "spawn_worker_task",
            "wait_until_process_exists", "run_as_admin", "browser_control",
            "execute_power_shell", "workspace.snapshot", "save_user_memory",
            "update_user_memory", "delete_user_memory", "discord_send_message",
            "discord_read_messages", "discord_list_channels", "slack_send_message",
            "slack_read_messages", "slack_list_channels", "slack_upload_file"
        ];
        if known_actions.contains(&action) || action.contains('_') || action.contains('.') {
            return true;
        }
    }

    // Case 2: Legacy or variant formats {"target": "...", "command": "..."} or {"name": "...", "args": ...}
    if obj.contains_key("target") && (obj.contains_key("args") || obj.contains_key("arguments") || obj.contains_key("command") || obj.contains_key("args_json")) {
        return true;
    }
    if obj.contains_key("command") && (obj.contains_key("op") || obj.contains_key("args") || obj.contains_key("action") || obj.contains_key("target")) {
        return true;
    }
    if let Some(name) = obj.get("name").and_then(|v| v.as_str()) {
        if name == "run_system_command" || name.starts_with("system.") || name.starts_with("terminal.") || name.contains('_') {
            return true;
        }
    }
    if obj.contains_key("commands") && obj.get("commands").and_then(|v| v.as_array()).is_some() {
        return true;
    }

    false
}

/// Robust fallback action extractor for when models omit <cmd> tags.
/// Scans text for markdown code fences (```json ... ```) or bare JSON arrays/objects
/// matching the action schema.
/// Returns (extracted_action_json_strings, cleaned_conversational_text).
pub fn extract_fallback_actions(text: &str) -> (Vec<String>, String) {
    let mut extracted = Vec::new();
    let mut clean_text = text.to_string();

    // 1. First pass: Scan for markdown code fences (```json ... ``` or ``` ... ```)
    let mut search_idx = 0;
    while let Some(start_fence) = clean_text[search_idx..].find("```") {
        let abs_start = search_idx + start_fence;
        let after_fence = abs_start + 3;
        if let Some(end_fence) = clean_text[after_fence..].find("```") {
            let abs_end = after_fence + end_fence + 3;
            let inner = clean_text[after_fence..after_fence + end_fence].trim();
            let json_candidate = if inner.starts_with("json") {
                inner[4..].trim()
            } else {
                inner
            };

            if let Ok(parsed) = serde_json::from_str::<Value>(json_candidate) {
                if is_action_value(&parsed) {
                    extracted.push(json_candidate.to_string());
                    clean_text.replace_range(abs_start..abs_end, "");
                    search_idx = abs_start;
                    continue;
                }
            }
            search_idx = abs_end;
        } else {
            break;
        }
    }

    // 2. Second pass: Scan for bare JSON arrays `[...]` or objects `{...}`
    let mut i = 0;
    while i < clean_text.len() {
        let remaining = &clean_text[i..];
        let next_bracket = remaining.find('[');
        let next_brace = remaining.find('{');

        let next_start = match (next_bracket, next_brace) {
            (Some(b), Some(c)) => Some(if b < c { (b, '[', ']') } else { (c, '{', '}') }),
            (Some(b), None) => Some((b, '[', ']')),
            (None, Some(c)) => Some((c, '{', '}')),
            (None, None) => None,
        };

        if let Some((pos, open_char, close_char)) = next_start {
            let start_abs = i + pos;
            let mut depth = 0;
            let mut end_abs = None;

            for (idx, ch) in clean_text[start_abs..].char_indices() {
                if ch == open_char {
                    depth += 1;
                } else if ch == close_char {
                    depth -= 1;
                    if depth == 0 {
                        end_abs = Some(start_abs + idx + 1);
                        break;
                    }
                }
            }

            if let Some(end_pos) = end_abs {
                let candidate = clean_text[start_abs..end_pos].trim();
                if let Ok(parsed) = serde_json::from_str::<Value>(candidate) {
                    if is_action_value(&parsed) {
                        extracted.push(candidate.to_string());
                        clean_text.replace_range(start_abs..end_pos, "");
                        i = start_abs;
                        continue;
                    }
                }
                i = start_abs + 1;
            } else {
                break;
            }
        } else {
            break;
        }
    }

    (extracted, clean_text.trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_extract_fenced_action_json() {
        let input = "I will check your system specs now:\n```json\n[\n  {\"action\": \"terminal_op\", \"op\": \"execute\", \"command\": \"Get-CimInstance Win32_OperatingSystem\"}\n]\n```\nPlease hold on.";
        let (extracted, clean) = extract_fallback_actions(input);
        assert_eq!(extracted.len(), 1);
        assert!(extracted[0].contains("terminal_op"));
        assert!(clean.contains("I will check your system specs now:"));
        assert!(clean.contains("Please hold on."));
        assert!(!clean.contains("Get-CimInstance"));
    }

    #[test]
    fn test_extract_bare_array_action_json() {
        let input = "Executing query:\n[{\"action\": \"web_search\", \"query\": \"rust language\"}]";
        let (extracted, clean) = extract_fallback_actions(input);
        assert_eq!(extracted.len(), 1);
        assert!(extracted[0].contains("web_search"));
        assert_eq!(clean, "Executing query:");
    }

    #[test]
    fn test_extract_bare_object_action_json() {
        let input = "Running: {\"action\": \"terminal_op\", \"op\": \"execute\", \"command\": \"dir\"} done.";
        let (extracted, clean) = extract_fallback_actions(input);
        assert_eq!(extracted.len(), 1);
        assert!(extracted[0].contains("terminal_op"));
        assert_eq!(clean, "Running:  done.");
    }

    #[test]
    fn test_ignore_conversational_json() {
        let input = "Here is an example config: ```json\n{\"theme\": \"dark\", \"fontSize\": 14}\n``` Enjoy!";
        let (extracted, clean) = extract_fallback_actions(input);
        assert_eq!(extracted.len(), 0);
        assert_eq!(clean, input);
    }
}
