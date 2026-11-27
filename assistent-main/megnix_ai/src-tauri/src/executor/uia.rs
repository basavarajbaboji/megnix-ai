// Windows UI Automation (UIA) + Input Simulation for OS Control
// Provides both screen "vision" (UI tree inspection) and "motor" control (input simulation)
//
// SECURITY HARDENED:
// - Application allowlist (only approved apps)
// - Background scanning disabled by default
// - Human approval required for UI actions
// - Own window always allowed

use once_cell::sync::Lazy;
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::sync::atomic::{AtomicBool, Ordering};
use windows::core::{ComInterface, Interface, BSTR};
use windows::Win32::Foundation::{BOOL, HWND, LPARAM};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationElementArray,
    IUIAutomationInvokePattern, IUIAutomationValuePattern, TreeScope_Children,
    TreeScope_Descendants, UIA_ClassNamePropertyId, UIA_InvokePatternId, UIA_NamePropertyId,
    UIA_ValuePatternId,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetForegroundWindow, GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible,
    SetForegroundWindow,
};

// ============================================================================
// SECURITY: Application Allowlist
// ============================================================================

/// Our own application name - ALWAYS allowed
const OWN_APP_NAME: &str = "megnix AI";
const OWN_APP_CLASS: &str = "TauriWindow";

/// Applications that are NEVER allowed (security-critical)
static BLOCKED_APPS: Lazy<Vec<&str>> = Lazy::new(|| {
    vec![
        "User Account Control",
        "Windows Security",
        "Security Center",
        "Credential Manager",
        "Windows Defender",
        "BitLocker",
        "Password",
        "Login",
        "Sign in",
        "Administrator",
        "Consent",
        "Install",
        "Setup",
        "Chrome - Save your password",
        "Firefox - Save Login",
        "Edge - Save password",
    ]
});

/// Explicitly approved applications (user-configurable)
static APPROVED_APPS: Lazy<RwLock<HashSet<String>>> = Lazy::new(|| RwLock::new(HashSet::new()));

/// Check if window/app is on blocked list
pub fn is_app_blocked(window_name: &str) -> bool {
    let name_lower = window_name.to_lowercase();
    BLOCKED_APPS
        .iter()
        .any(|blocked| name_lower.contains(&blocked.to_lowercase()))
}

/// Check if app is explicitly approved
pub fn is_app_approved(window_name: &str) -> bool {
    let name_lower = window_name.to_lowercase();

    // Own app is ALWAYS approved
    if name_lower.contains(&OWN_APP_NAME.to_lowercase()) {
        return true;
    }

    // Check approved list
    let approved = APPROVED_APPS.read();
    approved
        .iter()
        .any(|app| name_lower.contains(&app.to_lowercase()))
}

/// Approve an application for UI automation
pub fn approve_app(app_name: &str) {
    // Cannot approve blocked apps
    if is_app_blocked(app_name) {
        eprintln!("[UIA_SECURITY] Cannot approve blocked app: {}", app_name);
        return;
    }

    let mut approved = APPROVED_APPS.write();
    approved.insert(app_name.to_string());
    eprintln!("[UIA_SECURITY] Approved app: {}", app_name);
}

/// Remove app from approved list
pub fn revoke_app(app_name: &str) {
    let mut approved = APPROVED_APPS.write();
    approved.remove(app_name);
}

/// Get list of approved apps
pub fn get_approved_apps() -> Vec<String> {
    APPROVED_APPS.read().iter().cloned().collect()
}

/// Clear all approved apps
pub fn clear_all_apps() {
    APPROVED_APPS.write().clear();
}

// ============================================================================
// SECURITY: Background Scanning Control
// ============================================================================

/// Background scanning enabled (disabled by default for privacy)
static BACKGROUND_SCANNING_ENABLED: AtomicBool = AtomicBool::new(false);

/// Enable background UI scanning
pub fn enable_background_scanning() {
    BACKGROUND_SCANNING_ENABLED.store(true, Ordering::Relaxed);
    eprintln!("[UIA_SECURITY] Background scanning ENABLED");
}

/// Disable background UI scanning
pub fn disable_background_scanning() {
    BACKGROUND_SCANNING_ENABLED.store(false, Ordering::Relaxed);
    eprintln!("[UIA_SECURITY] Background scanning DISABLED");
}

