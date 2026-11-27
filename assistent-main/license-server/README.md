# Megnix AI Self-Hosted License Server

Cloudflare Workers + D1 + KV + Ed25519 licensing backend with an Admin Dashboard, hardware-bound token signing, trust scoring, quarantine, soft bans, hard bans, and device transfers — provided under the repository's [Source-Available License](../../LICENSE) for **testing, evaluation, and upstream contributions** (not third-party production redistribution without permission).

Paired cleanly with:
- Desktop Rust verification: `assistent-main/megnix_ai/src-tauri/src/security/{token.rs,license_manager.rs,hwid.rs}`
- Mesh crate verification: `assistent-main/megnix_connect/megnix_desktop/src/license.rs`

---

## Features

- **Asymmetric Ed25519 Signatures:** Tokens are signed server-side via `@noble/curves/ed25519` and verified offline in Rust using `ed25519-dalek`.
- **Hardware Binding:** Ties license keys to a SHA-256 hardware fingerprint (`hw_fingerprint`) plus device nickname.
- **L1 + KV Caching & Rate Limiting:** Protects D1 database reads under load with isolate L1 cache, Cloudflare KV caching, load shedding, and write throttling.
- **Operational Admin Deck (`/admin/dashboard`):**
  - Generate single or batch license keys (`Free`, `Pro`, `Enterprise`)
  - Inspect bound devices, trust scores, and audit logs
  - Trigger `soft_ban` (with countdown timer), `hard_ban`, `quarantined` warnings, or device transfers
  - Emergency global kill-switches (`pause_activations`, `disable_refreshes`)

---

## Local Development Setup

```powershell
cd assistent-main/license-server
npm install
copy .dev.vars.example .dev.vars
npm run db:setup
npm run dev
```

- Worker listens on `http://127.0.0.1:8787`
- Local Admin Dashboard: `http://127.0.0.1:8787/admin/dashboard?key=dev-secret` (or whatever `ADMIN_SECRET` you set in `.dev.vars`)
- If `PRIVATE_KEY` is omitted in `.dev.vars`, local dev on `127.0.0.1` / `localhost` uses the built-in deterministic test keypair whose public key (`8a88e3dd7409f195fd52db2d3cba5d72ca6709bf1d94121bf3748801b40f6f5c`) matches the default Rust dev fallback.

---

## Production Deployment (Cloudflare Workers)

1. **Generate your own Ed25519 keypair (mandatory for production):**
   ```powershell
   npm run keygen
   ```
   Save `PRIVATE_KEY` and `MEGNIX_LICENSE_PUBLIC_KEY`.

2. **Create Cloudflare D1 & KV resources:**
   ```powershell
   npx wrangler d1 create megnix-license-db
   npx wrangler kv namespace create LICENSE_CACHE
   ```
   Put the returned IDs into `wrangler.toml`, then apply the schema remotely:
   ```powershell
   npx wrangler d1 execute megnix-license-db --remote --file=./schema.sql
   ```

3. **Set Cloudflare secrets:**
   ```powershell
   npx wrangler secret put ADMIN_SECRET
   npx wrangler secret put PRIVATE_KEY
   ```
   > **Security note:** Non-local deployments fail closed if `ADMIN_SECRET` or `PRIVATE_KEY` is missing.

4. **Deploy:**
   ```powershell
   npm run deploy
   ```

5. **Wire your desktop build to your Worker:**
   Set both variables in `assistent-main/megnix_ai/src-tauri/.env` (or compile-time environment before `cargo build` / `npm run build:x64`):
   ```env
   MEGNIX_LICENSE_API_URL=https://your-worker.your-subdomain.workers.dev
   MEGNIX_LICENSE_PUBLIC_KEY=<your_64_char_hex_public_key>
   ```

---

## API Endpoints

| Method | Path | Auth | Purpose |
| :--- | :--- | :--- | :--- |
| `GET` | `/health` | Public | Health check |
| `GET` | `/api/version` | Public | Minimum/latest client version metadata |
| `POST` | `/api/license/activate` | Public | Activate a key & bind `device_id`, returns signed token |
| `POST` | `/api/license/refresh` | Public | Refresh token & enforce trust/ban/quarantine status |
| `GET` | `/admin/dashboard?key=...` | `ADMIN_SECRET` | Web admin UI |
| `GET` | `/admin/public-key?key=...` | `ADMIN_SECRET` | Returns active hex & Rust `[u8; 32]` public key |
| `GET/POST` | `/admin/api/*?key=...` | `ADMIN_SECRET` | License & device management endpoints |
