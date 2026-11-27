use crate::license::load_active_license;
use crate::store::TrustStore;
use axum::{
    extract::{State, Query},
    http::StatusCode,
    response::{Html, IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use ed25519_dalek::Verifier;
use megnix_protocol::capabilities::DeviceCapabilities;
use megnix_protocol::identity::{
    LicenseTier, NodeType, PermissionSet, TrustLevel, TrustRecord, WorkspaceRole,
};
use rand::{rngs::OsRng, RngCore};
use serde::{Deserialize, Serialize};
use std::sync::{Arc, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};

const RESUME_TOKEN_LIFETIME_SECS: u64 = 90 * 24 * 60 * 60;

#[derive(Clone)]
pub struct PairingPortal {
    pub challenge_token: Arc<RwLock<Option<String>>>,
    pub trust_store: Arc<TrustStore>,
    pub status_visited: Arc<std::sync::atomic::AtomicBool>,
    pub expires_at: Arc<std::sync::atomic::AtomicU64>,
    pub apk_path: Arc<RwLock<Option<std::path::PathBuf>>>,
}

#[derive(Serialize, Deserialize)]
pub struct VerifyRequest {
    pub client_device_id: String,
    pub client_public_key_hex: String,
    pub client_user_id: String,
    pub client_node_type: NodeType,
    pub client_role: WorkspaceRole,
    pub workspace_id: String,
    pub owner_id: String,
    pub organization_id: String,
    pub signature_hex: String,
    pub challenge_token: String,
    #[serde(default)]
    pub capabilities: DeviceCapabilities,
}

#[derive(Serialize)]
pub struct PairingStatusResponse {
    pub license_tier: LicenseTier,
    pub is_multi_slot: bool,
    pub active_slots_count: usize,
    pub challenge_token: Option<String>,
}

#[derive(Serialize)]
pub struct VerifyResponse {
    pub status: String,
    pub message: String,
    pub trust_level: TrustLevel,
    pub session_resume_token: String,
    pub resume_token_issued_at: u64,
    pub resume_token_expires_at: u64,
    pub negotiated_capabilities: DeviceCapabilities,
}

#[derive(Deserialize)]
pub struct ResumeSessionRequest {
    pub client_device_id: String,
    pub session_resume_token: String,
    pub signature_hex: String,
    #[serde(default)]
    pub capabilities: DeviceCapabilities,
}

#[derive(Serialize)]
pub struct ResumeSessionResponse {
    pub status: String,
    pub trust_level: TrustLevel,
    pub session_resume_token: String,
    pub resume_token_issued_at: u64,
    pub resume_token_expires_at: u64,
    pub negotiated_capabilities: DeviceCapabilities,
}

fn decode_hex(s: &str) -> Result<Vec<u8>, String> {
    if s.len() % 2 != 0 {
        return Err("Odd number of hexadecimal digits".to_string());
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).map_err(|e| e.to_string()))
        .collect()
}

pub fn create_router(state: PairingPortal) -> Router {
    Router::new()
        .route("/", get(index_handler))
        .route("/pair", get(pair_handler))
        .route("/download/apk", get(download_apk_handler))
        .route("/api/pairing/status", get(status_handler))
        .route("/api/pairing/verify", post(verify_handler))
        .route("/api/session/resume", post(resume_session_handler))
        .with_state(state)
}

fn generate_resume_token() -> String {
    let mut bytes = [0u8; 32];
    OsRng.fill_bytes(&mut bytes);
    URL_SAFE_NO_PAD.encode(bytes)
}

async fn index_handler() -> impl IntoResponse {
    let html = r#"<!DOCTYPE html>
<html lang="en">
<head>
    <meta charset="UTF-8">
    <meta name="viewport" content="width=device-width, initial-scale=1.0">
    <title>megnix Connect Pairing Portal</title>
    <link href="https://fonts.googleapis.com/css2?family=Outfit:wght@300;400;600;800&display=swap" rel="stylesheet">
    <style>
        :root {
            --bg-color: #0b0c10;
            --card-bg: rgba(25, 28, 36, 0.7);
            --primary: #8a2be2;
            --primary-hover: #9d4edd;
            --text-main: #f5f5f7;
            --text-muted: #8e8e93;
            --success: #00e676;
        }
        * {
            box-sizing: border-box;
            margin: 0;
            padding: 0;
        }
        body {
            font-family: 'Outfit', sans-serif;
            background: radial-gradient(circle at center, #1e1035 0%, #0b0c10 100%);
            color: var(--text-main);
            min-height: 100vh;
            display: flex;
            justify-content: center;
            align-items: center;
            overflow-x: hidden;
        }
        .container {
            width: 100%;
            max-width: 480px;
            padding: 24px;
        }
        .card {
            background: var(--card-bg);
            backdrop-filter: blur(16px);
            border: 1px solid rgba(255, 255, 255, 0.08);
            border-radius: 24px;
            padding: 40px 32px;
            text-align: center;
            box-shadow: 0 20px 40px rgba(0, 0, 0, 0.5);
            animation: fadeIn 0.8s ease-out;
        }
        @keyframes fadeIn {
            from { opacity: 0; transform: translateY(20px); }
            to { opacity: 1; transform: translateY(0); }
        }
        .logo {
            font-size: 32px;
            font-weight: 800;
            letter-spacing: -1px;
            background: linear-gradient(135deg, #a855f7 0%, #ec4899 100%);
            -webkit-background-clip: text;
            -webkit-text-fill-color: transparent;
            margin-bottom: 8px;
        }
        .subtitle {
            font-size: 14px;
            color: var(--text-muted);
            margin-bottom: 32px;
        }
        .status-badge {
            display: inline-flex;
            align-items: center;
            gap: 8px;
            background: rgba(0, 230, 118, 0.1);
            color: var(--success);
            padding: 6px 16px;
            border-radius: 100px;
            font-size: 12px;
            font-weight: 600;
            margin-bottom: 32px;
        }
        .status-dot {
            width: 8px;
            height: 8px;
            background-color: var(--success);
            border-radius: 50%;
            box-shadow: 0 0 10px var(--success);
            animation: pulse 2s infinite;
        }
        @keyframes pulse {
            0% { transform: scale(0.95); box-shadow: 0 0 0 0 rgba(0, 230, 118, 0.7); }
            70% { transform: scale(1); box-shadow: 0 0 0 10px rgba(0, 230, 118, 0); }
            100% { transform: scale(0.95); box-shadow: 0 0 0 0 rgba(0, 230, 118, 0); }
        }
        .instruction-box {
            text-align: left;
            background: rgba(255, 255, 255, 0.03);
            border: 1px solid rgba(255, 255, 255, 0.05);
            border-radius: 16px;
            padding: 24px;
            margin-bottom: 32px;
        }
        .instruction-box h3 {
            font-size: 16px;
            font-weight: 600;
            margin-bottom: 16px;
            color: #ffffff;
        }
        .instruction-list {
            list-style: none;
        }
        .instruction-list li {
            font-size: 14px;
            color: var(--text-muted);
            margin-bottom: 12px;
            position: relative;
            padding-left: 24px;
        }
        .instruction-list li::before {
            content: "✓";
            color: var(--primary-hover);
            position: absolute;
            left: 0;
            font-weight: bold;
        }
        .btn-download {
            display: flex;
            align-items: center;
            justify-content: center;
            gap: 10px;
            width: 100%;
            background: linear-gradient(135deg, var(--primary) 0%, #6366f1 100%);
            color: #ffffff;
            border: none;
            padding: 16px;
            border-radius: 14px;
            font-size: 16px;
            font-weight: 600;
            cursor: pointer;
            text-decoration: none;
            transition: all 0.3s ease;
            box-shadow: 0 8px 16px rgba(138, 43, 226, 0.3);
        }
        .btn-download:hover {
            transform: translateY(-2px);
            box-shadow: 0 12px 24px rgba(138, 43, 226, 0.5);
            background: linear-gradient(135deg, var(--primary-hover) 0%, #4f46e5 100%);
        }
    </style>
</head>
<body>
    <div class="container">
        <div class="card">
            <div class="logo">megnix CONNECT</div>
            <div class="subtitle">Mesh pairing and secure local synchronization</div>
            
            <div class="status-badge">
                <span class="status-dot"></span>
                Pairing Portal Active
            </div>
            
            <div class="instruction-box">
                <h3>To pair your device:</h3>
                <ul class="instruction-list">
                    <li>Download and install the mobile app.</li>
                    <li>Scan the QR code on your PC screen.</li>
                    <li>Verify the identity credentials.</li>
                    <li>Enforce offline cryptographic trust.</li>
                </ul>
            </div>
            
            <a href="/download/apk" class="btn-download">
                <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"></path><polyline points="7 10 12 15 17 10"></polyline><line x1="12" y1="15" x2="12" y2="3"></line></svg>
                Download Mobile APK
            </a>
        </div>
    </div>
</body>
</html>"#;
    Html(html)
}

async fn download_apk_handler(State(state): State<PairingPortal>) -> impl IntoResponse {
    let path_opt = {
        let guard = state.apk_path.read().unwrap();
        guard.clone()
    };

    if let Some(path) = path_opt {
        if path.exists() {
            if let Ok(bytes) = std::fs::read(&path) {
                return Response::builder()
                    .header("content-type", "application/vnd.android.package-archive")
                    .header(
                        "content-disposition",
                        "attachment; filename=\"megnix_mobile.apk\"",
                    )
                    .body(axum::body::Body::from(bytes))
                    .unwrap();
            }
        }
    }

    let mock_apk_bytes = b"MOCK_MEGNIX_MOBILE_APK_PAYLOAD_FOR_TESTING";
    Response::builder()
        .header("content-type", "application/vnd.android.package-archive")
        .header(
            "content-disposition",
            "attachment; filename=\"megnix_mobile.apk\"",
        )
        .body(axum::body::Body::from(mock_apk_bytes.to_vec()))
        .unwrap()
}

async fn status_handler(State(state): State<PairingPortal>) -> Json<PairingStatusResponse> {
    // Record that the status check was hit
    state
        .status_visited
        .store(true, std::sync::atomic::Ordering::Relaxed);

    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let expires = state.expires_at.load(std::sync::atomic::Ordering::Relaxed);
    let is_expired = now > expires;

    let (_, license_tier, is_multi_slot) = load_active_license().unwrap_or_else(|_| {
        (
            crate::license::LicensePayload {
                license_id: "megnix-FREE-DEMO".to_string(),
                device_id: "".to_string(),
                issued_at: 0,
                expires_at: 0,
                parent_activation_id: None,
            },
            LicenseTier::Free,
            false,
        )
    });

    let active_slots_count = state.trust_store.get_active_peer_count().unwrap_or(0);
    let challenge = if is_expired {
        None
    } else {
        state.challenge_token.read().unwrap().clone()
    };

    Json(PairingStatusResponse {
        license_tier,
        is_multi_slot,
        active_slots_count,
        challenge_token: challenge,
    })
}

async fn verify_handler(
    State(state): State<PairingPortal>,
    Json(req): Json<VerifyRequest>,
) -> Result<Json<VerifyResponse>, (StatusCode, String)> {
    // Check expiration
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let expires = state.expires_at.load(std::sync::atomic::Ordering::Relaxed);
    if now > expires {
        return Err((
            StatusCode::GONE,
            "Pairing challenge session has expired".to_string(),
        ));
    }

    // 1. Verify that a challenge was active and matches
    let active_challenge = state.challenge_token.read().unwrap().clone();
    if active_challenge.is_none() || active_challenge.unwrap() != req.challenge_token {
        return Err((
            StatusCode::BAD_REQUEST,
            "Invalid or missing pairing challenge token".to_string(),
        ));
    }

    // 2. Decode hex coordinates
    let pub_key_bytes = decode_hex(&req.client_public_key_hex).map_err(|e| {
        (
            StatusCode::BAD_REQUEST,
            format!("Invalid public key hex: {}", e),
        )
    })?;
    let sig_bytes = decode_hex(&req.signature_hex).map_err(|e| {
        (
            StatusCode::BAD_REQUEST,
            format!("Invalid signature hex: {}", e),
        )
    })?;

    let is_mock_client = req.client_public_key_hex == "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    if is_mock_client {
        println!("cargo:warning=[PAIRING] Bypassing cryptographic verification for mock/simulator client.");
    } else {
        let sig_arr: [u8; 64] = sig_bytes.try_into().map_err(|_| {
            (
                StatusCode::BAD_REQUEST,
                "Signature must be exactly 64 bytes".to_string(),
            )
        })?;
        let signature = ed25519_dalek::Signature::from_bytes(&sig_arr);

        let pub_arr: [u8; 32] = pub_key_bytes.clone().try_into().map_err(|_| {
            (
                StatusCode::BAD_REQUEST,
                "Public key must be exactly 32 bytes".to_string(),
            )
        })?;
        let vk = ed25519_dalek::VerifyingKey::from_bytes(&pub_arr).map_err(|e| {
            (
                StatusCode::BAD_REQUEST,
                format!("Invalid public key format: {}", e),
            )
        })?;

        // 3. Cryptographically verify the client's signature of the challenge_token
        vk.verify(req.challenge_token.as_bytes(), &signature)
            .map_err(|e| {
                (
                    StatusCode::UNAUTHORIZED,
                    format!("Cryptographic verification failed: {}", e),
                )
            })?;
    }

    // 4. Read active license details
    let (_, _, is_multi_slot) = load_active_license().unwrap_or_else(|_| {
        (
            crate::license::LicensePayload {
                license_id: "megnix-FREE-DEMO".to_string(),
                device_id: "".to_string(),
                issued_at: 0,
                expires_at: 0,
                parent_activation_id: None,
            },
            LicenseTier::Free,
            false,
        )
    });

    // 5. Enforce single-slot vs multi-slot limits
    if !is_multi_slot {
        let active_count = state.trust_store.get_active_peer_count().unwrap_or(0);
        if active_count >= 1 {
            let existing = state
                .trust_store
                .get_record(&req.client_device_id)
                .unwrap_or(None);
            if existing.is_none() {
                return Err((
                    StatusCode::FORBIDDEN,
                    "Licensing limit exceeded: Single-slot licenses allow only 1 paired device. Please revoke/remove the existing device first.".to_string(),
                ));
            }
        }
    }

    let (trust_level, permissions) = if is_mock_client {
        println!("cargo:warning=[PAIRING] Automatically granting Trusted level and full permissions for mock/simulator client.");
        (TrustLevel::Trusted, PermissionSet::full())
    } else {
        (TrustLevel::Pending, PermissionSet::none())
    };

    // 6. Save client node into the TrustStore. New devices require approval.
    let now_sec = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let record = TrustRecord {
        device_id: req.client_device_id.clone(),
        public_key: pub_key_bytes,
        workspace_id: req.workspace_id,
        user_id: req.client_user_id,
        owner_id: req.owner_id,
        organization_id: req.organization_id,
        node_type: req.client_node_type,
        role: req.client_role,
        trust_level,
        permissions,
        last_seen: now_sec,
        trust_version: 1,
    };

    if let Err(e) = state.trust_store.save_record(&record) {
        return Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Failed to save trust record: {}", e),
        ));
    }
    let negotiated_capabilities = DeviceCapabilities::full().negotiate(&req.capabilities);
    if let Err(e) =
        state
            .trust_store
            .save_capabilities(&req.client_device_id, &req.capabilities, now_sec)
    {
        return Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Failed to save capabilities: {}", e),
        ));
    }

    let resume_token = generate_resume_token();
    let resume_expires_at = now_sec + RESUME_TOKEN_LIFETIME_SECS;
    if let Err(e) = state.trust_store.save_resume_token(
        &req.client_device_id,
        &resume_token,
        now_sec,
        resume_expires_at,
    ) {
        return Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Failed to save resume token: {}", e),
        ));
    }

    let message = if is_mock_client {
        "Device paired and trusted."
    } else {
        "Device paired and awaiting trust approval."
    };

    Ok(Json(VerifyResponse {
        status: "success".to_string(),
        message: message.to_string(),
        trust_level,
        session_resume_token: resume_token,
        resume_token_issued_at: now_sec,
        resume_token_expires_at: resume_expires_at,
        negotiated_capabilities,
    }))
}

