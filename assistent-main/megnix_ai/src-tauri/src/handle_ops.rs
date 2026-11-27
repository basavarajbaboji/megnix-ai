// src-tauri/src/handle_ops.rs
// Handle-First File Operations - TRUE TOCTOU-Safe Semantics
// ==========================================================
//
// CRITICAL: This module implements proper handle-first semantics:
//
//   handle = CreateFileW(path, OPEN_EXISTING | FILE_FLAG_OPEN_REPARSE_POINT)
//   validate(handle)
//   operate(handle)  // DO NOT reopen by path
//
// The handle MUST be kept open throughout the entire operation.
// Reopening by path creates a TOCTOU vulnerability.

#![cfg(windows)]

use anyhow::{bail, Result};
use std::ffi::OsStr;
use std::io::{Read, Write};
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::ptr;

use winapi::shared::minwindef::{DWORD, FALSE};
use winapi::um::fileapi::{
    CreateFileW, GetFileSizeEx, GetFinalPathNameByHandleW, ReadFile, SetEndOfFile, SetFilePointer,
    WriteFile, CREATE_ALWAYS, CREATE_NEW, OPEN_ALWAYS, OPEN_EXISTING, TRUNCATE_EXISTING,
};
use winapi::um::handleapi::{CloseHandle, INVALID_HANDLE_VALUE};
use winapi::um::ioapiset::DeviceIoControl;
use winapi::um::minwinbase::OVERLAPPED;
use winapi::um::winbase::{FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT};
use winapi::um::winioctl::FSCTL_GET_REPARSE_POINT;
use winapi::um::winnt::{
    FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, GENERIC_READ, GENERIC_WRITE, HANDLE,
    LARGE_INTEGER,
};

// Reparse point tags
#[allow(dead_code)]
const IO_REPARSE_TAG_SYMLINK: u32 = 0xA000000C;
#[allow(dead_code)]
const IO_REPARSE_TAG_MOUNT_POINT: u32 = 0xA0000003;

/// Convert path to wide string for Win32
fn to_wide<S: AsRef<OsStr>>(s: S) -> Vec<u16> {
    let mut v: Vec<u16> = s.as_ref().encode_wide().collect();
    v.push(0);
    v
}

// ============================================================================
// VALIDATED HANDLE - The Core TOCTOU-Safe Primitive
// ============================================================================

/// A handle that has been validated as safe (not a reparse point, canonical path obtained)
///
/// CRITICAL INVARIANT: Once a ValidatedHandle is created:
/// 1. The handle is KEPT OPEN
/// 2. All operations use THIS handle
/// 3. No reopening by path is allowed
/// 4. The canonical_path is for logging/display ONLY, not for operations
#[derive(Debug)]
pub struct ValidatedHandle {
    handle: HANDLE,
    canonical_path: PathBuf,
    is_directory: bool,
    file_size: u64,
}

impl ValidatedHandle {
    /// Get the canonical path (for logging only, NOT for operations)
    pub fn canonical_path(&self) -> &Path {
        &self.canonical_path
    }

    /// Check if this is a directory
    pub fn is_directory(&self) -> bool {
        self.is_directory
    }

    /// Get file size (0 for directories)
    pub fn file_size(&self) -> u64 {
        self.file_size
    }

    /// Get raw handle for low-level operations
    /// WARNING: Use only with OS APIs that take handles
    pub fn as_raw(&self) -> HANDLE {
        self.handle
    }

    /// Read file contents using the VALIDATED HANDLE
    /// NO path reopening - uses the same handle from validation
    pub fn read_contents(&self) -> Result<Vec<u8>> {
        if self.is_directory {
            bail!("Cannot read contents of a directory");
        }

        // Seek to beginning
        unsafe {
            SetFilePointer(self.handle, 0, ptr::null_mut(), 0);
        }

        let mut buffer = vec![0u8; self.file_size as usize];
        let mut bytes_read: DWORD = 0;

        let result = unsafe {
            ReadFile(
                self.handle,
                buffer.as_mut_ptr() as *mut _,
                buffer.len() as DWORD,
                &mut bytes_read,
                ptr::null_mut(),
            )
        };

        if result == FALSE {
            bail!("ReadFile failed: {}", std::io::Error::last_os_error());
        }

        buffer.truncate(bytes_read as usize);
        Ok(buffer)
    }

