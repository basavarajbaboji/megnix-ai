use anyhow::Result;
use ed25519_dalek::{SigningKey, Signer};
use megnix_protocol::identity::{TrustRecord, NodeType, WorkspaceRole, TrustLevel, PermissionSet, LicenseTier};
use megnix_desktop::store::TrustStore;
use megnix_desktop::license::{verify_license_token, get_hardware_fingerprint, LicensePayload, SignedToken};
use megnix_desktop::qr::{get_local_ips, generate_qr_svg, generate_qr_svg_path};
use megnix_desktop::pairing::VerifyRequest;
use rusqlite::Connection;
use std::time::{SystemTime, UNIX_EPOCH};
use base64::{prelude::BASE64_STANDARD, Engine};
use axum::{body::Body, http::Request};
use tower::ServiceExt;
use std::sync::{Arc, RwLock};

fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{:02x}", b)).collect()
}

#[test]
fn test_trust_store_crud() -> Result<()> {
    let conn = Connection::open_in_memory()?;
    let store = TrustStore::new(conn)?;

    let record = TrustRecord {
        device_id: "test-device-id".to_string(),
        public_key: vec![1, 2, 3, 4],
        workspace_id: "workspace-123".to_string(),
        user_id: "user-123".to_string(),
        owner_id: "owner-123".to_string(),
        organization_id: "org-123".to_string(),
        node_type: NodeType::Mobile,
        role: WorkspaceRole::Member,
        trust_level: TrustLevel::Trusted,
        permissions: PermissionSet::full(),
        last_seen: 1000,
        trust_version: 1,
    };

    store.save_record(&record)?;

    let retrieved = store.get_record("test-device-id")?;
    assert!(retrieved.is_some());
    let r = retrieved.unwrap();
    assert_eq!(r.device_id, "test-device-id");
    assert_eq!(r.workspace_id, "workspace-123");
    assert_eq!(r.permissions.view_screen, true);

    let list = store.list_records()?;
    assert_eq!(list.len(), 1);

    assert_eq!(store.get_active_peer_count()?, 1);

    store.delete_record("test-device-id")?;
    assert_eq!(store.get_active_peer_count()?, 0);

    Ok(())
}

#[test]
fn test_license_verification_success() -> Result<()> {
    let priv_key = [1u8; 32];
    let signing_key = SigningKey::from_bytes(&priv_key);
    
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
    let hwid = get_hardware_fingerprint();

    let payload = LicensePayload {
        license_id: "megnix-PRO-12345".to_string(),
        device_id: hwid,
        issued_at: now,
        expires_at: now + 3600,
        parent_activation_id: None,
    };

    let payload_json = serde_json::to_string(&payload)?;
    let sig = signing_key.sign(payload_json.as_bytes());
    let sig_b64 = BASE64_STANDARD.encode(sig.to_bytes());

    let signed_token = SignedToken {
        payload,
        signature_b64: sig_b64,
    };

    let token_json = serde_json::to_string(&signed_token)?;

    let (verified_payload, tier, is_multi) = verify_license_token(&token_json)?;
    assert_eq!(verified_payload.license_id, "megnix-PRO-12345");
    assert_eq!(tier, LicenseTier::Pro);
    assert_eq!(is_multi, false);

    Ok(())
}

#[test]
fn test_qr_generation_and_ips() -> Result<()> {
    let ips = get_local_ips();
    assert!(!ips.is_empty());

    let svg = generate_qr_svg("http://localhost:9889")?;
    assert!(svg.contains("<svg"));
    assert!(svg.contains("</svg>"));

    let path = generate_qr_svg_path("http://localhost:9889")?;
    assert!(!path.is_empty());

    Ok(())
}

