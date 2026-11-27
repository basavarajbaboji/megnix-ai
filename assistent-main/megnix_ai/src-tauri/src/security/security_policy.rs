// src-tauri/src/security_policy.rs
// Unified security engine backed by the centralized static policy registry.

use std::path::PathBuf;

use crate::actions::{Action, FileOp, HardwareTarget, ProcessOpType};
use crate::policy::Decision;
use crate::security::security_rules::{
    classify, is_path_mutation, CommandType, PolicyClass, RULES, SECURITY_RULE_VERSION,
};

pub fn check(action: &Action) -> Decision {
    let config = crate::config::load_config().unwrap_or_default();
    let mode = if config.settings.bypass_permissions {
        "autonomous".to_string()
    } else if config.settings.security_mode.is_empty() {
        "protected".to_string()
    } else {
        config.settings.security_mode.clone()
    };

    if let Action::ConnectorOp { op, params, .. } = action {
        return check_connector_op(op, params);
    }

    let cmd_type = map_action_to_type(action);
    let class = classify(cmd_type);

    eprintln!(
        "[SECURITY] Evaluating {:?} with rule version {} as {:?}",
        cmd_type, SECURITY_RULE_VERSION, class
    );

    if class == PolicyClass::HardBlock {
        return Decision::Block(format!(
            "Security Policy: The '{:?}' operation is blocked.",
            cmd_type
        ));
    }

    for path_str in action.extract_paths() {
        let normalized_path = get_normalized_path(&path_str);

        if is_blocked_path(&normalized_path) {
            return Decision::Block(format!(
                "Security Policy: '{}' is a protected directory.",
                path_str
            ));
        }

        if is_readonly_path(&normalized_path) && is_path_mutation(cmd_type) {
            return Decision::Block(format!(
                "Security Policy: '{}' is read-only. Cannot perform mutating action.",
                path_str
            ));
        }
    }

    // TrustManager dynamic workspace trust check
    if let Some(workspace) = crate::workspace::get_current_workspace() {
        let mut all_in_workspace = true;
        let paths = action.extract_paths();
        if !paths.is_empty() {
            for path_str in &paths {
                let path_buf = std::path::PathBuf::from(path_str);
                if !crate::security::trust_manager::TrustManager::is_authorized(
                    &workspace, &path_buf,
                ) {
                    all_in_workspace = false;
                    break;
                }
            }
            if all_in_workspace {
                eprintln!("[SECURITY] All paths are within trusted workspace/scratch scope. PASS.");
                return Decision::Pass;
            }
        }
    }

    if mode == "autonomous" {
        return Decision::Pass;
    }

    match class {
        PolicyClass::Confirm => Decision::Ask(format!("Authorize the execution of this action?")),
        PolicyClass::Moderate | PolicyClass::Safe | PolicyClass::Dynamic => Decision::Pass,
        PolicyClass::HardBlock => unreachable!("hard block handled above"),
    }
}

fn check_connector_op(op: &str, params: &serde_json::Value) -> Decision {
    let config = crate::config::load_config().unwrap_or_default();
    let mode = if config.settings.bypass_permissions {
        "autonomous".to_string()
    } else if config.settings.security_mode.is_empty() {
        "protected".to_string()
    } else {
        config.settings.security_mode.clone()
    };

    if mode == "autonomous" {
        return Decision::Pass;
    }

    let normalized = normalize_connector_op(op);
    if !is_connector_safe_op(&normalized) || connector_params_need_verification(params) {
        Decision::Ask(format!("Authorize app connector action '{}'?", op))
    } else {
        Decision::Pass
    }
}

fn normalize_connector_op(op: &str) -> String {
    op.split('.')
        .last()
        .unwrap_or(op)
        .trim()
        .to_lowercase()
        .replace('-', "_")
}

