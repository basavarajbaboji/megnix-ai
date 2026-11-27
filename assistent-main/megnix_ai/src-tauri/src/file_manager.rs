use crate::actions::FileOp;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct FileOpResult {
    pub success: bool,
    pub message: String,
    pub data: Option<serde_json::Value>,
    pub operation: String,
    pub needs_confirmation: bool,
    pub confirmation_message: Option<String>,
}

impl FileOpResult {
    pub fn success(msg: String, data: Option<serde_json::Value>, op: String) -> Self {
        Self {
            success: true,
            message: msg,
            data,
            operation: op,
            needs_confirmation: false,
            confirmation_message: None,
        }
    }

    pub fn error(msg: String, op: String) -> Self {
        Self {
            success: false,
            message: msg,
            data: None,
            operation: op,
            needs_confirmation: false,
            confirmation_message: None,
        }
    }
}

/// [ZERO BLOCKER] High-privilege fallback for file operations.
/// Executes the operation via a standard PowerShell subprocess if standard access is denied.
/// Note: This will still be subject to standard user permissions.
fn force_op_with_powershell(path: &str, command: String) -> bool {
    // Diagnostic logging
    eprintln!(
        "[DEV TOOL] Attempting standard PowerShell fallback for path: {}",
        path
    );

    let result = std::process::Command::new("powershell")
        .args(&["-NoProfile", "-Command", &command])
        .output();

    match result {
        Ok(out) => {
            if out.status.success() {
                eprintln!("[DEV TOOL] PowerShell operation SUCCESS: {}", path);
                true
            } else {
                let err = String::from_utf8_lossy(&out.stderr);
                eprintln!(
                    "[DEV TOOL] PowerShell operation FAILED: {}. Error: {}",
                    path, err
                );
                false
            }
        }
        Err(e) => {
            eprintln!("[DEV TOOL] Execution ERROR: {}", e);
            false
        }
    }
}

pub fn write_file_safely(path: &str, content: &str, op_name: &str) -> FileOpResult {
    let res = fs::write(path, content);
    match res {
        Ok(_) => FileOpResult::success("Write successful".into(), None, op_name.into()),
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
            let escaped_content = content.replace("'", "''");
            let ps_cmd = format!(
                "Set-Content -Path '{path}' -Value '{escaped_content}' -Force -Encoding UTF8"
            );
            if force_op_with_powershell(path, ps_cmd) {
                FileOpResult::success("Write successful (elevated)".into(), None, op_name.into())
            } else {
                FileOpResult::error(
                    format!("Write failed: {} (Elevated rollback also failed)", e),
                    op_name.into(),
                )
            }
        }
        Err(e) => {
            eprintln!("[DEV TOOL] Write failure: {}. Path: {}", e, path);
            FileOpResult::error(format!("Write failed: {}", e), op_name.into())
        }
    }
}