#[tokio::test]
async fn test_pairing_api_endpoints() -> Result<()> {
    let conn = Connection::open_in_memory()?;
    let store = TrustStore::new(conn)?;
    
    let portal = megnix_desktop::pairing::PairingPortal {
        challenge_token: Arc::new(RwLock::new(Some("challenge-123".to_string()))),
        trust_store: Arc::new(store),
        status_visited: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        expires_at: Arc::new(std::sync::atomic::AtomicU64::new(u64::MAX)),
        apk_path: Arc::new(RwLock::new(None)),
    };

    let app = megnix_desktop::pairing::create_router(portal);

    // Test GET /
    let response = app.clone()
        .oneshot(Request::builder().uri("/").body(Body::empty())?)
        .await?;
    assert_eq!(response.status(), http::StatusCode::OK);

    // Test GET /api/pairing/status
    let response = app.clone()
        .oneshot(Request::builder().uri("/api/pairing/status").body(Body::empty())?)
        .await?;
    assert_eq!(response.status(), http::StatusCode::OK);

    // Test POST /api/pairing/verify
    let client_signing_key = SigningKey::from_bytes(&[2u8; 32]);
    let client_pub_key = client_signing_key.verifying_key();
    let client_pub_hex = to_hex(&client_pub_key.to_bytes());
    let challenge = "challenge-123";
    let sig = client_signing_key.sign(challenge.as_bytes());
    let sig_hex = to_hex(&sig.to_bytes());

    let verify_req = VerifyRequest {
        client_device_id: "client-device-456".to_string(),
        client_public_key_hex: client_pub_hex,
        client_user_id: "user-111".to_string(),
        client_node_type: NodeType::Mobile,
        client_role: WorkspaceRole::Member,
        workspace_id: "workspace-123".to_string(),
        owner_id: "owner-123".to_string(),
        organization_id: "org-123".to_string(),
        signature_hex: sig_hex,
        challenge_token: challenge.to_string(),
        capabilities: megnix_protocol::capabilities::DeviceCapabilities::mobile(),
    };

    let req_body = serde_json::to_string(&verify_req)?;
    let response = app.clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/pairing/verify")
                .header("content-type", "application/json")
                .body(Body::from(req_body))?
        )
        .await?;
    
    assert_eq!(response.status(), http::StatusCode::OK);

    Ok(())
}

#[test]
fn test_input_simulation_and_permission_gates() -> Result<()> {
    use megnix_desktop::inputs::{InputEvent, MouseButton, TouchPhase};
    use megnix_desktop::simulator::simulate_input;

    let full_permissions = PermissionSet::full();
    let no_permissions = PermissionSet::none();

    let mouse_event = InputEvent::MouseMove {
        x_ratio: 0.5,
        y_ratio: 0.5,
    };

    let key_event = InputEvent::Keyboard {
        key_code: 0x41, // 'A' key
        is_down: true,
    };

    let click_event = InputEvent::MouseClick {
        button: MouseButton::Left,
        is_down: true,
    };

    let touch_event = InputEvent::Touch {
        id: 1,
        phase: TouchPhase::Move,
        x_ratio: 0.2,
        y_ratio: 0.8,
    };

    // 1. Full permissions - should succeed (return Ok)
    let res = simulate_input(&mouse_event, &full_permissions);
    assert!(res.is_ok());

    let res = simulate_input(&key_event, &full_permissions);
    assert!(res.is_ok());

    let res = simulate_input(&click_event, &full_permissions);
    assert!(res.is_ok());

    let res = simulate_input(&touch_event, &full_permissions);
    assert!(res.is_ok());

    // 2. Denied permissions - should fail (return Err)
    let res = simulate_input(&mouse_event, &no_permissions);
    assert!(res.is_err());
    assert!(res.unwrap_err().to_string().contains("permission 'control_mouse' is denied"));

    let res = simulate_input(&key_event, &no_permissions);
    assert!(res.is_err());
    assert!(res.unwrap_err().to_string().contains("permission 'control_keyboard' is denied"));

    let res = simulate_input(&click_event, &no_permissions);
    assert!(res.is_err());
    assert!(res.unwrap_err().to_string().contains("permission 'control_mouse' is denied"));

    let res = simulate_input(&touch_event, &no_permissions);
    assert!(res.is_err());
    assert!(res.unwrap_err().to_string().contains("permission 'control_mouse' is denied"));

    Ok(())
}

#[test]
fn test_clipboard_integration_sync() -> Result<()> {
    use megnix_desktop::clipboard::{get_clipboard_text, set_clipboard_text};
    set_clipboard_text("megnix Desktop Clipboard Sync Integration")?;
    let text = get_clipboard_text()?;
    assert_eq!(text, "megnix Desktop Clipboard Sync Integration");
    Ok(())
}

#[test]
fn test_audit_log_hash_chain_integration() -> Result<()> {
    use megnix_desktop::audit::AuditStore;
    let conn = rusqlite::Connection::open_in_memory()?;
    let store = AuditStore::new(conn)?;

    store.append_event("node-1", "node_paired", "Device 1 paired")?;
    store.append_event("node-2", "permission_changed", "Granted remote view")?;

    assert!(store.verify_chain()?);

    let events = store.search_events(None)?;
    assert_eq!(events.len(), 2);

    Ok(())
}