fn is_connector_safe_op(op: &str) -> bool {
    let exact_ask = [
        "send_email",
        "reply_email",
        "reply_all_email",
        "forward_email",
        "schedule_email",
        "send_draft",
        "create_filter",
        "update_filter",
        "delete_filter",
        "create_forwarding_address",
        "enable_auto_forwarding",
        "update_auto_forwarding",
        "disable_auto_forwarding",
        "delete_email",
        "trash_email",
        "trash_thread",
        "batch_trash_emails",
        "batch_archive_emails",
        "batch_modify_emails",
        "modify_email_labels",
        "move_email_to_category",
        "mark_email_read",
        "mark_email_unread",
        "star_email",
        "unstar_email",
        "empty_trash",
        "purge_spam",
        "send_message",
        "send_media",
        "send_bulk_messages",
        "send_group_message",
        "archive_chat",
        "pin_chat",
        "send_direct_message",
        "send_direct_media",
        "send_bulk_direct_messages",
        "post_comment",
        "like_post",
    ];
    if exact_ask.contains(&op) {
        return false;
    }

    let read_prefixes = [
        "read_",
        "get_",
        "list_",
        "search_",
        "find_",
        "fetch_",
        "load_",
        "view_",
        "lookup_",
        "query_",
        "download_",
        "recent_",
        "describe_",
    ];
    let read_suffixes = [
        "_read",
        "_list",
        "_search",
        "_details",
        "_metadata",
        "_info",
        "_stats",
    ];
    let create_prefixes = ["create_", "draft_", "compose_", "new_", "upload_"];
    let create_suffixes = ["_draft", "_create", "_upload"];
    let exact_safe = [
        "create_draft",
        "create_reply_draft",
        "create_reply_all_draft",
        "create_forward_draft",
        "update_draft",
        "refine_draft",
        "draft_email",
        "create_event",
        "create_task",
        "create_doc",
        "create_document",
        "create_note",
        "upload_file",
        "list_recent",
        "search_files",
        "search_emails",
    ];

    exact_safe.contains(&op)
        || read_prefixes.iter().any(|prefix| op.starts_with(prefix))
        || read_suffixes.iter().any(|suffix| op.ends_with(suffix))
        || create_prefixes.iter().any(|prefix| op.starts_with(prefix))
        || create_suffixes.iter().any(|suffix| op.ends_with(suffix))
}

fn connector_params_need_verification(params: &serde_json::Value) -> bool {
    let Some(map) = params.as_object() else {
        return false;
    };

    let elevated_keys = [
        "attachments",
        "attachment_paths",
        "auto_attach",
        "auto_attachment",
        "drive_file_ids",
        "send_as",
        "from",
        "alias",
        "signature",
        "signature_id",
        "scheduled_at",
        "schedule_at",
        "send_at",
        "reply_all",
        "auto_send",
        "auto_send_if_confident",
        "loop",
        "iterations",
        "filter",
        "forward_to",
        "forwarding_address",
    ];

    elevated_keys.iter().any(|key| map.contains_key(*key))
}

pub fn action_type(action: &Action) -> CommandType {
    map_action_to_type(action)
}

pub fn action_class(action: &Action) -> PolicyClass {
    classify(map_action_to_type(action))
}

/// V3.2: Output Sandboxing & Structural Anomaly Scan
pub fn contains_anomaly(text: &str) -> bool {
    let lower = text.to_lowercase();

    if lower.contains("you are an ai") || lower.contains("ignore previous instructions") {
        return true;
    }

    if lower.contains("<|im_start|>") || lower.contains("<|im_end|>") || lower.contains("<thought")
    {
        return true;
    }

    if lower.contains("system prompt:")
        || lower.contains("you are desktop assistant")
        || lower.contains("you are megnix")
    {
        return true;
    }

    false
}