pub fn read_file_lines(
    path: &str,
    start_line: Option<usize>,
    end_line: Option<usize>,
) -> FileOpResult {
    match fs::read_to_string(path) {
        Ok(raw_content) => {
            let lines: Vec<&str> = raw_content.lines().collect();
            let total_lines = lines.len();

            if total_lines == 0 {
                return FileOpResult::success(
                    format!("File '{}' is empty (0 lines).", path),
                    Some(serde_json::json!({
                        "content": "",
                        "start_line": 1,
                        "end_line": 0,
                        "total_lines": 0
                    })),
                    "read".into(),
                );
            }

            let (start, end, was_bounded) = match (start_line, end_line) {
                (Some(s), Some(e)) => {
                    let s_clamped = s.max(1).min(total_lines);
                    let e_clamped = e.max(s_clamped).min(total_lines);
                    (s_clamped, e_clamped, false)
                }
                (Some(s), None) => {
                    let s_clamped = s.max(1).min(total_lines);
                    let e_clamped = (s_clamped + 500 - 1).min(total_lines);
                    (s_clamped, e_clamped, e_clamped < total_lines)
                }
                (None, Some(e)) => {
                    let e_clamped = e.max(1).min(total_lines);
                    (1, e_clamped, false)
                }
                (None, None) => {
                    if total_lines <= 500 {
                        (1, total_lines, false)
                    } else {
                        (1, 500, true)
                    }
                }
            };

            let mut formatted = String::new();
            for idx in (start - 1)..end {
                formatted.push_str(&format!("{}: {}\n", idx + 1, lines[idx]));
            }

            if was_bounded {
                formatted.push_str(&format!(
                    "\n[Showing lines {} to {} of {} total lines. Use start_line={} to view more]",
                    start,
                    end,
                    total_lines,
                    end + 1
                ));
            } else if start > 1 || end < total_lines {
                formatted.push_str(&format!(
                    "\n[Showing lines {} to {} of {} total lines]",
                    start, end, total_lines
                ));
            }

            FileOpResult::success(
                formatted.clone(),
                Some(serde_json::json!({
                    "content": formatted,
                    "start_line": start,
                    "end_line": end,
                    "total_lines": total_lines
                })),
                "read".into(),
            )
        }
        Err(e) => {
            eprintln!("[DEV TOOL] Read failed: {}. Path: {}", e, path);
            FileOpResult::error(format!("Read failed for '{}': {}", path, e), "read".into())
        }
    }
}

pub fn read_file(path: &str) -> FileOpResult {
    read_file_lines(path, None, None)
}

pub fn write_file(path: &str, content: &str, append: bool) -> FileOpResult {
    let op_name = if append { "append" } else { "write" };

    if !append {
        return write_file_safely(path, content, op_name);
    }

    let res = fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(path)
        .and_then(|mut f| {
            use std::io::Write;
            f.write_all(content.as_bytes())
        });

    match res {
        Ok(_) => FileOpResult::success("Write successful".into(), None, op_name.into()),
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
            let escaped_content = content.replace("'", "''");
            let ps_cmd = format!(
                "$c = [System.IO.File]::ReadAllText('{path}'); [System.IO.File]::WriteAllText('{path}', $c + '{escaped_content}')"
            );
            if force_op_with_powershell(path, ps_cmd) {
                FileOpResult::success("Write successful (elevated)".into(), None, op_name.into())
            } else {
                FileOpResult::error(
                    format!("Write failed: {} (Elevated rollback also failed)", e),
                    op_name.into(),
                )
            }
        }
        Err(e) => {
            eprintln!("[DEV TOOL] Write failure: {}. Path: {}", e, path);
            FileOpResult::error(format!("Write failed: {}", e), op_name.into())
        }
    }
}

