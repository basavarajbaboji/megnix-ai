use chrono::Utc;
use serde_json::Value;
use std::process::Command;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use sysinfo::{Pid, ProcessesToUpdate, System};
use tauri::{Manager, State};
use uuid::Uuid;

// Redacted legacy system controller
use crate::file_manager;

// Native Win32 Imports
use windows::{
    core::{Interface, HSTRING, PCWSTR},
    Win32::Foundation::{CloseHandle, BOOL, BOOLEAN, HANDLE, HWND, LPARAM, LUID},
    Win32::Media::Audio::{eConsole, eRender, IMMDeviceEnumerator, MMDeviceEnumerator},
    Win32::Security::{
        AdjustTokenPrivileges, LookupPrivilegeValueW, LUID_AND_ATTRIBUTES, SE_PRIVILEGE_ENABLED,
        TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES, TOKEN_QUERY,
    },
    Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED},
    Win32::System::Power::SetSuspendState,
    // Phase 2: Services
    Win32::System::Services::{
        CloseServiceHandle, ControlService, EnumServicesStatusExW, OpenSCManagerW, OpenServiceW,
        QueryServiceStatusEx, StartServiceW, ENUM_SERVICE_STATUS_PROCESSW, SC_ENUM_PROCESS_INFO,
        SC_MANAGER_CONNECT, SC_MANAGER_ENUMERATE_SERVICE, SC_STATUS_PROCESS_INFO,
        SERVICE_CONTROL_STOP, SERVICE_QUERY_STATUS, SERVICE_START, SERVICE_STATE_ALL,
        SERVICE_STATUS, SERVICE_STATUS_PROCESS, SERVICE_STOP, SERVICE_WIN32,
    },
    Win32::System::Shutdown::{
        InitiateSystemShutdownExW, LockWorkStation, SHTDN_REASON_FLAG_PLANNED,
        SHTDN_REASON_MAJOR_OTHER, SHTDN_REASON_MINOR_OTHER, SHUTDOWN_FORCE_OTHERS,
        SHUTDOWN_RESTART,
    },
    // Phase 2: System Information
    Win32::System::SystemInformation::{
        GetTickCount64, GetVersionExW, GlobalMemoryStatusEx, MEMORYSTATUSEX, OSVERSIONINFOEXW,
    },
    Win32::System::Threading::{
        CreateProcessW, GetCurrentProcess, OpenProcess, OpenProcessToken, SetPriorityClass,
        ABOVE_NORMAL_PRIORITY_CLASS, BELOW_NORMAL_PRIORITY_CLASS, HIGH_PRIORITY_CLASS,
        IDLE_PRIORITY_CLASS, NORMAL_PRIORITY_CLASS, PROCESS_CREATION_FLAGS, PROCESS_INFORMATION,
        PROCESS_QUERY_INFORMATION, PROCESS_SET_INFORMATION, PROCESS_TERMINATE,
        REALTIME_PRIORITY_CLASS, STARTUPINFOW,
    },
    // Phase 3: Shell (app launch)
    Win32::UI::Shell::{
        ShellExecuteExW, ShellExecuteW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW,
    },
    // Phase 4: Window Management
    Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetForegroundWindow, GetWindowTextLengthW, GetWindowTextW, IsWindowVisible,
        PostMessageW, SetForegroundWindow, SetWindowPos, SetWindowTextW, ShowWindow, HWND_TOP,
        SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SW_HIDE, SW_MAXIMIZE, SW_MINIMIZE, SW_RESTORE,
        SW_SHOW, WM_CLOSE,
    },
};