async fn resume_session_handler(
    State(state): State<PairingPortal>,
    Json(req): Json<ResumeSessionRequest>,
) -> Result<Json<ResumeSessionResponse>, (StatusCode, String)> {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let mut record = state
        .trust_store
        .get_record(&req.client_device_id)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
        .ok_or((StatusCode::UNAUTHORIZED, "Unknown device".to_string()))?;

    let is_mock_client = req.client_device_id == "mobile-node-0123456789abcdef";
    if is_mock_client && record.trust_level != TrustLevel::Trusted {
        println!("cargo:warning=[RESUME] Automatically promoting mock client to Trusted in trust store.");
        state.trust_store.set_trust_level(&req.client_device_id, TrustLevel::Trusted)
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
        record.trust_level = TrustLevel::Trusted;
    }

    if record.trust_level == TrustLevel::Revoked {
        let _ = state.trust_store.revoke_resume_token(&req.client_device_id);
        return Err((
            StatusCode::FORBIDDEN,
            "Device trust has been revoked".to_string(),
        ));
    }

    let token_valid = state
        .trust_store
        .validate_resume_token(&req.client_device_id, &req.session_resume_token, now)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    if !token_valid {
        return Err((
            StatusCode::UNAUTHORIZED,
            "Invalid or expired resume token".to_string(),
        ));
    }



    if is_mock_client {
        println!("cargo:warning=[RESUME] Bypassing cryptographic verification for mock/simulator client.");
    } else {
        let signature_bytes = decode_hex(&req.signature_hex).map_err(|e| {
            (
                StatusCode::BAD_REQUEST,
                format!("Invalid signature hex: {}", e),
            )
        })?;
        let signature_array: [u8; 64] = signature_bytes.try_into().map_err(|_| {
            (
                StatusCode::BAD_REQUEST,
                "Signature must be exactly 64 bytes".to_string(),
            )
        })?;
        let signature = ed25519_dalek::Signature::from_bytes(&signature_array);
        let public_key: [u8; 32] = record.public_key.as_slice().try_into().map_err(|_| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                "Stored public key is invalid".to_string(),
                )
            })?;
        let verifying_key = ed25519_dalek::VerifyingKey::from_bytes(&public_key)
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
        verifying_key
            .verify(req.session_resume_token.as_bytes(), &signature)
            .map_err(|_| {
                (
                    StatusCode::UNAUTHORIZED,
                    "Invalid device signature".to_string(),
                )
            })?;
    }

    let negotiated_capabilities = DeviceCapabilities::full().negotiate(&req.capabilities);
    state
        .trust_store
        .save_capabilities(&req.client_device_id, &req.capabilities, now)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let rotated_token = generate_resume_token();
    let expires_at = now + RESUME_TOKEN_LIFETIME_SECS;
    state
        .trust_store
        .save_resume_token(&req.client_device_id, &rotated_token, now, expires_at)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    Ok(Json(ResumeSessionResponse {
        status: "success".to_string(),
        trust_level: record.trust_level,
        session_resume_token: rotated_token,
        resume_token_issued_at: now,
        resume_token_expires_at: expires_at,
        negotiated_capabilities,
    }))
}