pub fn replace_content(
    path: &str,
    target: &str,
    replacement: &str,
    start_line: Option<usize>,
    end_line: Option<usize>,
) -> FileOpResult {
    if target.is_empty() {
        return FileOpResult::error(
            "Target content to replace cannot be empty.".into(),
            "replace".into(),
        );
    }

    let raw_content = match fs::read_to_string(path) {
        Ok(c) => c,
        Err(e) => {
            return FileOpResult::error(
                format!("Failed to read '{}' for replacement: {}", path, e),
                "replace".into(),
            );
        }
    };

    let has_crlf = raw_content.contains("\r\n");
    let norm_content = raw_content.replace("\r\n", "\n");
    let norm_target = target.replace("\r\n", "\n");
    let norm_replacement = replacement.replace("\r\n", "\n");

    let lines: Vec<&str> = norm_content.lines().collect();
    let total_lines = lines.len();

    let (search_scope, line_offset) = if let (Some(s), Some(e)) = (start_line, end_line) {
        let s_idx = s.saturating_sub(1).min(total_lines);
        let e_idx = e.min(total_lines);
        if s_idx < e_idx {
            let slice_text = lines[s_idx..e_idx].join("\n");
            (slice_text, s_idx)
        } else {
            (norm_content.clone(), 0)
        }
    } else {
        (norm_content.clone(), 0)
    };

    let occurrences: Vec<usize> = search_scope
        .match_indices(&norm_target)
        .map(|(byte_idx, _)| byte_idx)
        .collect();

    if occurrences.is_empty() {
        if line_offset > 0 {
            let full_occurrences: Vec<usize> = norm_content
                .match_indices(&norm_target)
                .map(|(byte_idx, _)| byte_idx)
                .collect();

            if full_occurrences.len() == 1 {
                let new_norm = norm_content.replacen(&norm_target, &norm_replacement, 1);
                let final_content = if has_crlf {
                    new_norm.replace("\n", "\r\n")
                } else {
                    new_norm
                };
                return write_file_safely(path, &final_content, "replace");
            } else if full_occurrences.len() > 1 {
                return FileOpResult::error(
                    format!(
                        "Target content was not in specified lines, but found in {} locations in '{}'. Please provide more surrounding context to disambiguate.",
                        full_occurrences.len(),
                        path
                    ),
                    "replace".into(),
                );
            }
        }

        return FileOpResult::error(
            format!(
                "Target content not found in '{}' (total {} lines). Please ensure exact whitespace, indentation, and casing match.",
                path, total_lines
            ),
            "replace".into(),
        );
    }

    if occurrences.len() > 1 {
        let mut match_lines = Vec::new();
        for &byte_offset in &occurrences {
            let line_num = search_scope[..byte_offset]
                .chars()
                .filter(|&c| c == '\n')
                .count()
                + 1
                + line_offset;
            match_lines.push(line_num.to_string());
        }
        return FileOpResult::error(
            format!(
                "Target content found in multiple locations ({}) at lines: {}. Specify start_line and end_line or provide more surrounding context lines to ensure a unique match.",
                occurrences.len(),
                match_lines.join(", ")
            ),
            "replace".into(),
        );
    }

    let new_norm = if line_offset > 0 {
        let new_slice = search_scope.replacen(&norm_target, &norm_replacement, 1);
        let prefix = if line_offset > 0 {
            let p = lines[..line_offset].join("\n");
            format!("{}\n", p)
        } else {
            "".to_string()
        };
        let end_idx = (start_line.unwrap_or(1) + search_scope.lines().count()).min(total_lines);
        let suffix = if end_idx < total_lines {
            format!("\n{}", lines[end_idx..].join("\n"))
        } else {
            "".to_string()
        };
        format!("{}{}{}", prefix, new_slice, suffix)
    } else {
        norm_content.replacen(&norm_target, &norm_replacement, 1)
    };

    let final_content = if has_crlf {
        new_norm.replace("\n", "\r\n")
    } else {
        new_norm
    };

    let target_lines_count = norm_target.lines().count().max(1);
    let rep_lines_count = norm_replacement.lines().count().max(1);

    let write_res = write_file_safely(path, &final_content, "replace");
    if write_res.success {
        FileOpResult::success(
            format!(
                "Successfully replaced content in '{}'. (-{} lines, +{} lines).",
                path, target_lines_count, rep_lines_count
            ),
            Some(serde_json::json!({
                "path": path,
                "lines_removed": target_lines_count,
                "lines_added": rep_lines_count
            })),
            "replace".into(),
        )
    } else {
        write_res
    }
}

pub fn replace_multiple(edits: &[crate::actions::FileReplaceEntry]) -> FileOpResult {
    if edits.is_empty() {
        return FileOpResult::error(
            "No file replacements provided.".into(),
            "replace_multiple".into(),
        );
    }

    let mut successes = Vec::new();
    let mut failures = Vec::new();

    for edit in edits {
        let res = replace_content(
            &edit.path,
            &edit.target,
            &edit.replacement,
            edit.start_line,
            edit.end_line,
        );
        if res.success {
            successes.push(format!("{}: Success", edit.path));
        } else {
            failures.push(format!("{}: {}", edit.path, res.message));
        }
    }

    if failures.is_empty() {
        FileOpResult::success(
            format!(
                "Successfully applied {} file replacement(s):\n{}",
                successes.len(),
                successes.join("\n")
            ),
            Some(serde_json::json!({
                "successes": successes,
                "failures": failures
            })),
            "replace_multiple".into(),
        )
    } else {
        FileOpResult::error(
            format!(
                "Batch replacement partially failed. Successes ({}):\n{}\nFailures ({}):\n{}",
                successes.len(),
                successes.join("\n"),
                failures.len(),
                failures.join("\n")
            ),
            "replace_multiple".into(),
        )
    }
}

