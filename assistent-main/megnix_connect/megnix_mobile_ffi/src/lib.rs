use ed25519_dalek::{Signer, SigningKey};
use x25519_dalek::{EphemeralSecret, PublicKey};
use once_cell::sync::Lazy;
use rand::rngs::OsRng;
use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use std::sync::RwLock;

// Static storage for the mobile device identity keypair.
// In a full production build, this would be read from/written to the platform's secure keystore.
static IDENTITY_KEY: Lazy<RwLock<Option<SigningKey>>> = Lazy::new(|| RwLock::new(None));

/// Returns true if an identity has been generated or loaded.
#[no_mangle]
pub extern "C" fn mobile_has_identity() -> bool {
    let guard = IDENTITY_KEY.read().unwrap();
    guard.is_some()
}

/// Generates a new Ed25519 identity key pair, stores it internally,
/// and writes the hex-encoded public key to the pre-allocated out_pub_hex buffer (min 65 bytes).
#[no_mangle]
pub extern "C" fn mobile_create_identity(out_pub_hex: *mut c_char) -> i32 {
    if out_pub_hex.is_null() {
        return -1;
    }

    let mut csprng = OsRng;
    let signing_key = SigningKey::generate(&mut csprng);
    let verifying_key = signing_key.verifying_key();

    // Hex encode public key (32 bytes -> 64 characters)
    let pub_hex = hex::encode(&verifying_key.to_bytes());
    let c_pub = match CString::new(pub_hex) {
        Ok(c) => c,
        Err(_) => return -2,
    };

    unsafe {
        std::ptr::copy_nonoverlapping(c_pub.as_ptr(), out_pub_hex, 65);
    }

    let mut guard = IDENTITY_KEY.write().unwrap();
    *guard = Some(signing_key);
    0
}

/// Returns the hex-encoded public identity key as a dynamically allocated C string.
/// Caller MUST call mobile_free_string on the returned pointer to free Rust heap memory.
#[no_mangle]
pub extern "C" fn mobile_get_public_identity() -> *mut c_char {
    let guard = IDENTITY_KEY.read().unwrap();
    if let Some(ref signing_key) = *guard {
        let verifying_key = signing_key.verifying_key();
        let pub_hex = hex::encode(&verifying_key.to_bytes());
        let c_str = CString::new(pub_hex).unwrap();
        c_str.into_raw()
    } else {
        std::ptr::null_mut()
    }
}

/// Exports the 32-byte Ed25519 secret seed for storage in the platform keystore.
#[no_mangle]
pub extern "C" fn mobile_export_identity() -> *mut c_char {
    let guard = IDENTITY_KEY.read().unwrap();
    match *guard {
        Some(ref signing_key) => CString::new(hex::encode(&signing_key.to_bytes()))
            .unwrap()
            .into_raw(),
        None => std::ptr::null_mut(),
    }
}

/// Restores an Ed25519 identity seed loaded from the platform keystore.
#[no_mangle]
pub extern "C" fn mobile_import_identity(secret_hex: *const c_char) -> i32 {
    if secret_hex.is_null() {
        return -1;
    }
    let secret = unsafe { CStr::from_ptr(secret_hex) };
    let bytes = match hex::decode(secret.to_bytes()) {
        Some(bytes) => bytes,
        None => return -2,
    };
    let seed: [u8; 32] = match bytes.try_into() {
        Ok(seed) => seed,
        Err(_) => return -3,
    };
    *IDENTITY_KEY.write().unwrap() = Some(SigningKey::from_bytes(&seed));
    0
}

/// Signs the challenge token with the stored private identity key.
/// Writes the 128-char hex-encoded signature to the pre-allocated out_sig_hex buffer (min 129 bytes).
#[no_mangle]
pub extern "C" fn mobile_sign_challenge(
    challenge_token: *const c_char,
    out_sig_hex: *mut c_char,
) -> i32 {
    if challenge_token.is_null() || out_sig_hex.is_null() {
        return -1;
    }

    let c_str = unsafe { CStr::from_ptr(challenge_token) };
    let challenge_bytes = c_str.to_bytes();

    let guard = IDENTITY_KEY.read().unwrap();
    let signing_key = match *guard {
        Some(ref key) => key,
        None => return -2, // Identity not generated
    };

    let signature = signing_key.sign(challenge_bytes);
    let sig_hex = hex::encode(&signature.to_bytes());

    let c_sig = match CString::new(sig_hex) {
        Ok(c) => c,
        Err(_) => return -3,
    };

    unsafe {
        std::ptr::copy_nonoverlapping(c_sig.as_ptr(), out_sig_hex, 129);
    }
    0
}