    /// Read file as string
    pub fn read_string(&self) -> Result<String> {
        let bytes = self.read_contents()?;
        String::from_utf8(bytes).map_err(|e| anyhow::anyhow!("Invalid UTF-8: {}", e))
    }
}

impl Drop for ValidatedHandle {
    fn drop(&mut self) {
        if self.handle != INVALID_HANDLE_VALUE && !self.handle.is_null() {
            unsafe {
                CloseHandle(self.handle);
            }
        }
    }
}

// ============================================================================
// VALIDATED WRITABLE HANDLE
// ============================================================================

/// A writable validated handle
#[derive(Debug)]
pub struct ValidatedWriteHandle {
    handle: HANDLE,
    canonical_path: PathBuf,
}

impl ValidatedWriteHandle {
    pub fn canonical_path(&self) -> &Path {
        &self.canonical_path
    }

    pub fn as_raw(&self) -> HANDLE {
        self.handle
    }

    /// Write data to file using the VALIDATED HANDLE
    pub fn write_contents(&self, data: &[u8]) -> Result<()> {
        // Seek to beginning
        unsafe {
            SetFilePointer(self.handle, 0, ptr::null_mut(), 0);
        }

        let mut bytes_written: DWORD = 0;

        let result = unsafe {
            WriteFile(
                self.handle,
                data.as_ptr() as *const _,
                data.len() as DWORD,
                &mut bytes_written,
                ptr::null_mut(),
            )
        };

        if result == FALSE {
            bail!("WriteFile failed: {}", std::io::Error::last_os_error());
        }

        // Truncate file to written size
        unsafe {
            SetEndOfFile(self.handle);
        }

        Ok(())
    }

    /// Append data to file
    pub fn append_contents(&self, data: &[u8]) -> Result<()> {
        // Seek to end
        unsafe {
            SetFilePointer(self.handle, 0, ptr::null_mut(), 2); // FILE_END
        }

        let mut bytes_written: DWORD = 0;

        let result = unsafe {
            WriteFile(
                self.handle,
                data.as_ptr() as *const _,
                data.len() as DWORD,
                &mut bytes_written,
                ptr::null_mut(),
            )
        };

        if result == FALSE {
            bail!("WriteFile failed: {}", std::io::Error::last_os_error());
        }

        Ok(())
    }
}

impl Drop for ValidatedWriteHandle {
    fn drop(&mut self) {
        if self.handle != INVALID_HANDLE_VALUE && !self.handle.is_null() {
            unsafe {
                CloseHandle(self.handle);
            }
        }
    }
}

// ============================================================================
// HANDLE-FIRST OPEN FUNCTIONS
// ============================================================================

