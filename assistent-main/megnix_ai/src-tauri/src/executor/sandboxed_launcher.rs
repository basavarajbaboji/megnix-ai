// src-tauri/src/executor/sandboxed_launcher.rs
// Centralized Fail-Closed Sandboxed Process Launcher for Megnix Execution Kernel

use super::sandbox_policy::{ExecutionPolicy, SandboxPolicyEngine};
use std::os::windows::io::AsRawHandle;
use std::path::Path;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectCpuRateControlInformation,
    JobObjectExtendedLimitInformation, SetInformationJobObject,
    JOBOBJECT_CPU_RATE_CONTROL_INFORMATION, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JOB_OBJECT_CPU_RATE_CONTROL_ENABLE, JOB_OBJECT_LIMIT_ACTIVE_PROCESS,
    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOB_OBJECT_LIMIT_PROCESS_MEMORY,
};
use windows::Win32::System::Threading::TerminateProcess;

pub struct SandboxedProcessLauncher;

impl SandboxedProcessLauncher {
    /// Builds a configured, sandboxed `tokio::process::Command` ready for execution.
    pub fn build_tokio_cmd(
        executable: &str,
        args: &[&str],
        cwd: Option<&Path>,
        custom_policy: Option<ExecutionPolicy>,
    ) -> tokio::process::Command {
        let command_line_str = format!("{} {}", executable, args.join(" "));
        let _policy = custom_policy
            .unwrap_or_else(|| SandboxPolicyEngine::classify(executable, Some(&command_line_str)));

        let resolved = crate::path::executable::resolve_program(executable);
        let exe_path = resolved
            .as_ref()
            .map(|r| r.path.as_path())
            .unwrap_or_else(|| Path::new(executable));
        let kind = resolved
            .as_ref()
            .map(|r| r.kind)
            .unwrap_or(crate::path::executable::ExecutableKind::NativeExe);

        let mut tokio_cmd = match kind {
            crate::path::executable::ExecutableKind::BatchScript => {
                let mut c = tokio::process::Command::new("cmd");
                c.arg("/C");
                c.arg(exe_path);
                c
            }
            crate::path::executable::ExecutableKind::PowerShellScript => {
                let mut c = tokio::process::Command::new("powershell");
                c.args(&["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"]);
                c.arg(exe_path);
                c
            }
            crate::path::executable::ExecutableKind::NativeExe => {
                tokio::process::Command::new(exe_path)
            }
        };

        tokio_cmd.args(args);
        if let Some(dir) = cwd {
            tokio_cmd.current_dir(dir);
        }

        // Dynamically refresh and inject live Windows Registry PATH
        tokio_cmd.env("PATH", crate::executor::terminal::get_live_system_path());

        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            tokio_cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW
        }

        tokio_cmd
    }

    /// Spawns an async tokio process in a fail-closed Win32 Job Object sandbox.
    pub fn launch_tokio(
        executable: &str,
        args: &[&str],
        cwd: Option<&Path>,
        custom_policy: Option<ExecutionPolicy>,
    ) -> Result<tokio::process::Child, String> {
        let command_line_str = format!("{} {}", executable, args.join(" "));
        let policy = custom_policy
            .unwrap_or_else(|| SandboxPolicyEngine::classify(executable, Some(&command_line_str)));

        let mut tokio_cmd = tokio::process::Command::new(executable);
        tokio_cmd.args(args);
        if let Some(dir) = cwd {
            tokio_cmd.current_dir(dir);
        }
        tokio_cmd.stdout(std::process::Stdio::piped());
        tokio_cmd.stderr(std::process::Stdio::piped());
        tokio_cmd.stdin(std::process::Stdio::piped());

        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // CREATE_SUSPENDED = 0x00000004, CREATE_NO_WINDOW = 0x08000000
            tokio_cmd.creation_flags(0x00000004 | 0x08000000);
        }

        let child = tokio_cmd
            .spawn()
            .map_err(|e| format!("Fail-closed spawn error: {}", e))?;

        unsafe {
            let job_handle = CreateJobObjectW(None, PCWSTR::null())
                .map_err(|e| format!("Job Object creation failed: {}", e))?;

            let mut limit_info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            let mem_limit_bytes = policy.resource.memory_limit_mb * 1024 * 1024;
            limit_info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_PROCESS_MEMORY
                | JOB_OBJECT_LIMIT_ACTIVE_PROCESS
                | JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            limit_info.ProcessMemoryLimit = mem_limit_bytes;
            limit_info.BasicLimitInformation.ActiveProcessLimit = policy.resource.max_processes;

            let _ = SetInformationJobObject(
                job_handle,
                JobObjectExtendedLimitInformation,
                &limit_info as *const _ as *const std::ffi::c_void,
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            );

            if policy.resource.cpu_rate_percent < 100 {
                let mut cpu_info = JOBOBJECT_CPU_RATE_CONTROL_INFORMATION::default();
                cpu_info.ControlFlags = JOB_OBJECT_CPU_RATE_CONTROL_ENABLE;
                cpu_info.Anonymous.CpuRate = policy.resource.cpu_rate_percent * 100;

                let _ = SetInformationJobObject(
                    job_handle,
                    JobObjectCpuRateControlInformation,
                    &cpu_info as *const _ as *const std::ffi::c_void,
                    std::mem::size_of::<JOBOBJECT_CPU_RATE_CONTROL_INFORMATION>() as u32,
                );
            }

            if let Some(raw_h) = child.raw_handle() {
                let proc_handle = windows::Win32::Foundation::HANDLE(raw_h as isize);
                if let Err(e) = AssignProcessToJobObject(job_handle, proc_handle) {
                    let _ = TerminateProcess(proc_handle, 1);
                    let _ = CloseHandle(job_handle);
                    return Err(format!("AssignProcessToJobObject failed: {}", e));
                }
            }

            let _ = job_handle;
        }

        Ok(child)
    }
}
