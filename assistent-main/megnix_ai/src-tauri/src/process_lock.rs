#![allow(dead_code)]
// src-tauri/src/process_lock.rs
// Process Lock - Multi-Instance Safety Using Named Mutexes
// Prevents resource conflicts when multiple app instances run

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

// ============== Process Lock ==============

/// Named mutex for single-instance resource protection
/// Note: Uses AtomicUsize to store handle value (thread-safe)
pub struct ProcessLock {
    name: String,
    acquired: AtomicBool,
    #[cfg(target_os = "windows")]
    handle_value: AtomicUsize, // Store handle as integer for thread safety
}

// SAFETY: ProcessLock only uses atomic primitives, so it's safe to share
unsafe impl Send for ProcessLock {}
unsafe impl Sync for ProcessLock {}

impl ProcessLock {
    /// Create a new process lock (does not acquire yet)
    pub fn new(resource: &str) -> Self {
        Self {
            name: format!("Global\\megnixAgent_{}", resource),
            acquired: AtomicBool::new(false),
            #[cfg(target_os = "windows")]
            handle_value: AtomicUsize::new(0),
        }
    }

    /// Attempt to acquire the lock
    /// Returns true if acquired, false if another process holds it
    pub fn try_acquire(&mut self) -> Result<bool, LockError> {
        #[cfg(target_os = "windows")]
        {
            use windows::core::PCWSTR;
            use windows::Win32::Foundation::*;
            use windows::Win32::System::Threading::*;

            let name_wide: Vec<u16> = self.name.encode_utf16().chain(std::iter::once(0)).collect();

            unsafe {
                let handle = CreateMutexW(None, false, PCWSTR::from_raw(name_wide.as_ptr()));

                match handle {
                    Ok(h) => {
                        let last_error = windows::core::Error::from_win32();

                        // Check if error code matches ERROR_ALREADY_EXISTS (183)
                        if last_error.code().0 == -2147024713 {
                            // HRESULT_FROM_WIN32(183) = 0x800700B7
                            // Mutex exists, try to acquire
                            let wait_result = WaitForSingleObject(h, 0);

                            if wait_result == WAIT_OBJECT_0 {
                                self.handle_value.store(h.0 as usize, Ordering::SeqCst);
                                self.acquired.store(true, Ordering::SeqCst);
                                Ok(true)
                            } else {
                                // Another process holds the lock
                                let _ = CloseHandle(h);
                                Ok(false)
                            }
                        } else {
                            // We created the mutex
                            self.handle_value.store(h.0 as usize, Ordering::SeqCst);
                            self.acquired.store(true, Ordering::SeqCst);
                            Ok(true)
                        }
                    }
                    Err(e) => Err(LockError::SystemError(e.to_string())),
                }
            }
        }

        #[cfg(not(target_os = "windows"))]
        {
            // On non-Windows, use file-based locking
            use std::fs::OpenOptions;
            use std::io::Write;

            let lock_path = format!("/tmp/megnix_agent_{}.lock", self.name);

            match OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&lock_path)
            {
                Ok(mut file) => {
                    let _ = writeln!(file, "{}", std::process::id());
                    self.acquired.store(true, Ordering::SeqCst);
                    Ok(true)
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    // Check if the process is still running
                    if let Ok(contents) = std::fs::read_to_string(&lock_path) {
                        if let Ok(pid) = contents.trim().parse::<u32>() {
                            // Check if process still exists
                            if !process_exists(pid) {
                                // Stale lock, remove and retry
                                let _ = std::fs::remove_file(&lock_path);
                                return self.try_acquire();
                            }
                        }
                    }
                    Ok(false)
                }
                Err(e) => Err(LockError::SystemError(e.to_string())),
            }
        }
    }

    /// Block until lock is acquired or timeout
    pub fn acquire_with_timeout(&mut self, timeout_ms: u32) -> Result<bool, LockError> {
        #[cfg(target_os = "windows")]
        {
            use windows::core::PCWSTR;
            use windows::Win32::Foundation::*;
            use windows::Win32::System::Threading::*;

            let name_wide: Vec<u16> = self.name.encode_utf16().chain(std::iter::once(0)).collect();

            unsafe {
                let handle = CreateMutexW(None, false, PCWSTR::from_raw(name_wide.as_ptr()))
                    .map_err(|e| LockError::SystemError(e.to_string()))?;

                let wait_result = WaitForSingleObject(handle, timeout_ms);

                if wait_result == WAIT_OBJECT_0 {
                    self.handle_value.store(handle.0 as usize, Ordering::SeqCst);
                    self.acquired.store(true, Ordering::SeqCst);
                    Ok(true)
                } else if wait_result.0 == 258 {
                    // WAIT_TIMEOUT
                    let _ = CloseHandle(handle);
                    Ok(false)
                } else {
                    let _ = CloseHandle(handle);
                    Err(LockError::SystemError(format!(
                        "Wait failed: {:?}",
                        wait_result
                    )))
                }
            }
        }

        #[cfg(not(target_os = "windows"))]
        {
            let start = std::time::Instant::now();
            let timeout = std::time::Duration::from_millis(timeout_ms as u64);

            while start.elapsed() < timeout {
                if self.try_acquire()? {
                    return Ok(true);
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }

            Ok(false)
        }
    }

    /// Release the lock
    pub fn release(&mut self) {
        if !self.acquired.load(Ordering::SeqCst) {
            return;
        }

        #[cfg(target_os = "windows")]
        {
            use windows::Win32::Foundation::{CloseHandle, HANDLE};
            use windows::Win32::System::Threading::ReleaseMutex;

            let handle_val = self.handle_value.swap(0, Ordering::SeqCst);
            if handle_val != 0 {
                let handle = HANDLE(handle_val as isize);
                unsafe {
                    let _ = ReleaseMutex(handle);
                    let _ = CloseHandle(handle);
                }
            }
        }

        #[cfg(not(target_os = "windows"))]
        {
            let lock_path = format!("/tmp/megnix_agent_{}.lock", self.name);
            let _ = std::fs::remove_file(&lock_path);
        }

        self.acquired.store(false, Ordering::SeqCst);
    }

    /// Check if lock is currently held by this process
    pub fn is_acquired(&self) -> bool {
        self.acquired.load(Ordering::SeqCst)
    }
}

