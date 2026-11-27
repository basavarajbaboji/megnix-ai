// src-tauri/src/browser/manager.rs
// ── PinchTab Server Lifecycle Manager ──────────────────────────────────
// Handles start/stop/restart of the PinchTab sidecar process with:
//   - Per-session token security (never persisted)
//   - Crash loop protection (3 tries / 5 min cooldown)
//   - Chrome/Edge/Chromium detection on Windows
//   - Dev vs Production binary resolution
//
// PinchTab API:
//   Default port: 9867
//   Navigate:  POST /navigate  {"url":"..."}
//   Snapshot:  GET  /snapshot?filter=interactive
//   Action:    POST /action    {"kind":"click","ref":"e1"}
//   Health:    GET  /health

use crate::config::BrowserConfig;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::Mutex;

/// Default port for the PinchTab server
const DEFAULT_PORT: u16 = 9867;

/// Runtime state of the PinchTab server managed by megnix AI.
#[derive(Debug, Clone)]
pub struct PinchTabState {
    /// Active port the server is listening on
    pub port: u16,
    /// Session-scoped auth token (in-memory only, never logged)
    pub token: String,
    /// Whether the server is confirmed healthy via /health
    pub ready: bool,
    /// PID of the running PinchTab process (for kill/monitoring)
    pub pid: Option<u32>,
    /// Whether browser features are currently disabled due to crash loop
    pub disabled: bool,
}

/// Tracks restart timestamps for crash loop detection.
struct RestartTracker {
    timestamps: VecDeque<std::time::Instant>,
    max_attempts: u32,
    cooldown: std::time::Duration,
}

impl RestartTracker {
    fn new(max_attempts: u32, cooldown_secs: u64) -> Self {
        Self {
            timestamps: VecDeque::new(),
            max_attempts,
            cooldown: std::time::Duration::from_secs(cooldown_secs),
        }
    }

    /// Returns true if a restart is allowed (within policy limits).
    fn can_restart(&mut self) -> bool {
        let now = std::time::Instant::now();
        // Evict timestamps older than cooldown window
        while let Some(front) = self.timestamps.front() {
            if now.duration_since(*front) > self.cooldown {
                self.timestamps.pop_front();
            } else {
                break;
            }
        }
        if self.timestamps.len() >= self.max_attempts as usize {
            return false;
        }
        self.timestamps.push_back(now);
        true
    }
}

pub struct BrowserManager {
    pub state: Arc<Mutex<PinchTabState>>,
    config: BrowserConfig,
    restart_tracker: Arc<Mutex<RestartTracker>>,
}

impl BrowserManager {
    pub fn new(config: BrowserConfig) -> Self {
        let token = read_pinchtab_token().unwrap_or_else(|| {
            println!("[BROWSER] Warning: Could not read PinchTab token from config. Run 'npx pinchtab config init' to generate one.");
            String::new()
        });
        Self {
            state: Arc::new(Mutex::new(PinchTabState {
                port: DEFAULT_PORT,
                token,
                ready: false,
                pid: None,
                disabled: false,
            })),
            restart_tracker: Arc::new(Mutex::new(RestartTracker::new(
                config.max_restart_attempts,
                config.restart_cooldown_secs,
            ))),
            config,
        }
    }

    /// Find the PinchTab binary in this order:
    /// 1. Production sidecar (bundled with the Tauri app)
    /// 2. ~/.pinchtab/bin/<version>/pinchtab-<os>-<arch> (npm postinstall location)
    /// 3. ~/.pinchtab/bin/pinchtab-<os>-<arch> (fallback path)
    /// 4. System PATH
    pub fn resolve_binary_path() -> Result<PathBuf, String> {
        let pinchtab_version = "0.10.0";

        // 1. Production: bundled sidecar (next to the Tauri binary)
        if let Ok(exe_dir) = std::env::current_exe().map(|p| p.parent().unwrap().to_path_buf()) {
            let prod_path = exe_dir
                .join("pinchtab")
                .with_extension(std::env::consts::EXE_EXTENSION);
            if prod_path.exists() {
                println!(
                    "[BROWSER] Using production sidecar: {}",
                    prod_path.display()
                );
                return Ok(prod_path);
            }
            let resource_path = exe_dir
                .join("resources")
                .join("pinchtab")
                .with_extension(std::env::consts::EXE_EXTENSION);
            if resource_path.exists() {
                println!(
                    "[BROWSER] Using bundled resource: {}",
                    resource_path.display()
                );
                return Ok(resource_path);
            }
        }

        // 2. Dev mode: native binary installed by npm at ~/.pinchtab/bin/
        // PinchTab npm package downloads the Go binary here during postinstall
        let native_binary_name = get_native_binary_name();
        if let Some(home) = dirs::home_dir() {
            // Versioned path: ~/.pinchtab/bin/0.10.0/pinchtab-windows-amd64.exe
            let versioned = home
                .join(".pinchtab")
                .join("bin")
                .join(pinchtab_version)
                .join(&native_binary_name);
            if versioned.exists() {
                println!(
                    "[BROWSER] Using versioned native binary: {}",
                    versioned.display()
                );
                return Ok(versioned);
            }
            // Fallback: ~/.pinchtab/bin/pinchtab-windows-amd64.exe
            let fallback = home.join(".pinchtab").join("bin").join(&native_binary_name);
            if fallback.exists() {
                println!(
                    "[BROWSER] Using fallback native binary: {}",
                    fallback.display()
                );
                return Ok(fallback);
            }
        }

        // 3. System PATH
        if let Some(path) = which_pinchtab() {
            println!("[BROWSER] Using PATH binary: {}", path.display());
            return Ok(path);
        }

        Err("PinchTab binary not found. Run 'npm install pinchtab@0.10.0' to download it.".into())
    }

