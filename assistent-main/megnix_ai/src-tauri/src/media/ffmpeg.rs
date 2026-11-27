// src-tauri/src/media/ffmpeg.rs

use std::path::{Path, PathBuf};
use std::process::Command;
use tauri::AppHandle;
use tauri::Manager;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct VideoMetadata {
    pub duration_secs: f64,
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub codec: String,
}

pub struct Ffmpeg;

impl Ffmpeg {
    /// Resolve FFmpeg/FFprobe binaries via ManagedToolchain
    pub fn resolve_bin(binary_name: &str, app: &AppHandle) -> PathBuf {
        use crate::connectors::managed_toolchain::ManagedToolchain;
        if let Some(path) = ManagedToolchain::resolve_binary(binary_name, app) {
            path
        } else {
            PathBuf::from(binary_name)
        }
    }

    /// Extract video metadata using FFprobe
    pub fn get_video_metadata(video_path: &Path, app: &AppHandle) -> anyhow::Result<VideoMetadata> {
        let ffprobe = Self::resolve_bin("ffprobe", app);
        let output = Command::new(&ffprobe)
            .args([
                "-v",
                "error",
                "-select_streams",
                "v:0",
                "-show_entries",
                "stream=width,height,avg_frame_rate,codec_name",
                "-show_entries",
                "format=duration",
                "-of",
                "json",
                video_path
                    .to_str()
                    .ok_or_else(|| anyhow::anyhow!("Invalid video path"))?,
            ])
            .output()?;

        if !output.status.success() {
            let err = String::from_utf8_lossy(&output.stderr);
            anyhow::bail!("FFprobe failed: {}", err);
        }

        let json_val: serde_json::Value = serde_json::from_slice(&output.stdout)?;

        let duration_secs = json_val["format"]["duration"]
            .as_str()
            .and_then(|d| d.parse::<f64>().ok())
            .unwrap_or(0.0);

        let stream = &json_val["streams"][0];
        let width = stream["width"].as_u64().unwrap_or(0) as u32;
        let height = stream["height"].as_u64().unwrap_or(0) as u32;
        let codec = stream["codec_name"]
            .as_str()
            .unwrap_or("unknown")
            .to_string();

        let fps = if let Some(fps_str) = stream["avg_frame_rate"].as_str() {
            if let Some((num, den)) = fps_str.split_once('/') {
                let n = num.parse::<f64>().unwrap_or(0.0);
                let d = den.parse::<f64>().unwrap_or(1.0);
                if d > 0.0 {
                    n / d
                } else {
                    0.0
                }
            } else {
                fps_str.parse::<f64>().unwrap_or(0.0)
            }
        } else {
            0.0
        };

        Ok(VideoMetadata {
            duration_secs,
            width,
            height,
            fps,
            codec,
        })
    }

    /// Extract audio to a mono 16kHz WAV file
    pub fn extract_audio(
        video_path: &Path,
        output_audio_path: &Path,
        app: &AppHandle,
    ) -> anyhow::Result<()> {
        let ffmpeg = Self::resolve_bin("ffmpeg", app);
        let output = Command::new(&ffmpeg)
            .args([
                "-y",
                "-i",
                video_path.to_str().unwrap(),
                "-vn", // skip video
                "-acodec",
                "pcm_s16le",
                "-ar",
                "16000",
                "-ac",
                "1",
                output_audio_path.to_str().unwrap(),
            ])
            .output()?;

        if !output.status.success() {
            let err = String::from_utf8_lossy(&output.stderr);
            anyhow::bail!("FFmpeg audio extraction failed: {}", err);
        }

        Ok(())
    }

    /// Run scene-cut detection and extract keyframes in a single pass.
    /// Returns a list of (image_path, timestamp_secs)
    pub fn extract_keyframes(
        video_path: &Path,
        output_dir: &Path,
        fps: f64,
        app: &AppHandle,
    ) -> anyhow::Result<Vec<(PathBuf, f64)>> {
        let ffmpeg = Self::resolve_bin("ffmpeg", app);

        // Single pass: extract frames at specified FPS, log timestamps, and save to output_dir
        let output_pattern = output_dir.join("scene_%03d.jpg");

        let output = Command::new(&ffmpeg)
            .args([
                "-y",
                "-i",
                video_path.to_str().unwrap(),
                "-vf",
                &format!("fps={},showinfo", fps),
                "-vsync",
                "vfr",
                output_pattern.to_str().unwrap(),
            ])
            .output()?;

        if !output.status.success() {
            let err = String::from_utf8_lossy(&output.stderr);
            anyhow::bail!("FFmpeg keyframe extraction failed: {}", err);
        }

        // Parse stderr to match frame indices with their timestamps
        let stderr = String::from_utf8_lossy(&output.stderr);
        let mut frames = Vec::new();

        // Stderr showinfo outputs look like:
        // [Parsed_showinfo_x @ ...] n:   0 pts:   54000 pts_time:2.250000 ...
        for line in stderr.lines() {
            if line.contains("Parsed_showinfo") && line.contains("pts_time:") {
                if let Some(n_pos) = line.find("n:") {
                    let after_n = &line[n_pos + 2..].trim_start();
                    let n_str: String =
                        after_n.chars().take_while(|c| c.is_ascii_digit()).collect();
                    if let Ok(n_idx) = n_str.parse::<u32>() {
                        if let Some(pts_pos) = line.find("pts_time:") {
                            let after_pts = &line[pts_pos + 9..].trim_start();
                            let pts_str: String = after_pts
                                .chars()
                                .take_while(|c| c.is_ascii_digit() || *c == '.')
                                .collect();
                            if let Ok(pts_time) = pts_str.parse::<f64>() {
                                // FFmpeg outputs scene_001.jpg for index 0, scene_002.jpg for index 1, etc.
                                let frame_file_name = format!("scene_{:03}.jpg", n_idx + 1);
                                let frame_path = output_dir.join(frame_file_name);
                                if frame_path.exists() {
                                    frames.push((frame_path, pts_time));
                                }
                            }
                        }
                    }
                }
            }
        }

        Ok(frames)
    }
}
