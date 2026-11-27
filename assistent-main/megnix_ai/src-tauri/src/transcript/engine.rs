// src-tauri/src/transcript/engine.rs
// Dual-Ledger Transcript Engine: Thread-Safe Disk I/O & Structured Context Window Compiler

use super::{StepSource, StepStatus, StepType, ToolCallEntry, TranscriptEntry};
use crate::backend::Message;
use std::fs::{create_dir_all, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use parking_lot::Mutex;

pub struct TranscriptEngine {
    base_dir: PathBuf,
    step_counters: Arc<Mutex<std::collections::HashMap<String, u64>>>,
}

impl TranscriptEngine {
    /// Initialize TranscriptEngine with the default brain/ storage directory
    pub fn new(base_dir: PathBuf) -> Self {
        Self {
            base_dir,
            step_counters: Arc::new(Mutex::new(std::collections::HashMap::new())),
        }
    }

    /// Get the next sequential step index for a given session
    pub fn next_step(&self, session_id: &str) -> u64 {
        let mut counters = self.step_counters.lock();
        let counter = counters.entry(session_id.to_string()).or_insert(0);
        *counter += 1;
        *counter
    }

    /// Resolve canonical directory for a specific session: megnix_ai/brain/<session_id>/ (Outside src-tauri to prevent dev restarts)
    pub fn session_dir(&self, session_id: &str) -> PathBuf {
        let brain_base = if let Ok(manifest_dir) = std::env::var("CARGO_MANIFEST_DIR") {
            let manifest_path = PathBuf::from(manifest_dir);
            if let Some(parent) = manifest_path.parent() {
                parent.join("brain")
            } else {
                manifest_path.join("brain")
            }
        } else if Path::new("../brain").exists() || Path::new("../package.json").exists() {
            PathBuf::from("../brain")
        } else {
            self.base_dir.join("brain")
        };
        let dir = brain_base.join(session_id);
        let _ = create_dir_all(&dir);
        dir
    }

    /// Delete transcript files and directory for a session
    pub fn delete_session_transcript(&self, session_id: &str) -> std::io::Result<()> {
        let session_dir = self.session_dir(session_id);
        if session_dir.exists() {
            let _ = std::fs::remove_dir_all(&session_dir);
        }
        let mut counters = self.step_counters.lock();
        counters.remove(session_id);
        Ok(())
    }

    /// Append an entry to both transcript_full.jsonl (full raw) and transcript.jsonl (token budgeted)
    pub fn append_entry(&self, mut entry: TranscriptEntry) {
        let session_dir = self.session_dir(&entry.session_id);
        let full_path = session_dir.join("transcript_full.jsonl");
        let proj_path = session_dir.join("transcript.jsonl");

        // 1. Write 100% full raw log to transcript_full.jsonl
        if let Ok(full_json) = serde_json::to_string(&entry) {
            if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(&full_path) {
                let _ = writeln!(file, "{}", full_json);
            }
        }

        // 2. Compact very large contents (>32000 chars / ~8K tokens) for transcript.jsonl context window ledger
        if let Some(ref content) = entry.content {
            const MAX_ENTRY_CHARS: usize = 32_000;
            const HALF_ENTRY: usize = 16_000;
            if content.len() > MAX_ENTRY_CHARS {
                let head = crate::safe_truncate_str(content, HALF_ENTRY);
                let tail = if content.len() > MAX_ENTRY_CHARS {
                    crate::safe_tail_str(content, HALF_ENTRY)
                } else {
                    ""
                };
                let truncated_len = content.len().saturating_sub(head.len() + tail.len());
                entry.content = Some(format!(
                    "{}\n\n<truncated {} characters; full untruncated log preserved in transcript_full.jsonl>\n\n{}",
                    head, truncated_len, tail
                ));
                entry.is_truncated = true;
                entry.truncated_fields = Some(vec!["content".to_string()]);
            }
        }

        if let Ok(proj_json) = serde_json::to_string(&entry) {
            if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(&proj_path) {
                let _ = writeln!(file, "{}", proj_json);
            }
        }
    }

    /// Append a User Input step
    pub fn append_user_input(&self, session_id: &str, content: &str) -> u64 {
        let step_index = self.next_step(session_id);
        let entry = TranscriptEntry {
            step_index,
            session_id: session_id.to_string(),
            source: StepSource::User,
            step_type: StepType::UserInput,
            status: StepStatus::Done,
            created_at: TranscriptEntry::now_iso(),
            thinking: None,
            tool_calls: None,
            content: Some(content.to_string()),
            is_truncated: false,
            truncated_fields: None,
        };
        self.append_entry(entry);
        step_index
    }

    /// Append a Planner Response / Thought / Tool Calls / Text Response step
    pub fn append_planner_response(
        &self,
        session_id: &str,
        thinking: Option<String>,
        tool_calls: Option<Vec<ToolCallEntry>>,
        content: Option<String>,
    ) -> u64 {
        let step_index = self.next_step(session_id);
        let entry = TranscriptEntry {
            step_index,
            session_id: session_id.to_string(),
            source: StepSource::Model,
            step_type: StepType::PlannerResponse,
            status: StepStatus::Done,
            created_at: TranscriptEntry::now_iso(),
            thinking,
            tool_calls,
            content,
            is_truncated: false,
            truncated_fields: None,
        };
        self.append_entry(entry);
        step_index
    }

    /// Append a Tool Execution step
    pub fn append_tool_execution(
        &self,
        session_id: &str,
        tool_name: &str,
        raw_content: &str,
        status: StepStatus,
    ) -> u64 {
        let step_index = self.next_step(session_id);
        let step_type = match tool_name {
            "run_command" | "terminal_exec" => StepType::RunCommand,
            "view_file" | "read_file" => StepType::ViewFile,
            "edit_file" | "write_file" => StepType::EditFile,
            "list_dir" | "list_directory" => StepType::ListDirectory,
            "grep_search" => StepType::GrepSearch,
            "web_search" => StepType::WebSearch,
            other => StepType::Custom(other.to_string()),
        };

        let entry = TranscriptEntry {
            step_index,
            session_id: session_id.to_string(),
            source: StepSource::Tool,
            step_type,
            status,
            created_at: TranscriptEntry::now_iso(),
            thinking: None,
            tool_calls: None,
            content: Some(raw_content.to_string()),
            is_truncated: false,
            truncated_fields: None,
        };
        self.append_entry(entry);
        step_index
    }

    /// Save the exact final compiled message array sent to the LLM model into what_sent_to_ai.json
    pub fn log_what_sent_to_ai(&self, session_id: &str, messages: &[crate::backend::Message]) {
        let session_dir = self.session_dir(session_id);
        let log_path = session_dir.join("what_sent_to_ai.json");

        let payload = serde_json::json!({
            "timestamp": TranscriptEntry::now_iso(),
            "session_id": session_id,
            "message_count": messages.len(),
            "messages": messages
        });

        if let Ok(json_str) = serde_json::to_string_pretty(&payload) {
            let _ = std::fs::write(&log_path, json_str);
        }
    }

    /// Read all full entries from transcript_full.jsonl for a given session
    pub fn load_transcript_full(&self, session_id: &str) -> Vec<TranscriptEntry> {
        let full_path = self.session_dir(session_id).join("transcript_full.jsonl");
        if !full_path.exists() {
            return Vec::new();
        }

        let content = std::fs::read_to_string(&full_path).unwrap_or_default();
        content
            .lines()
            .filter(|line| !line.trim().is_empty())
            .filter_map(|line| serde_json::from_str::<TranscriptEntry>(line).ok())
            .collect()
    }

    /// Read all entries from transcript.jsonl for a given session
    pub fn load_transcript(&self, session_id: &str) -> Vec<TranscriptEntry> {
        let proj_path = self.session_dir(session_id).join("transcript.jsonl");
        if !proj_path.exists() {
            return Vec::new();
        }

        let content = std::fs::read_to_string(&proj_path).unwrap_or_default();
        content
            .lines()
            .filter(|line| !line.trim().is_empty())
            .filter_map(|line| serde_json::from_str::<TranscriptEntry>(line).ok())
            .collect()
    }

    /// Delete a turn (user input, model planner steps, and intermediate tool executions) from transcript files
    pub fn delete_turn(
        &self,
        session_id: &str,
        user_content: Option<&str>,
        assistant_content: Option<&str>,
    ) -> bool {
        let session_dir = self.session_dir(session_id);
        let full_path = session_dir.join("transcript_full.jsonl");
        let proj_path = session_dir.join("transcript.jsonl");

        if !full_path.exists() && !proj_path.exists() {
            return false;
        }

        let mut entries = self.load_transcript_full(session_id);
        if entries.is_empty() {
            entries = self.load_transcript(session_id);
        }
        if entries.is_empty() {
            return false;
        }

        // Identify turn boundaries. A turn begins at UserInput (or source == User).
        let mut turn_ranges: Vec<(usize, usize)> = Vec::new();
        let mut current_start = None;

        for (i, entry) in entries.iter().enumerate() {
            if entry.step_type == StepType::UserInput || entry.source == StepSource::User {
                if let Some(start) = current_start {
                    turn_ranges.push((start, i));
                }
                current_start = Some(i);
            }
        }
        if let Some(start) = current_start {
            turn_ranges.push((start, entries.len()));
        }

        // If no user turns detected, each PlannerResponse/entry is standalone
        if turn_ranges.is_empty() {
            turn_ranges.push((0, entries.len()));
        }

        // Clean query search targets
        let target_u = user_content.map(|u| {
            let mut s = u.trim();
            if s.starts_with("[System Context:") {
                if let Some(end_pos) = s.find("]\n\n") {
                    s = s[end_pos + 3..].trim();
                } else if let Some(bracket_end) = s.find(']') {
                    s = s[bracket_end + 1..].trim();
                }
            }
            s
        }).filter(|s| !s.is_empty());

        let target_a = assistant_content.map(|a| {
            crate::tools_db::strip_commands(a).trim().to_string()
        }).filter(|s| !s.is_empty());

        let mut matched_turn_idx = None;

        // 1. Try matching turn by user_content (searching newest to oldest)
        if let Some(u_query) = target_u {
            for (idx, &(start, _end)) in turn_ranges.iter().enumerate().rev() {
                if let Some(ref content) = entries[start].content {
                    let c = content.trim();
                    if c == u_query || c.contains(u_query) || u_query.contains(c) {
                        matched_turn_idx = Some(idx);
                        break;
                    }
                }
            }
        }

        // 2. If not matched, try matching by assistant_content
        if matched_turn_idx.is_none() {
            if let Some(ref a_query) = target_a {
                for (idx, &(start, end)) in turn_ranges.iter().enumerate().rev() {
                    let has_match = entries[start..end].iter().any(|e| {
                        if let Some(ref content) = e.content {
                            let clean_e = crate::tools_db::strip_commands(content);
                            let c = clean_e.trim();
                            !c.is_empty() && (c == a_query.as_str() || c.contains(a_query.as_str()) || a_query.contains(c))
                        } else {
                            false
                        }
                    });
                    if has_match {
                        matched_turn_idx = Some(idx);
                        break;
                    }
                }
            }
        }

        // 3. Fallback: match the last turn (undo last)
        let turn_to_remove = matched_turn_idx.unwrap_or(turn_ranges.len().saturating_sub(1));

        if turn_to_remove >= turn_ranges.len() {
            return false;
        }

        let (del_start, del_end) = turn_ranges[turn_to_remove];
        entries.drain(del_start..del_end);

        // Re-index remaining entries
        for (i, entry) in entries.iter_mut().enumerate() {
            entry.step_index = (i + 1) as u64;
        }

        let remaining_len = entries.len();
        {
            let mut counters = self.step_counters.lock();
            if remaining_len == 0 {
                counters.remove(session_id);
            } else {
                counters.insert(session_id.to_string(), remaining_len as u64);
            }
        }

        if remaining_len == 0 {
            let _ = std::fs::remove_file(&full_path);
            let _ = std::fs::remove_file(&proj_path);
            let _ = std::fs::remove_file(session_dir.join("what_sent_to_ai.json"));
            return true;
        }

        // Write full transcript
        if let Ok(mut full_file) = std::fs::File::create(&full_path) {
            for entry in &entries {
                if let Ok(json) = serde_json::to_string(entry) {
                    let _ = writeln!(full_file, "{}", json);
                }
            }
        }

        // Write projected/compacted transcript
        if let Ok(mut proj_file) = std::fs::File::create(&proj_path) {
            for mut entry in entries {
                if let Some(ref content) = entry.content {
                    if content.len() > 1000 {
                        let head = crate::safe_truncate_str(content, 400);
                        let tail = if content.len() > 800 {
                            crate::safe_tail_str(content, 400)
                        } else {
                            ""
                        };
                        let truncated_len = content.len().saturating_sub(head.len() + tail.len());
                        entry.content = Some(format!(
                            "{}\n\n<truncated {} bytes>\n\n{}",
                            head, truncated_len, tail
                        ));
                        entry.is_truncated = true;
                        entry.truncated_fields = Some(vec!["content".to_string()]);
                    }
                }
                if let Ok(json) = serde_json::to_string(&entry) {
                    let _ = writeln!(proj_file, "{}", json);
                }
            }
        }

        // Update what_sent_to_ai.json with the new compiled messages
        let updated_messages = self.compile_context_messages(session_id, "", 128000);
        self.log_what_sent_to_ai(session_id, &updated_messages);

        true
    }

    /// Compile transcript entries into a clean structured message array for the LLM
    pub fn compile_context_messages(
        &self,
        session_id: &str,
        system_prompt: &str,
        model_context_limit: usize,
    ) -> Vec<Message> {
        let entries = self.load_transcript(session_id);
        let mut messages = Vec::new();

        // 1. Pinned Invariant Static System Prompt (KV-Cache friendly)
        if !system_prompt.trim().is_empty() {
            messages.push(Message {
                role: "system".to_string(),
                content: system_prompt.trim().to_string(),
                images: None,
            });
        }

        // If no transcript exists yet, return system prompt
        if entries.is_empty() {
            return messages;
        }

        // 2. Pure Chronological Transcript Steps
        for entry in &entries {
            match entry.step_type {
                StepType::UserInput => {
                    if let Some(ref text) = entry.content {
                        messages.push(Message {
                            role: "user".to_string(),
                            content: text.clone(),
                            images: None,
                        });
                    }
                }
                StepType::PlannerResponse => {
                    let mut text = String::new();
                    if let Some(ref thought) = entry.thinking {
                        text.push_str(&format!("<thought>\n{}\n</thought>\n", thought));
                    }
                    let content_text = entry.content.as_deref().unwrap_or("").trim();
                    if !content_text.is_empty() {
                        if !text.is_empty() {
                            text.push_str("\n");
                        }
                        text.push_str(content_text);
                    } else if let Some(ref calls) = entry.tool_calls {
                        let mut tool_objs = Vec::new();
                        for call in calls {
                            if call.args.is_array() {
                                if let Some(arr) = call.args.as_array() {
                                    tool_objs.extend(arr.clone());
                                }
                            } else if call.args.is_object() {
                                tool_objs.push(call.args.clone());
                            }
                        }
                        if !tool_objs.is_empty() {
                            if !text.is_empty() {
                                text.push_str("\n");
                            }
                            if let Ok(json_str) = serde_json::to_string(&tool_objs) {
                                text.push_str(&format!("<cmd>{}</cmd>", json_str));
                            }
                        }
                    }
                    if !text.is_empty() {
                        messages.push(Message {
                            role: "assistant".to_string(),
                            content: text,
                            images: None,
                        });
                    }
                }
                StepType::ToolExecution
                | StepType::RunCommand
                | StepType::ViewFile
                | StepType::EditFile
                | StepType::ListDirectory
                | StepType::GrepSearch
                | StepType::WebSearch
                | StepType::Custom(_) => {
                    if let Some(ref text) = entry.content {
                        let (status_str, directive) = match entry.status {
                            StepStatus::Error | StepStatus::Cancelled => (
                                if entry.status == StepStatus::Error { "ERROR" } else { "CANCELLED" },
                                "[DIRECTIVE: The previous action encountered an error or failed. Do NOT give up and do NOT stop prematurely. Carefully analyze the diagnostic error and stderr details above, determine the root cause, and autonomously self-heal: adjust arguments, fix syntax/paths, try an alternative tool/command, or diagnose the environment using a <cmd>[...]</cmd> block to solve the problem and complete the user's objective. Continue until finish everything; only stop if the error is demonstrably impossible to solve autonomously.]",
                            ),
                            StepStatus::Done => (
                                "DONE",
                                "[DIRECTIVE: Action succeeded. If this completely satisfies the user's overall request, synthesize and present the final results clearly in clean Markdown. If subsequent actions or further steps are required to fully complete the user's goal, emit the next <cmd>[...]</cmd> block immediately.]",
                            ),
                            _ => (
                                "EXECUTED",
                                "[DIRECTIVE: Action executed. If further steps are required to accomplish the user's overall goal, emit the next <cmd>[...]</cmd> block. Otherwise, deliver the final clean Markdown answer.]",
                            ),
                        };
                        messages.push(Message {
                            role: "user".to_string(),
                            content: format!(
                                "[TOOL OBSERVATION / STATUS: {}]:\n{}\n\n{}",
                                status_str, text, directive
                            ),
                            images: None,
                        });
                    }
                }
                StepType::EphemeralMessage | StepType::Observation => {
                    if let Some(ref text) = entry.content {
                        messages.push(Message {
                            role: "user".to_string(),
                            content: format!("[SYSTEM NOTIFICATION]:\n{}", text),
                            images: None,
                        });
                    }
                }
            }
        }

        // 3. Model-Aware Token Budget Sliding Window
        if model_context_limit > 0 && messages.len() > 2 {
            let budget_chars = (model_context_limit as f32 * 3.5 * 0.85) as usize;
            let total_chars: usize = messages.iter().map(|m| m.content.len()).sum();
            if total_chars > budget_chars {
                let mut pruned = Vec::new();
                pruned.push(messages[0].clone());
                let first_user = messages.get(1).cloned();

                let mut suffix = Vec::new();
                let mut current_chars = messages[0].content.len()
                    + first_user.as_ref().map(|m| m.content.len()).unwrap_or(0);
                for msg in messages.iter().skip(2).rev() {
                    if current_chars + msg.content.len() <= budget_chars {
                        current_chars += msg.content.len();
                        suffix.push(msg.clone());
                    } else {
                        break;
                    }
                }
                if let Some(fu) = first_user {
                    pruned.push(fu);
                }
                suffix.reverse();
                pruned.extend(suffix);
                return pruned;
            }
        }

        messages
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_delete_turn_and_context_sync() {
        let temp_dir = std::env::temp_dir().join(format!("megnix_test_{}", uuid::Uuid::new_v4()));
        let engine = TranscriptEngine::new(temp_dir.clone());
        let session_id = "test_session_undo";

        // Turn 1
        engine.append_user_input(session_id, "What is the capital of France?");
        engine.append_planner_response(session_id, None, None, Some("The capital is Paris.".to_string()));

        // Turn 2
        engine.append_user_input(session_id, "Search the web for weather");
        engine.append_tool_execution(session_id, "web_search", "Sunny 22C", StepStatus::Done);
        engine.append_planner_response(session_id, None, None, Some("The weather is Sunny.".to_string()));

        let entries_before = engine.load_transcript(session_id);
        assert_eq!(entries_before.len(), 5);

        // Delete Turn 2 by user content
        let deleted = engine.delete_turn(session_id, Some("Search the web for weather"), None);
        assert!(deleted);

        let entries_after = engine.load_transcript(session_id);
        assert_eq!(entries_after.len(), 2);
        assert_eq!(entries_after[0].content.as_deref(), Some("What is the capital of France?"));
        assert_eq!(entries_after[1].content.as_deref(), Some("The capital is Paris."));
        assert_eq!(entries_after[0].step_index, 1);
        assert_eq!(entries_after[1].step_index, 2);

        // Compile messages and verify context
        let compiled = engine.compile_context_messages(session_id, "System prompt", 128000);
        assert_eq!(compiled.len(), 3); // 1 system + 1 user + 1 assistant
        assert_eq!(compiled[0].role, "system");
        assert_eq!(compiled[1].role, "user");
        assert_eq!(compiled[1].content, "What is the capital of France?");
        assert_eq!(compiled[2].role, "assistant");
        assert_eq!(compiled[2].content, "The capital is Paris.");

        // Delete Turn 1 (last remaining)
        let deleted_last = engine.delete_turn(session_id, None, None);
        assert!(deleted_last);

        let entries_empty = engine.load_transcript(session_id);
        assert_eq!(entries_empty.len(), 0);

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_directive_differentiation_for_error_and_done() {
        let temp_dir = std::env::temp_dir().join(format!("megnix_test_{}", uuid::Uuid::new_v4()));
        let engine = TranscriptEngine::new(temp_dir.clone());
        let session_id = "test_directive_session";

        engine.append_user_input(session_id, "Run build");
        engine.append_planner_response(session_id, None, None, Some("<cmd>[{\"action\":\"terminal_op\",\"command\":\"cargo build\"}]</cmd>".to_string()));
        engine.append_tool_execution(session_id, "terminal_op", "error[E0432]: unresolved import", StepStatus::Error);

        let compiled = engine.compile_context_messages(session_id, "System prompt", 128000);
        let last_msg = compiled.last().expect("must have message");
        assert_eq!(last_msg.role, "user");
        assert!(last_msg.content.contains("[TOOL OBSERVATION / STATUS: ERROR]"));
        assert!(last_msg.content.contains("autonomously self-heal"));
        assert!(!last_msg.content.contains("The tool execution is COMPLETE"));

        // Now test done step
        engine.append_tool_execution(session_id, "terminal_op", "Finished dev profile", StepStatus::Done);
        let compiled_done = engine.compile_context_messages(session_id, "System prompt", 128000);
        let last_done_msg = compiled_done.last().expect("must have message");
        assert!(last_done_msg.content.contains("[TOOL OBSERVATION / STATUS: DONE]"));
        assert!(last_done_msg.content.contains("Action succeeded"));

        let _ = std::fs::remove_dir_all(&temp_dir);
    }
}