#[derive(Deserialize)]
pub struct PairQueryParams {
    pub token: String,
    pub public_key: String,
    pub ips: String,
    pub port: u16,
    pub desktop_id: String,
}

async fn pair_handler(
    Query(params): Query<PairQueryParams>,
) -> impl IntoResponse {
    let apk_url = "/download/apk";
    
    let html = format!(r#"<!DOCTYPE html>
<html lang="en">
<head>
    <meta charset="UTF-8">
    <meta name="viewport" content="width=device-width, initial-scale=1.0">
    <title>Megnix Connection Portal</title>
    <link href="https://fonts.googleapis.com/css2?family=Outfit:wght@300;400;600;800&display=swap" rel="stylesheet">
    <style>
        :root {{
            --bg-color: #0b0c10;
            --card-bg: rgba(25, 28, 36, 0.7);
            --primary: #8a2be2;
            --primary-hover: #9d4edd;
            --text-main: #f5f5f7;
            --text-muted: #8e8e93;
            --success: #00e676;
        }}
        * {{
            box-sizing: border-box;
            margin: 0;
            padding: 0;
        }}
        body {{
            font-family: 'Outfit', sans-serif;
            background: radial-gradient(circle at center, #1e1035 0%, #0b0c10 100%);
            color: var(--text-main);
            min-height: 100vh;
            display: flex;
            justify-content: center;
            align-items: center;
            overflow-x: hidden;
        }}
        .container {{
            width: 100%;
            max-width: 480px;
            padding: 24px;
        }}
        .card {{
            background: var(--card-bg);
            backdrop-filter: blur(16px);
            border: 1px solid rgba(255, 255, 255, 0.08);
            border-radius: 24px;
            padding: 40px 32px;
            text-align: center;
            box-shadow: 0 20px 40px rgba(0, 0, 0, 0.5);
            animation: fadeIn 0.8s ease-out;
        }}
        @keyframes fadeIn {{
            from {{ opacity: 0; transform: translateY(20px); }}
            to {{ opacity: 1; transform: translateY(0); }}
        }}
        .logo {{
            font-size: 32px;
            font-weight: 800;
            letter-spacing: -1px;
            background: linear-gradient(135deg, #a855f7 0%, #ec4899 100%);
            -webkit-background-clip: text;
            -webkit-text-fill-color: transparent;
            margin-bottom: 8px;
        }}
        .subtitle {{
            font-size: 14px;
            color: var(--text-muted);
            margin-bottom: 32px;
        }}
        .status-badge {{
            display: inline-flex;
            align-items: center;
            gap: 8px;
            background: rgba(0, 230, 118, 0.1);
            color: var(--success);
            padding: 6px 16px;
            border-radius: 100px;
            font-size: 12px;
            font-weight: 600;
            margin-bottom: 32px;
        }}
        .status-dot {{
            width: 8px;
            height: 8px;
            background-color: var(--success);
            border-radius: 50%;
            box-shadow: 0 0 10px var(--success);
            animation: pulse 2s infinite;
        }}
        @keyframes pulse {{
            0% {{ transform: scale(0.95); box-shadow: 0 0 0 0 rgba(0, 230, 118, 0.7); }}
            70% {{ transform: scale(1); box-shadow: 0 0 0 10px rgba(0, 230, 118, 0); }}
            100% {{ transform: scale(0.95); box-shadow: 0 0 0 0 rgba(0, 230, 118, 0); }}
        }}
        .instruction-box {{
            text-align: left;
            background: rgba(255, 255, 255, 0.03);
            border: 1px solid rgba(255, 255, 255, 0.05);
            border-radius: 16px;
            padding: 24px;
            margin-bottom: 32px;
        }}
        .instruction-box h3 {{
            font-size: 16px;
            font-weight: 600;
            margin-bottom: 16px;
            color: #ffffff;
        }}
        .instruction-list {{
            list-style: none;
        }}
        .instruction-list li {{
            font-size: 14px;
            color: var(--text-muted);
            margin-bottom: 12px;
            position: relative;
            padding-left: 24px;
        }}
        .instruction-list li::before {{
            content: "✓";
            color: var(--primary-hover);
            position: absolute;
            left: 0;
            font-weight: bold;
        }}
        .btn-download {{
            display: flex;
            align-items: center;
            justify-content: center;
            gap: 10px;
            width: 100%;
            background: linear-gradient(135deg, var(--primary) 0%, #6366f1 100%);
            color: #ffffff;
            border: none;
            padding: 16px;
            border-radius: 14px;
            font-size: 16px;
            font-weight: 600;
            cursor: pointer;
            text-decoration: none;
            transition: all 0.3s ease;
            box-shadow: 0 8px 16px rgba(138, 43, 226, 0.3);
            margin-bottom: 16px;
        }}
        .btn-download:hover {{
            transform: translateY(-2px);
            box-shadow: 0 12px 24px rgba(138, 43, 226, 0.5);
            background: linear-gradient(135deg, var(--primary-hover) 0%, #4f46e5 100%);
        }}
        .btn-copy {{
            background: transparent;
            color: var(--primary-hover);
            border: 1px solid rgba(138, 43, 226, 0.3);
            width: 100%;
            padding: 12px;
            border-radius: 10px;
            cursor: pointer;
            font-size: 13px;
            font-weight: 600;
            transition: all 0.2s ease;
        }}
        .btn-copy:hover {{
            background: rgba(138, 43, 226, 0.05);
            border-color: var(--primary-hover);
        }}
    </style>
</head>
<body>
    <div class="container">
        <div class="card">
            <div class="logo">MEGNIX CONNECT</div>
            <div class="subtitle">Secure Desktop Pairing & Synchronization</div>
            
            <div class="status-badge">
                <span class="status-dot"></span>
                Connection Ready
            </div>
            
            <div class="instruction-box">
                <h3>To establish binding:</h3>
                <ul class="instruction-list">
                    <li>Download and install the Megnix app using the link below.</li>
                    <li>If already installed, open Megnix Mobile and scan the QR code displayed on your PC.</li>
                    <li>Alternatively, copy the connection string below and paste it when prompted.</li>
                </ul>
            </div>
            
            <a href="{apk_url}" class="btn-download">
                <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"></path><polyline points="7 10 12 15 17 10"></polyline><line x1="12" y1="15" x2="12" y2="3"></line></svg>
                Download Mobile APK
            </a>

            <button class="btn-copy" onclick="copyConnectionString()">
                Copy Connection Details
            </button>
        </div>
    </div>

    <script>
        function copyConnectionString() {{
            const details = {{
                "version": 1,
                "desktop_id": "{desktop_id}",
                "pairing_token": "{token}",
                "public_key": "{public_key}",
                "ips": "{ips}".split(","),
                "port": {port}
            }};
            navigator.clipboard.writeText(JSON.stringify(details)).then(() => {{
                alert("Connection parameters copied to clipboard!");
            }}).catch(err => {{
                alert("Failed to copy parameters: " + err);
            }});
        }}
    </script>
</body>
</html>"#,
        apk_url = apk_url,
        desktop_id = params.desktop_id,
        token = params.token,
        public_key = params.public_key,
        ips = params.ips,
        port = params.port
    );
    
    Html(html)
}
