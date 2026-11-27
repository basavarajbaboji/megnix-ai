---
name: yt-dlp
description: Download and extract online video, audio, playlists, and metadata
---

# yt-dlp Skill

Use when the user wants to download video/audio from URLs, playlists, channels, or extract metadata/subtitles.

## Before You Start

1. Confirm `yt-dlp` is installed: `yt-dlp --version` via `execute_power_shell`.
2. If missing, load the `winget` skill and install: `winget install yt-dlp`, or guide the user to install manually.
3. Choose an output folder under the user's downloads or documents scope — never hardcode paths.

## Workflow

1. **Clarify intent** — single video, playlist, audio-only, subtitles, quality, format.
2. **Inspect (optional)** — list formats without downloading:
   ```powershell
   yt-dlp -F "<URL>"
   ```
3. **Download** — use explicit output template with a resolved folder:
   ```powershell
   $out = Join-Path ([Environment]::GetFolderPath("UserProfile")) "Downloads"
   yt-dlp -o "$out\%(title)s.%(ext)s" "<URL>"
   ```
4. **Verify** — check file exists and size via `file_system_op` metadata.
5. **Report** — output path, format, duration if known.

## Common Commands

| Task | Command |
|------|---------|
| Best quality video | `yt-dlp "<URL>"` |
| Audio only (mp3) | `yt-dlp -x --audio-format mp3 "<URL>"` |
| Specific format id | `yt-dlp -f <ID> "<URL>"` |
| Playlist | `yt-dlp --yes-playlist "<PLAYLIST_URL>"` |
| Subtitles only | `yt-dlp --write-subs --skip-download "<URL>"` |
| Metadata JSON | `yt-dlp -j "<URL>"` |
| Resume partial | `yt-dlp -c "<URL>"` |

## Output Templates

- `%(title)s.%(ext)s` — title + extension
- `%(uploader)s - %(title)s.%(ext)s` — uploader prefix
- Always quote URLs and paths with spaces.

## Authentication & Restrictions

- Age-restricted or member content may need cookies: `--cookies-from-browser chrome` (only if user explicitly allows).
- Geo blocks: mention VPN/proxy limitations honestly; do not bypass illegally.
- Never download copyrighted content the user has no right to access.

## Safety

- Confirm destination folder before large playlist downloads.
- Use `--playlist-end N` to limit playlist size when testing.
- Read terminal output — never claim success without verifying the file exists.

## Errors

- `ERROR: Unsupported URL` — site may be unsupported; try updating: `yt-dlp -U`
- `ffmpeg not found` — install ffmpeg (load `ffmpeg` skill) for merge/audio extraction
- HTTP 403 — may need cookies or updated yt-dlp