impl Drop for ProcessLock {
    fn drop(&mut self) {
        self.release();
    }
}

// ============== Lock Error ==============

#[derive(Debug, Clone)]
pub enum LockError {
    AlreadyHeld,
    Timeout,
    SystemError(String),
}

impl std::fmt::Display for LockError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::AlreadyHeld => write!(f, "Lock already held by another process"),
            Self::Timeout => write!(f, "Lock acquisition timed out"),
            Self::SystemError(e) => write!(f, "System error: {}", e),
        }
    }
}

impl std::error::Error for LockError {}

// ============== Resource Locks ==============

/// Predefined resource locks for common resources
pub mod resources {
    use super::ProcessLock;
    use once_cell::sync::Lazy;
    use std::sync::Mutex;

    /// Lock for STT engine (only one instance should access microphone)
    pub static STT_LOCK: Lazy<Mutex<ProcessLock>> =
        Lazy::new(|| Mutex::new(ProcessLock::new("STT")));

    /// Lock for TTS engine (prevent audio output conflicts)
    pub static TTS_LOCK: Lazy<Mutex<ProcessLock>> =
        Lazy::new(|| Mutex::new(ProcessLock::new("TTS")));

    /// Lock for audio device access
    pub static AUDIO_DEVICE_LOCK: Lazy<Mutex<ProcessLock>> =
        Lazy::new(|| Mutex::new(ProcessLock::new("AudioDevice")));

    /// Lock for database writes
    pub static DATABASE_LOCK: Lazy<Mutex<ProcessLock>> =
        Lazy::new(|| Mutex::new(ProcessLock::new("Database")));
}

// ============== Helper Functions ==============

#[cfg(not(target_os = "windows"))]
fn process_exists(pid: u32) -> bool {
    std::path::Path::new(&format!("/proc/{}", pid)).exists()
}

// ============== RAII Guard ==============

/// RAII guard for process lock
pub struct LockGuard<'a> {
    lock: &'a mut ProcessLock,
}

impl<'a> LockGuard<'a> {
    pub fn acquire(lock: &'a mut ProcessLock) -> Result<Self, LockError> {
        if lock.try_acquire()? {
            Ok(Self { lock })
        } else {
            Err(LockError::AlreadyHeld)
        }
    }

    pub fn acquire_with_timeout(
        lock: &'a mut ProcessLock,
        timeout_ms: u32,
    ) -> Result<Self, LockError> {
        if lock.acquire_with_timeout(timeout_ms)? {
            Ok(Self { lock })
        } else {
            Err(LockError::Timeout)
        }
    }
}

impl Drop for LockGuard<'_> {
    fn drop(&mut self) {
        self.lock.release();
    }
}

// ============== Unit Tests ==============

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_lock_acquire_release() {
        let mut lock = ProcessLock::new("test_resource");

        assert!(!lock.is_acquired());

        let acquired = lock.try_acquire().unwrap();
        assert!(acquired);
        assert!(lock.is_acquired());

        lock.release();
        assert!(!lock.is_acquired());
    }

    #[test]
    fn test_lock_guard() {
        let mut lock = ProcessLock::new("test_guard_resource");

        {
            let _guard = LockGuard::acquire(&mut lock).unwrap();
            // Note: Cannot check lock.is_acquired() here due to mutable borrow
            // The guard existing proves the lock is held
        }

        // Lock should be released when guard drops
    }

    #[test]
    fn test_multiple_acquire_same_process() {
        // Within same process, mutex should be acquirable
        let mut lock1 = ProcessLock::new("test_same_process");
        let mut lock2 = ProcessLock::new("test_same_process");

        assert!(lock1.try_acquire().unwrap());
        // Note: On Windows, same process can acquire same mutex multiple times
    }
}
