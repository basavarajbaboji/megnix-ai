// src-tauri/src/network_policy.rs
// Network Policy & Domain Filtering

/// Blacklist of known malicious or unwanted domains.
/// SECURITY: This provides a baseline layer of protection while allowing standard web use.
pub const MALICIOUS_DOMAINS: &[&str] = &[
    "phish",
    "malware",
    "evil",
    "attack",
    "exploit",
    "bit.ly/malicious",
    "danger",
];

/// Checks if navigation to a specific URL is permitted (Safe but not Malicious).
pub fn is_domain_trusted(url_str: &str) -> bool {
    let host = url::Url::parse(url_str)
        .ok()
        .and_then(|u| u.host_str().map(String::from))
        .unwrap_or_else(|| {
            url_str
                .strip_prefix("https://")
                .or_else(|| url_str.strip_prefix("http://"))
                .unwrap_or(url_str)
                .split('/')
                .next()
                .unwrap_or("")
                .to_lowercase()
        });

    for &blocked in MALICIOUS_DOMAINS {
        if host == blocked || host.ends_with(&format!(".{}", blocked)) {
            eprintln!("[SECURITY] Blocked malicious domain match: {}", blocked);
            return false;
        }
    }

    true
}
