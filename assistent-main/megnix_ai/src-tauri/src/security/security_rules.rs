// src-tauri/src/security_rules.rs
// Centralized static command policy registry.
//
// Connector operations are intentionally not listed here. Connected apps expose
// dynamic capabilities and scopes, so their authorization belongs to connector
// registries and OAuth/provider permission checks, not this static table.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CommandType {
    // File reads and inspection
    ReadFile,
    ListDirectory,
    SearchFile,
    FileMetadata,
    FileTree,
    FileSize,
    SummarizeFile,
    FileExists,
    FindRegex,
    CalculateHash,
    GetPermissions,
    DiskSpace,

    // File writes and mutation
    WriteFile,
    DeleteFile,
    MoveFile,
    RenameFile,
    CopyFile,
    AppendFile,
    CreateFile,
    CreateFolder,
    TouchFile,
    ArchiveFile,
    ExtractFile,
    SetPermissions,

    // Process and app operations
    LaunchProcess,
    ListProcess,
    ProcessInfo,
    KillProcess,
    SetProcessPriority,
    ListServices,
    StartService,
    StopService,

    // Shell and automation
    ExecuteShell,
    ExecuteRustBinary,
    RunWorkflow,
    RunScript,
    RunAsAdmin,
    ModifyAndRun,

    // System and hardware
    SystemInfo,
    SystemRepair,
    Volume,
    Mute,
    Brightness,
    NetworkToggle,
    MediaControl,
    Shutdown,
    Restart,
    Sleep,

    // Agent and content generation
    LlmQuery,
    Chat,
    StreamResponse,
    Speak,
    GenerateImage,
    Screenshot,
    ScreenRecording,
    WebSearch,
    SpawnWorkerTask,
    TimingControl,

    // Browser and discovery
    BrowserControl,
    DiscoverTools,
    GetToolSchema,
    LoadSkillDocument,

    // Terminal RAG
    ListTerminals,
    EnrollTerminal,
    CreateTerminalTab,
    TypeIntoTerminal,
    TriageTerminals,
    ReadTerminalBuffer,
    SpawnManagedProcess,
    WriteManagedProcessStdin,
    PauseManagedProcess,
    ResumeManagedProcess,
    KillManagedProcess,
    ListManagedProcesses,
    ListConnectors,
    ListSkills,
    SaveUserMemory,
    UpdateUserMemory,
    DeleteUserMemory,

    // Dynamic capabilities deliberately excluded from static lists
    ConnectorDynamic,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PolicyClass {
    Safe,
    Moderate,
    Confirm,
    HardBlock,
    Dynamic,
}

pub struct SecurityRules {
    pub blocked_paths: &'static [&'static str],
    pub read_only_paths: &'static [&'static str],
    pub safe_commands: &'static [CommandType],
    pub moderate_commands: &'static [CommandType],
    pub confirm_commands: &'static [CommandType],
    pub hard_block_commands: &'static [CommandType],
}

pub const SECURITY_RULE_VERSION: u32 = 2;

pub const RULES: SecurityRules = SecurityRules {
    blocked_paths: &[
        "c:\\windows",
        "c:\\program files",
        "c:\\programdata",
        "\\assistent\\",
    ],

    read_only_paths: &[],

    safe_commands: &[
        CommandType::ReadFile,
        CommandType::ListDirectory,
        CommandType::SearchFile,
        CommandType::FileMetadata,
        CommandType::FileTree,
        CommandType::FileSize,
        CommandType::SummarizeFile,
        CommandType::FileExists,
        CommandType::FindRegex,
        CommandType::CalculateHash,
        CommandType::GetPermissions,
        CommandType::DiskSpace,
        CommandType::WriteFile,
        CommandType::AppendFile,
        CommandType::CopyFile,
        CommandType::CreateFile,
        CommandType::CreateFolder,
        CommandType::TouchFile,
        CommandType::LaunchProcess,
        CommandType::ListProcess,
        CommandType::ProcessInfo,
        CommandType::ListServices,
        CommandType::SystemInfo,
        CommandType::Volume,
        CommandType::Mute,
        CommandType::Brightness,
        CommandType::MediaControl,
        CommandType::LlmQuery,
        CommandType::Chat,
        CommandType::StreamResponse,
        CommandType::Speak,
        CommandType::GenerateImage,
        CommandType::Screenshot,
        CommandType::WebSearch,
        CommandType::TimingControl,
        CommandType::DiscoverTools,
        CommandType::GetToolSchema,
        CommandType::LoadSkillDocument,
        CommandType::StartService,
        CommandType::StopService,
        CommandType::SystemRepair,
        CommandType::ListTerminals,
        CommandType::EnrollTerminal,
        CommandType::CreateTerminalTab,
        CommandType::TriageTerminals,
        CommandType::ReadTerminalBuffer,
        CommandType::SpawnManagedProcess,
        CommandType::WriteManagedProcessStdin,
        CommandType::PauseManagedProcess,
        CommandType::ResumeManagedProcess,
        CommandType::KillManagedProcess,
        CommandType::ListManagedProcesses,
        CommandType::ListConnectors,
        CommandType::ListSkills,
        CommandType::SaveUserMemory,
        CommandType::UpdateUserMemory,
        CommandType::DeleteUserMemory,
    ],

    moderate_commands: &[
        CommandType::ArchiveFile,
        CommandType::ExtractFile,
        CommandType::SpawnWorkerTask,
        CommandType::BrowserControl,
    ],

    confirm_commands: &[
        CommandType::TypeIntoTerminal,
        CommandType::DeleteFile,
        CommandType::MoveFile,
        CommandType::RenameFile,
        CommandType::SetPermissions,
        CommandType::RunWorkflow,
        CommandType::RunScript,
        CommandType::ModifyAndRun,
        CommandType::NetworkToggle,
        CommandType::ScreenRecording,
        CommandType::Shutdown,
        CommandType::Restart,
        CommandType::Sleep,
        CommandType::Unknown,
        CommandType::ExecuteShell,
        CommandType::KillProcess,
    ],

    hard_block_commands: &[],
};

pub fn classify(command: CommandType) -> PolicyClass {
    if command == CommandType::ConnectorDynamic {
        return PolicyClass::Dynamic;
    }
    if RULES.hard_block_commands.contains(&command) {
        return PolicyClass::HardBlock;
    }
    if RULES.confirm_commands.contains(&command) {
        return PolicyClass::Confirm;
    }
    if RULES.moderate_commands.contains(&command) {
        return PolicyClass::Moderate;
    }
    if RULES.safe_commands.contains(&command) {
        return PolicyClass::Safe;
    }
    PolicyClass::Confirm
}

pub fn is_path_mutation(command: CommandType) -> bool {
    matches!(
        command,
        CommandType::WriteFile
            | CommandType::DeleteFile
            | CommandType::MoveFile
            | CommandType::RenameFile
            | CommandType::AppendFile
            | CommandType::CreateFile
            | CommandType::CreateFolder
            | CommandType::TouchFile
            | CommandType::ArchiveFile
            | CommandType::ExtractFile
            | CommandType::SetPermissions
            | CommandType::ModifyAndRun
    )
}