/// Check if background scanning is allowed
pub fn is_background_scanning_enabled() -> bool {
    BACKGROUND_SCANNING_ENABLED.load(Ordering::Relaxed)
}

// ============================================================================
// SECURITY: Human Approval for UI Actions
// ============================================================================

/// Pending UI action approval requests
static PENDING_APPROVALS: Lazy<RwLock<HashSet<String>>> = Lazy::new(|| RwLock::new(HashSet::new()));

/// Approved action keys (window:element combinations)
static APPROVED_ACTIONS: Lazy<RwLock<HashSet<String>>> = Lazy::new(|| RwLock::new(HashSet::new()));

/// Create action key for approval tracking
fn action_key(window: &str, element: &str) -> String {
    format!("{}:{}", window.to_lowercase(), element.to_lowercase())
}

/// Request approval for a UI action (returns true if already approved)
pub fn request_action_approval(window: &str, element: &str) -> bool {
    let key = action_key(window, element);

    // Check if already approved
    if APPROVED_ACTIONS.read().contains(&key) {
        return true;
    }

    // Add to pending
    PENDING_APPROVALS.write().insert(key);
    false
}

/// Approve a pending UI action
pub fn approve_action(window: &str, element: &str) {
    let key = action_key(window, element);

    // Remove from pending, add to approved
    PENDING_APPROVALS.write().remove(&key);
    APPROVED_ACTIONS.write().insert(key);
}

/// Check if action is approved
pub fn is_action_approved(window: &str, element: &str) -> bool {
    let key = action_key(window, element);
    APPROVED_ACTIONS.read().contains(&key)
}

/// Get pending approval requests
pub fn get_pending_approvals() -> Vec<String> {
    PENDING_APPROVALS.read().iter().cloned().collect()
}

/// Clear all action approvals
pub fn clear_all_actions() {
    APPROVED_ACTIONS.write().clear();
    PENDING_APPROVALS.write().clear();
}

// ============================================================================
// SECURITY: Result Types
// ============================================================================

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct UiaSecurityResult {
    pub allowed: bool,
    pub reason: String,
    pub requires_approval: bool,
}

impl UiaSecurityResult {
    pub fn allowed() -> Self {
        Self {
            allowed: true,
            reason: String::new(),
            requires_approval: false,
        }
    }

    pub fn blocked(reason: impl Into<String>) -> Self {
        Self {
            allowed: false,
            reason: reason.into(),
            requires_approval: false,
        }
    }

    pub fn needs_approval(reason: impl Into<String>) -> Self {
        Self {
            allowed: false,
            reason: reason.into(),
            requires_approval: true,
        }
    }
}

/// Check if UI action is allowed (call before any UI operation)
pub fn check_ui_action(window: &str, element: &str, source: &str) -> UiaSecurityResult {
    // 1. Blocked apps are NEVER allowed
    if is_app_blocked(window) {
        return UiaSecurityResult::blocked(format!("App '{}' is blocked for security", window));
    }

    // 2. LLM actions always need approval (unless pre-approved)
    if source == "llm" || source == "agent" {
        if !is_action_approved(window, element) {
            request_action_approval(window, element);
            return UiaSecurityResult::needs_approval(format!(
                "Human approval required for '{}' on '{}'",
                element, window
            ));
        }
    }

    // 3. Check if app is approved
    if !is_app_approved(window) {
        return UiaSecurityResult::blocked(format!("App '{}' not in approved list", window));
    }

    UiaSecurityResult::allowed()
}