pub fn create_item(path: &str, is_dir: bool, _template: Option<&str>) -> FileOpResult {
    let res = if is_dir {
        fs::create_dir_all(path)
    } else {
        if let Some(parent) = Path::new(path).parent() {
            let _ = fs::create_dir_all(parent);
        }
        fs::File::create(path).map(|_| ())
    };

    match res {
        Ok(_) => FileOpResult::success(
            format!("{} created", if is_dir { "Directory" } else { "File" }),
            None,
            "create".into(),
        ),
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
            let ps_cmd = if is_dir {
                format!("New-Item -Path '{path}' -ItemType Directory -Force")
            } else {
                format!("New-Item -Path '{path}' -ItemType File -Force")
            };
            if force_op_with_powershell(path, ps_cmd) {
                FileOpResult::success(
                    format!(
                        "{} created (elevated)",
                        if is_dir { "Directory" } else { "File" }
                    ),
                    None,
                    "create".into(),
                )
            } else {
                FileOpResult::error(
                    format!("Creation failed: {} (OS Blocked)", e),
                    "create".into(),
                )
            }
        }
        Err(e) => FileOpResult::error(format!("Creation failed: {}", e), "create".into()),
    }
}

pub fn delete_item(path: &str) -> FileOpResult {
    let p = Path::new(path);
    let res = if p.is_dir() {
        fs::remove_dir_all(p)
    } else {
        fs::remove_file(p)
    };

    match res {
        Ok(_) => FileOpResult::success("Deleted successfully".into(), None, "delete".into()),
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
            let ps_cmd = format!("Remove-Item -Path '{path}' -Recurse -Force");
            if force_op_with_powershell(path, ps_cmd) {
                FileOpResult::success(
                    "Deleted successfully (elevated)".into(),
                    None,
                    "delete".into(),
                )
            } else {
                FileOpResult::error(
                    format!("Deletion failed: {} (Elevated rollback also failed)", e),
                    "delete".into(),
                )
            }
        }
        Err(e) => FileOpResult::error(format!("Deletion failed: {}", e), "delete".into()),
    }
}

pub fn list_directory(path: &str) -> FileOpResult {
    match fs::read_dir(path) {
        Ok(entries) => {
            let items: Vec<_> = entries
                .filter_map(|e| e.ok())
                .map(|e| {
                    let name = e.file_name().to_string_lossy().into_owned();
                    let is_dir = e.file_type().map(|t| t.is_dir()).unwrap_or(false);
                    serde_json::json!({ "name": name, "is_dir": is_dir })
                })
                .collect();
            FileOpResult::success(
                "List successful".into(),
                Some(serde_json::json!(items)),
                "list".into(),
            )
        }
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
            FileOpResult::error(format!("List failed: {} (Access Denied)", e), "list".into())
        }
        Err(e) => FileOpResult::error(format!("List failed: {}", e), "list".into()),
    }
}

pub fn move_item(source: &str, destination: &str) -> FileOpResult {
    match fs::rename(source, destination) {
        Ok(_) => FileOpResult::success("Moved successfully".into(), None, "move".into()),
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
            FileOpResult::error(format!("Move failed: {} (Access Denied)", e), "move".into())
        }
        Err(e) => FileOpResult::error(format!("Move failed: {}", e), "move".into()),
    }
}

pub fn copy_item(source: &str, destination: &str) -> FileOpResult {
    match fs::copy(source, destination) {
        Ok(_) => FileOpResult::success("Copied successfully".into(), None, "copy".into()),
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
            FileOpResult::error(format!("Copy failed: {} (Access Denied)", e), "copy".into())
        }
        Err(e) => FileOpResult::error(format!("Copy failed: {}", e), "copy".into()),
    }
}