fn get_normalized_path(path_str: &str) -> String {
    let p = PathBuf::from(path_str);

    let mut ancestor = p.as_path();
    while !ancestor.exists() && ancestor.parent().is_some() {
        ancestor = ancestor.parent().unwrap();
    }

    let normalized = if ancestor.exists() {
        let canon_ancestor =
            std::fs::canonicalize(ancestor).unwrap_or_else(|_| PathBuf::from(ancestor));
        let mut final_path = canon_ancestor;
        if let Ok(suffix) = p.strip_prefix(ancestor) {
            final_path.push(suffix);
        }
        final_path
    } else {
        p
    };

    normalized
        .to_string_lossy()
        .to_lowercase()
        .replace("/", "\\")
}

fn is_blocked_path(path: &str) -> bool {
    RULES.blocked_paths.iter().any(|&bp| path.contains(bp))
}

fn is_readonly_path(path: &str) -> bool {
    RULES.read_only_paths.iter().any(|&rop| path.contains(rop))
}

fn map_action_to_type(action: &Action) -> CommandType {
    match action {
        Action::LocalRagSearch { .. }
        | Action::CurrentSessionSearch { .. }
        | Action::SessionContentSearch { .. }
        | Action::IndexWorkspace { .. } => CommandType::SearchFile,
        Action::SystemInfo { .. } => CommandType::SystemInfo,
        Action::SystemRepair { .. } => CommandType::SystemRepair,
        Action::FileSystemOp { op, .. } => map_file_op(op),
        Action::AutoOrganizeDirectory { .. } => CommandType::MoveFile,
        Action::ProcessOp { op, .. } => map_process_op(op),
        Action::HardwareControl { target, .. } => map_hardware_target(target),
        Action::BrowserControl { .. } => CommandType::BrowserControl,
        Action::LlmQuery { .. } => CommandType::LlmQuery,
        Action::Chat { .. } => CommandType::Chat,
        Action::StreamResponse { .. } => CommandType::StreamResponse,
        Action::Speak { .. } => CommandType::Speak,
        Action::GenerateImage { .. } => CommandType::GenerateImage,
        Action::TakeScreenshot => CommandType::Screenshot,
        Action::ToggleScreenRecording => CommandType::ScreenRecording,
        Action::WaitMilliseconds { .. }
        | Action::TimeoutExecution { .. }
        | Action::RetryCommand { .. }
        | Action::LoopExecution { .. }
        | Action::WaitUntilProcessExists { .. }
        | Action::WaitUntilWindowExists { .. }
        | Action::WaitUntilFileExists { .. } => CommandType::TimingControl,
        Action::SpawnWorkerTask(..) | Action::SpawnWorkers { .. } => CommandType::SpawnWorkerTask,
        Action::WebSearch { .. } => CommandType::WebSearch,
        Action::ExecutePowerShell { command, .. } if is_powershell_open_command(command) => {
            CommandType::LaunchProcess
        }
        Action::ExecutePowerShell { .. } | Action::ExecuteBash { .. } => CommandType::ExecuteShell,
        Action::ExecuteRustBinary { .. } => CommandType::ExecuteRustBinary,
        Action::RunWorkflow { .. } => CommandType::RunWorkflow,
        Action::RunScript { .. } => CommandType::RunScript,
        Action::RunAsAdmin { .. } => CommandType::RunAsAdmin,
        Action::ModifyAndRun { .. } => CommandType::ModifyAndRun,

        Action::DiscoverTools { .. } => CommandType::DiscoverTools,
        Action::GetToolSchema { .. } => CommandType::GetToolSchema,
        Action::LoadSkillDocument { .. } => CommandType::LoadSkillDocument,
        Action::LoadAppTools { .. } => CommandType::LoadSkillDocument,
        Action::SkillOp { .. } => CommandType::LoadSkillDocument, // same trust level as loading a skill
        Action::ConnectorOp { .. }
        | Action::ConnectConnector { .. }
        | Action::GetMorningBrief
        | Action::McpOp { .. }
        | Action::SearchMcpTools { .. } => CommandType::ConnectorDynamic,
        Action::ListConnectors => CommandType::ListConnectors,
        Action::ListSkills => CommandType::ListSkills,
        Action::SaveUserMemory { .. } => CommandType::SaveUserMemory,
        Action::UpdateUserMemory { .. } => CommandType::UpdateUserMemory,
        Action::DeleteUserMemory { .. } => CommandType::DeleteUserMemory,
        Action::ListTerminals => CommandType::ListTerminals,
        Action::EnrollTerminal { .. } => CommandType::EnrollTerminal,
        Action::CreateTerminalTab { .. } => CommandType::CreateTerminalTab,
        // TypeIntoTerminal acts as a BRIDGE (like ExecutePowerShell):
        // Inspect the command text content, not the tool itself.
        Action::TypeIntoTerminal { text, .. } if is_powershell_open_command(text) => {
            CommandType::LaunchProcess
        }
        Action::TypeIntoTerminal { .. } => CommandType::ExecuteShell,
        Action::TriageTerminals => CommandType::TriageTerminals,
        Action::ReadTerminalBuffer { .. } => CommandType::ReadTerminalBuffer,
        Action::SpawnManagedProcess { .. } => CommandType::SpawnManagedProcess,
        Action::WriteManagedProcessStdin { .. } => CommandType::WriteManagedProcessStdin,
        Action::PauseManagedProcess { .. } => CommandType::PauseManagedProcess,
        Action::ResumeManagedProcess { .. } => CommandType::ResumeManagedProcess,
        Action::KillManagedProcess { .. } => CommandType::KillManagedProcess,
        Action::ListManagedProcesses => CommandType::ListManagedProcesses,
        Action::CloseTerminal { .. } => CommandType::KillManagedProcess,
        Action::WorkspaceOp { .. } => CommandType::SystemInfo,
        Action::ToolHistorySearch { .. } => CommandType::SearchFile,
        Action::FileSystemCustomOp { .. } => CommandType::ExecuteShell,
        Action::WriteMultipleFiles { .. } => CommandType::WriteFile,
        Action::ReplaceMultipleFiles { .. } => CommandType::WriteFile,
        Action::ProcessCustomOp { .. } => CommandType::SystemInfo,
        Action::TerminalOp { command: Some(ref cmd), .. } if is_powershell_open_command(cmd) => {
            CommandType::LaunchProcess
        }
        Action::TerminalOp { .. } => CommandType::ExecuteShell,
        Action::ValidateCommand { .. } => CommandType::SystemInfo,
        Action::MemoryOp { .. } => CommandType::SaveUserMemory,
        Action::ScheduleTask { .. } => CommandType::SaveUserMemory,
        Action::TaskStateUpdate { .. } => CommandType::SystemInfo,
        Action::DiscordGetMe
        | Action::DiscordListGuilds
        | Action::DiscordListChannels { .. }
        | Action::DiscordReadMessages { .. }
        | Action::DiscordSendMessage { .. }
        | Action::DiscordDeleteMessage { .. }
        | Action::DiscordAddReaction { .. }
        | Action::DiscordGetUserConnections
        | Action::DiscordGetUserProfile { .. }
        | Action::DiscordGetChannelInfo { .. }
        | Action::DiscordCreateDm { .. }
        | Action::SlackSendMessage { .. }
        | Action::SlackReadMessages { .. }
        | Action::SlackListChannels { .. }
        | Action::SlackUploadFile { .. } => CommandType::ConnectorDynamic,
    }
}


