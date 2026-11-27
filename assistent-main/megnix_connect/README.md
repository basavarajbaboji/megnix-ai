# Megnix Connect

End-to-end encrypted desktop ↔ mobile relay, pairing, transport, and synchronization workspace written in Rust.

> **License:** Source-available for local testing, personal use, and upstream Pull Requests only. See [`../../LICENSE`](../../LICENSE) — third-party redistribution and commercial/production forks are restricted.

## Workspace Crates

| Crate | Responsibility |
| :--- | :--- |
| `megnix_protocol` | Shared identity types, pairing payloads, capabilities, and `EventEnvelope` schemas |
| `megnix_crypto` | `X25519` key exchange, `Ed25519` signatures, `HKDF` key derivation, and `AES-GCM` encryption |
| `megnix_relay` | Stateless Axum WebSocket coordination relay (`/ws`, `/health`) forwarding opaque envelopes |
| `megnix_desktop` | Desktop pairing portal, QR code generation, SQLite trust store, Win32 GDI/`xcap` capture, `SendInput`/clipboard control, license helper, and `audio` loopback scaffold |
| `megnix_transport` | Chunked transfer primitives, priority stream multiplexer (`Control` / `Input` / `Media` / `Data`), and `udp_fallback` socket helper |
| `megnix_sync` | Cross-device workspace state synchronization engine |
| `megnix_mobile_ffi` | C-ABI FFI bridge consumed by the Flutter mobile app (`megnix_mobile`) |

## Running & Testing

```powershell
cd assistent-main/megnix_connect
cargo test
```

Run the standalone WebSocket relay server (default `0.0.0.0:9890`):
```powershell
cargo run -p megnix_relay
```

> **Note:** `megnix_ai` also starts `megnix_relay` automatically inside the desktop Tauri process on port `9890`. Set `MEGNIX_RELAY_URL` if you host `megnix_relay` remotely.