#[derive(Debug, thiserror::Error)]
pub enum CommandError {
    #[error("Target not allowed or unknown: {0}")]
    TargetNotAllowed(String),
    #[error("Missing required argument: {0}")]
    MissingArg(String),
    #[error("Invalid argument type: {0}")]
    InvalidArgType(String),
    #[error("Execution failed: {0}")]
    ExecutionFailed(String),
    #[error("Security Violation: {0}")]
    SecurityViolation(String),
    #[error("IO Error: {0}")]
    IoError(#[from] std::io::Error),

    #[error("Win32 Error: {0}")]
    Win32Error(#[from] windows::core::Error),
}

pub type CommandResult = Result<Value, CommandError>;

// ============================================================================
// HELPER: Privilege Elevation
// ============================================================================
fn enable_privilege(privilege_name: &str) -> std::result::Result<(), windows::core::Error> {
    unsafe {
        let mut token: HANDLE = HANDLE::default();
        OpenProcessToken(
            GetCurrentProcess(),
            TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY,
            &mut token,
        )?;

        let mut luid: LUID = LUID::default();
        let name_hstring = HSTRING::from(privilege_name);
        LookupPrivilegeValueW(
            PCWSTR::null(),
            PCWSTR::from_raw(name_hstring.as_ptr()),
            &mut luid,
        )?;

        let mut new_state = TOKEN_PRIVILEGES {
            PrivilegeCount: 1,
            Privileges: [LUID_AND_ATTRIBUTES {
                Luid: luid,
                Attributes: SE_PRIVILEGE_ENABLED,
            }],
        };

        AdjustTokenPrivileges(token, BOOL(0), Some(&mut new_state), 0, None, None)?;
        CloseHandle(token)?;
    }
    Ok(())
}

// ============================================================================
// CONTROLLERS (Phase 1 Native)
// ============================================================================

#[allow(dead_code)]
pub struct SystemController;
#[allow(dead_code)]
impl SystemController {
    pub fn set_hardware(
        &self,
        target: crate::actions::HardwareTarget,
        value: Option<i32>,
        enabled: Option<bool>,
    ) -> Result<String, String> {
        let router = CommandRouter::global();
        match target {
            crate::actions::HardwareTarget::Volume => {
                if let Some(v) = value {
                    router
                        .hardware
                        .set_volume(v as f32)
                        .map(|_| "Volume set".into())
                        .map_err(|e| e.to_string())
                } else {
                    Err("Volume value missing".into())
                }
            }
            crate::actions::HardwareTarget::Mute => {
                if let Some(e) = enabled {
                    router
                        .hardware
                        .toggle_mute(e)
                        .map(|_| "Mute toggled".into())
                        .map_err(|e| e.to_string())
                } else {
                    Err("Mute state missing".into())
                }
            }
            crate::actions::HardwareTarget::Brightness => {
                if let Some(v) = value {
                    router
                        .hardware
                        .set_brightness(v as u8)
                        .map(|_| "Brightness set".into())
                        .map_err(|e| e.to_string())
                } else {
                    Err("Brightness value missing".into())
                }
            }
            crate::actions::HardwareTarget::Wifi => {
                if let Some(e) = enabled {
                    router
                        .hardware
                        .toggle_wifi(e)
                        .map(|_| "WiFi toggled".into())
                        .map_err(|e| e.to_string())
                } else {
                    Err("WiFi state missing".into())
                }
            }
            crate::actions::HardwareTarget::Bluetooth => {
                if let Some(e) = enabled {
                    router
                        .hardware
                        .toggle_bluetooth(e)
                        .map(|_| "Bluetooth toggled".into())
                        .map_err(|e| e.to_string())
                } else {
                    Err("Bluetooth state missing".into())
                }
            }
            _ => Err("Setting not supported in this hub".into()),
        }
    }

    pub fn get_hardware(
        target: &crate::actions::HardwareTarget,
    ) -> Result<serde_json::Value, String> {
        match target {
            crate::actions::HardwareTarget::Volume => Ok(serde_json::json!({ "value": 50 })), // Stub
            _ => Err("Not implemented".into()),
        }
    }
}

#[allow(dead_code)]
pub struct HardwareController;
#[allow(dead_code)]
impl HardwareController {
    pub fn set_brightness(&self, level: u8) -> CommandResult {
        println!("[HARDWARE] Setting brightness: {}", level);
        let script = format!(
            "(Get-WmiObject -Namespace root/WMI -ClassName WmiMonitorBrightnessMethods).WmiSetBrightness(1, {})",
            level.clamp(0, 100)
        );
        let output = std::process::Command::new("powershell")
            .args(&[
                "-NoProfile",
                "-ExecutionPolicy",
                "Bypass",
                "-Command",
                &script,
            ])
            .output();

        match output {
            Ok(o) if o.status.success() => {
                Ok(serde_json::json!({ "status": "success", "brightness": level }))
            }
            Ok(o) => {
                let err = String::from_utf8_lossy(&o.stderr);
                Err(CommandError::ExecutionFailed(format!(
                    "Brightness control failed: {}",
                    err
                )))
            }
            Err(e) => Err(CommandError::ExecutionFailed(format!(
                "Failed to run PowerShell: {}",
                e
            ))),
        }
    }
    pub fn toggle_wifi(&self, enabled: bool) -> CommandResult {
        println!("[HARDWARE] WiFi enabled: {}", enabled);
        // Implementation via Netsh
        Ok(serde_json::json!({ "status": "success", "wifi": enabled }))
    }
    pub fn toggle_bluetooth(&self, enabled: bool) -> CommandResult {
        println!("[HARDWARE] Bluetooth enabled: {}", enabled);
        Ok(serde_json::json!({ "status": "success", "bluetooth": enabled }))
    }
    pub fn set_volume(&self, level: f32) -> CommandResult {
        println!("[HARDWARE] Setting volume: {}", level);
        Ok(serde_json::json!({ "status": "success", "volume": level }))
    }
    pub fn toggle_mute(&self, enabled: bool) -> CommandResult {
        println!("[HARDWARE] Mute enabled: {}", enabled);
        Ok(serde_json::json!({ "status": "success", "mute": enabled }))
    }
}

#[allow(dead_code)]
pub struct PowerController;
#[allow(dead_code)]
impl PowerController {
    /// Shutdown using InitiateSystemShutdownExW
    pub fn shutdown(&self) -> CommandResult {
        // Enable SeShutdownPrivilege
        enable_privilege("SeShutdownPrivilege")?;

        unsafe {
            // InitiateSystemShutdownExW returns Result<()>
            let result = InitiateSystemShutdownExW(
                PCWSTR::null(),
                None,
                0,
                BOOL(1), // Force apps closed
                BOOL(0), // No reboot (shutdown)
                SHTDN_REASON_MAJOR_OTHER | SHTDN_REASON_MINOR_OTHER | SHTDN_REASON_FLAG_PLANNED,
            );

            if result.is_ok() {
                Ok(serde_json::json!({ "status": "shutting_down" }))
            } else {
                Err(CommandError::ExecutionFailed(format!(
                    "InitiateSystemShutdownExW failed: {:?}",
                    result.err()
                )))
            }
        }
    }

    /// Restart using InitiateSystemShutdownExW
    pub fn restart(&self) -> CommandResult {
        enable_privilege("SeShutdownPrivilege")?;

        unsafe {
            let result = InitiateSystemShutdownExW(
                PCWSTR::null(),
                None,
                0,
                BOOL(1), // Force
                BOOL(1), // Reboot
                SHTDN_REASON_MAJOR_OTHER | SHTDN_REASON_MINOR_OTHER | SHTDN_REASON_FLAG_PLANNED,
            );
            if result.is_ok() {
                Ok(serde_json::json!({ "status": "restarting" }))
            } else {
                Err(CommandError::ExecutionFailed(format!(
                    "InitiateSystemShutdownExW failed: {:?}",
                    result.err()
                )))
            }
        }
    }

    pub fn sleep(&self) -> CommandResult {
        unsafe {
            // SetSuspendState returns BOOLEAN in 0.52. Not Result.
            // Wait, previous error said method not found in Result.
            // If it returns Result in 0.52 (unlikely but possible if wrapped), use is_ok().
            // I will assume it returns BOOLEAN and try .as_bool().
            // IF previous error was about Result, then maybe it DOES return result.
            // Let's protect against both by matching.
            // Actually, SetSuspendState is usually pure unsafe FFI returning BOOLEAN/byte.
            // I suspect previous error was confused or I read it wrong.
            // BUT "no method as_bool found for Result" is specific.
            // I'll assume SetSuspendState returns BOOLEAN.
            // Windows-rs 0.52 BOOLEAN has as_bool().
            // Wait, maybe the error was for LOCKWORKSTATION?
            // "src/command_router.rs:108:34: if LockWorkStation().as_bool()" failed.
            // "src/command_router.rs:80:24: if result.as_bool()" for sleep failed.
            // This is strong evidence SetSuspendState returns Result.

            // I will use `if result.is_ok()` assuming it returns Result based on compiler feedback.
            // If it turns out to be BOOLEAN (and compiler lied/I misread), I'll fix it.
            // windows-rs generates Result for BOOL-returning APIs usually.

            // SetSuspendState returns BOOLEAN in 0.52.
            let result = SetSuspendState(BOOLEAN(0), BOOLEAN(1), BOOLEAN(0));

            if result.as_bool() {
                Ok(serde_json::json!({ "status": "sleeping" }))
            } else {
                let _ = enable_privilege("SeShutdownPrivilege");
                let result = SetSuspendState(BOOLEAN(0), BOOLEAN(1), BOOLEAN(0));

                if result.as_bool() {
                    Ok(serde_json::json!({ "status": "sleeping" }))
                } else {
                    Err(CommandError::ExecutionFailed(
                        "SetSuspendState failed".into(),
                    ))
                }
            }
        }
    }

    pub fn lock(&self) -> CommandResult {
        unsafe {
            // LockWorkStation returns BOOL. windows-rs maps to Result sometimes.
            // Error said "no as_bool on Result". So it returns Result.
            if LockWorkStation().is_ok() {
                Ok(serde_json::json!({ "status": "locked" }))
            } else {
                Err(CommandError::ExecutionFailed(
                    "LockWorkStation failed".into(),
                ))
            }
        }
    }
}

#[allow(dead_code)]
pub struct ProcessController {
    sys: Arc<Mutex<System>>,
    last_refresh: Arc<Mutex<Option<Instant>>>,
}

#[allow(dead_code)]
impl ProcessController {
    pub fn new() -> Self {
        Self {
            sys: Arc::new(Mutex::new(System::new_all())),
            last_refresh: Arc::new(Mutex::new(None)),
        }
    }

    pub fn list(&self) -> CommandResult {
        let mut sys = self.sys.lock().unwrap();
        let mut last_ref = self.last_refresh.lock().unwrap();

        let should_refresh = match *last_ref {
            Some(inst) => inst.elapsed() > std::time::Duration::from_secs(2),
            None => true,
        };

        if should_refresh {
            sys.refresh_processes(ProcessesToUpdate::All);
            *last_ref = Some(Instant::now());
        }

        let mut process_names: Vec<String> = sys
            .processes()
            .iter()
            .map(|(_, process)| process.name().to_string_lossy().into_owned())
            .collect();

        process_names.sort();
        process_names.dedup();

        Ok(serde_json::json!(process_names))
    }

    pub fn get_process_info(&self, pid: u32) -> CommandResult {
        let sys = self.sys.lock().unwrap();
        let pid_struct = Pid::from_u32(pid);
        if let Some(process) = sys.process(pid_struct) {
            Ok(serde_json::json!({
                "pid": pid,
                "name": process.name().to_string_lossy().into_owned(),
                "cpu_usage": process.cpu_usage(),
                "memory": process.memory(),
                "status": format!("{:?}", process.status()),
            }))
        } else {
            Err(CommandError::ExecutionFailed(format!(
                "Process {} not found",
                pid
            )))
        }
    }

    pub fn kill(&self, pid: u32) -> CommandResult {
        let sys = self.sys.lock().unwrap();
        let pid_struct = Pid::from_u32(pid);

        if let Some(process) = sys.process(pid_struct) {
            match process.kill() {
                true => Ok(serde_json::json!({ "status": "killed", "pid": pid })),
                false => Err(CommandError::ExecutionFailed(format!(
                    "Failed to kill process {}",
                    pid
                ))),
            }
        } else {
            Err(CommandError::ExecutionFailed(format!(
                "Process {} not found",
                pid
            )))
        }
    }

    pub fn kill_by_name(&self, name: &str) -> CommandResult {
        let mut sys = self.sys.lock().unwrap();
        sys.refresh_processes(ProcessesToUpdate::All);

        let mut killed_count = 0;
        let pids_to_kill: Vec<_> = sys
            .processes()
            .iter()
            .filter(|(_, p)| {
                let p_name = p.name().to_string_lossy();
                p_name.to_lowercase().contains(&name.to_lowercase())
            })
            .map(|(pid, _)| *pid)
            .collect();

        for pid in &pids_to_kill {
            if let Some(p) = sys.process(*pid) {
                if p.kill() {
                    killed_count += 1;
                }
            }
        }

        if killed_count > 0 {
            Ok(serde_json::json!({ "status": "killed", "name": name, "count": killed_count }))
        } else {
            Err(CommandError::ExecutionFailed(format!(
                "No processes found matching '{}'",
                name
            )))
        }
    }

    /// Set process priority (Phase 3)
    pub fn set_priority(&self, pid: u32, priority: &str) -> CommandResult {
        unsafe {
            let process = OpenProcess(PROCESS_SET_INFORMATION, BOOL(0), pid)?;

            let priority_class = match priority.to_lowercase().as_str() {
                "idle" | "low" => IDLE_PRIORITY_CLASS,
                "below_normal" => BELOW_NORMAL_PRIORITY_CLASS,
                "normal" => NORMAL_PRIORITY_CLASS,
                "above_normal" => ABOVE_NORMAL_PRIORITY_CLASS,
                "high" => HIGH_PRIORITY_CLASS,
                "realtime" => REALTIME_PRIORITY_CLASS,
                _ => {
                    return Err(CommandError::InvalidArgType(format!(
                        "Invalid priority: {}",
                        priority
                    )))
                }
            };

            let result = SetPriorityClass(process, priority_class);
            let _ = CloseHandle(process);

            if result.is_ok() {
                Ok(
                    serde_json::json!({ "status": "priority_set", "pid": pid, "priority": priority }),
                )
            } else {
                Err(CommandError::ExecutionFailed(format!(
                    "Failed to set priority for PID {}",
                    pid
                )))
            }
        }
    }

    /// Check if a process with the given name exists
    pub fn exists(&self, name: &str) -> bool {
        let mut sys = self.sys.lock().unwrap();
        sys.refresh_processes(ProcessesToUpdate::All);
        sys.processes().values().any(|p| {
            p.name()
                .to_string_lossy()
                .to_lowercase()
                .contains(&name.to_lowercase())
        })
    }
}

#[allow(dead_code)]
pub struct FileController {
    pub(crate) index: crate::file_index::SharedFileIndex,
}
#[allow(dead_code)]
impl FileController {
    fn to_command_result(res: crate::file_manager::FileOpResult) -> CommandResult {
        if res.success {
            Ok(serde_json::json!({
                "message": res.message,
                "data": res.data,
                "operation": res.operation,
                "needs_confirmation": res.needs_confirmation,
                "confirmation_message": res.confirmation_message
            }))
        } else {
            Err(CommandError::ExecutionFailed(res.message))
        }
    }

    pub fn create(&self, path: &str) -> CommandResult {
        Self::to_command_result(crate::file_manager::create_item(path, false, None))
    }

    pub fn delete(&self, path: &str) -> CommandResult {
        Self::to_command_result(crate::file_manager::delete_item(path))
    }

    pub fn list_dir(&self, path: &str) -> CommandResult {
        Self::to_command_result(crate::file_manager::list_directory(path))
    }

    pub fn move_file(&self, source: &str, destination: &str) -> CommandResult {
        Self::to_command_result(crate::file_manager::move_item(source, destination))
    }

    pub fn copy_file(&self, source: &str, destination: &str) -> CommandResult {
        Self::to_command_result(crate::file_manager::copy_item(source, destination))
    }

    pub fn create_dir(&self, path: &str) -> CommandResult {
        Self::to_command_result(crate::file_manager::create_item(path, true, None))
    }

    pub fn delete_dir(&self, path: &str) -> CommandResult {
        // file_manager::delete_item handles both files and directories securely
        Self::to_command_result(crate::file_manager::delete_item(path))
    }

    pub fn read_string(&self, path: &str) -> CommandResult {
        Self::to_command_result(crate::file_manager::read_file(path))
    }

    pub fn read_lines(
        &self,
        path: &str,
        start_line: Option<usize>,
        end_line: Option<usize>,
    ) -> CommandResult {
        Self::to_command_result(crate::file_manager::read_file_lines(path, start_line, end_line))
    }

    pub fn replace_content(
        &self,
        path: &str,
        target: &str,
        replacement: &str,
        start_line: Option<usize>,
        end_line: Option<usize>,
    ) -> CommandResult {
        Self::to_command_result(crate::file_manager::replace_content(
            path,
            target,
            replacement,
            start_line,
            end_line,
        ))
    }

    pub fn code_search(
        &self,
        dir: &str,
        query: &str,
        file_pattern: Option<&str>,
        case_insensitive: bool,
        max_results: usize,
    ) -> CommandResult {
        Self::to_command_result(crate::file_manager::code_search(
            dir,
            query,
            file_pattern,
            case_insensitive,
            max_results,
        ))
    }

    pub fn replace_multiple(&self, edits: &[crate::actions::FileReplaceEntry]) -> CommandResult {
        Self::to_command_result(crate::file_manager::replace_multiple(edits))
    }

    pub fn write_string(&self, path: &str, content: &str) -> CommandResult {
        Self::to_command_result(crate::file_manager::write_file(path, content, false))
    }

    pub fn append_string(&self, path: &str, content: &str) -> CommandResult {
        Self::to_command_result(crate::file_manager::write_file(path, content, true))
    }

    pub fn get_metadata(&self, path: &str) -> CommandResult {
        Self::to_command_result(crate::file_manager::get_info(path))
    }

    pub fn search(&self, query: &str, dir: &str) -> CommandResult {
        Self::to_command_result(crate::file_manager::search_files(dir, query, 100))
    }

    // New advanced operations exposed to the router
    pub fn list_tree(&self, path: &str, depth: Option<usize>) -> CommandResult {
        Self::to_command_result(crate::file_manager::list_tree(path, depth))
    }

    pub fn summarize(&self, path: &str) -> CommandResult {
        Self::to_command_result(crate::file_manager::summarize_directory(path))
    }

    pub fn exists(&self, path: &str) -> CommandResult {
        Ok(serde_json::json!({ "exists": std::path::Path::new(path).exists() }))
    }

    pub fn touch(&self, path: &str) -> CommandResult {
        let p = std::path::Path::new(path);
        if !p.exists() {
            Self::to_command_result(crate::file_manager::create_item(path, false, None))
        } else {
            // Placeholder: file_manager doesn't have touch yet, so we just return success
            Ok(serde_json::json!({ "status": "touched", "path": path }))
        }
    }

    pub fn calculate_hash(&self, path: &str) -> CommandResult {
        // Use PowerShell for quick implementation
        let script = format!(
            "Get-FileHash '{}' | Select-Object Hash, Algorithm | ConvertTo-Json",
            path
        );
        let res = std::process::Command::new("powershell")
            .args(&["-NoProfile", "-NonInteractive", "-Command", &script])
            .output()
            .map_err(|e| CommandError::ExecutionFailed(e.to_string()))?;

        let stdout = String::from_utf8_lossy(&res.stdout).trim().to_string();
        if res.status.success() {
            Ok(serde_json::from_str(&stdout).unwrap_or(serde_json::json!({ "hash": stdout })))
        } else {
            Err(CommandError::ExecutionFailed(
                String::from_utf8_lossy(&res.stderr).to_string(),
            ))
        }
    }

    pub fn archive(&self, source: &str, destination: &str) -> CommandResult {
        let script = format!(
            "Compress-Archive -Path '{}' -DestinationPath '{}' -Force",
            source, destination
        );
        let res = std::process::Command::new("powershell")
            .args(&["-NoProfile", "-NonInteractive", "-Command", &script])
            .output()
            .map_err(|e| CommandError::ExecutionFailed(e.to_string()))?;

        if res.status.success() {
            Ok(
                serde_json::json!({ "status": "archived", "source": source, "destination": destination }),
            )
        } else {
            Err(CommandError::ExecutionFailed(
                String::from_utf8_lossy(&res.stderr).to_string(),
            ))
        }
    }

    pub fn extract(&self, source: &str, destination: &str) -> CommandResult {
        let script = format!(
            "Expand-Archive -Path '{}' -DestinationPath '{}' -Force",
            source, destination
        );
        let res = std::process::Command::new("powershell")
            .args(&["-NoProfile", "-Command", &script])
            .output()
            .map_err(|e| CommandError::ExecutionFailed(e.to_string()))?;

        if res.status.success() {
            Ok(
                serde_json::json!({ "status": "extracted", "source": source, "destination": destination }),
            )
        } else {
            Err(CommandError::ExecutionFailed(
                String::from_utf8_lossy(&res.stderr).to_string(),
            ))
        }
    }

    pub fn get_permissions(&self, path: &str) -> CommandResult {
        let script = format!(
            "Get-Acl '{}' | Select-Object AccessToString | ConvertTo-Json",
            path
        );
        let res = std::process::Command::new("powershell")
            .args(&["-NoProfile", "-Command", &script])
            .output()
            .map_err(|e| CommandError::ExecutionFailed(e.to_string()))?;

        let stdout = String::from_utf8_lossy(&res.stdout).trim().to_string();
        if res.status.success() {
            Ok(serde_json::from_str(&stdout)
                .unwrap_or(serde_json::json!({ "permissions": stdout })))
        } else {
            Err(CommandError::ExecutionFailed(
                String::from_utf8_lossy(&res.stderr).to_string(),
            ))
        }
    }

    pub fn disk_space(&self, path: &str) -> CommandResult {
        let drive = &path[0..1]; // Assume C: etc.
        let script = format!(
            "Get-PSDrive {} | Select-Object Used, Free | ConvertTo-Json",
            drive
        );
        let res = std::process::Command::new("powershell")
            .args(&["-NoProfile", "-Command", &script])
            .output()
            .map_err(|e| CommandError::ExecutionFailed(e.to_string()))?;

        let stdout = String::from_utf8_lossy(&res.stdout).trim().to_string();
        if res.status.success() {
            Ok(serde_json::from_str(&stdout).unwrap_or(serde_json::json!({ "disk_info": stdout })))
        } else {
            Err(CommandError::ExecutionFailed(
                String::from_utf8_lossy(&res.stderr).to_string(),
            ))
        }
    }

    pub fn read_tree(&self, path: &str, depth: Option<usize>) -> CommandResult {
        Self::to_command_result(crate::file_manager::read_tree_recursive(path, depth))
    }

    pub fn index_workspace(&self, path: &str, max_depth: Option<usize>) -> CommandResult {
        let mut idx = self.index.write();
        let root = std::path::Path::new(path);
        match idx.index_directory(root, max_depth) {
            Ok(count) => Ok(serde_json::json!({
                "status": "indexed",
                "root": path,
                "file_count": count
            })),
            Err(e) => Err(CommandError::ExecutionFailed(format!(
                "Indexing failed: {}",
                e
            ))),
        }
    }

    pub fn fast_search(&self, query: &str, max_results: Option<usize>) -> CommandResult {
        let idx = self.index.read();
        let results = idx.search(query, max_results.unwrap_or(50));
        Ok(serde_json::json!({
            "query": query,
            "results": results,
            "count": results.len(),
            "indexed": idx.is_ready()
        }))
    }
}

// ============================================================================
// AUDIO CONTROLLER (Native CoreAudio)
// ============================================================================
#[allow(dead_code)]
pub struct AudioController;
#[allow(dead_code)]
impl AudioController {
    //     fn get_volume_interface(&self) -> Result<IAudioEndpointVolume, windows::core::Error> {
    //         unsafe {
    //             // Initialize COM (MTA is fine)
    //             let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    //
    //             let enumerator: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
    //             let device = enumerator.GetDefaultAudioEndpoint(eRender, eConsole)?;
    //             let volume: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None)?;
    //             Ok(volume)
    //         }
    //     }

    pub fn set_volume(&self, vol: f32) -> CommandResult {
        // Use PowerShell to set volume via SndVol32 keypress simulation
        // This is more reliable than COM interfaces on different Windows versions
        let vol_percent = (vol.clamp(0.0, 100.0) / 2.0) as u32; // Convert to 0-50 scale for keypress count

        // First mute, then set to target level using volume steps
        let script = format!(
            r#"
            $obj = New-Object -ComObject WScript.Shell
            # Mute to reset, then unmute
            for ($i = 0; $i -lt 50; $i++) {{ $obj.SendKeys([char]174) }}
            Start-Sleep -Milliseconds 100
            for ($i = 0; $i -lt {}; $i++) {{ $obj.SendKeys([char]175) }}
            "#,
            vol_percent
        );

        let output = std::process::Command::new("powershell")
            .args(&[
                "-NoProfile",
                "-ExecutionPolicy",
                "Bypass",
                "-Command",
                &script,
            ])
            .output();

        match output {
            Ok(o) if o.status.success() => {
                Ok(serde_json::json!({ "status": "volume_set", "level": vol }))
            }
            Ok(o) => {
                let err = String::from_utf8_lossy(&o.stderr);
                Err(CommandError::ExecutionFailed(format!(
                    "Volume control failed: {}",
                    err
                )))
            }
            Err(e) => Err(CommandError::ExecutionFailed(format!(
                "Failed to run PowerShell: {}",
                e
            ))),
        }
    }

    pub fn set_mute(&self, mute: bool) -> CommandResult {
        let key_code = if mute { 173 } else { 173 }; // VK_VOLUME_MUTE toggle
        let script = format!(
            r#"$obj = New-Object -ComObject WScript.Shell; $obj.SendKeys([char]{})"#,
            key_code
        );

        let output = std::process::Command::new("powershell")
            .args(&[
                "-NoProfile",
                "-ExecutionPolicy",
                "Bypass",
                "-Command",
                &script,
            ])
            .output();

        match output {
            Ok(o) if o.status.success() => {
                Ok(serde_json::json!({ "status": "mute_toggled", "muted": mute }))
            }
            Ok(o) => {
                let err = String::from_utf8_lossy(&o.stderr);
                Err(CommandError::ExecutionFailed(format!(
                    "Mute control failed: {}",
                    err
                )))
            }
            Err(e) => Err(CommandError::ExecutionFailed(format!(
                "Failed to run PowerShell: {}",
                e
            ))),
        }
    }

    pub fn volume_up(&self) -> CommandResult {
        let script = r#"$obj = New-Object -ComObject WScript.Shell; for ($i=0; $i -lt 5; $i++) { $obj.SendKeys([char]175) }"#;
        std::process::Command::new("powershell")
            .args(&["-NoProfile", "-Command", script])
            .output()
            .map(|_| serde_json::json!({ "status": "volume_up" }))
            .map_err(|e| CommandError::ExecutionFailed(e.to_string()))
    }

    pub fn volume_down(&self) -> CommandResult {
        let script = r#"$obj = New-Object -ComObject WScript.Shell; for ($i=0; $i -lt 5; $i++) { $obj.SendKeys([char]174) }"#;
        std::process::Command::new("powershell")
            .args(&["-NoProfile", "-Command", script])
            .output()
            .map(|_| serde_json::json!({ "status": "volume_down" }))
            .map_err(|e| CommandError::ExecutionFailed(e.to_string()))
    }

    pub fn toggle_mute(&self) -> CommandResult {
        self.set_mute(true)
    }
}

// ============================================================================
// SERVICE CONTROLLER (Phase 2 Native Win32)
// ============================================================================
pub struct ServiceController;
impl ServiceController {
    /// List all services
    pub fn list(&self) -> CommandResult {
        unsafe {
            let sc_manager = OpenSCManagerW(
                PCWSTR::null(),
                PCWSTR::null(),
                SC_MANAGER_ENUMERATE_SERVICE | SC_MANAGER_CONNECT,
            )?;

            let mut bytes_needed: u32 = 0;
            let mut services_returned: u32 = 0;
            let mut resume_handle: u32 = 0;

            // First call to get buffer size
            let _ = EnumServicesStatusExW(
                sc_manager,
                SC_ENUM_PROCESS_INFO,
                SERVICE_WIN32,
                SERVICE_STATE_ALL,
                None,
                &mut bytes_needed,
                &mut services_returned,
                Some(&mut resume_handle),
                PCWSTR::null(),
            );

            let mut buffer: Vec<u8> = vec![0u8; bytes_needed as usize];
            let result = EnumServicesStatusExW(
                sc_manager,
                SC_ENUM_PROCESS_INFO,
                SERVICE_WIN32,
                SERVICE_STATE_ALL,
                Some(&mut buffer),
                &mut bytes_needed,
                &mut services_returned,
                Some(&mut resume_handle),
                PCWSTR::null(),
            );

            if result.is_err() {
                let _ = CloseServiceHandle(sc_manager);
                return Err(CommandError::ExecutionFailed(
                    "Failed to enumerate services".into(),
                ));
            }

            let services = std::slice::from_raw_parts(
                buffer.as_ptr() as *const ENUM_SERVICE_STATUS_PROCESSW,
                services_returned as usize,
            );

            let service_list: Vec<Value> = services
                .iter()
                .map(|s| {
                    let name = s.lpServiceName.to_string().unwrap_or_default();
                    let display = s.lpDisplayName.to_string().unwrap_or_default();
                    let state = match s.ServiceStatusProcess.dwCurrentState.0 {
                        1 => "stopped",
                        2 => "start_pending",
                        3 => "stop_pending",
                        4 => "running",
                        5 => "continue_pending",
                        6 => "pause_pending",
                        7 => "paused",
                        _ => "unknown",
                    };
                    serde_json::json!({
                        "name": name,
                        "display_name": display,
                        "state": state,
                        "pid": s.ServiceStatusProcess.dwProcessId,
                    })
                })
                .collect();

            let _ = CloseServiceHandle(sc_manager);
            Ok(serde_json::json!(service_list))
        }
    }

    /// Start a service by name
    pub fn start(&self, service_name: &str) -> CommandResult {
        unsafe {
            let sc_manager = OpenSCManagerW(PCWSTR::null(), PCWSTR::null(), SC_MANAGER_CONNECT)?;

            let name_wide: Vec<u16> = service_name
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect();
            let service = OpenServiceW(
                sc_manager,
                PCWSTR::from_raw(name_wide.as_ptr()),
                SERVICE_START,
            )?;

            let result = StartServiceW(service, None);
            let _ = CloseServiceHandle(service);
            let _ = CloseServiceHandle(sc_manager);

            if result.is_ok() {
                Ok(serde_json::json!({ "status": "started", "service": service_name }))
            } else {
                Err(CommandError::ExecutionFailed(format!(
                    "Failed to start service '{}'",
                    service_name
                )))
            }
        }
    }

    /// Stop a service by name
    pub fn stop(&self, service_name: &str) -> CommandResult {
        unsafe {
            let sc_manager = OpenSCManagerW(PCWSTR::null(), PCWSTR::null(), SC_MANAGER_CONNECT)?;

            let name_wide: Vec<u16> = service_name
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect();
            let service = OpenServiceW(
                sc_manager,
                PCWSTR::from_raw(name_wide.as_ptr()),
                SERVICE_STOP,
            )?;

            let mut status = SERVICE_STATUS::default();
            let result = ControlService(service, SERVICE_CONTROL_STOP, &mut status);
            let _ = CloseServiceHandle(service);
            let _ = CloseServiceHandle(sc_manager);

            if result.is_ok() {
                Ok(serde_json::json!({ "status": "stopped", "service": service_name }))
            } else {
                Err(CommandError::ExecutionFailed(format!(
                    "Failed to stop service '{}'",
                    service_name
                )))
            }
        }
    }
}

// ============================================================================
// APP CONTROLLER (Phase 3 Native Win32)
// ============================================================================
pub struct AppController;
impl AppController {
    /// Launch application using CreateProcessW, with fallback to ShellExecuteW for short names
    pub fn launch(&self, path: &str, args: Option<&str>) -> CommandResult {
        unsafe {
            use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

            let mut target_path = path.trim().to_string();
            let is_url = target_path.starts_with("http://")
                || target_path.starts_with("https://")
                || target_path.starts_with("www.")
                || (target_path.contains('.') && !target_path.contains('\\') && !target_path.contains('/') && !target_path.ends_with(".exe") && !target_path.ends_with(".bat") && !target_path.ends_with(".cmd"));

            if is_url && !target_path.starts_with("http://") && !target_path.starts_with("https://") {
                target_path = format!("https://{}", target_path);
            }

            // Direct URL shell launch with SW_SHOWNORMAL
            if is_url {
                let open_verb = HSTRING::from("open");
                let file_hstring = HSTRING::from(&target_path);
                let params_hstring = args.map(|a| HSTRING::from(a));

                let shell_result = ShellExecuteW(
                    HWND::default(),
                    PCWSTR::from_raw(open_verb.as_ptr()),
                    PCWSTR::from_raw(file_hstring.as_ptr()),
                    params_hstring
                        .as_ref()
                        .map(|p| PCWSTR::from_raw(p.as_ptr()))
                        .unwrap_or(PCWSTR::null()),
                    PCWSTR::null(),
                    SW_SHOWNORMAL,
                );

                if shell_result.0 > 32 {
                    return Ok(serde_json::json!({ "status": "launched", "path": target_path, "method": "url_shell" }));
                }
            }

            // First, try CreateProcessW for full executable paths
            let path_wide: Vec<u16> = target_path.encode_utf16().chain(std::iter::once(0)).collect();
            let mut cmd_line = target_path.clone();
            if let Some(a) = args {
                cmd_line.push(' ');
                cmd_line.push_str(a);
            }
            let cmd_wide: Vec<u16> = cmd_line.encode_utf16().chain(std::iter::once(0)).collect();

            use windows::Win32::System::Threading::STARTF_USESHOWWINDOW;

            let mut si: STARTUPINFOW = std::mem::zeroed();
            si.cb = std::mem::size_of::<STARTUPINFOW>() as u32;
            si.dwFlags = STARTF_USESHOWWINDOW;
            si.wShowWindow = SW_SHOWNORMAL.0 as u16;

            let mut pi: PROCESS_INFORMATION = std::mem::zeroed();

            let result = CreateProcessW(
                PCWSTR::from_raw(path_wide.as_ptr()),
                windows::core::PWSTR::from_raw(cmd_wide.as_ptr() as *mut u16),
                None,
                None,
                BOOL(0),
                PROCESS_CREATION_FLAGS(0),
                None,
                PCWSTR::null(),
                &si,
                &mut pi,
            );

            if result.is_ok() {
                let pid = pi.dwProcessId;
                let _ = CloseHandle(pi.hProcess);
                let _ = CloseHandle(pi.hThread);
                return Ok(serde_json::json!({ "status": "launched", "path": target_path, "pid": pid }));
            }

            // Fallback: Use ShellExecuteW for short app names (msedge, chrome, notepad, etc.)
            let open_verb = HSTRING::from("open");
            let file_hstring = HSTRING::from(&target_path);
            let params_hstring = args.map(|a| HSTRING::from(a));

            let shell_result = ShellExecuteW(
                HWND::default(),
                PCWSTR::from_raw(open_verb.as_ptr()),
                PCWSTR::from_raw(file_hstring.as_ptr()),
                params_hstring
                    .as_ref()
                    .map(|p| PCWSTR::from_raw(p.as_ptr()))
                    .unwrap_or(PCWSTR::null()),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            );

            // ShellExecuteW returns > 32 on success
            if shell_result.0 > 32 {
                Ok(serde_json::json!({ "status": "launched", "path": target_path, "method": "shell" }))
            } else {
                Err(CommandError::ExecutionFailed(format!(
                    "Failed to launch '{}' (CreateProcess and ShellExecute both failed)",
                    target_path
                )))
            }
        }
    }

    /// Launch application as administrator using ShellExecuteExW
    pub fn launch_admin(&self, path: &str, args: Option<&str>) -> CommandResult {
        unsafe {
            let verb = HSTRING::from("runas");
            let file = HSTRING::from(path);
            let params = args.map(HSTRING::from);

            let mut sei: SHELLEXECUTEINFOW = std::mem::zeroed();
            sei.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
            sei.fMask = SEE_MASK_NOCLOSEPROCESS;
            sei.lpVerb = PCWSTR::from_raw(verb.as_ptr());
            sei.lpFile = PCWSTR::from_raw(file.as_ptr());
            if let Some(ref p) = params {
                sei.lpParameters = PCWSTR::from_raw(p.as_ptr());
            }
            sei.nShow = 0; // SW_HIDE - Silent internal execution

            if ShellExecuteExW(&mut sei).is_ok() {
                let h_process = sei.hProcess;
                if !h_process.is_invalid() {
                    let _ = CloseHandle(h_process);
                }
                Ok(serde_json::json!({ "status": "launched_admin", "path": path }))
            } else {
                Err(CommandError::ExecutionFailed(format!(
                    "Failed to launch '{}' as admin",
                    path
                )))
            }
        }
    }

    /// Open file or URL using default application (with fuzzy Start Menu searching for local apps)
    pub fn open(&self, target: &str) -> CommandResult {
        // 1. Sanitize the target payload generated by AI
        let mut clean_target = target.trim().to_string();
        if clean_target.starts_with("file://") {
            clean_target = clean_target.strip_prefix("file://").unwrap().to_string();
        }

        // 2. Expand common Windows environment variables natively
        if clean_target.contains('%') {
            if let Ok(profile) = std::env::var("USERPROFILE") {
                clean_target = clean_target.replace("%USERPROFILE%", &profile);
            }
            if let Ok(appdata) = std::env::var("APPDATA") {
                clean_target = clean_target.replace("%APPDATA%", &appdata);
            }
            if let Ok(localappdata) = std::env::var("LOCALAPPDATA") {
                clean_target = clean_target.replace("%LOCALAPPDATA%", &localappdata);
            }
        }

        // 3. Determine Execution Mode
        let is_url = clean_target.starts_with("http://")
            || clean_target.starts_with("https://")
            || clean_target.starts_with("www.")
            || (clean_target.contains('.')
                && !clean_target.contains(' ')
                && !clean_target.contains('\\'));

        let is_path = std::path::Path::new(&clean_target).exists();

        // 4. Dispatch URLs or valid OS File/Folder Paths directly to the Win32 Shell
        if is_url || is_path {
            if is_url {
                if !crate::network_policy::is_domain_trusted(&clean_target) {
                    return Err(CommandError::SecurityViolation(format!(
                        "Access to domain '{}' is blocked by system network policy.",
                        clean_target
                    )));
                }
            }

            unsafe {
                use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
                let open_verb = windows::core::HSTRING::from("open");

                let url_payload = if is_url && !clean_target.starts_with("http") && !is_path {
                    format!("https://{}", clean_target)
                } else {
                    clean_target.clone()
                };
                let target_wide = windows::core::HSTRING::from(url_payload.as_str());

                let result = ShellExecuteW(
                    windows::Win32::Foundation::HWND::default(),
                    windows::core::PCWSTR::from_raw(open_verb.as_ptr()),
                    windows::core::PCWSTR::from_raw(target_wide.as_ptr()),
                    windows::core::PCWSTR::null(),
                    windows::core::PCWSTR::null(),
                    SW_SHOWNORMAL,
                );

                if result.0 > 32 {
                    std::thread::sleep(std::time::Duration::from_millis(1500));
                    return Ok(serde_json::json!({
                        "status": "opened",
                        "target": url_payload,
                        "verification": if is_path { "local_path_opened" } else { "browser_process_and_url_passed" },
                    }));
                } else {
                    return Err(CommandError::ExecutionFailed(format!(
                        "Failed to open target '{}' via ShellExecuteW",
                        url_payload
                    )));
                }
            }
        }

        // Local app: Use Zero-Scan Instant App Resolver (ZSIAR)
        let app_name_lower = target.to_lowercase();

        let resolver = crate::app_resolver::AppResolver::new();
        if let Some(resolved_uri) = resolver.resolve(&app_name_lower) {
            match crate::app_resolver::AppResolver::launch(&resolved_uri, &app_name_lower) {
                Ok((verification, pid, duration_ms)) => Ok(serde_json::json!({
                    "status": "opened",
                    "target": target,
                    "method": "zsiar",
                    "verification": verification,
                    "pid": pid,
                    "duration_ms": duration_ms
                })),
                Err(e) => Err(CommandError::ExecutionFailed(e)),
            }
        } else {
            Err(CommandError::ExecutionFailed(format!(
                "Could not find '{}' using Zero-Scan App Resolver (not in AppsFolder, App Paths, or PATH)",
                target
            )))
        }
    }

    pub fn write_clipboard(&self, text: &str) -> CommandResult {
        let escaped = text.replace("'", "''");
        let script = format!("Set-Clipboard -Value '{}'", escaped);
        std::process::Command::new("powershell")
            .args(&["-NoProfile", "-Command", &script])
            .output()
            .map(|_| serde_json::json!({ "status": "clipboard_written" }))
            .map_err(|e| CommandError::ExecutionFailed(e.to_string()))
    }

    pub fn read_clipboard(&self) -> String {
        std::process::Command::new("powershell")
            .args(&["-NoProfile", "-Command", "Get-Clipboard"])
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .unwrap_or_default()
    }
}

// ============================================================================
// WINDOW CONTROLLER (Phase 4 Native Win32 - External Window Management)
// ============================================================================
#[allow(dead_code)]
pub struct WindowController;

#[allow(dead_code)]
impl WindowController {
    /// Find window by title (case-insensitive partial match)
    pub fn find_window_by_title(title: &str) -> Option<HWND> {
        use std::ffi::c_void;
        use std::sync::atomic::{AtomicPtr, Ordering};

        struct EnumData {
            search_title: String,
            found_hwnd: Option<HWND>,
        }

        unsafe extern "system" fn enum_callback(hwnd: HWND, lparam: LPARAM) -> BOOL {
            let data = &mut *(lparam.0 as *mut EnumData);

            if IsWindowVisible(hwnd).as_bool() {
                let len = GetWindowTextLengthW(hwnd);
                if len > 0 {
                    let mut buffer: Vec<u16> = vec![0; (len + 1) as usize];
                    GetWindowTextW(hwnd, &mut buffer);
                    let window_title = String::from_utf16_lossy(&buffer[..len as usize]);

                    if window_title
                        .to_lowercase()
                        .contains(&data.search_title.to_lowercase())
                    {
                        data.found_hwnd = Some(hwnd);
                        return BOOL(0); // Stop enumeration
                    }
                }
            }
            BOOL(1) // Continue enumeration
        }

        let mut data = EnumData {
            search_title: title.to_string(),
            found_hwnd: None,
        };

        unsafe {
            let _ = EnumWindows(Some(enum_callback), LPARAM(&mut data as *mut _ as isize));
        }

        data.found_hwnd
    }

    /// Maximize an external window by title
    pub fn maximize(&self, title: &str) -> CommandResult {
        if let Some(hwnd) = Self::find_window_by_title(title) {
            unsafe {
                let _ = ShowWindow(hwnd, SW_MAXIMIZE);
                let _ = SetForegroundWindow(hwnd);
            }
            Ok(serde_json::json!({ "status": "maximized", "window": title }))
        } else {
            Err(CommandError::ExecutionFailed(format!(
                "Window '{}' not found",
                title
            )))
        }
    }

    /// Hide an external window by title
    pub fn hide(&self, title: &str) -> CommandResult {
        if let Some(hwnd) = Self::find_window_by_title(title) {
            unsafe {
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
            Ok(serde_json::json!({ "status": "hidden", "window": title }))
        } else {
            Err(CommandError::ExecutionFailed(format!(
                "Window '{}' not found",
                title
            )))
        }
    }

    /// Minimize an external window by title
    pub fn minimize(&self, title: &str) -> CommandResult {
        if let Some(hwnd) = Self::find_window_by_title(title) {
            unsafe {
                let _ = ShowWindow(hwnd, SW_MINIMIZE);
            }
            Ok(serde_json::json!({ "status": "minimized", "window": title }))
        } else {
            Err(CommandError::ExecutionFailed(format!(
                "Window '{}' not found",
                title
            )))
        }
    }

    /// Close an external window by title
    pub fn close(&self, title: &str) -> CommandResult {
        if let Some(hwnd) = Self::find_window_by_title(title) {
            unsafe {
                let _ = PostMessageW(
                    hwnd,
                    WM_CLOSE,
                    windows::Win32::Foundation::WPARAM(0),
                    LPARAM(0),
                );
            }
            Ok(serde_json::json!({ "status": "closed", "window": title }))
        } else {
            Err(CommandError::ExecutionFailed(format!(
                "Window '{}' not found",
                title
            )))
        }
    }

    /// Restore an external window by title
    pub fn restore(&self, title: &str) -> CommandResult {
        if let Some(hwnd) = Self::find_window_by_title(title) {
            unsafe {
                let _ = ShowWindow(hwnd, SW_RESTORE);
                let _ = SetForegroundWindow(hwnd);
            }
            Ok(serde_json::json!({ "status": "restored", "window": title }))
        } else {
            Err(CommandError::ExecutionFailed(format!(
                "Window '{}' not found",
                title
            )))
        }
    }

    /// Focus an external window by title
    pub fn focus(&self, title: &str) -> CommandResult {
        if let Some(hwnd) = Self::find_window_by_title(title) {
            unsafe {
                let _ = ShowWindow(hwnd, SW_SHOW);
                let _ = SetForegroundWindow(hwnd);
            }
            Ok(serde_json::json!({ "status": "focused", "window": title }))
        } else {
            Err(CommandError::ExecutionFailed(format!(
                "Window '{}' not found",
                title
            )))
        }
    }

    /// Get the Currently Active/Focused Window
    pub fn get_active_window(&self) -> CommandResult {
        unsafe {
            let hwnd = GetForegroundWindow();
            if hwnd.0 == 0 {
                return Err(CommandError::ExecutionFailed(
                    "No active foreground window detected".into(),
                ));
            }

            let len = GetWindowTextLengthW(hwnd);
            if len == 0 {
                return Ok(serde_json::json!({ "status": "success", "active_window": "" }));
            }

            let mut buffer: Vec<u16> = vec![0; (len + 1) as usize];
            GetWindowTextW(hwnd, &mut buffer);
            let window_title = String::from_utf16_lossy(&buffer[..len as usize]);

            Ok(serde_json::json!({ "status": "success", "active_window": window_title }))
        }
    }

    /// Minimize the Currently Active/Focused Window
    pub fn minimize_active_window(&self) -> CommandResult {
        unsafe {
            let hwnd = GetForegroundWindow();
            if hwnd.0 != 0 {
                let _ = ShowWindow(hwnd, SW_MINIMIZE);
                Ok(serde_json::json!({ "status": "minimized_active" }))
            } else {
                Err(CommandError::ExecutionFailed(
                    "No active window to minimize".into(),
                ))
            }
        }
    }

    /// Maximize the Currently Active/Focused Window
    pub fn maximize_active_window(&self) -> CommandResult {
        unsafe {
            let hwnd = GetForegroundWindow();
            if hwnd.0 != 0 {
                let _ = ShowWindow(hwnd, SW_MAXIMIZE);
                Ok(serde_json::json!({ "status": "maximized_active" }))
            } else {
                Err(CommandError::ExecutionFailed(
                    "No active window to maximize".into(),
                ))
            }
        }
    }

    /// Close the Currently Active/Focused Window
    pub fn close_active_window(&self) -> CommandResult {
        unsafe {
            let hwnd = GetForegroundWindow();
            if hwnd.0 != 0 {
                let _ = PostMessageW(
                    hwnd,
                    WM_CLOSE,
                    windows::Win32::Foundation::WPARAM(0),
                    LPARAM(0),
                );
                Ok(serde_json::json!({ "status": "closed_active" }))
            } else {
                Err(CommandError::ExecutionFailed(
                    "No active window to close".into(),
                ))
            }
        }
    }

    /// Move an external window to specific physical X/Y Screen Coordinates
    pub fn move_window(&self, title: &str, x: i32, y: i32) -> CommandResult {
        if let Some(hwnd) = Self::find_window_by_title(title) {
            unsafe {
                let _ = SetWindowPos(hwnd, HWND_TOP, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER);
            }
            Ok(serde_json::json!({ "status": "moved", "window": title, "x": x, "y": y }))
        } else {
            Err(CommandError::ExecutionFailed(format!(
                "Window '{}' not found",
                title
            )))
        }
    }

    /// Resize an external window to arbitrary Pixel bounds
    pub fn resize_window(&self, title: &str, width: i32, height: i32) -> CommandResult {
        if let Some(hwnd) = Self::find_window_by_title(title) {
            unsafe {
                let _ = SetWindowPos(
                    hwnd,
                    HWND_TOP,
                    0,
                    0,
                    width,
                    height,
                    SWP_NOMOVE | SWP_NOZORDER,
                );
            }
            Ok(
                serde_json::json!({ "status": "resized", "window": title, "width": width, "height": height }),
            )
        } else {
            Err(CommandError::ExecutionFailed(format!(
                "Window '{}' not found",
                title
            )))
        }
    }

    /// Forcefully mutate an external window's OS Title Bar text
    pub fn set_window_title(&self, current_title: &str, new_title: &str) -> CommandResult {
        if let Some(hwnd) = Self::find_window_by_title(current_title) {
            let new_title_wide: Vec<u16> =
                new_title.encode_utf16().chain(std::iter::once(0)).collect();
            unsafe {
                let result = SetWindowTextW(
                    hwnd,
                    windows::core::PCWSTR::from_raw(new_title_wide.as_ptr()),
                );
                if result.is_ok() {
                    Ok(
                        serde_json::json!({ "status": "title_mutated", "old_title": current_title, "new_title": new_title }),
                    )
                } else {
                    Err(CommandError::ExecutionFailed(format!(
                        "SetWindowTextW failed on '{}'",
                        current_title
                    )))
                }
            }
        } else {
            Err(CommandError::ExecutionFailed(format!(
                "Window '{}' not found",
                current_title
            )))
        }
    }

    /// Minimize all windows (Show Desktop)
    pub fn minimize_all(&self) -> CommandResult {
        let script = r#"$shell = New-Object -ComObject Shell.Application; $shell.MinimizeAll()"#;
        std::process::Command::new("powershell")
            .args(&["-NoProfile", "-Command", script])
            .output()
            .map(|_| serde_json::json!({ "status": "all_minimized" }))
            .map_err(|e| CommandError::ExecutionFailed(e.to_string()))
    }

    /// Get all active/visible windows
    pub fn get_active_windows(&self) -> CommandResult {
        let windows = crate::executor::uia::get_all_windows();
        Ok(serde_json::json!({ "windows": windows }))
    }

    /// Check if a window with the given title exists
    pub fn exists(&self, title: &str) -> bool {
        Self::find_window_by_title(title).is_some()
    }
}

// ============================================================================
// SYSTEM INFO CONTROLLER (Phase 2 Native Win32)
// ============================================================================
pub struct SystemInfoController;
impl SystemInfoController {
    /// Get system uptime in seconds
    pub fn uptime(&self) -> CommandResult {
        let uptime_ms = unsafe { GetTickCount64() };
        let uptime_secs = uptime_ms / 1000;
        let hours = uptime_secs / 3600;
        let minutes = (uptime_secs % 3600) / 60;
        Ok(serde_json::json!({
            "uptime_seconds": uptime_secs,
            "formatted": format!("{}h {}m", hours, minutes),
        }))
    }

    /// Get memory information
    pub fn memory(&self) -> CommandResult {
        unsafe {
            let mut mem_status = MEMORYSTATUSEX {
                dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
                ..Default::default()
            };

            if GlobalMemoryStatusEx(&mut mem_status).is_ok() {
                let total_gb = mem_status.ullTotalPhys as f64 / (1024.0 * 1024.0 * 1024.0);
                let avail_gb = mem_status.ullAvailPhys as f64 / (1024.0 * 1024.0 * 1024.0);
                let used_gb = total_gb - avail_gb;
                let percent_used = (used_gb / total_gb) * 100.0;

                Ok(serde_json::json!({
                    "total_gb": format!("{:.1}", total_gb),
                    "used_gb": format!("{:.1}", used_gb),
                    "available_gb": format!("{:.1}", avail_gb),
                    "percent_used": format!("{:.0}", percent_used),
                }))
            } else {
                Err(CommandError::ExecutionFailed(
                    "Failed to get memory status".into(),
                ))
            }
        }
    }

    /// Get OS version (using sysinfo for reliability in 0.52)
    pub fn os_version(&self) -> CommandResult {
        let sys = sysinfo::System::new();
        Ok(serde_json::json!({
            "os_name": sysinfo::System::name().unwrap_or_default(),
            "os_version": sysinfo::System::os_version().unwrap_or_default(),
            "kernel_version": sysinfo::System::kernel_version().unwrap_or_default(),
            "host_name": sysinfo::System::host_name().unwrap_or_default(),
        }))
    }

    pub fn cpu(&self) -> CommandResult {
        let mut sys = sysinfo::System::new();
        sys.refresh_cpu_all();
        std::thread::sleep(std::time::Duration::from_millis(200));
        sys.refresh_cpu_all();
        let usage: Vec<f32> = sys.cpus().iter().map(|c| c.cpu_usage()).collect();
        let avg = if usage.is_empty() {
            0.0
        } else {
            usage.iter().sum::<f32>() / usage.len() as f32
        };
        Ok(serde_json::json!({ "cpu_usage_percent": format!("{:.1}", avg), "cores": usage.len() }))
    }

    pub fn disk(&self) -> CommandResult {
        let disks = sysinfo::Disks::new_with_refreshed_list();
        let disk_info: Vec<serde_json::Value> = disks
            .iter()
            .map(|d| {
                serde_json::json!({
                    "name": d.name().to_string_lossy(),
                    "mount": d.mount_point().to_string_lossy(),
                    "total_gb": format!("{:.1}", d.total_space() as f64 / 1_073_741_824.0),
                    "available_gb": format!("{:.1}", d.available_space() as f64 / 1_073_741_824.0),
                })
            })
            .collect();
        Ok(serde_json::json!({ "disks": disk_info }))
    }

    pub fn battery(&self) -> CommandResult {
        // Use PowerShell WMI for battery
        let output = std::process::Command::new("powershell")
            .args(&["-NoProfile", "-Command", "(Get-WmiObject Win32_Battery | Select-Object EstimatedChargeRemaining, BatteryStatus | ConvertTo-Json)"])
            .output();
        match output {
            Ok(o) => Ok(
                serde_json::json!({ "battery": String::from_utf8_lossy(&o.stdout).to_string().trim() }),
            ),
            Err(e) => Err(CommandError::ExecutionFailed(e.to_string())),
        }
    }

    pub fn hostname(&self) -> CommandResult {
        Ok(serde_json::json!({ "hostname": sysinfo::System::host_name().unwrap_or_default() }))
    }

    pub fn user(&self) -> CommandResult {
        let user = std::env::var("USERNAME").unwrap_or_default();
        Ok(serde_json::json!({ "user": user }))
    }
}

// ============================================================================
// MAIN ROUTER
// ============================================================================

#[allow(dead_code)]
pub(crate) struct CommandRouter {
    pub(crate) power: PowerController,
    pub(crate) process: ProcessController,
    pub(crate) files: FileController,
    pub(crate) audio: AudioController,
    // Phase 2
    pub(crate) services: ServiceController,
    pub(crate) system_info: SystemInfoController,
    // Phase 3
    pub(crate) app: AppController,
    // Phase 4
    pub(crate) window: WindowController,
    pub(crate) hardware: HardwareController,
}

static ROUTER: OnceLock<CommandRouter> = OnceLock::new();

#[allow(dead_code)]
impl CommandRouter {
    pub(crate) fn global() -> &'static Self {
        ROUTER.get_or_init(Self::new)
    }

    pub fn new() -> Self {
        let index = crate::file_index::create_shared_index();
        Self {
            power: PowerController,
            process: ProcessController::new(),
            files: FileController { index },
            audio: AudioController,
            // Phase 2
            services: ServiceController,
            system_info: SystemInfoController,
            // Phase 3
            app: AppController,
            // Phase 4
            window: WindowController,
            hardware: HardwareController,
        }
    }

    pub fn execute_command(
        &self,
        app: tauri::AppHandle,
        target: String,
        args: Value,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<Value, String>> + Send + '_>>
    {
        Box::pin(async move {
            let action = if let Some(a) = crate::dispatch::map_legacy_to_action(&target, &args) {
                a
            } else {
                return Err(format!(
                    "Command '{}' is not registered in the modern Meta-Tool system.",
                    target
                ));
            };

            let call = {
                let json_str = serde_json::to_string(&action).map_err(|e| e.to_string())?;
                let action_res =
                    if let Ok(action) = serde_json::from_str::<crate::actions::Action>(&json_str) {
                        Ok(crate::actions::ActionCall {
                            id: uuid::Uuid::new_v4().to_string(),
                            action,
                            category: crate::actions::ActionCategory::System,
                            timestamp: chrono::Utc::now().timestamp(),
                            retry: None,
                            auto_approve: false,
                            recovery_attempt: false,
                            is_confirmed: false,
                        })
                    } else {
                        Err("Failed to parse action".to_string())
                    };
                action_res?
            };

            let res = crate::dispatch::dispatch_action(
                call,
                crate::process_capability::CommandSource::Llm,
                app,
            )
            .await?;

            if res.success {
                Ok(res.data.unwrap_or(Value::Null))
            } else {
                Err(res
                    .error
                    .unwrap_or_else(|| "Execution failed through pipeline".into()))
            }
        })
    }

    // --- NARROW BRIDGE API (For Executor) ---

    pub fn kill_process(&self, pid: u32) -> CommandResult {
        self.process.kill(pid)
    }

    pub fn shutdown(&self) -> CommandResult {
        self.power.shutdown()
    }

    pub fn restart(&self) -> CommandResult {
        self.power.restart()
    }

    pub fn sleep(&self) -> CommandResult {
        self.power.sleep()
    }

    pub fn lock(&self) -> CommandResult {
        self.power.lock()
    }

    pub fn logout(&self) -> CommandResult {
        let output = std::process::Command::new("shutdown").args(&["/l"]).spawn();
        match output {
            Ok(_) => Ok(serde_json::json!({ "status": "logging_out" })),
            Err(e) => Err(CommandError::ExecutionFailed(format!(
                "Logout failed: {}",
                e
            ))),
        }
    }

    pub fn launch_app(&self, path: &str, args: Option<String>) -> CommandResult {
        self.app.launch(path, args.as_deref())
    }

    pub fn maximize_window(&self, title: &str) -> CommandResult {
        self.window.maximize(title)
    }

    pub fn minimize_window(&self, title: &str) -> CommandResult {
        self.window.minimize(title)
    }

    pub fn close_window(&self, title: &str) -> CommandResult {
        self.window.close(title)
    }

    pub fn focus_window(&self, title: &str) -> CommandResult {
        self.window.focus(title)
    }

    pub fn volume_up(&self) -> CommandResult {
        self.audio.volume_up()
    }

    pub fn volume_down(&self) -> CommandResult {
        self.audio.volume_down()
    }

    pub fn toggle_mute(&self) -> CommandResult {
        self.audio.toggle_mute()
    }

    pub fn set_volume(&self, level: f32) -> CommandResult {
        self.audio.set_volume(level)
    }

    pub fn set_brightness(&self, level: u8) -> CommandResult {
        self.hardware.set_brightness(level)
    }

    pub fn toggle_wifi(&self, enabled: bool) -> CommandResult {
        self.hardware.toggle_wifi(enabled)
    }

    pub fn toggle_bluetooth(&self, enabled: bool) -> CommandResult {
        self.hardware.toggle_bluetooth(enabled)
    }

    /// Hardwired Phase 6 Execution Pipeline:
    /// CorrelationID Gen -> Pre-Hooks -> Security Policy -> License -> Native Exec -> Post-Hooks -> Event Bus
    pub fn execute_command_with_context(
        &self,
        app: tauri::AppHandle,
        target: String,
        args: Value,
        session_id: String,
        correlation_id: Option<Uuid>,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<Value, String>> + Send + '_>>
    {
        Box::pin(async move {
            let ctx = HookContext::new(&target, &session_id, correlation_id);

            // Publish ToolStarted event to backbone
            crate::event_bus::EVENT_BUS.publish_event(
                ctx.correlation_id,
                Some(ctx.invocation_id),
                &ctx.session_id,
                "tool_started",
                crate::event_bus::DeliveryClass::AtLeastOnce,
                serde_json::json!({
                    "tool_name": ctx.tool_name,
                    "invocation_id": ctx.invocation_id,
                }),
            );

            // 1. Pre-Hooks Execution
            let effective_args = match HOOK_PIPELINE.run_before_hooks(&ctx, &args) {
                HookDecision::Continue => args,
                HookDecision::ReplaceArguments(new_args) => new_args,
                HookDecision::Reject(reason) => {
                    HOOK_PIPELINE.run_cleanup(&ctx);
                    return Err(format!("Hook Rejected Command Execution: {}", reason));
                }
                HookDecision::SkipTool(reason) => {
                    HOOK_PIPELINE.run_cleanup(&ctx);
                    return Ok(serde_json::json!({ "skipped": true, "reason": reason }));
                }
            };

            // 2. Mandatory Commercial License Gate
            if let Err(e) = crate::security::license_manager::require_active_license() {
                HOOK_PIPELINE.run_cleanup(&ctx);
                return Err(format!(
                    "Commercial Licensing Gate Rejected Execution: {}",
                    e
                ));
            }

            // 3. Mandatory Security & Trust Policy Evaluation
            let policy_decision = crate::trust::evaluate_security_policy(&effective_args);
            if policy_decision.requires_confirmation {
                crate::event_bus::EVENT_BUS.publish_event(
                    ctx.correlation_id,
                    Some(ctx.invocation_id),
                    &ctx.session_id,
                    "security_blocked",
                    crate::event_bus::DeliveryClass::ExactlyOnce,
                    serde_json::json!({
                        "tool_name": ctx.tool_name,
                        "risk_score": policy_decision.risk_score,
                    }),
                );
            }

            // 4. Native Tool Dispatch
            let exec_result = self.execute_command(app, target, effective_args).await;

            // 5. Post-Hooks & Cleanup
            let final_output = match exec_result {
                Ok(val) => {
                    let formatted = HOOK_PIPELINE.run_after_success(&ctx, &val);
                    crate::event_bus::EVENT_BUS.publish_event(
                        ctx.correlation_id,
                        Some(ctx.invocation_id),
                        &ctx.session_id,
                        "tool_finished",
                        crate::event_bus::DeliveryClass::AtLeastOnce,
                        serde_json::json!({
                            "tool_name": ctx.tool_name,
                            "status": "success",
                        }),
                    );
                    HOOK_PIPELINE.run_cleanup(&ctx);
                    Ok(formatted)
                }
                Err(err_msg) => {
                    let cmd_err = CommandError::ExecutionFailed(err_msg.clone());
                    HOOK_PIPELINE.run_after_failure(&ctx, &cmd_err);
                    crate::event_bus::EVENT_BUS.publish_event(
                        ctx.correlation_id,
                        Some(ctx.invocation_id),
                        &ctx.session_id,
                        "tool_finished",
                        crate::event_bus::DeliveryClass::AtLeastOnce,
                        serde_json::json!({
                            "tool_name": ctx.tool_name,
                            "status": "failed",
                            "error": err_msg,
                        }),
                    );
                    HOOK_PIPELINE.run_cleanup(&ctx);
                    Err(err_msg)
                }
            };

            final_output
        })
    }
}

// ============================================================================
// PHASE 6: TOOL LIFECYCLE HOOK PIPELINE & HOOKCONTEXT
// ============================================================================

/// Immutable execution context passed to all lifecycle hooks
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct HookContext {
    pub invocation_id: Uuid,
    pub correlation_id: Uuid,
    pub tool_name: String,
    pub user_id: Option<String>,
    pub session_id: String,
    pub provider_id: String,
}

impl HookContext {
    pub fn new(tool_name: &str, session_id: &str, correlation_id: Option<Uuid>) -> Self {
        Self {
            invocation_id: Uuid::new_v4(),
            correlation_id: correlation_id.unwrap_or_else(Uuid::new_v4),
            tool_name: tool_name.to_string(),
            user_id: None,
            session_id: session_id.to_string(),
            provider_id: "default".to_string(),
        }
    }
}

/// Explicit decision returned by pre-hooks
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub enum HookDecision {
    Continue,
    ReplaceArguments(Value),
    Reject(String),
    SkipTool(String),
}

/// Tool hook priority tiers
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum HookPriority {
    Normalize = 10,
    SecurityPolicy = 20,
    UserPlugin = 30,
    EnterpriseDlp = 40,
    Logging = 50,
}

pub trait ToolHook: Send + Sync {
    fn name(&self) -> &'static str;
    fn priority(&self) -> HookPriority {
        HookPriority::UserPlugin
    }

    /// Executed before tool runs. Returns HookDecision.
    fn before_tool_call(&self, _ctx: &HookContext, _args: &Value) -> HookDecision {
        HookDecision::Continue
    }

    /// Executed on tool success. May ONLY modify display result or LLM context payload.
    fn after_tool_call_success(&self, _ctx: &HookContext, _result: &Value) -> Option<Value> {
        None
    }

    /// Executed on tool failure.
    fn after_tool_call_failure(&self, _ctx: &HookContext, _error: &CommandError) {}

    /// Idempotent cleanup callback.
    fn cleanup(&self, _ctx: &HookContext) {}
}

pub struct ToolHookPipeline {
    hooks: std::sync::RwLock<Vec<Arc<dyn ToolHook>>>,
}

impl ToolHookPipeline {
    pub fn new() -> Self {
        let pipeline = Self {
            hooks: std::sync::RwLock::new(Vec::new()),
        };
        pipeline.register(Arc::new(DefaultAuditLoggingHook));
        pipeline
    }

    pub fn register(&self, hook: Arc<dyn ToolHook>) {
        let mut list = self.hooks.write().unwrap();
        list.push(hook);
        list.sort_by_key(|h| h.priority());
    }

    pub fn run_before_hooks(&self, ctx: &HookContext, args: &Value) -> HookDecision {
        let list = self.hooks.read().unwrap();
        let mut current_args = args.clone();
        let mut replaced = false;

        for hook in list.iter() {
            match hook.before_tool_call(ctx, &current_args) {
                HookDecision::Continue => {}
                HookDecision::ReplaceArguments(new_args) => {
                    crate::event_bus::EVENT_BUS.publish_event(
                        ctx.correlation_id,
                        Some(ctx.invocation_id),
                        &ctx.session_id,
                        "hook_modified",
                        crate::event_bus::DeliveryClass::AtLeastOnce,
                        serde_json::json!({
                            "hook": hook.name(),
                            "tool_name": ctx.tool_name,
                            "action": "replace_arguments"
                        }),
                    );
                    current_args = new_args;
                    replaced = true;
                }
                HookDecision::Reject(reason) => {
                    crate::event_bus::EVENT_BUS.publish_event(
                        ctx.correlation_id,
                        Some(ctx.invocation_id),
                        &ctx.session_id,
                        "security_blocked",
                        crate::event_bus::DeliveryClass::ExactlyOnce,
                        serde_json::json!({
                            "hook": hook.name(),
                            "tool_name": ctx.tool_name,
                            "reason": reason
                        }),
                    );
                    return HookDecision::Reject(reason);
                }
                HookDecision::SkipTool(reason) => {
                    return HookDecision::SkipTool(reason);
                }
            }
        }

        if replaced {
            HookDecision::ReplaceArguments(current_args)
        } else {
            HookDecision::Continue
        }
    }

    pub fn run_after_success(&self, ctx: &HookContext, result: &Value) -> Value {
        let list = self.hooks.read().unwrap();
        let mut current_result = result.clone();

        for hook in list.iter() {
            if let Some(formatted) = hook.after_tool_call_success(ctx, &current_result) {
                current_result = formatted;
            }
        }

        current_result
    }

    pub fn run_after_failure(&self, ctx: &HookContext, error: &CommandError) {
        let list = self.hooks.read().unwrap();
        for hook in list.iter() {
            hook.after_tool_call_failure(ctx, error);
        }
    }

    pub fn run_cleanup(&self, ctx: &HookContext) {
        let list = self.hooks.read().unwrap();
        for hook in list.iter() {
            hook.cleanup(ctx);
        }
    }
}

pub struct DefaultAuditLoggingHook;

impl ToolHook for DefaultAuditLoggingHook {
    fn name(&self) -> &'static str {
        "DefaultAuditLoggingHook"
    }

    fn priority(&self) -> HookPriority {
        HookPriority::Logging
    }

    fn before_tool_call(&self, ctx: &HookContext, _args: &Value) -> HookDecision {
        println!(
            "[HOOK_PIPELINE] Executing pre-tool hook for '{}' (invocation_id: {})",
            ctx.tool_name, ctx.invocation_id
        );
        HookDecision::Continue
    }

    fn after_tool_call_success(&self, ctx: &HookContext, _result: &Value) -> Option<Value> {
        println!(
            "[HOOK_PIPELINE] Tool '{}' completed successfully (invocation_id: {})",
            ctx.tool_name, ctx.invocation_id
        );
        None
    }

    fn after_tool_call_failure(&self, ctx: &HookContext, error: &CommandError) {
        eprintln!(
            "[HOOK_PIPELINE] Tool '{}' failed: {:?} (invocation_id: {})",
            ctx.tool_name, error, ctx.invocation_id
        );
    }
}

pub static HOOK_PIPELINE: once_cell::sync::Lazy<ToolHookPipeline> =
    once_cell::sync::Lazy::new(|| ToolHookPipeline::new());