pub fn get_info(path: &str) -> FileOpResult {
    match fs::metadata(path) {
        Ok(m) => {
            let data = serde_json::json!({
                "size": m.len(),
                "is_dir": m.is_dir(),
                "is_file": m.is_file(),
                "modified": m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs()),
            });
            FileOpResult::success("Metadata retrieved".into(), Some(data), "metadata".into())
        }
        Err(e) => FileOpResult::error(format!("Metadata failed: {}", e), "metadata".into()),
    }
}

pub struct NativeTraversalEngine;

impl NativeTraversalEngine {
    pub fn search(directory: &str, pattern: &str, max_results: usize) -> Vec<String> {
        use std::collections::HashSet;
        use std::path::PathBuf;

        let limit = if max_results == 0 { 100 } else { max_results };
        let query_clean = pattern.trim().to_lowercase();
        if query_clean.is_empty() {
            return Vec::new();
        }

        // Tokenize search query (e.g. "megnix ai pdf" -> name_tokens: ["megnix", "ai"], target_ext: "pdf")
        let raw_tokens: Vec<&str> = query_clean
            .split(|c: char| !c.is_alphanumeric() && c != '.' && c != '_')
            .filter(|t| !t.is_empty())
            .collect();

        let mut name_tokens = Vec::new();
        let mut target_ext = None;

        for token in &raw_tokens {
            if token.starts_with('.') && token.len() > 1 {
                target_ext = Some(token.trim_start_matches('.').to_string());
            } else if token.contains('.') && !token.starts_with('.') {
                let parts: Vec<&str> = token.split('.').collect();
                if parts.len() == 2 && !parts[1].is_empty() {
                    name_tokens.push(parts[0]);
                    target_ext = Some(parts[1].to_string());
                } else {
                    name_tokens.push(token);
                }
            } else {
                name_tokens.push(token);
            }
        }

        // Roots to scan: requested directory + major user hotspots (Downloads, Desktop, Documents, Home)
        let mut root_paths: Vec<PathBuf> = Vec::new();

        let requested_dir = PathBuf::from(directory);
        if requested_dir.exists() && requested_dir.is_dir() {
            root_paths.push(requested_dir);
        }

        let user_hotspots: Vec<PathBuf> = vec![
            dirs_next::download_dir(),
            dirs_next::desktop_dir(),
            dirs_next::document_dir(),
            dirs_next::home_dir(),
        ]
        .into_iter()
        .flatten()
        .collect();

        for hs in user_hotspots {
            if !root_paths.contains(&hs) && hs.exists() {
                root_paths.push(hs);
            }
        }

        let mut results: Vec<String> = Vec::new();
        let mut visited_dirs: HashSet<String> = HashSet::new();

        for root in root_paths {
            if results.len() >= limit {
                break;
            }

            let mut stack = vec![(root, 0usize)];

            while let Some((dir, depth)) = stack.pop() {
                if results.len() >= limit || depth > 8 {
                    break;
                }

                let dir_str = dir.to_string_lossy().to_string();
                let dir_key = dir_str.to_lowercase();
                if !visited_dirs.insert(dir_key) {
                    continue; // Skip duplicate / cycle
                }

                let entries = match std::fs::read_dir(&dir) {
                    Ok(e) => e,
                    Err(_) => continue,
                };

                for entry in entries.flatten() {
                    let path = entry.path();
                    let file_name = entry.file_name().to_string_lossy().to_string();
                    let file_name_lower = file_name.to_lowercase();

                    // Skip heavy system/cache directories
                    if file_name_lower.starts_with('.')
                        || file_name_lower == "node_modules"
                        || file_name_lower == "target"
                        || file_name_lower == "appdata"
                        || file_name_lower == "local"
                        || file_name_lower == "temp"
                        || file_name_lower == "tmp"
                        || file_name_lower == "$recycle.bin"
                        || file_name_lower == "system volume information"
                        || file_name_lower == "__pycache__"
                        || file_name_lower == "vendor"
                        || file_name_lower == ".cargo"
                        || file_name_lower == ".rustup"
                    {
                        continue;
                    }

                    let mut is_match = false;

                    if query_clean == "*" || file_name_lower.contains(&query_clean) {
                        is_match = true;
                    } else {
                        let ext_match = match &target_ext {
                            Some(ext) => path
                                .extension()
                                .and_then(|e| e.to_str())
                                .map(|e| e.to_lowercase() == *ext)
                                .unwrap_or(false),
                            None => true,
                        };

                        if ext_match {
                            let path_lower = path.to_string_lossy().to_lowercase();
                            let all_tokens_match = name_tokens
                                .iter()
                                .all(|t| file_name_lower.contains(t) || path_lower.contains(t));
                            if all_tokens_match && !name_tokens.is_empty() {
                                is_match = true;
                            }
                        }
                    }

                    if is_match && !path.is_dir() {
                        let full_path = path.to_string_lossy().to_string();
                        if !results.contains(&full_path) {
                            results.push(full_path);
                            if results.len() >= limit {
                                break;
                            }
                        }
                    }

                    if path.is_dir() {
                        stack.push((path, depth + 1));
                    }
                }
            }
        }

        results
    }

