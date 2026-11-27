// src-tauri/src/app_registry.rs
// Universal App Resolver - Data-driven application launching
// Features: JSON registry, fuzzy matching, fallback scanning

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// App entry in the registry
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppEntry {
    pub name: String,
    pub aliases: Vec<String>,
    pub path: String,
    #[serde(default)]
    pub launch_count: u32,
}

/// The app registry loaded from JSON
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AppRegistry {
    pub apps: Vec<AppEntry>,
}

/// Result of app resolution
#[derive(Debug, Clone, Serialize)]
pub struct ResolveResult {
    pub found: bool,
    pub app_name: String,
    pub resolved_path: String,
    pub match_type: String, // "exact", "alias", "fuzzy", "fallback"
    pub confidence: f32,
}

impl AppRegistry {
    /// Load registry from JSON file, create default if not exists
    pub fn load() -> Self {
        let config_path = Self::get_config_path();

        if config_path.exists() {
            if let Ok(content) = fs::read_to_string(&config_path) {
                if let Ok(registry) = serde_json::from_str::<AppRegistry>(&content) {
                    println!(
                        "[APP_REGISTRY] Loaded {} apps from registry",
                        registry.apps.len()
                    );
                    return registry;
                }
            }
        }

        // Create default registry
        let default = Self::create_default();
        let _ = default.save();
        default
    }

    /// Save registry to JSON file
    pub fn save(&self) -> anyhow::Result<()> {
        let config_path = Self::get_config_path();

        // Ensure directory exists
        if let Some(parent) = config_path.parent() {
            fs::create_dir_all(parent)?;
        }

        let json = serde_json::to_string_pretty(self)?;
        fs::write(&config_path, json)?;
        println!("[APP_REGISTRY] Saved registry to {:?}", config_path);
        Ok(())
    }

    /// Get config file path
    fn get_config_path() -> PathBuf {
        dirs_next::data_local_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("DesktopAssistant")
            .join("apps.json")
    }

