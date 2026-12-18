// src-tauri/src/tool_registry.rs
// Centralized tool metadata for the Small Prompt Architecture mission exam.

use crate::actions::ActionCategory;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolMetadata {
    pub name: String,
    pub description: String,
    pub category: ActionCategory,
    pub usage_example: String,
    pub parameters: serde_json::Value,
}

pub struct ToolRegistry;

impl ToolRegistry {
    pub fn get_tools(category: Option<ActionCategory>) -> Vec<ToolMetadata> {
        let all_tools = vec![
            ToolMetadata {
                name: "SystemInfo".into(),
                description: "Retrieves detailed hardware, OS, or process metrics exam.".into(),
                category: ActionCategory::System,
                usage_example: r#"<cmd>{"action": "system_info", "targets": ["cpu", "memory"]}</cmd>"#.into(),
                parameters: serde_json::json!({
                    "targets": "Array of metrics: [cpu, memory, disk, network, gpu, uptime, battery, os_version, hostname, locale, processes, etc.]"
                }),
            },
            ToolMetadata {
                name: "SystemRepair".into(),
                description: "Automated system healing and maintenance tasks exam.".into(),
                category: ActionCategory::System,
                usage_example: r#"<cmd>{"action": "system_repair", "repair": "flush_dns"}</cmd>"#.into(),
                parameters: serde_json::json!({
                    "repair": "One of: [flush_dns, renew_ip, restart_audio_service, reset_brightness_auto, clear_temp_files, clear_browser_cache, etc.]"
                }),
            },
            ToolMetadata {
                name: "FileSystemOp".into(),
                description: "Scoped file management with security enforcement exam.".into(),
                category: ActionCategory::File,
                usage_example: r#"<cmd>{"action": "file_system_op", "op": "read", "path": "notes.txt", "scope": "documents"}</cmd>"#.into(),
                parameters: serde_json::json!({
                    "op": "[read, write, append, move, copy, delete, rename, list, tree, metadata]",
                    "path": "Target path string",
                    "target_path": "Optional (for move/copy)",
                    "content": "Optional (for write/append)",
                    "scope": "[workspace, documents, downloads, desktop, home]"
                }),
            },
            ToolMetadata {
                name: "WebSearch".into(),
                description: "Ground-truth web search for external world facts, news, documentation, and API references.".into(),
                category: ActionCategory::Network,
                usage_example: r#"<cmd>[{"action":"web_search","query":"latest release features"}]</cmd>"#.into(),
                parameters: serde_json::json!({
                    "query": "Search query string (required)"
                }),
            },
            ToolMetadata {
                name: "CurrentSessionSearch".into(),
                description: "Searches conversation turns and chat memory within the current session. Use this to recover facts, decisions, or code discussed earlier in this chat session before asking the user or assuming you do not know.".into(),
                category: ActionCategory::System,
                usage_example: r#"<cmd>{"action": "current_session_search", "query": "vulkan configuration setup", "limit": 5}</cmd>"#.into(),
                parameters: serde_json::json!({
                    "query": "The semantic search query string",
                    "limit": "Optional. Maximum number of results to return (defaults to 5)."
                }),
            },
            ToolMetadata {
                name: "SessionContentSearch".into(),
                description: "Searches conversation turns and chat memory across historical past sessions. Does not search the current active session. Use this to retrieve information, configurations, or context from past conversations.".into(),
                category: ActionCategory::System,
                usage_example: r#"<cmd>{"action": "session_content_search", "query": "rust gpu compiler settings", "focus": "last 10 sessions", "limit": 5}</cmd>"#.into(),
                parameters: serde_json::json!({
                    "query": "The semantic search query string",
                    "focus": "Optional. Focus range: 'last N sessions', 'first N sessions', 'all' (max 100 sessions). Defaults to 'all'.",
                    "limit": "Optional. Maximum number of results to return (defaults to 5)."
                }),
            },
            ToolMetadata {
                name: "ToolHistorySearch".into(),
                description: "Searches the tool execution history (executed commands/tools, arguments, results, outputs) to find what actions were run previously. Use scope 'current' to search inside the current session, or 'all' to search across all sessions.".into(),
                category: ActionCategory::System,
                usage_example: r#"<cmd>{"action": "tool_history_search", "query": "git commit", "scope": "current", "limit": 5}</cmd>"#.into(),
                parameters: serde_json::json!({
                    "query": "The search query string (e.g. tool name, part of command/arguments, or command output)",
                    "scope": "Search scope: 'current' (current session only) or 'all' (all previous sessions). Defaults to 'current'.",
                    "limit": "Optional. Maximum number of results to return (defaults to 5)."
                }),
            },
            ToolMetadata {
                name: "SpawnWorkerTask".into(),
                description: "Spawns a temporary worker task for parallel execution of an independent sub-task. Use only when decomposition provides measurable benefit such as reduced completion time, concurrent data collection, context reduction, or improved result quality. Do not use for simple requests, purely sequential workflows, or tasks where a single execution pass is sufficient. Prefer worker spawning only when sub-tasks can execute independently or in a dependency graph.".into(),
                category: ActionCategory::Automation,
                usage_example: r#"<cmd>{"action": "spawn_worker_task", "task_id": "step_1", "task": "Execute step 1 of plan", "sub_task": "Analyze input parameter boundaries", "required_capability": ["reasoning"], "depends_on": [], "priority": 1, "timeout_ms": 15000}</cmd>"#.into(),
                parameters: serde_json::json!({
                    "task_id": "Unique identifier for this sub-task (e.g. 'worker_1')",
                    "task": "High-level goal description",
                    "sub_task": "Specific description of the sub-task for the worker to execute",
                    "required_capability": "Array of strings from: [file, network, system, browser, reasoning]",
                    "depends_on": "Array of task_ids this task depends on (for sequential chains)",
                    "priority": "Integer priority (lower is run sooner)",
                    "timeout_ms": "Time limit in milliseconds",
                    "max_tokens": "Optional maximum tokens limit"
                }),
            },
            ToolMetadata {
                name: "MemoryOp".into(),
                description: "Persistent key-value memory store for saving, recalling, listing, and clearing facts and variables across turns and sessions.".into(),
                category: ActionCategory::System,
                usage_example: r#"<cmd>{"action": "memory_op", "op": "save|recall|clear|list", "key": "user_name", "value": "Alex"}</cmd>"#.into(),
                parameters: serde_json::json!({
                    "op": "Operation type: 'save', 'recall', 'clear', or 'list'",
                    "key": "Memory key name string",
                    "value": "Value to save (required when op is 'save')"
                }),
            },
            ToolMetadata {
                name: "WaitActions".into(),
                description: "Conditional execution and pauses exam.".into(),
                category: ActionCategory::Automation,
                usage_example: r#"<cmd>{"action": "wait_until_process_exists", "process_name": "chrome.exe", "timeout_ms": 5000}</cmd>"#.into(),
                parameters: serde_json::json!({
                    "action": "[wait_milliseconds, wait_until_process_exists, wait_until_window_exists, wait_until_file_exists]",
                    "ms / timeout_ms": "Time in milliseconds",
                    "process_name / window_title / file_path": "Matching criteria"
                }),
            },
            ToolMetadata {
                name: "RunAsAdmin".into(),
                description: "Execute a command with administrative (elevated) privileges. Triggers a Windows UAC prompt.".into(),
                category: ActionCategory::Automation,
                usage_example: r#"<cmd>{"action": "run_as_admin", "command": "powershell.exe", "args": ["-Command", "Stop-Service some_service"]}</cmd>"#.into(),
                parameters: serde_json::json!({
                    "command": "Executable path (e.g., powershell.exe, cmd.exe)",
                    "args": "Optional array of arguments"
                }),
            },
            ToolMetadata {
                name: "BrowserControl".into(),
                description: "Control the user's default browser (Edge, Chrome, Brave, Opera, Vivaldi) via text-only numbered DOM snapshots—no vision model needed. Read visible text, list/switch tabs, click buttons, type text, highlight/select words, scroll, and save screenshots to disk.".into(),
                category: ActionCategory::Automation,
                usage_example: r#"<cmd>{"action": "browser_control", "cmd": "snapshot"}</cmd>"#.into(),
                parameters: serde_json::json!({
                    "cmd": "[status, navigate, search, snapshot, click, type, select_text, get_selection, scroll, screenshot, list_tabs, switch_tab, new_tab, close_tab, back, forward, reload]",
                    "value": "URL for navigate, query for search, text for type/select_text, direction for scroll, keyword for switch_tab",
                    "selector": "Element ref ID from snapshot (e.g., 'e5') or tab ID",
                    "params": {
                        "url": "Target URL (for navigate)",
                        "query": "Search query (for search)",
                        "ref": "Element reference ID from snapshot (for click/type)",
                        "text": "Text to type or select",
                        "submit": "Optional bool for type: press Enter/submit after typing",
                        "direction": "up | down | top | bottom (for scroll)"
                    },
                    "workflow": "1) navigate/search (works on any default browser), 2) snapshot to see text & ref IDs [e1]..[eN], 3) click/type/select_text/scroll using ref IDs, 4) snapshot again to verify"
                }),
            },
            ToolMetadata {
                name: "TerminalOp".into(),
                description: "Complete unified lifecycle management of both physical (visible) and headless (invisible background) terminals. Use this ONLY for interactive sessions, user-visible terminal actions, or long-running stateful services (like dev servers). For simple, stateless command checks, prefer the direct 'ExecutePowerShell' tool.".into(),
                category: ActionCategory::System,
                usage_example: r#"<cmd>{"action": "terminal.type", "text": "npm run dev"}</cmd>"#.into(),
                parameters: serde_json::json!({
                    "action": "Must be one of: [terminal.list, terminal.triage, terminal.read, terminal.type, terminal.create, terminal.spawn_headless, terminal.enroll, terminal.close, terminal.validate_command]",
                    "pid": "Optional. The Process ID of the physical or headless terminal. If omitted or 0, auto-attaches to the last active terminal session.",
                    "uuid": "Optional. The UUID of a managed headless process (used for closing background tasks).",
                    "text": "Required for terminal.type. The command/text to send.",
                    "press_enter": "Optional for terminal.type (defaults to true). Set to false to send text without return key.",
                    "cmd_str": "Required for terminal.spawn_headless and terminal.validate_command. The command/executable path.",
                    "args": "Optional for terminal.spawn_headless and terminal.validate_command. Arguments array for the command.",
                    "cwd": "Optional. The working directory for terminal.create, terminal.spawn_headless, or terminal.validate_command.",
                    "shell": "Optional for terminal.create. Shell type: 'powershell', 'cmd', or 'bash'.",
                    "title": "Optional for terminal.create. A human-readable window title.",
                    "lines": "Optional for terminal.read. E.g., 'last_100' to read the last 100 lines.",
                    "grep": "Optional for terminal.read. A pattern to filter the output."
                }),
            },
            ToolMetadata {
                name: "ExecutePowerShell".into(),
                description: "Runs a stateless PowerShell command quickly and returns stdout/stderr. Use this as the default tool for standard, short-lived, non-interactive shell commands. For CLI tools (git, ffmpeg, winget, yt-dlp), load the matching skill first. Runs in the non-elevated application context. For admin tasks, use RunAsAdmin with powershell.exe.".into(),
                category: ActionCategory::Automation,
                usage_example: r#"<cmd>{"action": "execute_power_shell", "command": "Get-Process"}</cmd>"#.into(),
                parameters: serde_json::json!({
                    "command": "The PowerShell command or script block to execute"
                }),
            },
            ToolMetadata {
                name: "WorkspaceOp".into(),
                description: "Takes a snapshot of a directory before running risky commands, and rolls it back if they fail. Fallback is a simple copy/zip operation.".into(),
                category: ActionCategory::System,
                usage_example: r#"<cmd>{"action": "workspace.snapshot", "path": "./src"}</cmd>"#.into(),
                parameters: serde_json::json!({
                    "action": "Must be one of: [workspace.snapshot, workspace.rollback]",
                    "path": "The absolute or relative path to the directory to snapshot/rollback",
                    "snapshot_id": "Optional for snapshot, Required for rollback. An identifier for the snapshot. If omitted during snapshot, a UUID is returned."
                }),
            },

            ToolMetadata {
                name: "GoogleConnector".into(),
                description: "Full access to Google ecosystem (Gmail, Calendar, Drive, YouTube, Keep, Tasks, Sheets, Docs, Slides, Contacts). Call load_app_tools to load app tool specifications on-demand.".into(),
                category: ActionCategory::Network,
                usage_example: r#"<cmd>{"action": "connector_op", "connector_id": "google", "op": "calendar.events.insert", "params": {"summary": "Meeting"}}</cmd>"#.into(),
                parameters: serde_json::json!({
                    "connector_id": "Must be 'google'",
                    "op": "Operation ID or name from docs/google/<app_name>.md",
                    "params": "Object containing operation parameters payload"
                }),
            },
            ToolMetadata {
                name: "MicrosoftConnector".into(),
                description: "Full access to Microsoft ecosystem (Outlook, OneDrive, Teams, OneNote, Excel, Word, PowerPoint). Call load_app_tools to load app tool specifications on-demand.".into(),
                category: ActionCategory::Network,
                usage_example: r#"<cmd>{"action": "connector_op", "connector_id": "microsoft", "op": "outlook.send_email", "params": {"to": "user@example.com", "subject": "Hello"}}</cmd>"#.into(),
                parameters: serde_json::json!({
                    "connector_id": "Must be 'microsoft'",
                    "op": "Operation ID or name from docs/microsoft/<app_name>.md",
                    "params": "Object containing operation parameters payload"
                }),
            },
            ToolMetadata {
                name: "WhatsAppConnector".into(),
                description: "Full access to WhatsApp Multi-Device (messages, media, bulk campaigns, groups, contacts). Call load_app_tools or use capability preflight to interact.".into(),
                category: ActionCategory::Network,
                usage_example: r#"<cmd>{"action": "connector_op", "connector_id": "whatsapp", "op": "whatsapp.send_message", "params": {"recipient": "+1234567890", "text": "Hello"}}</cmd>"#.into(),
                parameters: serde_json::json!({
                    "connector_id": "Must be 'whatsapp'",
                    "op": "Operation ID or name from docs/whatsapp/whatsapp.md",
                    "params": "Object containing operation parameters payload"
                }),
            },
            ToolMetadata {
                name: "InstagramConnector".into(),
                description: "Full access to Instagram Embedded Session (direct messages, photo sending, user profiles, feed timeline, comments, likes, bulk DM campaigns). Call load_app_tools or use capability preflight to interact.".into(),
                category: ActionCategory::Network,
                usage_example: r#"<cmd>{"action": "connector_op", "connector_id": "instagram", "op": "instagram.send_direct_message", "params": {"recipient": "username", "text": "Hello"}}</cmd>"#.into(),
                parameters: serde_json::json!({
                    "connector_id": "Must be 'instagram'",
                    "op": "Operation ID or name from docs/instagram/instagram.md",
                    "params": "Object containing operation parameters payload"
                }),
            },
            ToolMetadata {
                name: "LoadAppTools".into(),
                description: "Load dynamic tool specifications and rules for any connected app (e.g. google/gmail, google/calendar, microsoft/outlook, telegram/telegram, whatsapp/whatsapp, instagram/instagram). Call before interacting with connected apps.".into(),
                category: ActionCategory::Network,
                usage_example: r#"<cmd>{"action": "load_app_tools", "provider": "whatsapp", "app": "whatsapp"}</cmd>"#.into(),
                parameters: serde_json::json!({
                    "provider": "Provider name: [google, microsoft, telegram, whatsapp, instagram]",
                    "app": "App name (e.g. gmail, calendar, drive, tasks, sheets, docs, slides, keep, contacts, outlook, onedrive, teams, onenote, excel, word, powerpoint, telegram, whatsapp, instagram)"
                }),
            },
            ToolMetadata {
                name: "LoadSkillDocument".into(),
                description: "Load expert CLI/tool instructions from the skill library (e.g. yt-dlp, winget, ffmpeg, git, pdf). Call before specialized work.".into(),
                category: ActionCategory::System,
                usage_example: r#"<cmd>{"action": "load_skill_document", "name": "git"}</cmd>"#.into(),
                parameters: serde_json::json!({
                    "name": "Skill filename without .md (e.g. git, winget, yt-dlp, ffmpeg, pdf)"
                }),
            },
            ToolMetadata {
                name: "SaveUserMemory".into(),
                description: "Saves a new fact, preference, or piece of information about the user to memory. Use this proactively when the user shares something important (e.g. name, role, tools used, coding styles) or when explicitly requested. Saving memory helps customize future responses.".into(),
                category: ActionCategory::System,
                usage_example: r#"<cmd>{"action": "save_user_memory", "content": "User prefers Rust for backend and React for frontend."}</cmd>"#.into(),
                parameters: serde_json::json!({
                    "content": "Required. The text content of the memory to save."
                }),
            },
            ToolMetadata {
                name: "UpdateUserMemory".into(),
                description: "Updates/modifies an existing memory entry with new information. Use this when the user's circumstances or preferences change, or when correcting/refining an existing memory.".into(),
                category: ActionCategory::System,
                usage_example: r#"<cmd>{"action": "update_user_memory", "id": "uuid-v4-of-memory", "content": "User switched from React to Vue for frontend development."}</cmd>"#.into(),
                parameters: serde_json::json!({
                    "id": "Required. The ID of the existing memory entry to update.",
                    "content": "Required. The updated text content for the memory entry."
                }),
            },
            ToolMetadata {
                name: "DeleteUserMemory".into(),
                description: "Removes/deletes a memory entry that is no longer valid, obsolete, or explicitly requested to be forgotten by the user.".into(),
                category: ActionCategory::System,
                usage_example: r#"<cmd>{"action": "delete_user_memory", "id": "uuid-v4-of-memory"}</cmd>"#.into(),
                parameters: serde_json::json!({
                    "id": "Required. The ID of the memory entry to delete."
                }),
            },
            ToolMetadata {
                name: "DiscordSendMessage".into(),
                description: "Sends a text message or embed to a Discord channel.".into(),
                category: ActionCategory::Network,
                usage_example: r#"<cmd>{"action": "discord_send_message", "channel_id": "123456789", "content": "Hello Discord!"}</cmd>"#.into(),
                parameters: serde_json::json!({
                    "channel_id": "Discord Channel Snowflake ID (string, required)",
                    "content": "Message body string (required)",
                    "reply_to": "Optional Message ID string to reply to"
                }),
            },
            ToolMetadata {
                name: "DiscordReadMessages".into(),
                description: "Reads message history from a Discord channel.".into(),
                category: ActionCategory::Network,
                usage_example: r#"<cmd>{"action": "discord_read_messages", "channel_id": "123456789", "limit": 20}</cmd>"#.into(),
                parameters: serde_json::json!({
                    "channel_id": "Discord Channel ID (string, required)",
                    "limit": "Optional number of messages to fetch (default: 20, max: 100)"
                }),
            },
            ToolMetadata {
                name: "DiscordListChannels".into(),
                description: "Lists all text and voice channels in a Discord server/guild.".into(),
                category: ActionCategory::Network,
                usage_example: r#"<cmd>{"action": "discord_list_channels", "guild_id": "987654321"}</cmd>"#.into(),
                parameters: serde_json::json!({
                    "guild_id": "Discord Server/Guild ID (string, required)"
                }),
            },
            ToolMetadata {
                name: "DiscordListGuilds".into(),
                description: "Lists all Discord servers/guilds the bot belongs to.".into(),
                category: ActionCategory::Network,
                usage_example: r#"<cmd>{"action": "discord_list_guilds"}</cmd>"#.into(),
                parameters: serde_json::json!({}),
            },
            ToolMetadata {
                name: "SlackSendMessage".into(),
                description: "Posts a text message or thread reply to a Slack channel.".into(),
                category: ActionCategory::Network,
                usage_example: r#"<cmd>{"action": "slack_send_message", "channel_id": "C12345678", "text": "Build completed!"}</cmd>"#.into(),
                parameters: serde_json::json!({
                    "channel_id": "Slack Channel ID starting with C or G (string, required)",
                    "text": "Message text string (required)",
                    "thread_ts": "Optional thread timestamp for threaded replies"
                }),
            },
            ToolMetadata {
                name: "SlackReadMessages".into(),
                description: "Reads message history from a Slack channel.".into(),
                category: ActionCategory::Network,
                usage_example: r#"<cmd>{"action": "slack_read_messages", "channel_id": "C12345678", "limit": 20}</cmd>"#.into(),
                parameters: serde_json::json!({
                    "channel_id": "Slack Channel ID (string, required)",
                    "limit": "Optional number of messages to fetch (default: 20)"
                }),
            },
            ToolMetadata {
                name: "SlackListChannels".into(),
                description: "Lists public and private channels in the Slack workspace.".into(),
                category: ActionCategory::Network,
                usage_example: r#"<cmd>{"action": "slack_list_channels", "types": "public_channel,private_channel"}</cmd>"#.into(),
                parameters: serde_json::json!({
                    "types": "Optional comma-separated channel types string"
                }),
            },
            ToolMetadata {
                name: "SlackUploadFile".into(),
                description: "Uploads a local file or document to a Slack channel.".into(),
                category: ActionCategory::Network,
                usage_example: r#"<cmd>{"action": "slack_upload_file", "channels": "C12345678", "file_path": "C:\\path\\report.pdf", "title": "Monthly Report"}</cmd>"#.into(),
                parameters: serde_json::json!({
                    "channels": "Target channel ID string (required)",
                    "file_path": "Absolute path to local file (required)",
                    "title": "Optional file title string"
                }),
            },
        ];


        match category {
            Some(cat) => all_tools
                .into_iter()
                .filter(|t| t.category == cat)
                .collect(),
            None => all_tools,
        }
    }

    pub fn get_schema(name: &str) -> Option<ToolMetadata> {
        Self::get_tools(None)
            .into_iter()
            .find(|t| t.name.to_lowercase() == name.to_lowercase())
    }
}