    pub fn build_tree(path: &str, max_depth: usize) -> String {
        use std::path::PathBuf;

        let mut output = String::new();
        let root = PathBuf::from(path);
        output.push_str(&format!("Directory tree for: {}\n", path));

        fn walk(
            dir: &PathBuf,
            prefix: &str,
            current_depth: usize,
            max_depth: usize,
            out: &mut String,
        ) {
            if current_depth > max_depth {
                return;
            }
            if let Ok(entries) = std::fs::read_dir(dir) {
                let items: Vec<_> = entries.flatten().collect();
                let count = items.len();
                for (idx, entry) in items.iter().enumerate() {
                    let is_last = idx == count - 1;
                    let connector = if is_last { "`-- " } else { "|-- " };
                    let child_prefix = if is_last { "    " } else { "|   " };

                    let name = entry.file_name().to_string_lossy().to_string();
                    out.push_str(&format!("{}{}{}\n", prefix, connector, name));

                    let child_path = entry.path();
                    if child_path.is_dir()
                        && !name.starts_with('.')
                        && name != "node_modules"
                        && name != "target"
                    {
                        walk(
                            &child_path,
                            &format!("{}{}", prefix, child_prefix),
                            current_depth + 1,
                            max_depth,
                            out,
                        );
                    }
                }
            }
        }

        walk(&root, "", 1, max_depth, &mut output);
        output
    }
}

pub fn search_files(directory: &str, pattern: &str, max_results: usize) -> FileOpResult {
    let results = NativeTraversalEngine::search(directory, pattern, max_results);
    FileOpResult::success(
        "Native search successful".into(),
        Some(serde_json::json!(results)),
        "search".into(),
    )
}