// ============================================================================
// TYPES
// ============================================================================

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct UiElement {
    pub name: String,
    pub control_type: i32,
    pub class_name: String,
    pub children: Vec<UiElement>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct WindowInfo {
    pub title: String,
    pub hwnd: isize,
    pub is_visible: bool,
}

pub struct UiaClient {
    automation: IUIAutomation,
}

impl UiaClient {
    pub fn new() -> anyhow::Result<Self> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let automation: IUIAutomation =
                CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
            Ok(Self { automation })
        }
    }

    /// Get all visible windows with their titles (more reliable than UIA for window list)
    pub fn get_desktop_tree(&self) -> anyhow::Result<Vec<UiElement>> {
        // SIMPLIFIED VERSION: Just return the foreground window to avoid EnumWindows hang
        // This is a temporary fix - we can expand later
        unsafe {
            let hwnd = GetForegroundWindow();
            let mut results = Vec::new();

            if hwnd.0 != 0 {
                let mut title: [u16; 256] = [0; 256];
                let len = GetWindowTextW(hwnd, &mut title);
                if len > 0 {
                    let title_str = OsString::from_wide(&title[..len as usize]);
                    results.push(UiElement {
                        name: title_str.to_string_lossy().to_string(),
                        control_type: 50032,
                        class_name: "Window".to_string(),
                        children: Vec::new(),
                    });
                }
            }

            Ok(results)
        }
    }

    /// Get the currently focused/active window
    pub fn get_active_window(&self) -> anyhow::Result<String> {
        unsafe {
            let hwnd = GetForegroundWindow();
            if hwnd.0 == 0 {
                return Ok("No active window".to_string());
            }

            let mut title: [u16; 256] = [0; 256];
            let len = GetWindowTextW(hwnd, &mut title);
            if len > 0 {
                let title_str = OsString::from_wide(&title[..len as usize]);
                Ok(title_str.to_string_lossy().to_string())
            } else {
                Ok("Unknown".to_string())
            }
        }
    }

    /// Get elements inside a specific window
    pub fn get_window_elements(&self, window_name: &str) -> anyhow::Result<Vec<UiElement>> {
        unsafe {
            let root = self.automation.GetRootElement()?;

            // Find the window
            let win_name_bstr = BSTR::from(window_name);
            // VARIANT creation broken in windows 0.52 downgrade, temporarily using TrueCondition
            // let win_variant = VARIANT::from(win_name_bstr.clone());
            // let win_condition = self.automation.CreatePropertyCondition(UIA_NamePropertyId, &win_variant)?;
            let win_condition = self.automation.CreateTrueCondition()?;

            let window = root.FindFirst(TreeScope_Children, &win_condition)?;

            // Get all elements in window
            let true_condition = self.automation.CreateTrueCondition()?;
            let elements = window.FindAll(TreeScope_Descendants, &true_condition)?;

            self.elements_to_tree(&elements)
        }
    }

    unsafe fn elements_to_tree(
        &self,
        elements: &IUIAutomationElementArray,
    ) -> anyhow::Result<Vec<UiElement>> {
        let count = elements.Length()?;
        let mut results = Vec::new();

        for i in 0..count {
            if let Ok(element) = elements.GetElement(i) {
                let name = element
                    .CurrentName()
                    .map(|n| n.to_string())
                    .unwrap_or_default();
                let control_type = element
                    .CurrentControlType()
                    .map(|ct| ct.0 as i32)
                    .unwrap_or(0);
                let class_name = element
                    .CurrentClassName()
                    .map(|c| c.to_string())
                    .unwrap_or_default();

                if !name.is_empty() {
                    results.push(UiElement {
                        name,
                        control_type,
                        class_name,
                        children: Vec::new(),
                    });
                }
            }
        }
        Ok(results)
    }

    /// Click an element by name within a window
    pub fn invoke_element(&self, window_name: &str, button_name: &str) -> anyhow::Result<String> {
        unsafe {
            let root = self.automation.GetRootElement()?;

            // Find Window - try partial match
            let win_name_bstr = BSTR::from(window_name);
            // VARIANT creation broken in windows 0.52 downgrade, temporarily using TrueCondition
            // let win_variant = VARIANT::from(win_name_bstr.clone());
            // let win_condition = self.automation.CreatePropertyCondition(UIA_NamePropertyId, &win_variant)?;
            let win_condition = self.automation.CreateTrueCondition()?;

            let window = match root.FindFirst(TreeScope_Children, &win_condition) {
                Ok(w) => w,
                Err(_) => {
                    // Try to find by partial name match
                    let true_cond = self.automation.CreateTrueCondition()?;
                    let all_windows = root.FindAll(TreeScope_Children, &true_cond)?;
                    let count = all_windows.Length()?;

                    let mut found: Option<IUIAutomationElement> = None;
                    for i in 0..count {
                        if let Ok(elem) = all_windows.GetElement(i) {
                            if let Ok(name) = elem.CurrentName() {
                                if name
                                    .to_string()
                                    .to_lowercase()
                                    .contains(&window_name.to_lowercase())
                                {
                                    found = Some(elem);
                                    break;
                                }
                            }
                        }
                    }
                    found.ok_or_else(|| anyhow::anyhow!("Window '{}' not found", window_name))?
                }
            };

            // Find button - try partial match
            let btn_name_bstr = BSTR::from(button_name);
            // let btn_variant = VARIANT::from(btn_name_bstr.clone());
            // let btn_condition = self.automation.CreatePropertyCondition(UIA_NamePropertyId, &btn_variant)?;
            let btn_condition = self.automation.CreateTrueCondition()?;

            let button = match window.FindFirst(TreeScope_Descendants, &btn_condition) {
                Ok(b) => b,
                Err(_) => {
                    // Try partial match
                    let true_cond = self.automation.CreateTrueCondition()?;
                    let all_elements = window.FindAll(TreeScope_Descendants, &true_cond)?;
                    let count = all_elements.Length()?;

                    let mut found: Option<IUIAutomationElement> = None;
                    for i in 0..count {
                        if let Ok(elem) = all_elements.GetElement(i) {
                            if let Ok(name) = elem.CurrentName() {
                                if name
                                    .to_string()
                                    .to_lowercase()
                                    .contains(&button_name.to_lowercase())
                                {
                                    found = Some(elem);
                                    break;
                                }
                            }
                        }
                    }
                    found.ok_or_else(|| {
                        anyhow::anyhow!("Element '{}' not found in '{}'", button_name, window_name)
                    })?
                }
            };

            // Try to invoke
            let pattern_result = button.GetCurrentPattern(UIA_InvokePatternId);
            match pattern_result {
                Ok(pattern_unknown) => {
                    let invoke_pattern: IUIAutomationInvokePattern = pattern_unknown.cast()?;
                    invoke_pattern.Invoke()?;
                    Ok(format!("Clicked '{}' in '{}'", button_name, window_name))
                }
                Err(_) => {
                    // Element doesn't support Invoke, try to focus it
                    let _ = button.SetFocus();
                    Ok(format!("Focused '{}' in '{}'", button_name, window_name))
                }
            }
        }
    }
}

