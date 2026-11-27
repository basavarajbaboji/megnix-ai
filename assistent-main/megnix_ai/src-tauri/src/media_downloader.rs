// media_downloader.rs
// Universal Content Downloader - Media Engine (yt-dlp integration)
// Handles video and music downloads from streaming platforms

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;
use tauri::{AppHandle, Emitter};

/// Content types for routing
#[derive(Debug, Clone, PartialEq)]
pub enum ContentType {
    Installer, // .exe, .msi, .dmg, .deb
    Image,     // .png, .jpg, .gif, .webp
    Document,  // .pdf, .docx, .xlsx
    Video,     // YouTube, Vimeo, TikTok, etc.
    Audio,     // SoundCloud, direct .mp3
    Unknown,
}

/// Download quality preference
#[derive(Debug, Clone)]
pub enum Quality {
    Best,
    Worst,
    Specific(String), // e.g., "1080p", "720p"
}

impl Default for Quality {
    fn default() -> Self {
        Quality::Best
    }
}

/// Result of a media download operation
#[derive(Debug)]
#[allow(dead_code)]
pub struct MediaDownloadResult {
    pub success: bool,
    pub file_path: Option<PathBuf>,
    pub error: Option<String>,
    pub retried: bool,
}

/// Errors that can occur during media download
#[derive(Debug)]
#[allow(dead_code)]
pub enum MediaError {
    YtDlpNotFound,
    ProcessTimeout,
    ProcessFailed(String),
    NetworkError(String),
    UnsupportedPlatform(String),
    ExtractionFailed(String),
}

impl std::fmt::Display for MediaError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            MediaError::YtDlpNotFound => write!(
                f,
                "Media engine not found. Please ensure yt-dlp is available."
            ),
            MediaError::ProcessTimeout => write!(
                f,
                "Download timed out. The server may be slow or unresponsive."
            ),
            MediaError::ProcessFailed(msg) => write!(f, "Download process failed: {}", msg),
            MediaError::NetworkError(msg) => write!(f, "Network error: {}", msg),
            MediaError::UnsupportedPlatform(url) => {
                write!(f, "Unsupported platform or URL: {}", url)
            }
            MediaError::ExtractionFailed(msg) => write!(f, "Failed to extract media: {}", msg),
        }
    }
}

/// Detect content type from URL
pub fn detect_content_type(url: &str) -> ContentType {
    let url_lower = url.to_lowercase();

    // Direct file extensions
    if url_lower.ends_with(".exe")
        || url_lower.ends_with(".msi")
        || url_lower.ends_with(".dmg")
        || url_lower.ends_with(".deb")
        || url_lower.ends_with(".rpm")
        || url_lower.ends_with(".appimage")
    {
        return ContentType::Installer;
    }

    if url_lower.ends_with(".png")
        || url_lower.ends_with(".jpg")
        || url_lower.ends_with(".jpeg")
        || url_lower.ends_with(".gif")
        || url_lower.ends_with(".webp")
        || url_lower.ends_with(".svg")
    {
        return ContentType::Image;
    }

    if url_lower.ends_with(".pdf")
        || url_lower.ends_with(".docx")
        || url_lower.ends_with(".xlsx")
        || url_lower.ends_with(".pptx")
    {
        return ContentType::Document;
    }

    if url_lower.ends_with(".mp3")
        || url_lower.ends_with(".flac")
        || url_lower.ends_with(".wav")
        || url_lower.ends_with(".aac")
        || url_lower.ends_with(".ogg")
    {
        return ContentType::Audio;
    }

    if url_lower.ends_with(".mp4")
        || url_lower.ends_with(".mkv")
        || url_lower.ends_with(".avi")
        || url_lower.ends_with(".webm")
    {
        return ContentType::Video;
    }

    // Platform detection for streaming sites
    if url_lower.contains("youtube.com")
        || url_lower.contains("youtu.be")
        || url_lower.contains("vimeo.com")
        || url_lower.contains("dailymotion.com")
        || url_lower.contains("tiktok.com")
        || url_lower.contains("twitter.com")
        || url_lower.contains("instagram.com")
        || url_lower.contains("facebook.com")
        || url_lower.contains("twitch.tv")
    {
        return ContentType::Video;
    }

    if url_lower.contains("soundcloud.com")
        || url_lower.contains("bandcamp.com")
        || url_lower.contains("spotify.com")
    {
        return ContentType::Audio;
    }

    ContentType::Unknown
}