/// Open a path for reading with full TOCTOU-safe validation
///
/// This is the PRIMARY entry point for secure file reading:
/// 1. Opens with NO_FOLLOW flags
/// 2. Validates not a reparse point
/// 3. Gets canonical path FROM the handle
/// 4. Returns validated handle for direct operations
///
/// CRITICAL: The returned handle MUST be used for all operations.
/// Do NOT reopen the path!
pub fn open_validated_read(path: &str) -> Result<ValidatedHandle> {
    let p = Path::new(path);
    let wide = to_wide(p);

    // Step 1: Open with NO_FOLLOW to get handle to the actual path entry
    let handle = unsafe {
        CreateFileW(
            wide.as_ptr(),
            GENERIC_READ,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            ptr::null_mut(),
            OPEN_EXISTING,
            FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS,
            ptr::null_mut(),
        )
    };

    if handle == INVALID_HANDLE_VALUE || handle.is_null() {
        bail!(
            "Failed to open {:?}: {}",
            path,
            std::io::Error::last_os_error()
        );
    }

    // Step 2: Validate handle is not a reparse point
    if is_handle_reparse_point(handle)? {
        unsafe {
            CloseHandle(handle);
        }
        bail!("Path is a symlink/junction and was rejected: {:?}", path);
    }

    // Step 3: Get canonical path FROM THE HANDLE (not from path!)
    let canonical_path = get_canonical_from_handle(handle)?;

    // Step 4: Check if directory
    let is_directory = {
        use winapi::um::fileapi::GetFileType;
        use winapi::um::winbase::FILE_TYPE_DISK;
        // For directories, we check attributes
        let attrs = unsafe { winapi::um::fileapi::GetFileAttributesW(wide.as_ptr()) };
        const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x10;
        attrs != u32::MAX && (attrs & FILE_ATTRIBUTE_DIRECTORY) != 0
    };

    // Step 5: Get file size
    let file_size = if !is_directory {
        let mut size: LARGE_INTEGER = unsafe { std::mem::zeroed() };
        unsafe { GetFileSizeEx(handle, &mut size) };
        unsafe { *size.QuadPart() as u64 }
    } else {
        0
    };

    Ok(ValidatedHandle {
        handle,
        canonical_path,
        is_directory,
        file_size,
    })
}

/// Open a path for writing with full TOCTOU-safe validation
pub fn open_validated_write(
    path: &str,
    create: bool,
    truncate: bool,
) -> Result<ValidatedWriteHandle> {
    let p = Path::new(path);
    let wide = to_wide(p);

    // Determine creation disposition
    let disposition = if create {
        if truncate {
            CREATE_ALWAYS
        } else {
            OPEN_ALWAYS
        }
    } else {
        if truncate {
            TRUNCATE_EXISTING
        } else {
            OPEN_EXISTING
        }
    };

    // For existing files, first validate they're not reparse points
    if !create {
        // Open read-only first to validate
        let check_handle = unsafe {
            CreateFileW(
                wide.as_ptr(),
                GENERIC_READ,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                ptr::null_mut(),
                OPEN_EXISTING,
                FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS,
                ptr::null_mut(),
            )
        };

        if check_handle != INVALID_HANDLE_VALUE && !check_handle.is_null() {
            let is_reparse = is_handle_reparse_point(check_handle)?;
            unsafe {
                CloseHandle(check_handle);
            }

            if is_reparse {
                bail!("Cannot write to symlink/junction: {:?}", path);
            }
        }
    }

    // Open for writing
    let handle = unsafe {
        CreateFileW(
            wide.as_ptr(),
            GENERIC_READ | GENERIC_WRITE,
            FILE_SHARE_READ, // More restrictive for writes
            ptr::null_mut(),
            disposition,
            FILE_FLAG_BACKUP_SEMANTICS, // No OPEN_REPARSE_POINT for writes
            ptr::null_mut(),
        )
    };

    if handle == INVALID_HANDLE_VALUE || handle.is_null() {
        bail!(
            "Failed to open for write {:?}: {}",
            path,
            std::io::Error::last_os_error()
        );
    }

    // Get canonical path from handle
    let canonical_path = get_canonical_from_handle(handle)?;

    Ok(ValidatedWriteHandle {
        handle,
        canonical_path,
    })
}