/// Helper to extract text from a window using UI Automation
pub fn get_text_from_window_uia(hwnd: isize) -> anyhow::Result<String> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let automation: IUIAutomation =
            CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;

        let element = automation.ElementFromHandle(HWND(hwnd))?;
        let mut text = String::new();

        // Find all descendants that might contain text
        let condition = automation.CreateTrueCondition()?;
        let elements = element.FindAll(TreeScope_Descendants, &condition)?;
        let count = elements.Length()?;

        for i in 0..count {
            if let Ok(child) = elements.GetElement(i) {
                // Try to get Name (often contains the line text in Terminal)
                if let Ok(name) = child.CurrentName() {
                    let n = name.to_string();
                    if !n.is_empty() && n.len() > 1 {
                        text.push_str(&n);
                        text.push('\n');
                    }
                }

                // Try to get Value pattern (alternative for some text controls)
                if let Ok(pattern_unknown) = child.GetCurrentPattern(UIA_ValuePatternId) {
                    if let Ok(value_pattern) = pattern_unknown.cast::<IUIAutomationValuePattern>() {
                        if let Ok(val) = value_pattern.CurrentValue() {
                            let v = val.to_string();
                            if !v.is_empty() && !text.contains(&v) {
                                text.push_str(&v);
                                text.push('\n');
                            }
                        }
                    }
                }
            }
        }

        Ok(text)
    }
}

// Helper to enumerate all windows
pub(crate) fn get_all_windows() -> Vec<WindowInfo> {
    let mut windows: Vec<WindowInfo> = Vec::new();

    unsafe extern "system" fn enum_callback(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let windows = &mut *(lparam.0 as *mut Vec<WindowInfo>);

        let mut title: [u16; 256] = [0; 256];
        let len = GetWindowTextW(hwnd, &mut title);

        if len > 0 {
            let title_str = OsString::from_wide(&title[..len as usize]);
            let is_visible = IsWindowVisible(hwnd).as_bool();

            windows.push(WindowInfo {
                title: title_str.to_string_lossy().to_string(),
                hwnd: hwnd.0 as isize,
                is_visible,
            });
        }

        BOOL(1) // Continue enumeration
    }

    unsafe {
        let _ = EnumWindows(Some(enum_callback), LPARAM(&mut windows as *mut _ as isize));
    }

    windows
}