    /// Detect if a Chromium-based browser is installed on this machine.
    /// Returns the path to the first found browser binary.
    pub fn detect_browser(search_order: &[String]) -> Result<PathBuf, String> {
        for browser in search_order {
            let paths = match browser.as_str() {
                "chrome" => vec![
                    r"C:\Program Files\Google\Chrome\Application\chrome.exe",
                    r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",
                ],
                "edge" => vec![
                    r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
                    r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
                ],
                "chromium" => vec![r"C:\Program Files\Chromium\Application\chrome.exe"],
                _ => continue,
            };
            for path_str in paths {
                let path = PathBuf::from(path_str);
                if path.exists() {
                    println!("[BROWSER] Found {}: {}", browser, path.display());
                    return Ok(path);
                }
            }
        }
        Err("No Chromium-based browser found. Please install Chrome, Edge, or Chromium.".into())
    }

    /// Start the PinchTab server. Non-blocking: returns immediately after spawning.
    pub async fn start(&self) -> Result<(), String> {
        if !self.config.browser_enabled {
            println!("[BROWSER] Browser runtime disabled by config.");
            return Ok(());
        }

        let binary = Self::resolve_binary_path()?;
        let _browser = Self::detect_browser(&self.config.browser_search_order)?;

        let mut state = self.state.lock().await;
        state.port = DEFAULT_PORT;
        let port = state.port;
        let token = state.token.clone();

        // Build command: pinchtab server [--headed]
        // PinchTab defaults to headless mode. Use --headed to show the browser.
        let mut cmd = tokio::process::Command::new(&binary);
        cmd.arg("server");

        // PinchTab defaults to headless; --headed shows the visible browser
        if !self.config.headless {
            cmd.arg("--headed");
        }

        // Do NOT set PINCHTAB_TOKEN env var — PinchTab manages its own token
        // in its config.json file. We read it from there instead.

        cmd.stdout(std::process::Stdio::piped());
        cmd.stderr(std::process::Stdio::piped());

        // Prevent the child process from creating a visible console window on Windows
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW
        }

        match cmd.spawn() {
            Ok(child) => {
                state.pid = child.id();
                println!(
                    "[BROWSER] PinchTab server started on port {} (PID: {:?})",
                    port, state.pid
                );
                drop(state);

                // Spawn health check waiter
                let state_clone = self.state.clone();
                let timeout_secs = self.config.health_timeout_secs;
                let health_token = token.clone();
                tokio::spawn(async move {
                    wait_for_health(state_clone, port, &health_token, timeout_secs).await;
                });

                Ok(())
            }
            Err(e) => {
                state.disabled = true;
                Err(format!("Failed to start PinchTab: {}", e))
            }
        }
    }

    /// Attempt a restart if crash loop policy allows it.
    pub async fn try_restart(&self) -> Result<(), String> {
        let mut tracker = self.restart_tracker.lock().await;
        if !tracker.can_restart() {
            let mut state = self.state.lock().await;
            state.disabled = true;
            state.ready = false;
            return Err(format!(
                "PinchTab crash loop detected ({} restarts in {} seconds). Browser features disabled.",
                self.config.max_restart_attempts, self.config.restart_cooldown_secs
            ));
        }
        drop(tracker);

        println!("[BROWSER] Restarting PinchTab server...");
        self.start().await
    }

    /// Get the base URL for PinchTab HTTP API calls.
    pub async fn base_url(&self) -> Result<String, String> {
        let state = self.state.lock().await;
        if state.disabled {
            return Err(
                "Browser features are currently disabled. Restart the app to retry.".into(),
            );
        }
        if !state.ready {
            return Err("Browser runtime is still starting up. Please wait.".into());
        }
        Ok(format!("http://127.0.0.1:{}", state.port))
    }

    /// Get the auth token for API requests.
    pub async fn token(&self) -> String {
        self.state.lock().await.token.clone()
    }

    /// Check if the browser runtime is ready for commands.
    pub async fn is_ready(&self) -> bool {
        let state = self.state.lock().await;
        state.ready && !state.disabled
    }
}