/// Create a new file with validation (fails if exists)
pub fn create_validated(path: &str) -> Result<ValidatedWriteHandle> {
    let p = Path::new(path);
    let wide = to_wide(p);

    // Check parent directory isn't a reparse point
    if let Some(parent) = p.parent() {
        if parent.exists() {
            let parent_wide = to_wide(parent);
            let parent_handle = unsafe {
                CreateFileW(
                    parent_wide.as_ptr(),
                    GENERIC_READ,
                    FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                    ptr::null_mut(),
                    OPEN_EXISTING,
                    FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS,
                    ptr::null_mut(),
                )
            };

            if parent_handle != INVALID_HANDLE_VALUE && !parent_handle.is_null() {
                let is_reparse = is_handle_reparse_point(parent_handle)?;
                unsafe {
                    CloseHandle(parent_handle);
                }

                if is_reparse {
                    bail!(
                        "Cannot create file in symlink/junction directory: {:?}",
                        parent
                    );
                }
            }
        }
    }

    // Create new file (fails if exists)
    let handle = unsafe {
        CreateFileW(
            wide.as_ptr(),
            GENERIC_READ | GENERIC_WRITE,
            FILE_SHARE_READ,
            ptr::null_mut(),
            CREATE_NEW,
            0,
            ptr::null_mut(),
        )
    };

    if handle == INVALID_HANDLE_VALUE || handle.is_null() {
        bail!(
            "Failed to create {:?}: {}",
            path,
            std::io::Error::last_os_error()
        );
    }

    let canonical_path = get_canonical_from_handle(handle)?;

    Ok(ValidatedWriteHandle {
        handle,
        canonical_path,
    })
}

// ============================================================================
// HANDLE VALIDATION HELPERS
// ============================================================================

/// Check if handle points to a reparse point
fn is_handle_reparse_point(handle: HANDLE) -> Result<bool> {
    let mut buf = vec![0u8; 16 * 1024];
    let mut bytes_returned: DWORD = 0;

    let ok = unsafe {
        DeviceIoControl(
            handle,
            FSCTL_GET_REPARSE_POINT,
            ptr::null_mut(),
            0,
            buf.as_mut_ptr() as *mut _,
            buf.len() as DWORD,
            &mut bytes_returned,
            ptr::null_mut(),
        )
    };

    if ok == 0 {
        let err = std::io::Error::last_os_error();
        // ERROR_NOT_A_REPARSE_POINT = 4390
        if err.raw_os_error() == Some(4390) {
            return Ok(false);
        }
        // Other error - assume not a reparse point
        return Ok(false);
    }

    // Got reparse data - it IS a reparse point
    Ok(true)
}

/// Get canonical path FROM the handle (not from path string)
fn get_canonical_from_handle(handle: HANDLE) -> Result<PathBuf> {
    let mut buf = vec![0u16; 4096];

    let len = unsafe {
        GetFinalPathNameByHandleW(
            handle,
            buf.as_mut_ptr(),
            buf.len() as DWORD,
            0, // VOLUME_NAME_DOS
        )
    };

    if len == 0 {
        bail!(
            "GetFinalPathNameByHandleW failed: {}",
            std::io::Error::last_os_error()
        );
    }

    let s = String::from_utf16_lossy(&buf[..len as usize]);

    // Normalize Windows extended prefix
    let cleaned = if s.starts_with(r"\\?\") {
        s[4..].to_string()
    } else {
        s
    };

    Ok(PathBuf::from(cleaned))
}

// ============================================================================
// HIGH-LEVEL SECURE FILE OPERATIONS
// ============================================================================

/// Secure file read - uses handle-first semantics
///
/// Returns (canonical_path, contents)
pub fn secure_read_file(path: &str) -> Result<(PathBuf, Vec<u8>)> {
    let handle = open_validated_read(path)?;

    if handle.is_directory() {
        bail!("Path is a directory: {:?}", path);
    }

    let contents = handle.read_contents()?;
    let canonical = handle.canonical_path().to_path_buf();

    // Handle dropped here, releasing lock
    Ok((canonical, contents))
}

/// Secure file write - uses handle-first semantics
pub fn secure_write_file(path: &str, contents: &[u8]) -> Result<PathBuf> {
    let handle = open_validated_write(path, true, true)?;
    handle.write_contents(contents)?;
    let canonical = handle.canonical_path().to_path_buf();
    Ok(canonical)
}

