---
name: ffmpeg
description: Convert, trim, merge, compress, and extract audio/video with ffmpeg
---

# FFmpeg Skill

Use when the user needs media conversion, audio extraction, trimming, compression, merging, or frame capture.

## Before You Start

1. Verify ffmpeg is installed: `ffmpeg -version` via `execute_power_shell`.
2. If missing, load the `winget` skill: `winget install Gyan.FFmpeg` (confirm id with `winget search ffmpeg`).
3. Work with absolute paths resolved at runtime — use `Resolve-Path` or `Join-Path`; never hardcode drive letters or usernames.

## Workflow

1. **Inspect input** — confirm file exists via `file_system_op`; probe with:
   ```powershell
   ffprobe -hide_banner -i "<input>"
   ```
2. **Plan operation** — transcode, extract audio, trim, resize, merge, etc.
3. **Run ffmpeg** — always quote paths; write output to user documents/downloads unless specified otherwise.
4. **Verify** — check output file size and duration with `ffprobe` or metadata.
5. **Report** — input/output paths, codec, and result.

## Common Commands

| Task | Command |
|------|---------|
| Video → MP3 | `ffmpeg -i "input.mp4" -vn -acodec libmp3lame -q:a 2 "output.mp3"` |
| Compress H.264 | `ffmpeg -i "input.mp4" -vcodec libx264 -crf 28 "output.mp4"` |
| Trim by time | `ffmpeg -ss 00:01:00 -to 00:02:30 -i "input.mp4" -c copy "clip.mp4"` |
| Resize 1080p | `ffmpeg -i "input.mp4" -vf scale=-2:1080 "output.mp4"` |
| Merge video+audio | `ffmpeg -i "video.mp4" -i "audio.m4a" -c copy "merged.mp4"` |
| Extract frame | `ffmpeg -ss 00:00:05 -i "input.mp4" -frames:v 1 "frame.jpg"` |
| GIF | `ffmpeg -i "input.mp4" -vf "fps=10,scale=480:-1" "out.gif"` |
| Concat files | See concat demuxer below |

## Concat Multiple Files

Create a list file `list.txt`:
```
file 'part1.mp4'
file 'part2.mp4'
```
Then:
```powershell
ffmpeg -f concat -safe 0 -i list.txt -c copy "merged.mp4"
```

## Quality Guidelines

- **CRF** (libx264): 18–23 = high quality, 28+ = smaller files
- **Audio MP3**: `-q:a 2` is good default; `-q:a 0` is highest VBR quality
- Use `-c copy` when trimming/remuxing without re-encoding (fast, lossless)

## Safety

- Never overwrite the only copy of a file without confirmation — use a new output name first.
- Re-encoding large files takes time — prefer headless terminal for long jobs.
- Read stderr for actual errors; exit code 0 with warnings may still be OK.

## Errors

- `Unknown encoder` — codec not built into this ffmpeg build; try libx264/libmp3lame or install full build
- `Invalid argument` — check quoting, path spaces, and filter syntax
- `Permission denied` — output path may be locked or need different folder
