use sha2::{Digest, Sha256};
use winreg::enums::*;
use winreg::RegKey;

/// Generates a stable hardware fingerprint securely via Windows Registry.
/// Uses MachineGuid and CPU info to build a stable identity, bypassing brittle WMI COM issues.
pub fn get_hardware_fingerprint() -> String {
    let mut parts = Vec::new();
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);

    // 1. Machine GUID (Extremely stable Windows install identity)
    if let Ok(crypto_key) = hklm.open_subkey("SOFTWARE\\Microsoft\\Cryptography") {
        if let Ok(guid) = crypto_key.get_value::<String, _>("MachineGuid") {
            let s = guid.trim();
            if !s.is_empty() {
                parts.push(s.to_string());
            }
        }
    }

    // 2. CPU Identifier
    if let Ok(cpu_key) = hklm.open_subkey("HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0") {
        if let Ok(cpu_name) = cpu_key.get_value::<String, _>("ProcessorNameString") {
            let s = cpu_name.trim();
            if !s.is_empty() {
                parts.push(s.to_string());
            }
        }
        if let Ok(cpu_id) = cpu_key.get_value::<String, _>("Identifier") {
            let s = cpu_id.trim();
            if !s.is_empty() {
                parts.push(s.to_string());
            }
        }
    }

    // 3. BaseBoard via Registry
    if let Ok(bios_key) = hklm.open_subkey("HARDWARE\\DESCRIPTION\\System\\BIOS") {
        if let Ok(baseboard) = bios_key.get_value::<String, _>("BaseBoardProduct") {
            let s = baseboard.trim();
            if !s.is_empty() && s != "To Be Filled By O.E.M." {
                parts.push(s.to_string());
            }
        }
    }

    if parts.is_empty() {
        parts.push("FALLBACK_UNKNOWN_DEVICE".to_string());
    }

    let raw_hwid = parts.join("-");

    // Hash it to preserve privacy
    let mut hasher = Sha256::new();
    hasher.update(raw_hwid.as_bytes());
    let result = hasher.finalize();

    format!("{:x}", result)
}

/// Returns the device nickname (Windows hostname) for operational logs.
pub fn get_device_nickname() -> String {
    hostname::get()
        .map(|h| h.to_string_lossy().to_string())
        .unwrap_or_else(|_| "Unknown PC".to_string())
}
