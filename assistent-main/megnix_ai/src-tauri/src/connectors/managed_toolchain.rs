// src-tauri/src/connectors/managed_toolchain.rs
// Managed Toolchain & Capability Registry Architecture for Megnix AI

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, RwLock};
use tauri::AppHandle;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CapabilityState {
    Ready,
    Updating,
    Degraded,
    Missing,
    Unavailable,
    Broken,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolStatus {
    pub name: String,
    pub state: CapabilityState,
    pub version: Option<String>,
    pub binary_path: Option<PathBuf>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResolvedPackage {
    pub id: String,
    pub name: String,
    pub publisher: String,
    pub version: String,
    pub resolution_token: String,
}

/// RAII Lease guard tracking active executions of managed binaries.
/// Prevents file-locking collisions on Windows during atomic updates.
pub struct ToolLease {
    active_counter: Arc<AtomicU32>,
}

impl ToolLease {
    pub fn new(counter: Arc<AtomicU32>) -> Self {
        counter.fetch_add(1, Ordering::SeqCst);
        Self {
            active_counter: counter,
        }
    }
}

impl Drop for ToolLease {
    fn drop(&mut self) {
        self.active_counter.fetch_sub(1, Ordering::SeqCst);
    }
}

pub struct ManagedToolchain {
    pub active_leases: Arc<AtomicU32>,
    pub package_resolutions: Arc<RwLock<HashMap<String, ResolvedPackage>>>,
}

impl ManagedToolchain {
    pub fn new() -> Self {
        Self {
            active_leases: Arc::new(AtomicU32::new(0)),
            package_resolutions: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    /// Acquires an execution lease for a managed tool
    pub fn acquire_lease(&self) -> ToolLease {
        ToolLease::new(self.active_leases.clone())
    }

    /// Returns the base directory for managed binaries
    pub fn get_bin_dir(app: &AppHandle) -> PathBuf {
        use tauri::Manager;
        let app_dir = app
            .path()
            .app_data_dir()
            .unwrap_or_else(|_| PathBuf::from("."));
        app_dir.join("bin")
    }

    pub fn get_current_dir(app: &AppHandle) -> PathBuf {
        Self::get_bin_dir(app).join("current")
    }

    pub fn get_staging_dir(app: &AppHandle) -> PathBuf {
        Self::get_bin_dir(app).join("staging")
    }

    pub fn get_previous_dir(app: &AppHandle) -> PathBuf {
        Self::get_bin_dir(app).join("previous")
    }

    /// Resolves an executable binary safely
    pub fn resolve_binary(binary_name: &str, app: &AppHandle) -> Option<PathBuf> {
        let exe_name = if cfg!(windows) && !binary_name.ends_with(".exe") {
            format!("{}.exe", binary_name)
        } else {
            binary_name.to_string()
        };

        // 1. Check current managed app directory
        let current_path = Self::get_current_dir(app).join(&exe_name);
        if current_path.exists() {
            return Some(current_path);
        }

        // 1b. Check dev workspace bin/current directory
        let dev_bin_path = PathBuf::from("bin").join("current").join(&exe_name);
        if dev_bin_path.exists() {
            return Some(dev_bin_path);
        }

        if let Ok(current_exe) = std::env::current_exe() {
            if let Some(parent) = current_exe.parent() {
                let local_path = parent.join("bin").join("current").join(&exe_name);
                if local_path.exists() {
                    return Some(local_path);
                }
            }
        }

        // 2. Check previous rollback directory
        let prev_path = Self::get_previous_dir(app).join(&exe_name);
        if prev_path.exists() {
            return Some(prev_path);
        }

        // 3. Check system PATH or AppInstaller location for winget
        if binary_name == "winget" {
            if let Some(w_path) = Self::resolve_system_winget() {
                return Some(w_path);
            }
        }

        // 4. Fallback to system PATH lookup
        if let Some(path_var) = std::env::var_os("PATH") {
            for dir in std::env::split_paths(&path_var) {
                let full_path = dir.join(&exe_name);
                if full_path.is_file() {
                    return Some(full_path);
                }
            }
        }

        None
    }

    fn resolve_system_winget() -> Option<PathBuf> {
        let default_sys = PathBuf::from(r"C:\Windows\System32\winget.exe");
        if default_sys.exists() {
            return Some(default_sys);
        }

        if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
            let win_apps = PathBuf::from(local_app_data)
                .join("Microsoft")
                .join("WindowsApps")
                .join("winget.exe");
            if win_apps.exists() {
                return Some(win_apps);
            }
        }
        None
    }

    /// Probes executable version at runtime (Tool Health Check)
    pub fn probe_version(binary_path: &Path) -> Result<String, String> {
        let output = std::process::Command::new(binary_path)
            .arg("--version")
            .output()
            .map_err(|e| format!("Executable failed to start: {}", e))?;

        if !output.status.success() {
            return Err("Executable returned non-zero on version probe".into());
        }

        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if stdout.is_empty() {
            Ok("Unknown".into())
        } else {
            Ok(stdout)
        }
    }

    /// Registers a resolved winget package for session-bound installation
    pub fn register_resolved_package(&self, pkg: ResolvedPackage) -> String {
        let token = pkg.resolution_token.clone();
        let mut map = self.package_resolutions.write().unwrap();
        map.insert(token.clone(), pkg);
        token
    }

    /// Retrieves a resolved package by token
    pub fn get_resolved_package(&self, token: &str) -> Option<ResolvedPackage> {
        let map = self.package_resolutions.read().unwrap();
        map.get(token).cloned()
    }

    /// Registers the managed binary directory directly into the Host Windows User Environment PATH (HKCU\Environment\Path)
    /// so ffmpeg, yt-dlp, and winget become available system-wide on the host machine in any terminal or subprocess.
    pub fn ensure_host_user_path(app: &AppHandle) {
        let bin_dir = Self::get_current_dir(app);
        let dev_bin_dir = PathBuf::from("bin").join("current");

        #[cfg(target_os = "windows")]
        {
            use winreg::enums::*;
            use winreg::RegKey;

            let hkcu = RegKey::predef(HKEY_CURRENT_USER);
            if let Ok(env_key) = hkcu.open_subkey_with_flags("Environment", KEY_READ | KEY_WRITE) {
                let current_path: String = env_key.get_value("Path").unwrap_or_default();
                let mut paths_to_add = Vec::new();

                if bin_dir.exists() {
                    let bin_str = bin_dir.to_string_lossy().to_string();
                    if !current_path
                        .to_lowercase()
                        .contains(&bin_str.to_lowercase())
                    {
                        paths_to_add.push(bin_str);
                    }
                }

                if dev_bin_dir.exists() {
                    if let Ok(abs_dev) = std::fs::canonicalize(&dev_bin_dir) {
                        let abs_str = abs_dev.to_string_lossy().replace(r"\\?\", "");
                        if !current_path
                            .to_lowercase()
                            .contains(&abs_str.to_lowercase())
                        {
                            paths_to_add.push(abs_str);
                        }
                    }
                }

                if !paths_to_add.is_empty() {
                    let new_path = format!("{};{}", paths_to_add.join(";"), current_path);
                    let _ = env_key.set_value("Path", &new_path);

                    // Broadcast WM_SETTINGCHANGE to notify Windows OS processes of the PATH update
                    unsafe {
                        use windows::Win32::UI::WindowsAndMessaging::{
                            SendMessageTimeoutW, HWND_BROADCAST, SMTO_ABORTIFHUNG, WM_SETTINGCHANGE,
                        };
                        let param = windows::core::w!("Environment");
                        let mut result = 0;
                        let _ = SendMessageTimeoutW(
                            HWND_BROADCAST,
                            WM_SETTINGCHANGE,
                            windows::Win32::Foundation::WPARAM(0),
                            windows::Win32::Foundation::LPARAM(param.as_ptr() as isize),
                            SMTO_ABORTIFHUNG,
                            5000,
                            Some(&mut result),
                        );
                    }
                }
            }
        }
    }
}

pub struct CapabilityRegistry {
    tools: Arc<RwLock<HashMap<String, ToolStatus>>>,
}

impl CapabilityRegistry {
    pub fn new() -> Self {
        Self {
            tools: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    /// Scans runtime tool readiness on app startup and registers PATH on host machine
    pub fn scan_on_startup(&self, app: &AppHandle) {
        ManagedToolchain::ensure_host_user_path(app);

        let mut map = self.tools.write().unwrap();

        // 1. yt-dlp
        if let Some(path) = ManagedToolchain::resolve_binary("yt-dlp", app) {
            let version = ManagedToolchain::probe_version(&path).ok();
            map.insert(
                "yt-dlp".into(),
                ToolStatus {
                    name: "yt-dlp".into(),
                    state: CapabilityState::Ready,
                    version,
                    binary_path: Some(path),
                },
            );
        } else {
            map.insert(
                "yt-dlp".into(),
                ToolStatus {
                    name: "yt-dlp".into(),
                    state: CapabilityState::Missing,
                    version: None,
                    binary_path: None,
                },
            );
        }

        // 2. FFmpeg & FFprobe
        let ffmpeg_path = ManagedToolchain::resolve_binary("ffmpeg", app);
        let ffprobe_path = ManagedToolchain::resolve_binary("ffprobe", app);

        if let (Some(ff_p), Some(fp_p)) = (ffmpeg_path, ffprobe_path) {
            let version = ManagedToolchain::probe_version(&ff_p).ok();
            map.insert(
                "ffmpeg".into(),
                ToolStatus {
                    name: "ffmpeg".into(),
                    state: CapabilityState::Ready,
                    version,
                    binary_path: Some(ff_p),
                },
            );
        } else {
            map.insert(
                "ffmpeg".into(),
                ToolStatus {
                    name: "ffmpeg".into(),
                    state: CapabilityState::Missing,
                    version: None,
                    binary_path: None,
                },
            );
        }

        // 3. winget
        if let Some(w_path) = ManagedToolchain::resolve_binary("winget", app) {
            let version = ManagedToolchain::probe_version(&w_path).ok();
            map.insert(
                "winget".into(),
                ToolStatus {
                    name: "winget".into(),
                    state: CapabilityState::Ready,
                    version,
                    binary_path: Some(w_path),
                },
            );
        } else {
            map.insert(
                "winget".into(),
                ToolStatus {
                    name: "winget".into(),
                    state: CapabilityState::Unavailable,
                    version: None,
                    binary_path: None,
                },
            );
        }
    }

    pub fn get_status(&self, name: &str) -> Option<ToolStatus> {
        let map = self.tools.read().unwrap();
        map.get(name).cloned()
    }
}
