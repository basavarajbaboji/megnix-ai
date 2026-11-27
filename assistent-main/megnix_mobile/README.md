# Megnix Mobile (`megnix_mobile`)

Flutter companion app for **Megnix AI**, connecting to the desktop host over the `megnix_connect` E2E-encrypted WebSocket relay and Rust FFI (`megnix_mobile_ffi`).

> **License:** Source-available for local testing, personal use, and upstream Pull Requests only. See [`../../LICENSE`](../../LICENSE) — third-party APK/binary redistribution and commercial/production forks are restricted.

## Features

- QR-code pairing (`mobile_scanner`) with desktop `PairingPortal`
- Secure credential persistence (`flutter_secure_storage`)
- Live remote desktop frame viewer & remote control (`remote_desktop_screen.dart`)
- Paired mesh node status & organization inspector (`mesh_nodes_screen.dart`, `organization_screen.dart`)

## Prerequisites

- **Flutter SDK** (Dart `^3.11.0`)
- **Rust + Android NDK / Xcode** if compiling `megnix_mobile_ffi` native libraries for Android/iOS

## Getting Started

```powershell
cd assistent-main/megnix_mobile
flutter pub get
flutter run
```

To build an Android APK locally:
```powershell
flutter build apk --release
```
*(Do not commit generated `.apk` binaries to Git — keep release builds local for personal testing only; third-party APK redistribution is restricted under [`../../LICENSE`](../../LICENSE).)*