    /// Create default registry with common apps
    fn create_default() -> Self {
        let username = std::env::var("USERNAME").unwrap_or_else(|_| "User".to_string());

        Self {
            apps: vec![
                AppEntry {
                    name: "Notepad".to_string(),
                    aliases: vec![
                        "notepad".to_string(),
                        "note".to_string(),
                        "text editor".to_string(),
                    ],
                    path: "notepad.exe".to_string(),
                    launch_count: 0,
                },
                AppEntry {
                    name: "Calculator".to_string(),
                    aliases: vec![
                        "calculator".to_string(),
                        "calc".to_string(),
                        "calcualtor".to_string(),
                    ],
                    path: "calc.exe".to_string(),
                    launch_count: 0,
                },
                AppEntry {
                    name: "Paint".to_string(),
                    aliases: vec![
                        "paint".to_string(),
                        "mspaint".to_string(),
                        "drawing".to_string(),
                    ],
                    path: "mspaint.exe".to_string(),
                    launch_count: 0,
                },
                AppEntry {
                    name: "File Explorer".to_string(),
                    aliases: vec![
                        "explorer".to_string(),
                        "file explorer".to_string(),
                        "files".to_string(),
                        "my computer".to_string(),
                    ],
                    path: "explorer.exe".to_string(),
                    launch_count: 0,
                },
                AppEntry {
                    name: "Settings".to_string(),
                    aliases: vec![
                        "settings".to_string(),
                        "control panel".to_string(),
                        "preferences".to_string(),
                    ],
                    path: "ms-settings:".to_string(),
                    launch_count: 0,
                },
                AppEntry {
                    name: "Command Prompt".to_string(),
                    aliases: vec![
                        "cmd".to_string(),
                        "command prompt".to_string(),
                        "terminal".to_string(),
                        "command line".to_string(),
                    ],
                    path: "cmd.exe".to_string(),
                    launch_count: 0,
                },
                AppEntry {
                    name: "PowerShell".to_string(),
                    aliases: vec!["powershell".to_string(), "ps".to_string()],
                    path: "powershell.exe".to_string(),
                    launch_count: 0,
                },
                AppEntry {
                    name: "Chrome".to_string(),
                    aliases: vec![
                        "chrome".to_string(),
                        "google chrome".to_string(),
                        "chrom".to_string(),
                        "gogle chrome".to_string(),
                    ],
                    path: "C:/Program Files/Google/Chrome/Application/chrome.exe".to_string(),
                    launch_count: 0,
                },
                AppEntry {
                    name: "Firefox".to_string(),
                    aliases: vec![
                        "firefox".to_string(),
                        "fire fox".to_string(),
                        "mozilla".to_string(),
                    ],
                    path: "C:/Program Files/Mozilla Firefox/firefox.exe".to_string(),
                    launch_count: 0,
                },
                AppEntry {
                    name: "Edge".to_string(),
                    aliases: vec![
                        "edge".to_string(),
                        "microsoft edge".to_string(),
                        "msedge".to_string(),
                    ],
                    path: "msedge.exe".to_string(),
                    launch_count: 0,
                },
                AppEntry {
                    name: "VS Code".to_string(),
                    aliases: vec![
                        "vscode".to_string(),
                        "code".to_string(),
                        "visual studio code".to_string(),
                        "vs code".to_string(),
                    ],
                    path: format!(
                        "C:/Users/{}/AppData/Local/Programs/Microsoft VS Code/Code.exe",
                        username
                    ),
                    launch_count: 0,
                },
                AppEntry {
                    name: "Word".to_string(),
                    aliases: vec![
                        "word".to_string(),
                        "microsoft word".to_string(),
                        "ms word".to_string(),
                    ],
                    path: "winword.exe".to_string(),
                    launch_count: 0,
                },
                AppEntry {
                    name: "Excel".to_string(),
                    aliases: vec![
                        "excel".to_string(),
                        "microsoft excel".to_string(),
                        "ms excel".to_string(),
                    ],
                    path: "excel.exe".to_string(),
                    launch_count: 0,
                },
                AppEntry {
                    name: "PowerPoint".to_string(),
                    aliases: vec![
                        "powerpoint".to_string(),
                        "ppt".to_string(),
                        "microsoft powerpoint".to_string(),
                    ],
                    path: "powerpnt.exe".to_string(),
                    launch_count: 0,
                },
                AppEntry {
                    name: "Spotify".to_string(),
                    aliases: vec![
                        "spotify".to_string(),
                        "music".to_string(),
                        "spotifi".to_string(),
                    ],
                    path: format!("C:/Users/{}/AppData/Roaming/Spotify/Spotify.exe", username),
                    launch_count: 0,
                },
                AppEntry {
                    name: "Discord".to_string(),
                    aliases: vec!["discord".to_string(), "discod".to_string()],
                    path: format!("C:/Users/{}/AppData/Local/Discord/Update.exe", username),
                    launch_count: 0,
                },
                AppEntry {
                    name: "WhatsApp".to_string(),
                    aliases: vec![
                        "whatsapp".to_string(),
                        "whatapp".to_string(),
                        "watsapp".to_string(),
                        "wa".to_string(),
                    ],
                    // Use shell:AppsFolder URI for MS Store apps
                    path:
                        "explorer.exe shell:AppsFolder\\5319275A.WhatsAppDesktop_cv1g1gvanyjgm!App"
                            .to_string(),
                    launch_count: 0,
                },
                AppEntry {
                    name: "Telegram".to_string(),
                    aliases: vec!["telegram".to_string(), "tg".to_string()],
                    path: format!(
                        "C:/Users/{}/AppData/Roaming/Telegram Desktop/Telegram.exe",
                        username
                    ),
                    launch_count: 0,
                },
            ],
        }
    }

