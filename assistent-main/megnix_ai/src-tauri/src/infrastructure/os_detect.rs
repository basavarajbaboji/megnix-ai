use once_cell::sync::Lazy;
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use std::env;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

// ==========================================
// Part 1: Device Detection (from device_info.rs)
// ==========================================

#[derive(Debug, Clone, serde::Serialize)]
pub struct DeviceInfo {
    pub os: String,
    pub arch: String,
    pub is_admin: bool,
    pub package_system: String,
}

pub fn detect_device() -> DeviceInfo {
    let os = env::consts::OS.to_string();
    let arch = match env::consts::ARCH {
        "x86_64" => "x64",
        "aarch64" => "arm64",
        "x86" => "x86",
        other => other,
    }
    .to_string();

    let is_admin = check_admin();
    let package_system = detect_package_system(&os).to_string();

    DeviceInfo {
        os,
        arch,
        is_admin,
        package_system,
    }
}

#[cfg(windows)]
fn check_admin() -> bool {
    use windows::Win32::UI::Shell::IsUserAnAdmin;
    unsafe { IsUserAnAdmin().as_bool() }
}

#[cfg(unix)]
fn check_admin() -> bool {
    unsafe { libc::geteuid() == 0 }
}

#[cfg(not(any(windows, unix)))]
fn check_admin() -> bool {
    false
}

fn detect_package_system(os: &str) -> &'static str {
    match os {
        "windows" => {
            if Path::new("C:\\Windows\\System32\\winget.exe").exists() {
                "winget"
            } else {
                "msi"
            }
        }
        "linux" => {
            if Path::new("/usr/bin/apt").exists() {
                "apt"
            } else if Path::new("/usr/bin/dnf").exists() {
                "rpm"
            } else if Path::new("/usr/bin/pacman").exists() {
                "pacman"
            } else {
                "unknown"
            }
        }
        "macos" => {
            if Path::new("/opt/homebrew/bin/brew").exists()
                || Path::new("/usr/local/bin/brew").exists()
            {
                "brew"
            } else {
                "pkg"
            }
        }
        _ => "unknown",
    }
}

// ==========================================
// Part 2: Proactive OS Context Monitoring (from os_context.rs)
// ==========================================

#[derive(Clone)]
pub struct AppContext {
    pub active_window: Arc<RwLock<String>>,
}

impl AppContext {
    pub fn new() -> Self {
        Self {
            active_window: Arc::new(RwLock::new("Unknown".to_string())),
        }
    }

    pub fn start_watcher(&self) {
        let active_win_ref = self.active_window.clone();
        thread::spawn(move || {
            println!("[WATCHER] Background OS monitor started");
            loop {
                let window_name = get_active_window_name();
                *active_win_ref.write() = window_name;
                thread::sleep(Duration::from_secs(1));
            }
        });
    }

    pub fn get_active_window(&self) -> String {
        self.active_window.read().clone()
    }
}

// ==========================================
// Part 3: Enhanced OS Scanning & UI Automation (from os_scanner.rs)
// ==========================================

static SCANNING_ENABLED: AtomicBool = AtomicBool::new(false);
static UI_ELEMENT_SCANNING_ENABLED: AtomicBool = AtomicBool::new(false);
static MIN_SCAN_INTERVAL_MS: AtomicU64 = AtomicU64::new(2000);
static LAST_SCAN_MS: AtomicU64 = AtomicU64::new(0);
static WINDOW_CHANGE_PENDING: AtomicBool = AtomicBool::new(false);
static PREV_WINDOW: Lazy<RwLock<String>> = Lazy::new(|| RwLock::new(String::new()));

pub fn enable_scanning() {
    SCANNING_ENABLED.store(true, Ordering::Relaxed);
    eprintln!("[OS_SCANNER] Scanning ENABLED");
}

pub fn disable_scanning() {
    SCANNING_ENABLED.store(false, Ordering::Relaxed);
    eprintln!("[OS_SCANNER] Scanning DISABLED");
}