/// Returns dynamic JSON workspace/organization metadata.
/// Caller must free using mobile_free_string.
#[no_mangle]
pub extern "C" fn mobile_get_workspace_info() -> *mut c_char {
    let info = serde_json::json!({
        "workspace_id": "ws-12345678-abcd-ef01-2345-6789abcdef01",
        "workspace_name": "megnix AI Corp",
        "owner_id": "owner-123",
        "license_tier": "Pro"
    });
    let c_str = CString::new(info.to_string()).unwrap();
    c_str.into_raw()
}

/// Returns a JSON list of paired nodes, trust levels, and connection status.
/// Caller must free using mobile_free_string.
#[no_mangle]
pub extern "C" fn mobile_get_mesh_nodes() -> *mut c_char {
    let list = serde_json::json!([
        {
            "device_id": "desktop-peer-abc123xyz",
            "node_type": "Desktop",
            "trust_level": "Trusted",
            "last_seen_str": "🟢 Online",
            "permissions": ["control_mouse", "control_keyboard", "read_clipboard", "write_clipboard"]
        },
        {
            "device_id": "server-peer-789qwe",
            "node_type": "Server",
            "trust_level": "Trusted",
            "last_seen_str": "🔴 Offline",
            "permissions": ["read_clipboard"]
        }
    ]);
    let c_str = CString::new(list.to_string()).unwrap();
    c_str.into_raw()
}

/// Returns a JSON object indicating local pairing/handshake status.
/// Caller must free using mobile_free_string.
#[no_mangle]
pub extern "C" fn mobile_get_pairing_status() -> *mut c_char {
    let status = serde_json::json!({
        "status": "idle",
        "message": "Ready to scan desktop challenge QR code."
    });
    let c_str = CString::new(status.to_string()).unwrap();
    c_str.into_raw()
}

/// Returns the current mobile connection state.
/// Caller must free using mobile_free_string.
#[no_mangle]
pub extern "C" fn mobile_get_connection_state() -> *mut c_char {
    let state = "Disconnected";
    let c_str = CString::new(state).unwrap();
    c_str.into_raw()
}

use sha2::Digest;
use aes_gcm::{aead::{Aead, KeyInit}, Aes256Gcm, Nonce};

// Ephemeral secret and derived key storage for session security
static EPHEMERAL_SECRET: Lazy<RwLock<Option<EphemeralSecret>>> = Lazy::new(|| RwLock::new(None));
static DERIVED_SESSION_KEY: Lazy<RwLock<Option<[u8; 32]>>> = Lazy::new(|| RwLock::new(None));

/// Generates an ephemeral x25519 secret and returns its public key hex.
#[no_mangle]
pub extern "C" fn mobile_generate_ephemeral_key(out_pub_hex: *mut c_char) -> i32 {
    if out_pub_hex.is_null() {
        return -1;
    }
    let secret = EphemeralSecret::random_from_rng(&mut OsRng);
    let public = PublicKey::from(&secret);
    let pub_hex = hex::encode(public.as_bytes());
    let c_pub = match CString::new(pub_hex) {
        Ok(c) => c,
        Err(_) => return -2,
    };
    unsafe {
        std::ptr::copy_nonoverlapping(c_pub.as_ptr(), out_pub_hex, 65);
    }
    *EPHEMERAL_SECRET.write().unwrap() = Some(secret);
    0
}