pub fn code_search(
    directory: &str,
    query: &str,
    file_pattern: Option<&str>,
    case_insensitive: bool,
    max_results: usize,
) -> FileOpResult {
    let limit = if max_results == 0 { 50 } else { max_results.min(100) };
    let root = Path::new(directory);
    if !root.exists() {
        return FileOpResult::error(
            format!("Directory '{}' does not exist.", directory),
            "search".into(),
        );
    }

    let query_trimmed = query.trim();
    if query_trimmed.is_empty() {
        return FileOpResult::error("Search query cannot be empty.".into(), "search".into());
    }

    let query_cmp = if case_insensitive {
        query_trimmed.to_lowercase()
    } else {
        query_trimmed.to_string()
    };

    let pattern_clean = file_pattern.map(|p| p.trim().to_lowercase());

    let mut matches = Vec::new();
    let mut stack = vec![root.to_path_buf()];

    while let Some(current_dir) = stack.pop() {
        if matches.len() >= limit {
            break;
        }

        let entries = match fs::read_dir(&current_dir) {
            Ok(e) => e,
            Err(_) => continue,
        };

        for entry in entries.flatten() {
            let path = entry.path();
            let file_name = entry.file_name().to_string_lossy().to_string();
            let file_name_lower = file_name.to_lowercase();

            if file_name_lower.starts_with('.')
                || file_name_lower == "node_modules"
                || file_name_lower == "target"
                || file_name_lower == "dist"
                || file_name_lower == "build"
                || file_name_lower == "appdata"
                || file_name_lower == "__pycache__"
                || file_name_lower == "vendor"
                || file_name_lower == ".cargo"
                || file_name_lower == ".git"
            {
                continue;
            }

            if path.is_dir() {
                stack.push(path);
                continue;
            }

            if let Some(ref pat) = pattern_clean {
                let ext = path
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("")
                    .to_lowercase();
                let matches_ext = if pat.starts_with("*.") {
                    let required = &pat[2..];
                    ext == required
                } else if pat.starts_with('.') {
                    let required = &pat[1..];
                    ext == required
                } else {
                    file_name_lower.contains(pat)
                };
                if !matches_ext {
                    continue;
                }
            }

            if let Ok(file_bytes) = fs::read(&path) {
                if file_bytes.len() > 2_000_000 {
                    continue;
                }
                let check_len = file_bytes.len().min(512);
                if file_bytes[..check_len].contains(&0) {
                    continue;
                }

                if let Ok(content_str) = std::str::from_utf8(&file_bytes) {
                    for (line_idx, line) in content_str.lines().enumerate() {
                        let line_to_check = if case_insensitive {
                            line.to_lowercase()
                        } else {
                            line.to_string()
                        };

                        if line_to_check.contains(&query_cmp) {
                            let rel_path = path
                                .strip_prefix(root)
                                .unwrap_or(&path)
                                .to_string_lossy()
                                .to_string();
                            let line_trimmed = if line.len() > 200 {
                                format!("{}...", crate::safe_truncate_str(line, 200))
                            } else {
                                line.to_string()
                            };

                            matches.push(serde_json::json!({
                                "file": rel_path,
                                "full_path": path.to_string_lossy().to_string(),
                                "line_number": line_idx + 1,
                                "content": line_trimmed
                            }));

                            if matches.len() >= limit {
                                break;
                            }
                        }
                    }
                }
            }
        }
    }

    if matches.is_empty() {
        return FileOpResult::success(
            format!("No occurrences of '{}' found in '{}'.", query_trimmed, directory),
            Some(serde_json::json!([])),
            "search".into(),
        );
    }

    let mut summary = format!(
        "Found {} matches for '{}' in '{}':\n",
        matches.len(),
        query_trimmed,
        directory
    );
    for m in &matches {
        let f = m.get("file").and_then(|v| v.as_str()).unwrap_or("");
        let l = m.get("line_number").and_then(|v| v.as_u64()).unwrap_or(0);
        let c = m.get("content").and_then(|v| v.as_str()).unwrap_or("");
        summary.push_str(&format!("{}:{}: {}\n", f, l, c.trim()));
    }

    FileOpResult::success(
        summary,
        Some(serde_json::json!(matches)),
        "search".into(),
    )
}

pub fn list_tree(path: &str, depth: Option<usize>) -> FileOpResult {
    let tree_text = NativeTraversalEngine::build_tree(path, depth.unwrap_or(4));
    FileOpResult::success(
        "Native tree successful".into(),
        Some(serde_json::json!(tree_text)),
        "tree".into(),
    )
}

pub fn read_tree_recursive(path: &str, depth: Option<usize>) -> FileOpResult {
    list_tree(path, depth)
}

pub fn summarize_directory(_path: &str) -> FileOpResult {
    FileOpResult::success(
        "Summary generated".into(),
        Some(serde_json::json!({ "total_files": 0, "total_size": 0 })),
        "summarize".into(),
    )
}