pub fn is_scanning_enabled() -> bool {
    SCANNING_ENABLED.load(Ordering::Relaxed)
}

pub fn enable_ui_element_scanning() {
    UI_ELEMENT_SCANNING_ENABLED.store(true, Ordering::Relaxed);
    eprintln!("[OS_SCANNER] UI element scanning ENABLED");
}

pub fn disable_ui_element_scanning() {
    UI_ELEMENT_SCANNING_ENABLED.store(false, Ordering::Relaxed);
    eprintln!("[OS_SCANNER] UI element scanning DISABLED");
}

pub fn is_ui_element_scanning_enabled() -> bool {
    SCANNING_ENABLED.load(Ordering::Relaxed) && UI_ELEMENT_SCANNING_ENABLED.load(Ordering::Relaxed)
}

pub fn set_scan_interval(interval_ms: u64) {
    let clamped = interval_ms.max(500).min(60000);
    MIN_SCAN_INTERVAL_MS.store(clamped, Ordering::Relaxed);
    eprintln!("[OS_SCANNER] Scan interval set to {}ms", clamped);
}

pub fn get_scan_interval() -> u64 {
    MIN_SCAN_INTERVAL_MS.load(Ordering::Relaxed)
}

pub fn signal_window_change() {
    WINDOW_CHANGE_PENDING.store(true, Ordering::Relaxed);
}

pub const MAX_WINDOWS: usize = 20;
pub const MAX_ELEMENTS: usize = 50;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UiElementInfo {
    pub name: String,
    pub control_type: String,
    pub automation_id: String,
}

#[derive(Clone)]
pub struct EnhancedContext {
    pub active_window: Arc<RwLock<String>>,
    pub all_windows: Arc<RwLock<Vec<String>>>,
    pub ui_elements: Arc<RwLock<Vec<UiElementInfo>>>,
    pub last_scan_time: Arc<RwLock<Instant>>,
    pub scan_count: Arc<AtomicU64>,
}

impl EnhancedContext {
    pub fn new() -> Self {
        Self {
            active_window: Arc::new(RwLock::new("Unknown".to_string())),
            all_windows: Arc::new(RwLock::new(Vec::new())),
            ui_elements: Arc::new(RwLock::new(Vec::new())),
            last_scan_time: Arc::new(RwLock::new(Instant::now())),
            scan_count: Arc::new(AtomicU64::new(0)),
        }
    }

    pub fn is_stale(&self, threshold_secs: u64) -> bool {
        self.last_scan_time.read().elapsed() > Duration::from_secs(threshold_secs)
    }

    pub fn get_scan_count(&self) -> u64 {
        self.scan_count.load(Ordering::Relaxed)
    }
}

#[cfg(target_os = "windows")]
pub fn get_active_window_name() -> String {
    unsafe {
        use std::ffi::OsString;
        use std::os::windows::ffi::OsStringExt;
        use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowTextW};

        let hwnd = GetForegroundWindow();
        if hwnd.0 == 0 {
            return "Unknown".to_string();
        }

        let mut text: [u16; 512] = [0; 512];
        let len = GetWindowTextW(hwnd, &mut text);

        if len > 0 {
            OsString::from_wide(&text[..len as usize])
                .to_string_lossy()
                .to_string()
        } else {
            "Unknown".to_string()
        }
    }
}

#[cfg(not(target_os = "windows"))]
pub fn get_active_window_name() -> String {
    "Not supported on this OS".to_string()
}

#[cfg(target_os = "windows")]
pub fn get_open_windows() -> Vec<String> {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;
    use windows::Win32::Foundation::{BOOL, HWND, LPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowTextLengthW, GetWindowTextW, IsWindowVisible,
    };

    let mut windows: Vec<String> = Vec::new();

    unsafe extern "system" fn enum_callback(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let windows = &mut *(lparam.0 as *mut Vec<String>);

        if IsWindowVisible(hwnd).as_bool() {
            let len = GetWindowTextLengthW(hwnd);
            if len > 0 {
                let mut title: Vec<u16> = vec![0; (len + 1) as usize];
                let actual_len = GetWindowTextW(hwnd, &mut title);
                if actual_len > 0 {
                    let title_str = OsString::from_wide(&title[..actual_len as usize])
                        .to_string_lossy()
                        .to_string();

                    if !title_str.is_empty()
                        && title_str != "Program Manager"
                        && !title_str.starts_with("MSCTFIME")
                    {
                        windows.push(title_str);
                    }
                }
            }
        }
        BOOL(1)
    }

    unsafe {
        let lparam = LPARAM(&mut windows as *mut Vec<String> as isize);
        let _ = EnumWindows(Some(enum_callback), lparam);
    }

    windows
}