/// Get organized download folder based on content type
pub fn get_download_folder(content_type: &ContentType) -> PathBuf {
    let base = dirs_next::download_dir().unwrap_or_else(|| PathBuf::from("."));

    match content_type {
        ContentType::Installer => base.join("Installers"),
        ContentType::Image => base.join("Images"),
        ContentType::Document => base.join("Documents"),
        ContentType::Video => base.join("Videos"),
        ContentType::Audio => base.join("Music"),
        ContentType::Unknown => base,
    }
}

/// yt-dlp download URL (Windows)
const YTDLP_DOWNLOAD_URL: &str =
    "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe";

/// Get the bin directory for bundled tools
fn get_bin_dir() -> Option<PathBuf> {
    let exe_dir = std::env::current_exe().ok()?.parent()?.to_path_buf();
    Some(exe_dir.join("bin"))
}

/// Download yt-dlp automatically if not present
async fn download_ytdlp(app: &AppHandle) -> Result<PathBuf, MediaError> {
    let bin_dir = get_bin_dir().ok_or(MediaError::ProcessFailed(
        "Cannot determine bin directory".to_string(),
    ))?;
    std::fs::create_dir_all(&bin_dir).map_err(|e| MediaError::ProcessFailed(e.to_string()))?;

    let ytdlp_path = bin_dir.join("yt-dlp.exe");

    let _ = app.emit(
        "terminal-out",
        "\n[MediaDownloader] yt-dlp not found. Auto-downloading...".to_string(),
    );
    let _ = app.emit(
        "terminal-out",
        format!("[MediaDownloader] Downloading from: {}", YTDLP_DOWNLOAD_URL),
    );

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(120))
        .build()
        .map_err(|e| MediaError::NetworkError(e.to_string()))?;

    let response = client
        .get(YTDLP_DOWNLOAD_URL)
        .send()
        .await
        .map_err(|e| MediaError::NetworkError(e.to_string()))?;

    if !response.status().is_success() {
        return Err(MediaError::NetworkError(format!(
            "Failed to download yt-dlp: {}",
            response.status()
        )));
    }

    let bytes = response
        .bytes()
        .await
        .map_err(|e| MediaError::NetworkError(e.to_string()))?;

    std::fs::write(&ytdlp_path, &bytes)
        .map_err(|e| MediaError::ProcessFailed(format!("Failed to save yt-dlp: {}", e)))?;

    let _ = app.emit(
        "terminal-out",
        format!(
            "[MediaDownloader] yt-dlp downloaded successfully to: {:?}",
            ytdlp_path
        ),
    );
    crate::health::log_healing(
        "MediaDownloader",
        "Dependency Provisioning",
        crate::health::HealingSeverity::Info,
        &format!("Successfully downloaded yt-dlp.exe to {:?}", ytdlp_path),
    );

    Ok(ytdlp_path)
}

/// Find yt-dlp executable (bundled, managed, or system)
fn find_ytdlp(app: &AppHandle) -> Option<PathBuf> {
    crate::connectors::managed_toolchain::ManagedToolchain::resolve_binary("yt-dlp", app)
}

/// Ensure yt-dlp is available - download if not found (self-healing)
pub async fn ensure_ytdlp(app: &AppHandle) -> Result<PathBuf, MediaError> {
    // First, try to find existing yt-dlp via ManagedToolchain
    if let Some(path) = find_ytdlp(app) {
        return Ok(path);
    }

    // Not found - auto-download
    download_ytdlp(app).await
}

/// Update yt-dlp to the latest version
pub async fn update_ytdlp(app: &AppHandle) -> Result<PathBuf, MediaError> {
    let _ = app.emit(
        "terminal-out",
        "\n[MediaDownloader] Checking for yt-dlp updates...".to_string(),
    );

    // Force download the latest version from GitHub
    download_ytdlp(app).await
}

