// src-tauri/src/actions.rs
// Hierarchical Meta-Tool Architecture (v5 Final Hardened)

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum ActionCategory {
    #[default]
    System,
    File,
    Process,
    Window,
    Hardware,
    Network,
    Automation,
    Browser,
    Document,
}

impl Action {
    /// Semantic action name for telemetry, logging, and plan alignment
    pub fn name(&self) -> &'static str {
        match self {
            Action::SystemInfo { .. } => "SystemInfo",
            Action::SystemRepair { .. } => "SystemRepair",
            Action::FileSystemOp { .. } => "FileSystemOp",
            Action::FileSystemCustomOp { .. } => "FileSystemCustomOp",
            Action::WriteMultipleFiles { .. } => "WriteMultipleFiles",
            Action::ReplaceMultipleFiles { .. } => "ReplaceMultipleFiles",
            Action::AutoOrganizeDirectory { .. } => "AutoOrganizeDirectory",
            Action::ProcessOp { .. } => "ProcessOp",
            Action::HardwareControl { .. } => "HardwareControl",
            Action::BrowserControl { .. } => "BrowserControl",
            Action::ExecuteRustBinary { .. } => "ExecuteRustBinary",
            Action::RunWorkflow { .. } => "RunWorkflow",
            Action::RunScript { .. } => "RunScript",
            Action::ModifyAndRun { .. } => "ModifyAndRun",
            Action::WaitMilliseconds { .. } => "WaitMilliseconds",
            Action::TimeoutExecution { .. } => "TimeoutExecution",
            Action::RetryCommand { .. } => "RetryCommand",
            Action::LoopExecution { .. } => "LoopExecution",
            Action::WaitUntilFileExists { .. } => "WaitUntilFileExists",
            Action::MemoryOp { .. } => "MemoryOp",
            Action::ScheduleTask { .. } => "ScheduleTask",
            _ => "Action",
        }
    }

    /// EXTRACTOR: Centralized path identification for all security layers.
    /// Ensures Layer 2 (Policy), Layer 7 (Sandbox), and Layer 9 (Execution) all see the same targets.
    pub fn extract_paths(&self) -> Vec<String> {
        let mut paths = Vec::new();
        match self {
            Action::FileSystemOp {
                path, target_path, ..
            } => {
                paths.push(path.clone());
                if let Some(ref t) = target_path {
                    paths.push(t.clone());
                }
            }
            Action::ReplaceMultipleFiles { files, .. } => {
                for f in files {
                    paths.push(f.path.clone());
                }
            }
            Action::ProcessOp { path, .. } => {
                if let Some(ref p) = path {
                    paths.push(p.clone());
                }
            }
            Action::BrowserControl { cmd, value, .. } if cmd == "save_to" => {
                if let Some(ref v) = value {
                    paths.push(v.clone());
                }
            }
            Action::WaitUntilFileExists { file_path, .. } => {
                paths.push(file_path.clone());
            }
            Action::ExecuteRustBinary { path, .. } => {
                paths.push(path.clone());
            }
            Action::RunWorkflow { path, .. } => {
                paths.push(path.clone());
            }
            Action::RunScript { path, .. } => {
                paths.push(path.clone());
            }
            Action::ModifyAndRun { path, .. } => {
                paths.push(path.clone());
            }
            _ => {}
        }
        paths
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum SystemInfoTarget {
    Cpu,
    Memory,
    Disk,
    Network,
    Gpu,
    Processes,
    Uptime,
    Battery,
    Temperature,
    Frequency,
    Load,
    FreeSpace,
    Health,
    DriveInfo,
    MountPoints,
    IoStats,
    ProcessInfo,
    ForegroundProcess,
    RunningApps,
    ProcessTree,
    AppUsage,
    SystemInfo,
    BootTime,
    Timezone,
    Locale,
    Interfaces,
    BluetoothStatus,
    OsVersion,
    Hostname,
    User,
    MachineId,
    NetworkUsage,
    DnsResolve,
    BatteryHealth,
    PowerState,
    ScreenResolution,
    DisplayInfo,
    AudioDevices,
    VolumeLevel,
    InputDevices,
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum SystemRepairType {
    ClearTempFiles,
    ClearCache,
    ClearAppCache,
    CleanupDownloadsTemp,
    CleanupLogs,
    RestartAgent,
    ResetAgentState,
    ReloadModels,
    ReinitializeTools,
    ReattachBrowser,
    ReloadPage,
    ClearBrowserCache,
    ClearBrowserStorage,
    ResetAgentMemory,
    FlushDns,
    RenewIp,
    RestartNetworkService,
    ResetNetworkAdapter,
    RestartAudioService,
    RestartBrowser,
    RestartAudio,
    ReinitializeDisplay,
    ResetAudioDevice,
    ReinitializeMicrophone,
    ReinitializeSpeakers,
    RefreshDisplay,
    ResetBrightnessAuto,
    RestartNetworkStack,
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub enum FileOp {
    #[serde(
        alias = "Read",
        alias = "read",
        alias = "read_text_file",
        alias = "read_file",
        alias = "file_read",
        alias = "cat",
        alias = "view"
    )]
    Read,
    #[serde(
        alias = "Write",
        alias = "write",
        alias = "write_text_file",
        alias = "write_file",
        alias = "file_write",
        alias = "save"
    )]
    Write,
    #[serde(
        alias = "Replace",
        alias = "replace",
        alias = "replace_content",
        alias = "replace_file_content",
        alias = "edit",
        alias = "patch"
    )]
    Replace,
    #[serde(alias = "Append", alias = "append")]
    Append,
    #[serde(
        alias = "Move",
        alias = "move",
        alias = "mv",
        alias = "move_file",
        alias = "rename_file"
    )]
    Move,
    #[serde(alias = "Copy", alias = "copy", alias = "cp", alias = "copy_file")]
    Copy,
    #[serde(
        alias = "Delete",
        alias = "delete",
        alias = "remove",
        alias = "delete_file",
        alias = "remove_file"
    )]
    Delete,
    #[serde(alias = "Rename", alias = "rename")]
    Rename,
    #[serde(
        alias = "List",
        alias = "list",
        alias = "ls",
        alias = "list_files",
        alias = "list_dir",
        alias = "dir"
    )]
    List,
    #[serde(
        alias = "Search",
        alias = "search",
        alias = "search_files",
        alias = "grep_search",
        alias = "grep"
    )]
    Search,
    #[serde(alias = "Info", alias = "info", alias = "metadata")]
    Metadata,
    #[serde(alias = "Tree", alias = "tree", alias = "list_tree")]
    Tree,
    #[serde(alias = "Size", alias = "size", alias = "get_size")]
    Size,
    #[serde(alias = "Summarize", alias = "summarize")]
    Summarize,
    #[serde(alias = "Create", alias = "create")]
    Create,
    #[serde(alias = "CreateDirectory", alias = "create_directory", alias = "mkdir")]
    CreateDirectory,
    #[serde(alias = "Exists", alias = "exists")]
    Exists,
    #[serde(alias = "Touch", alias = "touch")]
    Touch,
    #[serde(alias = "FindRegex", alias = "find_regex")]
    FindRegex,
    #[serde(alias = "CalculateHash", alias = "calculate_hash", alias = "hash")]
    CalculateHash,
    #[serde(alias = "Archive", alias = "archive", alias = "zip")]
    Archive,
    #[serde(alias = "Extract", alias = "extract", alias = "unzip")]
    Extract,
    #[serde(alias = "GetPermissions", alias = "get_permissions")]
    GetPermissions,
    #[serde(alias = "SetPermissions", alias = "set_permissions")]
    SetPermissions,
    #[serde(alias = "DiskSpace", alias = "disk_space", alias = "df")]
    DiskSpace,
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum FileScope {
    Workspace,
    Scratch,
    Documents,
    Downloads,
    Desktop,
    Home,
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum ProcessOpType {
    List,
    Kill,
    Launch,
    Info,
    SetPriority,
    ListServices,
    StartService,
    StopService,
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum HardwareTarget {
    Volume,
    Mute,
    Brightness,
    Wifi,
    Bluetooth,
    MediaPlay,
    MediaNext,
    MediaPrev,
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FileEntry {
    pub path: String,
    pub content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FileReplaceEntry {
    pub path: String,
    #[serde(alias = "target_content", alias = "old_str")]
    pub target: String,
    #[serde(alias = "replacement_content", alias = "new_str")]
    pub replacement: String,
    #[serde(default)]
    pub start_line: Option<usize>,
    #[serde(default)]
    pub end_line: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum Action {
    // --- The 6 Hubs (Hierarchical Meta-Tools) ---
    SystemInfo {
        targets: Vec<SystemInfoTarget>,
    },
    SystemRepair {
        repair: SystemRepairType,
    },
    #[serde(
        alias = "file_system_op",
        alias = "file_op",
        alias = "file",
        alias = "read_text_file",
        alias = "read_file",
        alias = "write_file",
        alias = "list_dir"
    )]
    FileSystemOp {
        op: FileOp,
        path: String,
        #[serde(default)]
        target_path: Option<String>,
        #[serde(default)]
        content: Option<String>,
        #[serde(default)]
        scope: Option<FileScope>,
        #[serde(default)]
        start_line: Option<usize>,
        #[serde(default)]
        end_line: Option<usize>,
        #[serde(default, alias = "target")]
        target_content: Option<String>,
        #[serde(default, alias = "replacement")]
        replacement_content: Option<String>,
    },
    FileSystemCustomOp {
        op: String,
        path: String,
        #[serde(default)]
        target_path: Option<String>,
        #[serde(default)]
        content: Option<String>,
        #[serde(default)]
        scope: Option<FileScope>,
    },
    WriteMultipleFiles {
        files: Vec<FileEntry>,
        #[serde(default)]
        scope: Option<FileScope>,
    },
    #[serde(
        alias = "replace_multiple_files",
        alias = "multi_replace_file_content",
        alias = "batch_replace"
    )]
    ReplaceMultipleFiles {
        files: Vec<FileReplaceEntry>,
        #[serde(default)]
        scope: Option<FileScope>,
    },
    AutoOrganizeDirectory {
        path: String,
        categories: Vec<String>,
    },
    ProcessOp {
        op: ProcessOpType,
        #[serde(default)]
        name: Option<String>,
        #[serde(default)]
        pid: Option<u32>,
        #[serde(default)]
        path: Option<String>,
        #[serde(default)]
        args: Option<Vec<String>>,
    },
    ProcessCustomOp {
        op: String,
        #[serde(default)]
        name: Option<String>,
        #[serde(default)]
        pid: Option<u32>,
        #[serde(default)]
        path: Option<String>,
        #[serde(default)]
        args: Option<Vec<String>>,
    },
    TerminalOp {
        op: String,
        #[serde(default)]
        command: Option<String>,
        #[serde(default)]
        tab_id: Option<String>,
        #[serde(default)]
        press_enter: bool,
    },
    HardwareControl {
        target: HardwareTarget,
        #[serde(default)]
        value: Option<i32>,
        #[serde(default)]
        enabled: Option<bool>,
    },
    BrowserControl {
        #[serde(alias = "command")]
        cmd: String,
        #[serde(default, alias = "ref")]
        selector: Option<String>,
        #[serde(default)]
        value: Option<String>,
        #[serde(default)]
        params: Option<serde_json::Value>,
    },

    // --- Core Agent & Communication ---
    LlmQuery {
        prompt: String,
    },
    Chat {
        content: String,
    },
    StreamResponse {
        text: String,
    },
    Speak {
        text: String,
    },

    #[serde(rename = "generate_image")]
    GenerateImage {
        prompt: String,
        #[serde(default)]
        negative_prompt: Option<String>,
        #[serde(default)]
        width: Option<u32>,
        #[serde(default)]
        height: Option<u32>,
        #[serde(default)]
        steps: Option<u32>,
        #[serde(default)]
        guidance: Option<f32>,
        #[serde(default)]
        model: Option<String>,
    },

    #[serde(rename = "take_screenshot")]
    TakeScreenshot,

    #[serde(rename = "toggle_screen_recording")]
    ToggleScreenRecording,

    // Timing & Control
    WaitMilliseconds {
        ms: u64,
    },
    TimeoutExecution {
        timeout_ms: u64,
        call: Box<ActionCall>,
    },
    RetryCommand {
        max_retries: u32,
        call: Box<ActionCall>,
    },
    LoopExecution {
        iterations: u32,
        call: Box<ActionCall>,
    },

    // Special Wait Actions
    WaitUntilProcessExists {
        process_name: String,
        timeout_ms: u64,
    },
    WaitUntilWindowExists {
        window_title: String,
        timeout_ms: u64,
    },
    WaitUntilFileExists {
        file_path: String,
        timeout_ms: u64,
    },

    // Dynamic Orchestration
    SpawnWorkerTask(WorkerTask),
    #[serde(rename = "spawn_workers")]
    SpawnWorkers {
        workers: Vec<WorkerTask>,
    },

    WebSearch {
        query: String,
        #[serde(default)]
        deep_search: bool,
        #[serde(default)]
        research_mode: bool,
    },

    LocalRagSearch {
        query: String,
    },
    CurrentSessionSearch {
        query: String,
        #[serde(default)]
        limit: Option<usize>,
    },
    SessionContentSearch {
        query: String,
        #[serde(default)]
        focus: Option<String>,
        #[serde(default)]
        limit: Option<usize>,
    },
    ToolHistorySearch {
        query: String,
        scope: String,
        #[serde(default)]
        limit: Option<usize>,
    },
    IndexWorkspace {
        path: String,
    },

    #[serde(rename = "memory_op")]
    MemoryOp {
        op: String,
        #[serde(default)]
        key: Option<String>,
        #[serde(default)]
        value: Option<String>,
    },

    #[serde(
        rename = "schedule_task",
        alias = "scheduled_task",
        alias = "create_scheduled_task",
        alias = "reminder",
        alias = "schedule_reminder"
    )]
    ScheduleTask {
        op: String,
        #[serde(default)]
        id: Option<String>,
        #[serde(default)]
        title: Option<String>,
        #[serde(default)]
        description: Option<String>,
        #[serde(default)]
        time: Option<String>,
        #[serde(default)]
        priority: Option<String>,
        #[serde(default)]
        situation: Option<String>,
        #[serde(default)]
        recurrence: Option<String>,
        #[serde(default)]
        new_time: Option<String>,
        #[serde(default)]
        reason: Option<String>,
    },

    #[serde(
        rename = "task_state_update",
        alias = "TaskStateUpdate",
        alias = "state_update",
        alias = "update_task_state"
    )]
    TaskStateUpdate {
        #[serde(default)]
        current_objective: Option<String>,
        #[serde(default)]
        completed_milestone: Option<String>,
        #[serde(default)]
        discovered_fact: Option<String>,
    },

    // Integrated Execution Hub (v6)
    ExecutePowerShell {
        command: String,
        #[serde(default)]
        detached: bool,
    },
    ExecuteBash {
        command: String,
        #[serde(default)]
        detached: bool,
    },
    ExecuteRustBinary {
        path: String,
        #[serde(default)]
        args: Vec<String>,
    },
    McpOp {
        #[serde(default)]
        server: Option<String>,
        #[serde(default)]
        tool: String,
        #[serde(default)]
        arguments: Option<serde_json::Value>,
        #[serde(default)]
        params: Option<serde_json::Value>,
    },
    SearchMcpTools {
        #[serde(default)]
        query: String,
    },
    RunWorkflow {
        path: String,
    },
    RunScript {
        path: String,
        lang: String,
    },
    RunAsAdmin {
        command: String,
        #[serde(default)]
        args: Option<Vec<String>>,
    },
    ModifyAndRun {
        path: String,
        target: String,
        replacement: String,
        lang: String,
    },

    // Dynamic Discovery (Small Prompt Architecture)
    DiscoverTools {
        #[serde(default)]
        category: Option<ActionCategory>,
    },
    GetToolSchema {
        tool_name: String,
    },
    LoadSkillDocument {
        name: String,
    },
    #[serde(alias = "load_app_tools")]
    LoadAppTools {
        #[serde(default)]
        provider: String,
        #[serde(default)]
        app: String,
    },

    /// AI self-modification skill operation.
    /// op: "update" — overwrite a user skill's content (AI-authored improvements only).
    /// op: "list"   — return all available skill names and descriptions.
    SkillOp {
        op: String, // "update" | "list"
        #[serde(default)]
        name: Option<String>, // required for "update"
        #[serde(default)]
        content: Option<String>, // new markdown content for "update"
    },

    // External App Connectors (v7)
    ConnectorOp {
        connector_id: String,
        op: String,
        params: serde_json::Value,
    },
    ConnectConnector {
        connector_id: String,
    },
    GetMorningBrief,

    // Discord Actions
    DiscordGetMe,
    DiscordListGuilds,
    DiscordListChannels {
        #[serde(default)]
        guild_id: String,
    },
    DiscordReadMessages {
        channel_id: String,
        #[serde(default)]
        limit: Option<u32>,
    },
    DiscordSendMessage {
        channel_id: String,
        content: String,
        #[serde(default)]
        reply_to: Option<String>,
    },
    DiscordDeleteMessage {
        channel_id: String,
        message_id: String,
    },
    DiscordAddReaction {
        channel_id: String,
        message_id: String,
        emoji: String,
    },
    DiscordGetUserConnections,
    DiscordGetUserProfile {
        user_id: String,
    },
    DiscordGetChannelInfo {
        channel_id: String,
    },
    DiscordCreateDm {
        recipient_id: String,
    },

    // Slack Actions
    SlackSendMessage {
        channel_id: String,
        text: String,
        #[serde(default)]
        thread_ts: Option<String>,
    },
    SlackReadMessages {
        channel_id: String,
        #[serde(default)]
        limit: Option<u32>,
    },
    SlackListChannels {
        #[serde(default)]
        types: Option<String>,
    },
    SlackUploadFile {
        channels: String,
        file_path: String,
        #[serde(default)]
        title: Option<String>,
    },

    // Terminal RAG & Active Orchestration (Phase 5)
    ListTerminals,
    EnrollTerminal {
        pid: u32,
    },
    CreateTerminalTab {
        #[serde(default)]
        shell: Option<String>,
        #[serde(default)]
        title: Option<String>,
    },
    TypeIntoTerminal {
        #[serde(default)]
        pid: Option<u32>,
        text: String,
        #[serde(default, alias = "pressEnter")]
        press_enter: bool,
    },
    TriageTerminals,
    ReadTerminalBuffer {
        #[serde(default)]
        pid: Option<u32>,
        #[serde(default)]
        lines: Option<String>,
        #[serde(default)]
        grep: Option<String>,
    },
    CloseTerminal {
        #[serde(default)]
        pid: Option<u32>,
        #[serde(default)]
        uuid: Option<String>,
    },

    // Managed terminal/process sessions owned by the app.
    SpawnManagedProcess {
        cmd_str: String,
        #[serde(default)]
        args: Vec<String>,
        #[serde(default)]
        cwd: Option<String>,
    },
    WriteManagedProcessStdin {
        uuid: String,
        text: String,
        #[serde(default = "default_press_enter")]
        press_enter: bool,
    },
    PauseManagedProcess {
        uuid: String,
    },
    ResumeManagedProcess {
        uuid: String,
    },
    KillManagedProcess {
        uuid: String,
    },
    ListManagedProcesses,
    ValidateCommand {
        cmd_str: String,
        #[serde(default)]
        args: Vec<String>,
        #[serde(default)]
        cwd: Option<String>,
    },
    WorkspaceOp {
        op: String,
        path: String,
        #[serde(default)]
        snapshot_id: Option<String>,
    },
    ListConnectors,
    ListSkills,
    SaveUserMemory {
        content: String,
    },
    UpdateUserMemory {
        id: String,
        content: String,
    },
    DeleteUserMemory {
        id: String,
    },
}

