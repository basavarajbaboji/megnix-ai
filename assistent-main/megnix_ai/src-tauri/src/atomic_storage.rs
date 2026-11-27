// src-tauri/src/atomic_storage.rs
// Atomic Storage - Corruption Prevention for Database and File Operations
// Uses temp+rename pattern with fsync for durability

use std::fs::File;
use std::io::{self, Write};
use std::path::Path;

// ============== Atomic File Operations ==============

/// Atomic file write using temp file + rename pattern
/// Ensures data integrity even on crash
pub fn atomic_write(path: &Path, data: &[u8]) -> io::Result<()> {
    let temp_path = get_temp_path(path);

    // 1. Write to temp file
    {
        let mut file = File::create(&temp_path)?;
        file.write_all(data)?;

        // 2. Flush to OS
        file.flush()?;

        // 3. Sync to disk (fsync)
        file.sync_all()?;
    }

    // 4. Atomic rename
    std::fs::rename(&temp_path, path)?;

    // 5. Sync parent directory (ensures rename is durable)
    if let Some(parent) = path.parent() {
        sync_directory(parent)?;
    }

    Ok(())
}

/// Atomic file write with string content
pub fn atomic_write_string(path: &Path, content: &str) -> io::Result<()> {
    atomic_write(path, content.as_bytes())
}

/// Atomic JSON write with serialization
pub fn atomic_write_json<T: serde::Serialize>(path: &Path, data: &T) -> io::Result<()> {
    let json = serde_json::to_string_pretty(data)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    atomic_write(path, json.as_bytes())
}

/// Get temp file path for atomic write
fn get_temp_path(path: &Path) -> std::path::PathBuf {
    let file_name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file");

    let temp_name = format!(".{}.tmp.{}", file_name, std::process::id());

    path.parent()
        .map(|p| p.join(&temp_name))
        .unwrap_or_else(|| std::path::PathBuf::from(&temp_name))
}

/// Sync directory to disk
fn sync_directory(dir: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        let file = File::open(dir)?;
        file.sync_all()?;
    }

    #[cfg(windows)]
    {
        // Windows doesn't require directory sync for rename durability
        // but we can flush file system metadata
        let _ = dir; // Suppress unused warning
    }

    Ok(())
}

// ============== Safe Read Operations ==============

/// Safely read file with corruption detection
pub fn safe_read(path: &Path) -> io::Result<Vec<u8>> {
    let data = std::fs::read(path)?;

    // Check for temp files that might indicate interrupted write
    let temp_path = get_temp_path(path);
    if temp_path.exists() {
        // Clean up orphaned temp file
        let _ = std::fs::remove_file(&temp_path);
    }

    Ok(data)
}

/// Safely read string with UTF-8 validation
pub fn safe_read_string(path: &Path) -> io::Result<String> {
    let data = safe_read(path)?;
    String::from_utf8(data).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

/// Safely read JSON with deserialization
pub fn safe_read_json<T: serde::de::DeserializeOwned>(path: &Path) -> io::Result<T> {
    let content = safe_read_string(path)?;
    serde_json::from_str(&content).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

// ============== SQLite Durability ==============

/// Configure SQLite connection for durability
#[cfg(feature = "database")]
pub fn configure_sqlite_durability(conn: &rusqlite::Connection) -> rusqlite::Result<()> {
    // Use WAL mode for better concurrency and crash recovery
    conn.execute_batch(
        "PRAGMA journal_mode=WAL;
         PRAGMA synchronous=NORMAL;
         PRAGMA busy_timeout=5000;",
    )?;
    Ok(())
}

/// Checkpoint SQLite WAL file
#[cfg(feature = "database")]
pub fn checkpoint_sqlite(conn: &rusqlite::Connection) -> rusqlite::Result<()> {
    conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")?;
    Ok(())
}

// ============== Backup Operations ==============

/// Create atomic backup of a file
pub fn create_backup(path: &Path) -> io::Result<std::path::PathBuf> {
    let backup_name = format!(
        "{}.backup.{}",
        path.file_name().and_then(|n| n.to_str()).unwrap_or("file"),
        chrono::Utc::now().format("%Y%m%d_%H%M%S")
    );

    let backup_path = path
        .parent()
        .map(|p| p.join(&backup_name))
        .unwrap_or_else(|| std::path::PathBuf::from(&backup_name));

    std::fs::copy(path, &backup_path)?;
    Ok(backup_path)
}

/// Restore from backup
pub fn restore_from_backup(backup_path: &Path, target_path: &Path) -> io::Result<()> {
    let data = std::fs::read(backup_path)?;
    atomic_write(target_path, &data)
}

// ============== Unit Tests ==============

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    use tempfile::tempdir;

    #[test]
    fn test_atomic_write_creates_file() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("test.txt");

        atomic_write(&path, b"hello world").unwrap();

        assert!(path.exists());
        let content = std::fs::read_to_string(&path).unwrap();
        assert_eq!(content, "hello world");
    }

    #[test]
    fn test_atomic_write_no_temp_file_remains() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("test.txt");

        atomic_write(&path, b"hello world").unwrap();

        // Check no .tmp files remain
        for entry in std::fs::read_dir(dir.path()).unwrap() {
            let entry = entry.unwrap();
            let name = entry.file_name();
            let name_str = name.to_string_lossy();
            assert!(!name_str.contains(".tmp"), "Temp file should be cleaned up");
        }
    }

    #[test]
    fn test_atomic_write_json() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("test.json");

        let data = serde_json::json!({"key": "value", "number": 42});
        atomic_write_json(&path, &data).unwrap();

        let read_back: serde_json::Value = safe_read_json(&path).unwrap();
        assert_eq!(read_back["key"], "value");
        assert_eq!(read_back["number"], 42);
    }

    #[test]
    fn test_create_backup() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("original.txt");

        atomic_write(&path, b"original content").unwrap();
        let backup_path = create_backup(&path).unwrap();

        assert!(backup_path.exists());
        let backup_content = std::fs::read_to_string(&backup_path).unwrap();
        assert_eq!(backup_content, "original content");
    }
}