    /// Resolve app name to executable path
    pub fn resolve(&self, query: &str) -> ResolveResult {
        let query_lower = query.to_lowercase().trim().to_string();

        // 0. URL Detection - Handle URLs directly (don't try to find as app)
        // Expanded TLD list for global support
        let url_indicators = [
            ".com", ".org", ".net", ".io", ".dev", ".co", ".edu", ".gov", ".app", ".ai", ".me",
            ".tv", ".info", ".biz", ".xyz", ".in", ".uk", ".de", ".fr", ".jp", ".cn", ".ru", ".br",
            "http://", "https://", "www.",
        ];

        let is_url = url_indicators.iter().any(|tld| query_lower.contains(tld));

        if is_url {
            // Ensure URL has protocol
            let url = if query_lower.starts_with("http") {
                query.to_string()
            } else if query_lower.starts_with("www.") {
                format!("https://{}", query)
            } else {
                format!("https://{}", query)
            };

            println!("[APP_REGISTRY] Detected as URL: {}", url);

            return ResolveResult {
                found: true,
                app_name: query.to_string(),
                resolved_path: url,
                match_type: "url".to_string(),
                confidence: 1.0,
            };
        }

        // 1. Exact name match
        for app in &self.apps {
            if app.name.to_lowercase() == query_lower {
                return ResolveResult {
                    found: true,
                    app_name: app.name.clone(),
                    resolved_path: app.path.clone(),
                    match_type: "exact".to_string(),
                    confidence: 1.0,
                };
            }
        }

        // 2. Alias match
        for app in &self.apps {
            for alias in &app.aliases {
                if alias.to_lowercase() == query_lower {
                    return ResolveResult {
                        found: true,
                        app_name: app.name.clone(),
                        resolved_path: app.path.clone(),
                        match_type: "alias".to_string(),
                        confidence: 0.95,
                    };
                }
            }
        }

        // 3. Fuzzy match - find best match using Levenshtein distance
        let mut best_match: Option<(&AppEntry, f32)> = None;

        for app in &self.apps {
            // Check name
            let name_score = Self::fuzzy_score(&query_lower, &app.name.to_lowercase());
            if name_score > 0.6 {
                if best_match.is_none() || name_score > best_match.unwrap().1 {
                    best_match = Some((app, name_score));
                }
            }

            // Check aliases
            for alias in &app.aliases {
                let alias_score = Self::fuzzy_score(&query_lower, &alias.to_lowercase());
                if alias_score > 0.6 {
                    if best_match.is_none() || alias_score > best_match.unwrap().1 {
                        best_match = Some((app, alias_score));
                    }
                }
            }
        }

        if let Some((app, score)) = best_match {
            return ResolveResult {
                found: true,
                app_name: app.name.clone(),
                resolved_path: app.path.clone(),
                match_type: "fuzzy".to_string(),
                confidence: score,
            };
        }

        // 4. Fallback - try system PATH and common locations
        if let Some(path) = Self::fallback_scan(&query_lower) {
            return ResolveResult {
                found: true,
                app_name: query.to_string(),
                resolved_path: path,
                match_type: "fallback".to_string(),
                confidence: 0.5,
            };
        }

        // Not found
        ResolveResult {
            found: false,
            app_name: query.to_string(),
            resolved_path: String::new(),
            match_type: "none".to_string(),
            confidence: 0.0,
        }
    }

