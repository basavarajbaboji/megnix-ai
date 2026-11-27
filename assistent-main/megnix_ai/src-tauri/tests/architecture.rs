use std::fs;
use std::path::{Path, PathBuf};

fn get_all_rs_files(dir: &Path) -> Vec<PathBuf> {
    let mut results = Vec::new();
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                results.extend(get_all_rs_files(&path));
            } else if path.extension().map_or(false, |ext| ext == "rs") {
                results.push(path);
            }
        }
    }
    results
}

#[test]
fn test_voice_memory_browser_boundaries() {
    let src_dir = Path::new("src");
    let voice_dir = src_dir.join("voice");
    let memory_dir = src_dir.join("memory");
    let browser_dir = src_dir.join("browser");

    let directories = vec![voice_dir, memory_dir, browser_dir];

    for dir in directories {
        if !dir.exists() {
            continue;
        }
        for file_path in get_all_rs_files(&dir) {
            let content = fs::read_to_string(&file_path).unwrap();

            assert!(
                !content.contains("use crate::lib"),
                "Architectural violation in {:?}: voice/memory/browser modules cannot import crate::lib",
                file_path
            );
            assert!(
                !content.contains("use crate::commands"),
                "Architectural violation in {:?}: voice/memory/browser modules cannot import presentation commands (crate::commands)",
                file_path
            );
            assert!(
                !content.contains("crate::commands::"),
                "Architectural violation in {:?}: voice/memory/browser modules cannot reference presentation commands (crate::commands::)",
                file_path
            );
        }
    }
}

#[test]
fn test_crawling_module_boundaries() {
    let web_ai_dir = Path::new("src").join("web_ai");
    if web_ai_dir.exists() {
        for file_path in get_all_rs_files(&web_ai_dir) {
            let content = fs::read_to_string(&file_path).unwrap();
            assert!(
                !content.contains("use crate::provider_adapters"),
                "Architectural violation in {:?}: web_ai module cannot import provider_adapters directly",
                file_path
            );
            assert!(
                !content.contains("crate::provider_adapters::"),
                "Architectural violation in {:?}: web_ai module cannot reference provider_adapters directly",
                file_path
            );
        }
    }
}

#[test]
fn test_database_module_boundaries() {
    let src_dir = Path::new("src");
    let db_files = vec![
        src_dir.join("database.rs"),
        src_dir.join("tools_db.rs"),
        src_dir.join("character_db.rs"),
    ];

    for file_path in db_files {
        if !file_path.exists() {
            continue;
        }
        let content = fs::read_to_string(&file_path).unwrap();

        // Database files may import shared DTO types (Message, UIMessage) from backend,
        // but must NOT use the Backend struct or its methods directly.
        assert!(
            !content.contains("Backend::"),
            "Architectural violation in {:?}: database files cannot call Backend methods directly",
            file_path
        );
        assert!(
            !content.contains("backend.stream_chat")
                && !content.contains("backend.chat")
                && !content.contains("Backend {"),
            "Architectural violation in {:?}: database files cannot instantiate or use Backend",
            file_path
        );
    }
}