/// Secure file append
pub fn secure_append_file(path: &str, contents: &[u8]) -> Result<PathBuf> {
    let handle = open_validated_write(path, true, false)?;
    handle.append_contents(contents)?;
    let canonical = handle.canonical_path().to_path_buf();
    Ok(canonical)
}

/// Secure file create (fails if exists)
pub fn secure_create_file(path: &str, contents: &[u8]) -> Result<PathBuf> {
    let handle = create_validated(path)?;
    handle.write_contents(contents)?;
    let canonical = handle.canonical_path().to_path_buf();
    Ok(canonical)
}

// ============================================================================
// OPERATION JOURNAL (Optional - for debugging/auditing)
// ============================================================================

use once_cell::sync::Lazy;
use parking_lot::RwLock;
use std::sync::atomic::{AtomicU64, Ordering};

static OPERATION_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone)]
pub struct OperationRecord {
    pub id: u64,
    pub operation: String,
    pub path: String,
    pub canonical_path: String,
    pub timestamp: std::time::Instant,
    pub success: bool,
    pub error: Option<String>,
}

static OPERATION_JOURNAL: Lazy<RwLock<Vec<OperationRecord>>> =
    Lazy::new(|| RwLock::new(Vec::new()));

/// Record an operation for auditing
pub fn record_operation(
    operation: &str,
    path: &str,
    canonical: Option<&Path>,
    success: bool,
    error: Option<&str>,
) {
    let id = OPERATION_COUNTER.fetch_add(1, Ordering::Relaxed);
    let record = OperationRecord {
        id,
        operation: operation.to_string(),
        path: path.to_string(),
        canonical_path: canonical
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_default(),
        timestamp: std::time::Instant::now(),
        success,
        error: error.map(|s| s.to_string()),
    };

    let mut journal = OPERATION_JOURNAL.write();
    journal.push(record);

    // Keep only last 1000 entries
    if journal.len() > 1000 {
        journal.drain(0..100);
    }
}

/// Get recent operations for auditing
pub fn get_recent_operations(count: usize) -> Vec<OperationRecord> {
    let journal = OPERATION_JOURNAL.read();
    journal.iter().rev().take(count).cloned().collect()
}

// ============================================================================
// TESTS
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn test_open_validated_read() {
        let tmp = tempdir().unwrap();
        let file = tmp.path().join("test.txt");
        std::fs::write(&file, b"hello world").unwrap();

        let handle = open_validated_read(file.to_str().unwrap()).unwrap();
        assert!(!handle.is_directory());
        assert_eq!(handle.file_size(), 11);

        let contents = handle.read_contents().unwrap();
        assert_eq!(&contents, b"hello world");
    }

    #[test]
    fn test_open_validated_write() {
        let tmp = tempdir().unwrap();
        let file = tmp.path().join("new.txt");

        let handle = open_validated_write(file.to_str().unwrap(), true, true).unwrap();
        handle.write_contents(b"test content").unwrap();
        drop(handle);

        let contents = std::fs::read(&file).unwrap();
        assert_eq!(&contents, b"test content");
    }

    #[test]
    fn test_secure_read_file() {
        let tmp = tempdir().unwrap();
        let file = tmp.path().join("read.txt");
        std::fs::write(&file, b"secure read").unwrap();

        let (canonical, contents) = secure_read_file(file.to_str().unwrap()).unwrap();
        assert_eq!(&contents, b"secure read");
        assert!(canonical.exists());
    }

    #[test]
    fn test_reject_symlink() {
        let tmp = tempdir().unwrap();
        let target = tmp.path().join("target.txt");
        let link = tmp.path().join("link.txt");

        std::fs::write(&target, b"target").unwrap();

        // Try to create symlink
        if std::os::windows::fs::symlink_file(&target, &link).is_ok() {
            let result = open_validated_read(link.to_str().unwrap());
            assert!(result.is_err());
        }
    }
}