// ── Internal Helpers ──────────────────────────────────────────────────

/// Read PinchTab's server token from its config file.
/// Config location (Windows): %APPDATA%/pinchtab/config.json
/// Config location (macOS/Linux): ~/.config/pinchtab/config.json
fn read_pinchtab_token() -> Option<String> {
    let config_path = get_pinchtab_config_path()?;
    let content = std::fs::read_to_string(&config_path).ok()?;
    let config: serde_json::Value = serde_json::from_str(&content).ok()?;
    let token = config.get("server")?.get("token")?.as_str()?.to_string();
    if token.is_empty() {
        None
    } else {
        println!(
            "[BROWSER] Read PinchTab token from {}",
            config_path.display()
        );
        Some(token)
    }
}

/// Get the path to PinchTab's config.json.
fn get_pinchtab_config_path() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        // Windows: %APPDATA%/pinchtab/config.json
        std::env::var("APPDATA")
            .ok()
            .map(|appdata| PathBuf::from(appdata).join("pinchtab").join("config.json"))
    }
    #[cfg(not(windows))]
    {
        // macOS/Linux: ~/.config/pinchtab/config.json
        dirs::config_dir().map(|config_dir| config_dir.join("pinchtab").join("config.json"))
    }
}

/// Get the platform-specific native binary name.
/// Matches the naming convention used by PinchTab's npm postinstall:
///   pinchtab-windows-amd64.exe, pinchtab-darwin-arm64, pinchtab-linux-amd64
fn get_native_binary_name() -> String {
    let os = if cfg!(target_os = "windows") {
        "windows"
    } else if cfg!(target_os = "macos") {
        "darwin"
    } else {
        "linux"
    };

    let arch = if cfg!(target_arch = "x86_64") {
        "amd64"
    } else if cfg!(target_arch = "aarch64") {
        "arm64"
    } else {
        "amd64" // fallback
    };

    if cfg!(windows) {
        format!("pinchtab-{}-{}.exe", os, arch)
    } else {
        format!("pinchtab-{}-{}", os, arch)
    }
}

/// Check if pinchtab is available on the system PATH.
fn which_pinchtab() -> Option<PathBuf> {
    let ext = if cfg!(windows) { ".exe" } else { "" };
    let name = format!("pinchtab{}", ext);
    std::env::var_os("PATH").and_then(|paths| {
        std::env::split_paths(&paths).find_map(|dir| {
            let full = dir.join(&name);
            if full.exists() {
                Some(full)
            } else {
                None
            }
        })
    })
}

/// Wait for the PinchTab /health endpoint to respond, with timeout.
/// PinchTab requires Bearer token auth on ALL endpoints, including /health.
async fn wait_for_health(
    state: Arc<Mutex<PinchTabState>>,
    port: u16,
    token: &str,
    timeout_secs: u64,
) {
    let client = reqwest::Client::new();
    let url = format!("http://127.0.0.1:{}/health", port);
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(timeout_secs);

    loop {
        if tokio::time::Instant::now() >= deadline {
            println!(
                "[BROWSER] Health check timed out after {}s. Browser features unavailable.",
                timeout_secs
            );
            let mut s = state.lock().await;
            s.ready = false;
            return;
        }

        let mut req = client.get(&url).timeout(std::time::Duration::from_secs(2));

        // Include auth token if available
        if !token.is_empty() {
            req = req.header("Authorization", format!("Bearer {}", token));
        }

        match req.send().await {
            Ok(resp) if resp.status().is_success() => {
                println!("[BROWSER] PinchTab is healthy and ready on port {}", port);
                let mut s = state.lock().await;
                s.ready = true;
                return;
            }
            Ok(resp) => {
                let status = resp.status();
                if status.as_u16() == 401 {
                    println!(
                        "[BROWSER] Health check got 401 Unauthorized - token mismatch. Retrying..."
                    );
                }
                tokio::time::sleep(std::time::Duration::from_millis(500)).await;
            }
            Err(_) => {
                tokio::time::sleep(std::time::Duration::from_millis(500)).await;
            }
        }
    }
}