fn default_press_enter() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct WorkerTask {
    pub task_id: String,
    pub task: String,
    pub sub_task: String,
    pub required_capability: Vec<String>,
    pub depends_on: Vec<String>,
    pub priority: u8,
    pub timeout_ms: u64,
    pub max_tokens: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ActionCall {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub category: ActionCategory,
    #[serde(flatten)]
    pub action: Action,
    #[serde(default)]
    pub timestamp: i64,
    #[serde(default)]
    pub retry: Option<u8>,
    #[serde(default)]
    pub auto_approve: bool,
    #[serde(default)]
    pub is_confirmed: bool,
    #[serde(default)]
    pub recovery_attempt: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct ActionResult {
    pub id: String,
    pub success: bool,
    pub message: String,
    pub data: Option<serde_json::Value>,
    pub error: Option<String>,
    pub retryable: bool,
    #[serde(default)]
    pub recovered: bool,
    #[serde(default)]
    pub retry_count: u32,
    pub classification: Option<String>,
    pub suggested_fix: Option<String>,
    pub initial_error: Option<String>,
    #[serde(default)]
    pub needs_confirmation: bool,
    #[serde(default)]
    pub confirmation_message: Option<String>,
    // --- Diagnostics 6.1 Final ---
    #[serde(default)]
    pub exit_code: Option<i32>,
    #[serde(default)]
    pub stdout: Option<String>,
    #[serde(default)]
    pub stderr: Option<String>,
    #[serde(default)]
    pub stderr_head: Option<String>,
    #[serde(default)]
    pub stderr_tail: Option<String>,
    #[serde(default)]
    pub stderr_truncated: bool,
    #[serde(default)]
    pub error_type: Option<String>,
    #[serde(default)]
    pub os: String,
    #[serde(default)]
    pub command: Option<String>,
    #[serde(default)]
    pub duration_ms: u64,
}

impl ActionResult {
    pub fn success(id: String, message: String, data: Option<serde_json::Value>) -> Self {
        Self {
            id,
            success: true,
            message,
            data,
            error: None,
            retryable: false,
            recovered: false,
            retry_count: 0,
            classification: None,
            suggested_fix: None,
            initial_error: None,
            needs_confirmation: false,
            confirmation_message: None,
            exit_code: Some(0),
            stdout: None,
            stderr: None,
            stderr_head: None,
            stderr_tail: None,
            stderr_truncated: false,
            error_type: None,
            os: std::env::consts::OS.to_string(),
            command: None,
            duration_ms: 0,
        }
    }
    pub fn error(id: String, message: String, error: Option<String>) -> Self {
        Self {
            id,
            success: false,
            message,
            data: None,
            error,
            retryable: false,
            recovered: false,
            retry_count: 0,
            classification: None,
            suggested_fix: None,
            initial_error: None,
            needs_confirmation: false,
            confirmation_message: None,
            exit_code: None,
            stdout: None,
            stderr: None,
            stderr_head: None,
            stderr_tail: None,
            stderr_truncated: false,
            error_type: None,
            os: std::env::consts::OS.to_string(),
            command: None,
            duration_ms: 0,
        }
    }
    pub fn request_confirmation(id: String, message: String) -> Self {
        Self {
            id,
            success: false,
            message: "Awaiting confirmation".to_string(),
            data: None,
            error: None,
            retryable: true,
            recovered: false,
            retry_count: 0,
            classification: Some("security_gate".to_string()),
            suggested_fix: Some("User must confirm action".to_string()),
            initial_error: None,
            needs_confirmation: true,
            confirmation_message: Some(message),
            exit_code: None,
            stdout: None,
            stderr: None,
            stderr_head: None,
            stderr_tail: None,
            stderr_truncated: false,
            error_type: None,
            os: std::env::consts::OS.to_string(),
            command: None,
            duration_ms: 0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentState {
    pub previous_actions: Vec<ActionCall>,
    pub results: Vec<ActionResult>,
}

impl AgentState {
    pub fn new() -> Self {
        Self {
            previous_actions: Vec::new(),
            results: Vec::new(),
        }
    }
}