/// Derives the shared session key from the PC's public key hex and stores it.
#[no_mangle]
pub extern "C" fn mobile_derive_session_key(pc_pub_hex: *const c_char) -> i32 {
    if pc_pub_hex.is_null() {
        return -1;
    }
    let pc_pub_str = unsafe { CStr::from_ptr(pc_pub_hex) };
    let pc_pub_bytes = match hex::decode(pc_pub_str.to_bytes()) {
        Some(bytes) => bytes,
        None => return -2,
    };
    let pc_pub_arr: [u8; 32] = match pc_pub_bytes.try_into() {
        Ok(arr) => arr,
        Err(_) => return -3,
    };
    let phone_secret_opt = EPHEMERAL_SECRET.write().unwrap().take();
    let phone_secret = match phone_secret_opt {
        Some(secret) => secret,
        None => return -4,
    };
    let pc_public = PublicKey::from(pc_pub_arr);
    let shared_secret = phone_secret.diffie_hellman(&pc_public);
    let session_key = sha2::Sha256::digest(shared_secret.as_bytes());
    
    let key_arr: [u8; 32] = session_key.into();
    *DERIVED_SESSION_KEY.write().unwrap() = Some(key_arr);
    0
}

/// Decrypts a binary payload block using the derived session key.
#[no_mangle]
pub extern "C" fn mobile_decrypt_payload(
    ciphertext_ptr: *const u8,
    ciphertext_len: usize,
    nonce_ptr: *const u8,
    nonce_len: usize,
    out_plain_ptr: *mut u8,
) -> i32 {
    if ciphertext_ptr.is_null() || nonce_ptr.is_null() || out_plain_ptr.is_null() {
        return -1;
    }
    let key_opt = *DERIVED_SESSION_KEY.read().unwrap();
    let key = match key_opt {
        Some(k) => k,
        None => return -2,
    };
    let cipher = match Aes256Gcm::new_from_slice(&key) {
        Ok(c) => c,
        Err(_) => return -3,
    };
    let ciphertext = unsafe { std::slice::from_raw_parts(ciphertext_ptr, ciphertext_len) };
    let nonce_bytes = unsafe { std::slice::from_raw_parts(nonce_ptr, nonce_len) };
    if nonce_bytes.len() < 12 {
        return -4;
    }
    let nonce = Nonce::from_slice(&nonce_bytes[..12]);
    match cipher.decrypt(nonce, ciphertext) {
        Ok(plaintext) => {
            unsafe {
                std::ptr::copy_nonoverlapping(plaintext.as_ptr(), out_plain_ptr, plaintext.len());
            }
            plaintext.len() as i32
        }
        Err(_) => -5,
    }
}

/// Encrypts a binary payload block using the derived session key.
#[no_mangle]
pub extern "C" fn mobile_encrypt_payload(
    plain_ptr: *const u8,
    plain_len: usize,
    nonce_ptr: *const u8,
    nonce_len: usize,
    out_cipher_ptr: *mut u8,
) -> i32 {
    if plain_ptr.is_null() || nonce_ptr.is_null() || out_cipher_ptr.is_null() {
        return -1;
    }
    let key_opt = *DERIVED_SESSION_KEY.read().unwrap();
    let key = match key_opt {
        Some(k) => k,
        None => return -2,
    };
    let cipher = match Aes256Gcm::new_from_slice(&key) {
        Ok(c) => c,
        Err(_) => return -3,
    };
    let plaintext = unsafe { std::slice::from_raw_parts(plain_ptr, plain_len) };
    let nonce_bytes = unsafe { std::slice::from_raw_parts(nonce_ptr, nonce_len) };
    if nonce_bytes.len() < 12 {
        return -4;
    }
    let nonce = Nonce::from_slice(&nonce_bytes[..12]);
    match cipher.encrypt(nonce, plaintext) {
        Ok(ciphertext) => {
            unsafe {
                std::ptr::copy_nonoverlapping(ciphertext.as_ptr(), out_cipher_ptr, ciphertext.len());
            }
            ciphertext.len() as i32
        }
        Err(_) => -5,
    }
}

/// Safe memory freeing helper for dynamically allocated C strings returned by Rust FFI.
#[no_mangle]
pub extern "C" fn mobile_free_string(ptr: *mut c_char) {
    if !ptr.is_null() {
        unsafe {
            let _ = CString::from_raw(ptr);
        }
    }
}

// Module for simple hex utility
mod hex {
    pub fn encode(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{:02x}", b)).collect()
    }

    pub fn decode(bytes: &[u8]) -> Option<Vec<u8>> {
        if bytes.len() % 2 != 0 {
            return None;
        }
        bytes
            .chunks_exact(2)
            .map(|pair| {
                let text = std::str::from_utf8(pair).ok()?;
                u8::from_str_radix(text, 16).ok()
            })
            .collect()
    }
}