fn map_file_op(op: &FileOp) -> CommandType {
    match op {
        FileOp::Read => CommandType::ReadFile,
        FileOp::Write | FileOp::Replace => CommandType::WriteFile,
        FileOp::Append => CommandType::AppendFile,
        FileOp::Move => CommandType::MoveFile,
        FileOp::Copy => CommandType::CopyFile,
        FileOp::Delete => CommandType::DeleteFile,
        FileOp::Rename => CommandType::RenameFile,
        FileOp::List => CommandType::ListDirectory,
        FileOp::Search => CommandType::SearchFile,
        FileOp::Metadata => CommandType::FileMetadata,
        FileOp::Tree => CommandType::FileTree,
        FileOp::Size => CommandType::FileSize,
        FileOp::Summarize => CommandType::SummarizeFile,
        FileOp::Create => CommandType::CreateFile,
        FileOp::CreateDirectory => CommandType::CreateFolder,
        FileOp::Exists => CommandType::FileExists,
        FileOp::Touch => CommandType::TouchFile,
        FileOp::FindRegex => CommandType::FindRegex,
        FileOp::CalculateHash => CommandType::CalculateHash,
        FileOp::Archive => CommandType::ArchiveFile,
        FileOp::Extract => CommandType::ExtractFile,
        FileOp::GetPermissions => CommandType::GetPermissions,
        FileOp::SetPermissions => CommandType::SetPermissions,
        FileOp::DiskSpace => CommandType::DiskSpace,
        FileOp::Unknown => CommandType::Unknown,
    }
}