#[cfg(not(target_os = "windows"))]
pub fn get_open_windows() -> Vec<String> {
    vec!["Not supported on this OS".to_string()]
}

#[cfg(target_os = "windows")]
pub fn get_foreground_elements() -> Vec<UiElementInfo> {
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
    };
    use windows::Win32::UI::Accessibility::{
        CUIAutomation, IUIAutomation, TreeScope_Descendants, UIA_ButtonControlTypeId,
        UIA_EditControlTypeId, UIA_HyperlinkControlTypeId, UIA_MenuItemControlTypeId,
        UIA_TextControlTypeId,
    };
    use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

    let mut elements = Vec::new();

    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);

        let automation: Result<IUIAutomation, _> =
            CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER);

        let automation = match automation {
            Ok(a) => a,
            Err(_) => return elements,
        };

        let hwnd = GetForegroundWindow();
        if hwnd.0 == 0 {
            return elements;
        }

        let window_element = match automation.ElementFromHandle(hwnd) {
            Ok(e) => e,
            Err(_) => return elements,
        };

        let true_condition = match automation.CreateTrueCondition() {
            Ok(c) => c,
            Err(_) => return elements,
        };

        let found_elements = match window_element.FindAll(TreeScope_Descendants, &true_condition) {
            Ok(e) => e,
            Err(_) => return elements,
        };

        let count = found_elements.Length().unwrap_or(0);

        for i in 0..count.min(MAX_ELEMENTS as i32) {
            if let Ok(element) = found_elements.GetElement(i) {
                let control_type = match element.CurrentControlType() {
                    Ok(ct) => ct,
                    Err(_) => continue,
                };

                let type_name = match control_type {
                    id if id == UIA_ButtonControlTypeId => "Button",
                    id if id == UIA_EditControlTypeId => "Edit",
                    id if id == UIA_TextControlTypeId => "Text",
                    id if id == UIA_HyperlinkControlTypeId => "Link",
                    id if id == UIA_MenuItemControlTypeId => "MenuItem",
                    _ => continue,
                };

                let name = element
                    .CurrentName()
                    .map(|s| s.to_string())
                    .unwrap_or_default();

                let automation_id = element
                    .CurrentAutomationId()
                    .map(|s| s.to_string())
                    .unwrap_or_default();

                if !name.is_empty() {
                    elements.push(UiElementInfo {
                        name,
                        control_type: type_name.to_string(),
                        automation_id,
                    });
                }

                if elements.len() >= MAX_ELEMENTS {
                    break;
                }
            }
        }
    }

    elements
}

#[cfg(not(target_os = "windows"))]
pub fn get_foreground_elements() -> Vec<UiElementInfo> {
    Vec::new()
}

pub fn start_enhanced_watcher(context: EnhancedContext) {
    let active_ref = context.active_window.clone();
    let windows_ref = context.all_windows.clone();
    let elements_ref = context.ui_elements.clone();
    let time_ref = context.last_scan_time.clone();

    thread::spawn(move || {
        println!("[OS_SCANNER] Enhanced background watcher started");

        loop {
            let active_name = get_active_window_name();
            *active_ref.write() = active_name;

            let all_windows = get_open_windows();
            *windows_ref.write() = all_windows;

            let elements = get_foreground_elements();
            *elements_ref.write() = elements;

            *time_ref.write() = Instant::now();

            thread::sleep(Duration::from_secs(2));
        }
    });
}
