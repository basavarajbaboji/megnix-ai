# Megnix AI Desktop (`megnix_ai`)

Tauri v2 + Rust desktop client for Windows 10/11 featuring local Ollama + BYOK cloud model routing, Monaco workspace canvas, MCP tool hosting, Windows UI Automation, voice pipeline, and E2E mobile mesh integration.

> **License:** Source-available for local testing, personal use, and upstream Pull Requests only. See [`../../LICENSE`](../../LICENSE) — redistribution and commercial/production forks are restricted.

## Prerequisites (Windows 10 / 11)

1. **Rust & Cargo** (`https://rustup.rs/`)
2. **Visual Studio 2022** (or Build Tools) with **Desktop development with C++** and **CMake**
3. **Node.js 20+** (`node` is also used at runtime if you enable optional WhatsApp/Instagram Node bridges)
4. **Microsoft Edge WebView2** (preinstalled on Windows 11)
5. **Optional Local AI & Voice:**
   - **Ollama** (`http://127.0.0.1:11434`) for offline local models
   - **Piper TTS**: run `powershell -ExecutionPolicy Bypass -File .\src-tauri\dl_piper.ps1` inside `assistent-main/megnix_ai`

## Environment Configuration

1. Copy the template:
   ```powershell
   copy src-tauri\.env.template src-tauri\.env
   ```
2. Fill in **only** the integrations you want to use:
   - **LLM API Keys** (OpenAI, Anthropic, Gemini, Mistral, ElevenLabs) can be entered directly in **Settings → API Keys** inside the app (saved to Windows Credential Manager via `keyring`).
   - **Google / Microsoft / Telegram / Discord / Slack** connectors require your own OAuth client IDs or API credentials in `src-tauri/.env`.
   - **Self-Hosted Licensing (Optional):** The app runs free without any license key. To connect to your own [`license-server`](../license-server/README.md), set `MEGNIX_LICENSE_API_URL` and `MEGNIX_LICENSE_PUBLIC_KEY`.

## Running & Building

```powershell
# Install JS dependencies
npm install

# Run in development mode
npm run dev

# Build 64-bit Windows installers (.exe NSIS and .msi)
npm run build:x64

# Build 32-bit Windows NSIS installer (.exe)
npm run build:x86
```

### Optional Cargo Features

Inside `src-tauri/Cargo.toml`:
- `local-whisper` — enables `whisper-rs` offline speech-to-text compilation
- `full_duplex` — enables full-duplex live voice mode checks

### Runtime Verification

```powershell
cd src-tauri
cargo check
cargo test --test architecture
```
