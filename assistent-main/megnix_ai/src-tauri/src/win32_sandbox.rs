use std::os::windows::io::AsRawHandle;
use windows::core::{Error, PCWSTR};
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
    SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_ACTIVE_PROCESS,
    JOB_OBJECT_LIMIT_PROCESS_MEMORY,
};

/// Secures a std::process::Child process by assigning it to a native Windows Job Object
/// bounded with strict memory and fork-bomb ceilings (512MB RAM, Max 10 Child processes).
pub fn apply_job_object_sandbox(child: &std::process::Child) -> Result<(), String> {
    unsafe {
        // Create an anonymous Job Object
        let job_handle = CreateJobObjectW(None, PCWSTR::null())
            .map_err(|e| format!("Failed to create Job Object: {}", e))?;

        let mut limit_info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();

        // Enterprise Sandbox Bounds: 512 MB and 10 active child processes strictly
        let mem_limit: usize = 512 * 1024 * 1024;

        limit_info.BasicLimitInformation.LimitFlags =
            JOB_OBJECT_LIMIT_PROCESS_MEMORY | JOB_OBJECT_LIMIT_ACTIVE_PROCESS;

        limit_info.ProcessMemoryLimit = mem_limit;
        limit_info.BasicLimitInformation.ActiveProcessLimit = 10;

        // Apply limit info to job bounds
        SetInformationJobObject(
            job_handle,
            JobObjectExtendedLimitInformation,
            &limit_info as *const _ as *const std::ffi::c_void,
            std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        )
        .map_err(|e| format!("Failed to SetInformationJobObject: {}", e))?;

        // Convert Child std handle to Win32 HANDLE (v0.52 expects isize)
        let process_handle = windows::Win32::Foundation::HANDLE(child.as_raw_handle() as isize);

        // Bind process into the strict Job Object container natively
        AssignProcessToJobObject(job_handle, process_handle)
            .map_err(|e| format!("Failed to AssignProcessToJobObject: {}", e))?;
    }

    Ok(())
}
