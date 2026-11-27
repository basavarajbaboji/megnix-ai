<div align="center">

# ⚡ Megnix AI

**Jarvis-Inspired Local-First Windows AI Agent, Desktop Computer-Use Assistant, E2E Encrypted Mobile Mesh & Ed25519 Licensing Stack**

[![License: Source-Available](https://img.shields.io/badge/License-Source--Available%20(No%20Redistribution)-red.svg)](LICENSE)
[![FKCCI Inno-MANTHAN 18th Ed](https://img.shields.io/badge/FKCCI_Inno--MANTHAN_18th_Ed-9th_Place_%C2%B7_%E2%82%B970K_Seed-D97706.svg)](#-megnix-ai)
[![Built with Rust](https://img.shields.io/badge/Backend-Rust%20%2B%20Tauri%20v2-orange.svg)](assistent-main/megnix_ai/README.md)
[![Mobile: Flutter](https://img.shields.io/badge/Mobile-Flutter%20%2B%20Rust%20FFI-02569B.svg)](assistent-main/megnix_mobile/README.md)
[![Licensing: Cloudflare Workers](https://img.shields.io/badge/License%20Server-Cloudflare%20Workers%20%2B%20Ed25519-F38020.svg)](assistent-main/license-server/README.md)
[![Platform: Windows 10/11](https://img.shields.io/badge/Platform-Windows%2010%20%2F%2011-0078D6.svg)](#-platform--experimental-notes)

*Source-available for local testing, personal use, security inspection, and upstream contributions — **redistribution, public binary/fork releases, and production/commercial forks are restricted** under [`LICENSE`](LICENSE).*

[Quick Start](#-quick-start) · [What's Inside](#-monorepo-overview) · [Architecture](#-architecture) · [Test Licensing Locally](#2-test-the-licensing-server-locally) · [Mobile Mesh](#3-run-the-e2e-mobile-mesh)

</div>

> **Megnix AI** is a native **Rust + Tauri v2 autonomous desktop AI agent** ("Jarvis for Windows") built for local-first intelligence (**Ollama**), BYOK cloud models (**OpenAI, Anthropic Claude, Google Gemini, Mistral**), **MCP (Model Context Protocol)** tool execution, Windows UI Automation, full-duplex voice, an **X25519 + AES-GCM mobile remote mesh**, and a **Cloudflare Workers Ed25519** licensing engine.
>
> 🏆 **Recognition:** Awarded **9th Place & ₹70,000 Seed Funding** at **FKCCI Inno-MANTHAN (18th Edition)**, Bengaluru (Federation of Karnataka Chambers of Commerce & Industry).

---

## ✨ Architecture Highlights & Capabilities

This repository combines **three Rust & TypeScript subsystems** engineered across desktop automation, cryptography, and edge licensing:

1. **🖥️ Native Windows AI Desktop Operator / Autonomous Agent (`megnix_ai`)**
   - **Hybrid Inference & Computer Use:** Auto-detects local **Ollama** (`127.0.0.1:11434`) and supports BYOK **OpenAI, Anthropic, Gemini, Mistral, HuggingFace, Replicate, ElevenLabs**, and custom OpenAI-compatible endpoints — with keys stored in **Windows Credential Manager** (`keyring`).
   - **Windows-Native Automation & Process Sandboxing:** Win32 UI Automation (`executor/uia.rs`) with explicit app allowlists/blocklists (`security_policy.rs`), Win32 Job Object resource limits (`executor/sandboxed_launcher.rs` via `process_supervisor.rs`), WinRT OCR (`Windows.Media.Ocr`), and PowerShell COM automation skills for Word, Excel, and PowerPoint.
   - **Capability Preflight & MCP Tool Host:** Injects tool schemas dynamically (`capability_preflight.rs`) across **MCP servers (`stdio` JSON-RPC via `mcp_client.rs`)**, **Google Workspace**, **Microsoft 365**, **Telegram (`grammers`)**, **Discord**, and **Slack**.
   - **Voice & Local RAG:** Full-duplex voice pipeline with WebRTC acoustic echo cancellation (`aec3`), **Piper** local TTS, optional offline **Whisper** (`local-whisper` feature), and `fastembed` + ONNX Runtime (`ort` DirectML) semantic memory.

2. **🔑 Cloudflare + Ed25519 Licensing Engine (`license-server` + Rust Verifier)**
   - **Cloudflare Workers + D1 + KV + Hono** licensing API with **Ed25519 asymmetric signing** (`@noble/curves` ↔ `ed25519-dalek` offline verification in Rust) for local testing and evaluation.
   - Built-in **SHA-256 Windows hardware fingerprinting**, trust scoring, quarantine states, timed soft-bans, hard-bans, device transfers, rate-limiting, audit logs, and an **Admin Web Deck**.

3. **📱 End-to-End Encrypted Desktop ↔ Mobile Mesh (`megnix_connect` + `megnix_mobile`)**
   - A **7-crate Rust workspace** implementing `X25519` key exchange, `HKDF`, `Ed25519` identity verification, `AES-GCM` encrypted envelopes, Win32 GDI/`xcap` screen capture, Win32 `SendInput` remote control, clipboard sync, chunked transfer framing, and an Axum WebSocket relay (`ws://127.0.0.1:9890/ws`).
   - Paired with a **Flutter mobile companion app** (`megnix_mobile`) loading C-ABI Rust FFI (`megnix_mobile_ffi`) with simulator fallback for QR pairing, remote desktop viewing/input, and mesh node inspection.

---

## 🗺️ Architecture

```mermaid
graph LR
    User([Windows User]) --> UI[Tauri v2 WebView2 Workspace]
    UI --> Core[Rust Core Engine]

    Core -->|Local HTTP| Ollama[Ollama 127.0.0.1:11434]
    Core -->|OS Keyring BYOK| Cloud[OpenAI / Anthropic / Gemini / Mistral]
    Core -->|MCP & OAuth| Apps[MCP Tools / Google / M365 / Telegram]
    Core -->|Win32 UIA / COM / Sandbox| OS[Windows 10 / 11]
    Core --> DB[(Local SQLite: megnix.db)]

    Core <-->|X25519 + AES-GCM Relay :9890| Mobile[Flutter Mobile App]
    Core -.->|Optional Ed25519 Check| Lic[Cloudflare Workers License Server]
```

---

## 📦 Monorepo Overview

| Component | Stack | Description | Guide |
| :--- | :--- | :--- | :--- |
| **`megnix_ai`** | Rust, Tauri v2, JS, SQLite | Core Windows desktop AI workspace, MCP host, voice pipeline & connectors | [Setup Guide](assistent-main/megnix_ai/README.md) |
| **`megnix_connect`** | Rust (7 workspace crates) | E2E-encrypted relay, protocol, transport, sync, desktop pairing & mobile FFI | [Crate Docs](assistent-main/megnix_connect/README.md) |
| **`megnix_mobile`** | Flutter / Dart + Rust FFI | Android/iOS companion app for QR pairing & remote desktop control | [Mobile Guide](assistent-main/megnix_mobile/README.md) |
| **`license-server`** | TypeScript, Hono, Cloudflare D1/KV | Standalone Ed25519 licensing API & Admin Dashboard | [Deploy Guide](assistent-main/license-server/README.md) |
| **`megnix_ai_website`** | Vite, Vanilla JS | Static docs, architecture explorer & download portal | — |

---

## 🚀 Quick Start

### 1. Run the Desktop Workspace

**Prerequisites (Windows 10/11):**
- [Rust & Cargo](https://rustup.rs/) + Visual Studio 2022 C++ Build Tools & CMake
- [Node.js 20+](https://nodejs.org/) + Microsoft Edge WebView2
- Optional: [Ollama](https://ollama.com/) for local models, and Piper TTS via `assistent-main/megnix_ai/src-tauri/dl_piper.ps1`

```powershell
git clone https://github.com/basavarajbaboji/megnix-ai.git
cd megnix-ai/assistent-main/megnix_ai

npm install
copy src-tauri\.env.template src-tauri\.env   # Optional: add OAuth/connector keys you want
npm run dev
```

Build release Windows installers (`.exe` NSIS & `.msi`):
```powershell
npm run build:x64
```

---

### 2. Test the Licensing Server Locally

Want to test or evaluate the Ed25519 licensing flow locally?

```powershell
cd assistent-main/license-server
npm install
npm run keygen                    # Generates a fresh Ed25519 PRIVATE_KEY & MEGNIX_LICENSE_PUBLIC_KEY
copy .dev.vars.example .dev.vars  # Set ADMIN_SECRET (and optional PRIVATE_KEY)
npm run db:setup                  # Initializes local Cloudflare D1 schema
npm run dev                       # Starts Worker on http://127.0.0.1:8787
```

Open the local Admin Deck at `http://127.0.0.1:8787/admin/dashboard?key=dev-secret` to generate keys (`MEGNIX-PRO-...`), bind devices, or test soft/hard bans. Full Cloudflare production steps are in [`assistent-main/license-server/README.md`](assistent-main/license-server/README.md).

---

### 3. Run the E2E Mobile Mesh

```powershell
# Run Rust protocol, crypto, relay, sync & transport tests
cd assistent-main/megnix_connect
cargo test --workspace -- --skip test_input_simulation_and_permission_gates

# Optional standalone relay server (also embedded inside desktop app on :9890)
cargo run -p megnix_relay
```

Then run the Flutter app inside `assistent-main/megnix_mobile`:
```powershell
flutter pub get
flutter run
```

---

## ⚠️ Platform & Experimental Notes

- **Windows 10/11 Primary Target:** The desktop backend uses Win32 UIA, WinRT OCR, Windows Registry hardware IDs, Windows COM Office skills, and PowerShell (`#[cfg(windows)]`). macOS and Linux ports will require abstracting those modules.
- **Local Storage:** Chat sessions and tool logs are persisted locally in SQLite (`%LOCALAPPDATA%\com.megnix.ai\megnix.db`); API keys and OAuth tokens are stored via the OS Credential Manager (`keyring`). Enable OS disk encryption (e.g., BitLocker) if you want database encryption at rest.
- **Experimental Bridges:** Optional WhatsApp (`@whiskeysockets/baileys`), Instagram (`instagram-private-api`), and ChatGPT OAuth connectors rely on unofficial or non-standard flows that can break or trigger account restrictions — use them strictly as opt-in tools with non-critical accounts.

---

## 📜 License & Contribution Rules

This project is **Source-Available** under [`LICENSE`](LICENSE) — **not** an OSI open-source license:

| Action | Allowed? | Notes |
| :--- | :---: | :--- |
| Clone, build, test & run locally on your own machine | ✅ Yes | For personal use, testing, evaluation & security research |
| Fork to fix bugs or build PRs back to upstream | ✅ Yes | Submit contributions via Pull Requests |
| Redistribute binaries/forks to third parties | ❌ No | Requires written permission from the Copyright Owner |
| Commercial production, SaaS hosting, or reselling forks | ❌ No | Strictly prohibited without a separate commercial license |

Pull requests, bug reports, and security feedback are welcome! See [`.github/workflows/ci.yml`](.github/workflows/ci.yml) for automated checks.
