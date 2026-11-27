---
name: winget
description: Install, update, search, and remove Windows packages via winget
---

# winget Skill

Use when the user wants to install, update, uninstall, or search for Windows applications and CLI tools.

## Before You Start

1. Verify winget is available: `winget --version` via `execute_power_shell`.
2. On older Windows builds, App Installer may need updating from the Microsoft Store.
3. Admin rights may be required for some installs — use `run_as_admin` only when necessary and with user awareness.

## Workflow

1. **Search** for the correct package id (never guess ids):
   ```powershell
   winget search "<app name>"
   ```
2. **Show details** before install:
   ```powershell
   winget show <Package.Id>
   ```
3. **Install / update / remove** with explicit id and agreements accepted:
   ```powershell
   winget install --id <Package.Id> -e --accept-package-agreements --accept-source-agreements
   ```
4. **Verify** — `winget list --id <Package.Id>` or run the installed binary with `--version`.
5. **Report** — package id, version, and outcome.

## Common Commands

| Task | Command |
|------|---------|
| Search | `winget search firefox` |
| Install | `winget install --id Mozilla.Firefox -e --accept-package-agreements --accept-source-agreements` |
| Upgrade one | `winget upgrade --id <Package.Id> -e` |
| Upgrade all | `winget upgrade --all` |
| Uninstall | `winget uninstall --id <Package.Id> -e` |
| List installed | `winget list` |
| Export list | `winget export -o packages.json` |
| Import list | `winget import -i packages.json` |

## Useful Package IDs

| Tool | Package ID |
|------|------------|
| Git | `Git.Git` |
| FFmpeg | `Gyan.FFmpeg` |
| yt-dlp | `yt-dlp.yt-dlp` |
| Node.js | `OpenJS.NodeJS.LTS` |
| Python | `Python.Python.3.12` |
| VS Code | `Microsoft.VisualStudioCode` |

Always run `winget search` to confirm the id on this machine — ids can change.

## Flags Reference

- `-e` / `--exact` — require exact package id match
- `--accept-package-agreements` — auto-accept license prompts (needed for non-interactive runs)
- `--accept-source-agreements` — accept source terms
- `-h` — silent install where supported
- `--scope user` — per-user install without admin (when supported)

## Safety

- Never mass-uninstall without explicit user confirmation.
- Show the package id and name before installing unknown software.
- Prefer `winget show` over guessing install commands.
- If winget fails, report the exact stderr — do not claim success.

## Errors

- `No package found` — search again with different terms or check spelling
- `Administrator privileges required` — retry with elevation or suggest `--scope user`
- `Already installed` — use `winget upgrade` instead
