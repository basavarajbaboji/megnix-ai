// src-tauri/tests/webdom_verify.rs
use megnix_ai_lib::browser::manager::BrowserManager;
use megnix_ai_lib::browser::pinchtab::{AXElement, FilteredSnapshot, PinchTabClient};

#[tokio::test]
async fn test_pinchtab_vision_formatter() {
    let mock_snapshot = FilteredSnapshot {
        url: "https://example.com".to_string(),
        title: "Example Domain".to_string(),
        elements: vec![
            AXElement {
                ref_id: "e0".to_string(),
                role: "link".to_string(),
                name: "More information...".to_string(),
                value: "".to_string(),
                focused: false,
                description: "Link to IANA pages".to_string(),
            },
            AXElement {
                ref_id: "e1".to_string(),
                role: "button".to_string(),
                name: "Accept Cookies".to_string(),
                value: "".to_string(),
                focused: true,
                description: "".to_string(),
            },
        ],
        total_raw: 15,
    };

    let formatted = PinchTabClient::format_snapshot_for_llm(&mock_snapshot);

    // Verify vision formatting
    assert!(formatted.contains("Example Domain"), "Missing title");
    assert!(formatted.contains("https://example.com"), "Missing URL");
    assert!(
        formatted.contains("[e0] link \"More information...\" (Link to IANA pages)"),
        "Missing e0"
    );
    assert!(
        formatted.contains("[e1] button \"Accept Cookies\" [FOCUSED]"),
        "Missing focused element e1"
    );

    println!("[TEST] PinchTab Vision formatting test PASSED.");
}

#[tokio::test]
async fn test_browser_manager_instantiation() {
    let config = megnix_ai_lib::config::BrowserConfig::default();
    let manager = BrowserManager::new(config);
    let state = manager.state.lock().await;
    assert_eq!(state.port, 9867, "Port should default to 9867");
    println!("[TEST] BrowserManager instantiation test PASSED.");
}