/// Download media using yt-dlp engine
pub async fn download_media(
    app: &AppHandle,
    url: &str,
    content_type: ContentType,
    quality: Quality,
    max_retries: u32,
) -> Result<MediaDownloadResult, MediaError> {
    // Self-healing: ensure yt-dlp is available (download if needed)
    let ytdlp_path = ensure_ytdlp(app).await?;

    let output_dir = get_download_folder(&content_type);
    std::fs::create_dir_all(&output_dir).map_err(|e| MediaError::ProcessFailed(e.to_string()))?;

    let output_template = output_dir.join("%(title)s.%(ext)s");

    let mut attempt = 0;
    let mut last_error: Option<MediaError> = None;

    while attempt < max_retries {
        attempt += 1;

        let _ = app.emit(
            "terminal-out",
            format!(
                "\n[MediaDownloader] Attempt {}/{} for: {}",
                attempt, max_retries, url
            ),
        );

        let mut cmd = Command::new(&ytdlp_path);

        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW
        }

        // Base arguments
        cmd.arg(url)
            .arg("-o")
            .arg(&output_template)
            .arg("--no-playlist")
            .arg("--newline")
            .arg("--no-warnings");

        // Quality selection
        match &quality {
            Quality::Best => {
                if content_type == ContentType::Audio {
                    cmd.arg("-x")
                        .arg("--audio-format")
                        .arg("mp3")
                        .arg("--audio-quality")
                        .arg("0");
                } else {
                    cmd.arg("-f")
                        .arg("bestvideo[ext=mp4]+bestaudio[ext=m4a]/best[ext=mp4]/best");
                }
            }
            Quality::Worst => {
                cmd.arg("-f").arg("worst");
            }
            Quality::Specific(q) => {
                cmd.arg("-f").arg(format!(
                    "bestvideo[height<={}]+bestaudio/best[height<={}]",
                    q.replace("p", ""),
                    q.replace("p", "")
                ));
            }
        }

        // Timeout and retry settings
        cmd.arg("--socket-timeout")
            .arg("30")
            .arg("--retries")
            .arg("3");

        cmd.stdout(Stdio::piped()).stderr(Stdio::piped());

        let mut child = cmd
            .spawn()
            .map_err(|e| MediaError::ProcessFailed(e.to_string()))?;

        // Stream stdout to terminal
        if let Some(stdout) = child.stdout.take() {
            let reader = BufReader::new(stdout);
            let app_clone = app.clone();

            std::thread::spawn(move || {
                for line in reader.lines().flatten() {
                    let _ = app_clone.emit("terminal-out", format!("[yt-dlp] {}", line));
                }
            });
        }

        // Capture stderr for errors
        let stderr_handle = if let Some(stderr) = child.stderr.take() {
            let reader = BufReader::new(stderr);
            Some(std::thread::spawn(move || {
                let mut errors = Vec::new();
                for line in reader.lines().flatten() {
                    errors.push(line);
                }
                errors.join("\n")
            }))
        } else {
            None
        };

        // Wait with timeout (5 minutes max)
        let timeout = Duration::from_secs(300);
        let start = std::time::Instant::now();

        loop {
            match child.try_wait() {
                Ok(Some(status)) => {
                    if status.success() {
                        let _ = app.emit(
                            "terminal-out",
                            "\n[MediaDownloader] Download completed successfully!".to_string(),
                        );
                        return Ok(MediaDownloadResult {
                            success: true,
                            file_path: Some(output_dir),
                            error: None,
                            retried: attempt > 1,
                        });
                    } else {
                        let stderr_output = stderr_handle
                            .and_then(|h| h.join().ok())
                            .unwrap_or_default();
                        last_error = Some(MediaError::ExtractionFailed(stderr_output.clone()));
                        let _ = app.emit(
                            "terminal-out",
                            format!(
                                "\n[MediaDownloader] Attempt {} failed: {}",
                                attempt, stderr_output
                            ),
                        );
                        break;
                    }
                }
                Ok(None) => {
                    if start.elapsed() > timeout {
                        let _ = child.kill();
                        last_error = Some(MediaError::ProcessTimeout);
                        let _ = app.emit(
                            "terminal-out",
                            "\n[MediaDownloader] Timeout! Killing process...".to_string(),
                        );
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
                Err(e) => {
                    last_error = Some(MediaError::ProcessFailed(e.to_string()));
                    break;
                }
            }
        }

        // Wait before retry
        if attempt < max_retries {
            let _ = app.emit(
                "terminal-out",
                format!("\n[MediaDownloader] Retrying in 2 seconds..."),
            );
            std::thread::sleep(Duration::from_secs(2));
        }
    }

    // All retries exhausted
    let error = last_error.unwrap_or(MediaError::ProcessFailed("Unknown error".to_string()));
    let _ = app.emit(
        "terminal-out",
        format!(
            "\n[MediaDownloader] All {} attempts failed: {}",
            max_retries, error
        ),
    );

    Err(error)
}