    /// Self-healing resolve: checks if path exists, runs fallback if not, updates JSON
    pub fn resolve_and_validate(&mut self, query: &str) -> ResolveResult {
        let result = self.resolve(query);

        // URLs don't need validation
        if result.match_type == "url" {
            return result;
        }

        // If not found, nothing to validate
        if !result.found {
            // Last resort: treat as URL if contains "."
            if query.contains('.') {
                println!(
                    "[APP_REGISTRY] Unknown '{}' contains '.', treating as URL",
                    query
                );
                let url = format!("https://{}", query);
                return ResolveResult {
                    found: true,
                    app_name: query.to_string(),
                    resolved_path: url,
                    match_type: "url_fallback".to_string(),
                    confidence: 0.5,
                };
            }
            return result;
        }

        // Check if resolved path actually exists
        let path = Path::new(&result.resolved_path);
        let path_exists = path.exists()
            || result.resolved_path.ends_with(".exe") && result.resolved_path.contains("shell:")
            || result.resolved_path.starts_with("ms-settings:")
            || result.resolved_path.starts_with("explorer.exe shell:");

        if path_exists {
            return result; // Path is valid, return as-is
        }

        println!(
            "[APP_REGISTRY] Path '{}' does not exist, attempting self-repair...",
            result.resolved_path
        );

        // Path doesn't exist - run fallback scan
        let query_lower = query.to_lowercase();
        if let Some(new_path) = Self::fallback_scan(&query_lower) {
            println!("[APP_REGISTRY] Self-repair found: {}", new_path);

            // Update the registry with the correct path
            for app in &mut self.apps {
                if app.name.to_lowercase() == result.app_name.to_lowercase()
                    || app.aliases.iter().any(|a| a.to_lowercase() == query_lower)
                {
                    println!(
                        "[APP_REGISTRY] Updating '{}' path: {} -> {}",
                        app.name, app.path, new_path
                    );
                    app.path = new_path.clone();
                    let _ = self.save();
                    break;
                }
            }

            crate::health::log_healing(
                "AppRegistry",
                "Path Repair",
                crate::health::HealingSeverity::Warning,
                &format!(
                    "Repaired path for '{}': {} -> {}",
                    result.app_name, result.resolved_path, new_path
                ),
            );
            return ResolveResult {
                found: true,
                app_name: result.app_name,
                resolved_path: new_path,
                match_type: "self_healed".to_string(),
                confidence: 0.8,
            };
        }

        // Fallback also failed - return not found
        println!(
            "[APP_REGISTRY] Self-repair failed for '{}', no valid path found",
            query
        );
        ResolveResult {
            found: false,
            app_name: result.app_name,
            resolved_path: String::new(),
            match_type: "invalid_path".to_string(),
            confidence: 0.0,
        }
    }

    /// Fuzzy matching using Levenshtein similarity
    fn fuzzy_score(s1: &str, s2: &str) -> f32 {
        if s1 == s2 {
            return 1.0;
        }

        // Contains check
        if s1.contains(s2) || s2.contains(s1) {
            return 0.85;
        }

        // Levenshtein distance
        let len1 = s1.chars().count();
        let len2 = s2.chars().count();

        if len1 == 0 || len2 == 0 {
            return 0.0;
        }

        let mut matrix: Vec<Vec<usize>> = vec![vec![0; len2 + 1]; len1 + 1];

        for i in 0..=len1 {
            matrix[i][0] = i;
        }
        for j in 0..=len2 {
            matrix[0][j] = j;
        }

        for (i, c1) in s1.chars().enumerate() {
            for (j, c2) in s2.chars().enumerate() {
                let cost = if c1 == c2 { 0 } else { 1 };
                matrix[i + 1][j + 1] = std::cmp::min(
                    std::cmp::min(matrix[i][j + 1] + 1, matrix[i + 1][j] + 1),
                    matrix[i][j] + cost,
                );
            }
        }

        let distance = matrix[len1][len2];
        let max_len = std::cmp::max(len1, len2);
        1.0 - (distance as f32 / max_len as f32)
    }

    /// Fallback scanning - search common locations
    fn fallback_scan(query: &str) -> Option<String> {
        let username = std::env::var("USERNAME").unwrap_or_default();

        // Start Menu shortcuts (finds most installed apps)
        let start_menu_paths = vec![
            PathBuf::from(format!(
                "C:/Users/{}/AppData/Roaming/Microsoft/Windows/Start Menu/Programs",
                username
            )),
            PathBuf::from("C:/ProgramData/Microsoft/Windows/Start Menu/Programs"),
        ];

        // Search Start Menu for .lnk shortcuts
        for menu_path in &start_menu_paths {
            if let Some(shortcut) = Self::search_start_menu(menu_path, query) {
                return Some(shortcut);
            }
        }

        let search_paths = vec![
            PathBuf::from("C:/Program Files"),
            PathBuf::from("C:/Program Files (x86)"),
            dirs_next::data_local_dir().unwrap_or_default(),
            PathBuf::from(std::env::var("APPDATA").unwrap_or_default()),
        ];

        let exe_variants = vec![
            format!("{}.exe", query),
            format!("{}.exe", query.replace(" ", "")),
            query.to_string(),
        ];

        // Try shell's where command first (checks PATH)
        if let Ok(output) = Command::new("where").arg(format!("{}.exe", query)).output() {
            if output.status.success() {
                let path = String::from_utf8_lossy(&output.stdout);
                let first_line = path.lines().next().unwrap_or("").trim();
                if !first_line.is_empty() && Path::new(first_line).exists() {
                    return Some(first_line.to_string());
                }
            }
        }

        // Search in common directories (shallow scan)
        for base_path in &search_paths {
            if !base_path.exists() {
                continue;
            }

            if let Ok(entries) = fs::read_dir(base_path) {
                for entry in entries.flatten() {
                    let entry_name = entry.file_name().to_string_lossy().to_lowercase();
                    if entry_name.contains(&query.to_lowercase()) {
                        // Check for exe in this folder
                        for exe in &exe_variants {
                            let exe_path = entry.path().join(exe);
                            if exe_path.exists() {
                                return Some(exe_path.to_string_lossy().to_string());
                            }
                        }
                    }
                }
            }
        }

        None
    }