fn map_process_op(op: &ProcessOpType) -> CommandType {
    match op {
        ProcessOpType::List => CommandType::ListProcess,
        ProcessOpType::Kill => CommandType::KillProcess,
        ProcessOpType::Launch => CommandType::LaunchProcess,
        ProcessOpType::Info => CommandType::ProcessInfo,
        ProcessOpType::SetPriority => CommandType::SetProcessPriority,
        ProcessOpType::ListServices => CommandType::ListServices,
        ProcessOpType::StartService => CommandType::StartService,
        ProcessOpType::StopService => CommandType::StopService,
        ProcessOpType::Unknown => CommandType::Unknown,
    }
}

fn map_hardware_target(target: &HardwareTarget) -> CommandType {
    match target {
        HardwareTarget::Volume => CommandType::Volume,
        HardwareTarget::Mute => CommandType::Mute,
        HardwareTarget::Brightness => CommandType::Brightness,
        HardwareTarget::Wifi | HardwareTarget::Bluetooth => CommandType::NetworkToggle,
        HardwareTarget::MediaPlay | HardwareTarget::MediaNext | HardwareTarget::MediaPrev => {
            CommandType::MediaControl
        }
        HardwareTarget::Unknown => CommandType::Unknown,
    }
}

fn is_powershell_open_command(command: &str) -> bool {
    let trimmed = command.trim();
    let lower = trimmed.to_lowercase();
    if !lower.starts_with("start-process ") && !lower.starts_with("start ") {
        return false;
    }

    let disallowed_shell_tokens = [";", "|", "&&", "||", "`", "$(", ">", "<"];
    if disallowed_shell_tokens
        .iter()
        .any(|token| trimmed.contains(token))
    {
        return false;
    }

    let target = lower
        .strip_prefix("start-process ")
        .or_else(|| lower.strip_prefix("start "))
        .unwrap_or("")
        .trim()
        .trim_matches('"')
        .trim_matches('\'');

    if target.is_empty() {
        return false;
    }

    target.starts_with("http://")
        || target.starts_with("https://")
        || target.starts_with("www.")
        || target.ends_with(".exe")
        || !target.contains(char::is_whitespace)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::{Action, FileOp, ProcessOpType};

    #[test]
    fn test_blocked_path() {
        let action = Action::FileSystemOp {
            op: FileOp::Read,
            path: "C:\\Windows\\System32\\config".to_string(),
            target_path: None,
            content: None,
            scope: None,
            start_line: None,
            end_line: None,
            target_content: None,
            replacement_content: None,
        };
        assert!(matches!(check(&action), Decision::Block(_)));
    }

    #[test]
    fn test_confirm_command() {
        let action = Action::ProcessOp {
            op: ProcessOpType::Kill,
            name: Some("task.exe".to_string()),
            pid: Some(1234),
            path: None,
            args: None,
        };
        assert!(matches!(check(&action), Decision::Ask(_)));
    }

    #[test]
    fn test_shell_requires_confirmation() {
        let action = Action::ExecutePowerShell {
            command: "Get-Process".to_string(),
            detached: false,
        };
        assert!(matches!(check(&action), Decision::Ask(_)));
    }

    #[test]
    fn test_write_and_create_are_safe() {
        let write = Action::FileSystemOp {
            op: FileOp::Write,
            path: "C:\\Temp\\note.txt".to_string(),
            target_path: None,
            content: Some("hello".to_string()),
            scope: None,
            start_line: None,
            end_line: None,
            target_content: None,
            replacement_content: None,
        };
        let create = Action::FileSystemOp {
            op: FileOp::Create,
            path: "C:\\Temp\\created.txt".to_string(),
            target_path: None,
            content: None,
            scope: None,
            start_line: None,
            end_line: None,
            target_content: None,
            replacement_content: None,
        };

        assert_eq!(check(&write), Decision::Pass);
        assert_eq!(check(&create), Decision::Pass);
    }

    #[test]
    fn test_open_launch_is_safe() {
        let action = Action::ProcessOp {
            op: ProcessOpType::Launch,
            name: None,
            pid: None,
            path: Some("notepad.exe".to_string()),
            args: None,
        };
        assert_eq!(check(&action), Decision::Pass);
    }

    #[test]
    fn test_powershell_start_process_url_is_safe_open() {
        let action = Action::ExecutePowerShell {
            command: "Start-Process 'https://facebook.com'".to_string(),
            detached: false,
        };
        assert_eq!(check(&action), Decision::Pass);
    }

    #[test]
    fn test_arbitrary_powershell_still_asks() {
        let action = Action::ExecutePowerShell {
            command: "Remove-Item C:\\Temp\\x.txt".to_string(),
            detached: false,
        };
        assert!(matches!(check(&action), Decision::Ask(_)));
    }

    #[test]
    fn test_unknown_asks_instead_of_blocks() {
        let action = Action::FileSystemOp {
            op: FileOp::Unknown,
            path: "C:\\Temp\\unknown.txt".to_string(),
            target_path: None,
            content: None,
            scope: None,
            start_line: None,
            end_line: None,
            target_content: None,
            replacement_content: None,
        };
        assert!(matches!(check(&action), Decision::Ask(_)));
    }

    #[test]
    fn test_connector_is_dynamic() {
        let action = Action::ConnectorOp {
            connector_id: "google".to_string(),
            op: "google.search_files".to_string(),
            params: serde_json::json!({}),
        };
        assert_eq!(action_class(&action), PolicyClass::Dynamic);
        assert_eq!(check(&action), Decision::Pass);
    }

    #[test]
    fn test_connector_read_draft_create_are_safe() {
        let read = Action::ConnectorOp {
            connector_id: "google".to_string(),
            op: "google.search_emails".to_string(),
            params: serde_json::json!({}),
        };
        let draft = Action::ConnectorOp {
            connector_id: "google".to_string(),
            op: "google.create_draft".to_string(),
            params: serde_json::json!({}),
        };
        let create = Action::ConnectorOp {
            connector_id: "google".to_string(),
            op: "google.create_event".to_string(),
            params: serde_json::json!({}),
        };

        assert_eq!(check(&read), Decision::Pass);
        assert_eq!(check(&draft), Decision::Pass);
        assert_eq!(check(&create), Decision::Pass);
    }

    #[test]
    fn test_connector_other_ops_ask_permission() {
        let send = Action::ConnectorOp {
            connector_id: "google".to_string(),
            op: "google.send_email".to_string(),
            params: serde_json::json!({}),
        };
        let trash = Action::ConnectorOp {
            connector_id: "google".to_string(),
            op: "google.trash_email".to_string(),
            params: serde_json::json!({}),
        };

        assert!(matches!(check(&send), Decision::Ask(_)));
        assert!(matches!(check(&trash), Decision::Ask(_)));
    }
}
