use std::collections::HashMap;
use std::process::Command;
use strsim::levenshtein;
use winreg::enums::*;
use winreg::RegKey;

pub struct AppResolver {
    apps_folder: HashMap<String, String>,
}

impl AppResolver {
    pub fn new() -> Self {
        Self {
            apps_folder: Self::get_apps_folder_index(),
        }
    }

    /// Quickly enumerates the UWP AppsFolder using PowerShell securely
    fn get_apps_folder_index() -> HashMap<String, String> {
        let mut index = HashMap::new();

        let script = r#"Get-StartApps | Select-Object Name, AppID | ConvertTo-Json -Compress"#;
        if let Ok(output) = Command::new("powershell")
            .args(["-NoProfile", "-Command", script])
            .output()
        {
            let text = String::from_utf8_lossy(&output.stdout);
            if let Ok(apps) = serde_json::from_str::<serde_json::Value>(&text) {
                if let Some(arr) = apps.as_array() {
                    for app in arr {
                        if let (Some(name), Some(id)) = (
                            app.get("Name").and_then(|v| v.as_str()),
                            app.get("AppID").and_then(|v| v.as_str()),
                        ) {
                            index.insert(name.to_lowercase(), id.to_string());
                        }
                    }
                } else if let Some(obj) = apps.as_object() {
                    // Fallback for single object response
                    if let (Some(name), Some(id)) = (
                        obj.get("Name").and_then(|v| v.as_str()),
                        obj.get("AppID").and_then(|v| v.as_str()),
                    ) {
                        index.insert(name.to_lowercase(), id.to_string());
                    }
                }
            }
        }
        index
    }

    /// Checks if the application exists natively in the user's PATH
    fn check_path_executable(cmd: &str) -> bool {
        Command::new("where").arg(cmd).output().is_ok()
    }

    /// Checks the App Paths registry key for installed desktop programs
    fn check_registry_app_path(target: &str) -> Option<String> {
        let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
        if let Ok(paths) =
            hklm.open_subkey("SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\App Paths")
        {
            let search_key = format!("{}.exe", target);
            if let Ok(app_key) = paths.open_subkey(&search_key) {
                if let Ok(path) = app_key.get_value::<String, _>("") {
                    return Some(path);
                }
            }
        }

        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        if let Ok(paths) =
            hkcu.open_subkey("SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\App Paths")
        {
            let search_key = format!("{}.exe", target);
            if let Ok(app_key) = paths.open_subkey(&search_key) {
                if let Ok(path) = app_key.get_value::<String, _>("") {
                    return Some(path);
                }
            }
        }

        None
    }

    /// Resolves common application intents (e.g. "whatsapp") to exact system URIs
    pub fn resolve(&self, input: &str) -> Option<String> {
        let normalized = input.to_lowercase();

        // 1. Direct UWP / Store Match
        if let Some(id) = self.apps_folder.get(&normalized) {
            return Some(format!("uwp:{}", id));
        }

        // 2. Fuzzy UWP Match (if exact fails)
        let mut best_score = 999;
        let mut best_match = None;

        for (name, id) in &self.apps_folder {
            let score = levenshtein(name, &normalized);
            // Must be a reasonably close match
            if score < best_score && score <= 3 {
                best_score = score;
                best_match = Some(format!("uwp:{}", id));
            }
        }

        if best_match.is_some() {
            return best_match;
        }

        // 3. Check App Paths in Registry
        if let Some(path) = Self::check_registry_app_path(&normalized) {
            return Some(format!("cmd:{}", path));
        }

        // 4. Try PATH execution
        if Self::check_path_executable(&normalized) {
            return Some(format!("cmd:{}", normalized));
        }

        // 5. Hardcoded Aliases (Edge cases like 'Chrome', 'Spotify' usually caught above, but a safety net for 'word' -> 'winword')
        let aliases = HashMap::from([
            ("word", "winword"),
            ("excel", "excel"),
            ("powerpoint", "powerpnt"),
            ("vscode", "code"),
        ]);

        if let Some(alias) = aliases.get(normalized.as_str()) {
            if let Some(path) = Self::check_registry_app_path(alias) {
                return Some(format!("cmd:{}", path));
            }
            if Self::check_path_executable(alias) {
                return Some(format!("cmd:{}", alias));
            }
        }

        None
    }

    /// Dispatches the resolved string payload and verifies execution
    pub fn launch(resolved: &str, target_name: &str) -> Result<(String, Option<u32>, u64), String> {
        let start_time = std::time::Instant::now();

        let spawn_res = if resolved.starts_with("uwp:") {
            let id = resolved.replace("uwp:", "");
            Command::new("explorer")
                .arg(format!("shell:AppsFolder\\{}", id))
                .spawn()
        } else if resolved.starts_with("cmd:") {
            let cmd = resolved.replace("cmd:", "");
            Command::new(&cmd).spawn()
        } else {
            return Err("Unknown resolution prefix".to_string());
        };

        match spawn_res {
            Ok(child) => {
                let mut pid = Some(child.id());
                // Explorer.exe routes UWP, so the explorer PID isn't the real application
                if resolved.starts_with("uwp:") {
                    pid = None;
                }

                // Verification Layer: Wait for OS window/process initialization
                std::thread::sleep(std::time::Duration::from_millis(1500));

                let is_verified = Self::verify_process(target_name);

                // If it is UWP, explorer fails silently if ID is bad. Bubble up error!
                if !is_verified && resolved.starts_with("uwp:") {
                    return Err(format!("Could not verify that '{}' started successfully. The OS shell accepted the intent without throwing an exception, but the physical application trace is completely missing from the memory subsystem.", target_name));
                }

                let verification = if is_verified {
                    "process_detected".to_string()
                } else {
                    "spawned_but_unverified".to_string() // Allowed for cmd processes (like scripts) that shut down fast
                };

                let duration_ms = start_time.elapsed().as_millis() as u64;
                Ok((verification, pid, duration_ms))
            }
            Err(e) => Err(format!("Failed to execute process: {}", e)),
        }
    }

    /// Validates if the target application actually booted via OS PID check
    fn verify_process(name: &str) -> bool {
        if let Ok(output) = Command::new("tasklist").output() {
            let text = String::from_utf8_lossy(&output.stdout).to_lowercase();
            // Fuzzy check if the executable name appears in the running task list
            if text.contains(&name.to_lowercase()) {
                return true;
            }
        }
        false
    }
}