    /// Search Start Menu recursively for matching shortcuts
    fn search_start_menu(path: &PathBuf, query: &str) -> Option<String> {
        if !path.exists() {
            return None;
        }

        let query_lower = query.to_lowercase();

        if let Ok(entries) = fs::read_dir(path) {
            for entry in entries.flatten() {
                let entry_path = entry.path();
                let entry_name = entry.file_name().to_string_lossy().to_lowercase();

                if entry_path.is_dir() {
                    // Recurse into subdirectories
                    if let Some(found) = Self::search_start_menu(&entry_path, query) {
                        return Some(found);
                    }
                } else if entry_name.ends_with(".lnk") && entry_name.contains(&query_lower) {
                    // Found a matching shortcut - return the .lnk path
                    // Windows cmd /C start can launch .lnk files directly
                    return Some(entry_path.to_string_lossy().to_string());
                }
            }
        }

        None
    }

    /// Launch an app by resolved path
    pub fn launch(&mut self, path: &str) -> anyhow::Result<String> {
        println!("[APP_REGISTRY] Launching: {}", path);

        // Update launch count for this app
        for app in &mut self.apps {
            if app.path == path {
                app.launch_count += 1;
                let _ = self.save();
                break;
            }
        }

        #[cfg(target_os = "windows")]
        {
            use std::path::Path;

            // 1. Check if it's a URL
            if path.starts_with("http://") || path.starts_with("https://") {
                Command::new("cmd")
                    .args(["/C", "start", "", path])
                    .spawn()
                    .map_err(|e| anyhow::anyhow!("Failed to open URL: {}", e))?;
                return Ok(format!("Opened URL: {}", path));
            }

            // 2. Check if it's a directory -> Use explorer
            let path_obj = Path::new(path);
            if path_obj.is_dir() {
                Command::new("explorer")
                    .arg(path)
                    .spawn()
                    .map_err(|e| anyhow::anyhow!("Failed to open folder: {}", e))?;
                return Ok(format!("Opened folder: {}", path));
            }

            // 3. Fallback: cmd /C start "" "path"
            // This handles executables, file associations (like .pdf), and remaining edge cases
            Command::new("cmd")
                .args(["/C", "start", "", path])
                .spawn()
                .map_err(|e| anyhow::anyhow!("Failed to launch: {}", e))?;

            Ok(format!("Launched: {}", path))
        }

        #[cfg(not(target_os = "windows"))]
        {
            Err(anyhow::anyhow!("App launching only supported on Windows"))
        }
    }

    /// Add a new app to the registry (for auto-learning)
    pub fn add_app(&mut self, name: String, aliases: Vec<String>, path: String) {
        // Check if already exists
        for app in &mut self.apps {
            if app.path == path {
                // Update aliases if new ones provided
                for alias in &aliases {
                    if !app.aliases.contains(alias) {
                        app.aliases.push(alias.clone());
                    }
                }
                let _ = self.save();
                return;
            }
        }

        // Add new entry
        self.apps.push(AppEntry {
            name,
            aliases,
            path,
            launch_count: 0,
        });
        let _ = self.save();
    }
}

// Singleton for global access
use once_cell::sync::Lazy;
use std::sync::Mutex;

pub static APP_REGISTRY: Lazy<Mutex<AppRegistry>> = Lazy::new(|| Mutex::new(AppRegistry::load()));
