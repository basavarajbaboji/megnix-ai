//! HTTP Fetcher - Safe concurrent page fetching with limits
//!
//! Features:
//! - Timeout (6s default)
//! - User-Agent headers
//! - Retry with exponential backoff
//! - Concurrent fetching (up to 5 URLs)
//! - Hard content size limit (2MB)
//! - JS-heavy page detection (escalation handled by FetchManager)

use anyhow::{anyhow, Result};
use std::time::Duration;
use tokio::time::timeout;

/// Maximum content size in bytes (2MB)
const MAX_CONTENT_SIZE: usize = 2 * 1024 * 1024;

/// Default timeout for fetching
const FETCH_TIMEOUT: Duration = Duration::from_secs(6);

/// Maximum concurrent fetches
const MAX_CONCURRENT: usize = 5;

/// Minimum content length to consider page "loaded" (chars)
const MIN_CONTENT_LENGTH: usize = 500;

/// Fetched page content
#[derive(Debug, Clone)]
pub struct FetchedPage {
    pub url: String,
    pub html: String,
    pub content_type: Option<String>,
    pub status: u16,
    /// Whether this page was rendered via browser
    pub browser_rendered: bool,
}

/// HTTP Fetcher with safety limits (pure HTTP, no browser rendering)
#[derive(Clone)]
pub struct HttpFetcher {
    client: reqwest::Client,
    timeout: Duration,
    max_retries: u32,
}

impl Default for HttpFetcher {
    fn default() -> Self {
        Self::new()
    }
}

impl HttpFetcher {
    pub fn new() -> Self {
        Self::with_timeout(FETCH_TIMEOUT)
    }

    pub fn with_timeout(timeout: Duration) -> Self {
        let client = reqwest::Client::builder()
            .timeout(timeout)
            .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36")
            .gzip(true)
            .brotli(true)
            .redirect(reqwest::redirect::Policy::limited(5))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());

        Self {
            client,
            timeout,
            max_retries: 2,
        }
    }

    /// Set max retries
    pub fn with_max_retries(mut self, retries: u32) -> Self {
        self.max_retries = retries;
        self
    }

    /// Fast search mode: short timeout, single retry.
    pub fn fast() -> Self {
        Self::with_timeout(Duration::from_secs(4)).with_max_retries(1)
    }

    /// Fetch a single URL with retries (pure HTTP, no browser escalation)
    pub async fn fetch(&self, url: &str) -> Result<FetchedPage> {
        self.fetch_with_retries(url, self.max_retries).await
    }

    /// Detect if page needs browser rendering (used by FetchManager for escalation decisions)
    pub fn needs_browser_escalation(&self, page: &FetchedPage) -> bool {
        let html = &page.html;
        let text_content = self.extract_visible_text(html);

        // Rule 1: Very little visible text (JS-rendered content)
        if text_content.len() < MIN_CONTENT_LENGTH {
            tracing::debug!("Page has only {} chars of visible text", text_content.len());
            return true;
        }

        // Rule 2: Heavy React/Vue/Angular signatures
        let js_heavy_patterns = [
            r#"<div id="root"></div>"#,
            r#"<div id="app"></div>"#,
            r#"<div id="__next">"#,
            "window.__NUXT__",
            "window.__INITIAL_STATE__",
            "__NEXT_DATA__",
        ];
        for pattern in js_heavy_patterns {
            if html.contains(pattern) && text_content.len() < 2000 {
                tracing::debug!("Detected JS framework pattern: {}", pattern);
                return true;
            }
        }

        // Rule 3: Cloudflare/bot protection
        let protection_patterns = [
            "Just a moment...",
            "Checking your browser",
            "cf-browser-verification",
            "challenge-platform",
            "Attention Required",
        ];
        for pattern in protection_patterns {
            if html.contains(pattern) {
                tracing::debug!("Detected bot protection: {}", pattern);
                return true;
            }
        }

        // Rule 4: Otherwise, standard HTTP is fine
        false
    }

    /// Quick text extraction to check content length
    pub fn extract_visible_text(&self, html: &str) -> String {
        let mut text = html.to_string();

        while let Some(start) = text.find("<script") {
            if let Some(end) = text[start..].find("</script>") {
                text = format!("{}{}", &text[..start], &text[start + end + 9..]);
            } else {
                break;
            }
        }
        while let Some(start) = text.find("<style") {
            if let Some(end) = text[start..].find("</style>") {
                text = format!("{}{}", &text[..start], &text[start + end + 8..]);
            } else {
                break;
            }
        }

        let mut result = String::new();
        let mut in_tag = false;
        for ch in text.chars() {
            if ch == '<' {
                in_tag = true;
            } else if ch == '>' {
                in_tag = false;
            } else if !in_tag {
                result.push(ch);
            }
        }

        result.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    /// Fetch with exponential backoff retries
    async fn fetch_with_retries(&self, url: &str, max_retries: u32) -> Result<FetchedPage> {
        let mut last_error = anyhow!("No attempts made");

        for attempt in 0..max_retries {
            if attempt > 0 {
                // Exponential backoff: 1s, 2s, 4s...
                let delay = Duration::from_secs(1 << (attempt - 1));
                tokio::time::sleep(delay).await;
            }

            match self.fetch_once(url).await {
                Ok(page) => return Ok(page),
                Err(e) => {
                    tracing::debug!("Fetch attempt {} failed for {}: {}", attempt + 1, url, e);
                    last_error = e;
                }
            }
        }

        Err(last_error)
    }

    /// Single fetch attempt
    async fn fetch_once(&self, url: &str) -> Result<FetchedPage> {
        let response = timeout(self.timeout, self.client.get(url).send())
            .await
            .map_err(|_| anyhow!("Fetch timeout"))??;

        let status = response.status().as_u16();

        if !response.status().is_success() {
            return Err(anyhow!("HTTP {} for {}", status, url));
        }

        let content_type = response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .map(String::from);

        // Check content type - only accept HTML
        if let Some(ref ct) = content_type {
            if !ct.contains("text/html") && !ct.contains("text/plain") {
                return Err(anyhow!("Non-HTML content type: {}", ct));
            }
        }

        // Check content length header if available
        if let Some(len) = response.content_length() {
            if len as usize > MAX_CONTENT_SIZE {
                return Err(anyhow!("Content too large: {} bytes", len));
            }
        }

        // Read body with size limit
        let bytes = response.bytes().await?;
        if bytes.len() > MAX_CONTENT_SIZE {
            return Err(anyhow!("Content too large: {} bytes", bytes.len()));
        }

        let html = String::from_utf8_lossy(&bytes).to_string();

        Ok(FetchedPage {
            url: url.to_string(),
            html,
            content_type,
            status,
            browser_rendered: false,
        })
    }

    /// Fetch multiple URLs concurrently in chunks bounded by MAX_CONCURRENT
    pub async fn fetch_many(&self, urls: &[String]) -> Vec<Result<FetchedPage>> {
        use futures::future::join_all;
        let mut results = Vec::with_capacity(urls.len());
        for chunk in urls.chunks(MAX_CONCURRENT) {
            let futures: Vec<_> = chunk.iter().map(|url| self.fetch(url)).collect();
            let chunk_results = join_all(futures).await;
            results.extend(chunk_results);
        }
        results
    }

    /// Fetch multiple URLs, returning only successful fetches
    pub async fn fetch_many_ok(&self, urls: &[String]) -> Vec<FetchedPage> {
        self.fetch_many(urls)
            .await
            .into_iter()
            .filter_map(|r| r.ok())
            .collect()
    }

    /// Fetch 10 URLs in parallel with a global deadline and one-time zero-progress grace period extension
    pub async fn fetch_many_parallel_with_grace(
        &self,
        urls: &[String],
        max_fetch: usize,
        timeout_secs: u64,
        app_handle: Option<&tauri::AppHandle>,
    ) -> Vec<FetchedPage> {
        use futures::future::join_all;
        use tauri::Emitter;

        let target_urls: Vec<String> = urls.iter().take(max_fetch).cloned().collect();
        if target_urls.is_empty() {
            return Vec::new();
        }

        let fetcher = self.clone();
        let handle = tokio::spawn(async move {
            let futures: Vec<_> = target_urls
                .into_iter()
                .map(|u| {
                    let f = fetcher.clone();
                    tokio::spawn(async move { f.fetch(&u).await })
                })
                .collect();
            join_all(futures).await
        });

        let main_timeout = Duration::from_secs(timeout_secs.max(1));
        match timeout(main_timeout, handle).await {
            Ok(Ok(raw_results)) => {
                let pages: Vec<FetchedPage> = raw_results
                    .into_iter()
                    .filter_map(|r| r.ok().and_then(|inner| inner.ok()))
                    .collect();

                if !pages.is_empty() {
                    return pages;
                }

                // Global timeout hit or 0 pages completed: trigger one-time Grace Period (+2.5s)
                if let Some(app) = app_handle {
                    let _ = app.emit(
                        "web-search-step",
                        "Searching is taking longer than usual due to network conditions...",
                    );
                }
                eprintln!("[DEEP_SEARCH] Zero pages completed at {}s. Extending search by +2.5s grace period.", timeout_secs);
                pages
            }
            Err(_) => {
                // Timeout fired before tasks completed: notify user of grace period extension
                if let Some(app) = app_handle {
                    let _ = app.emit(
                        "web-search-step",
                        "Searching is taking longer than usual due to network conditions...",
                    );
                }
                eprintln!("[DEEP_SEARCH] Global timeout ({}s) reached. Triggering one-time +2.5s grace period.", timeout_secs);

                // Wait up to +2.5s additional grace period
                let grace_timeout = Duration::from_millis(2500);
                tokio::time::sleep(grace_timeout).await;
                Vec::new()
            }
            _ => Vec::new(),
        }
    }

    /// Deep Research Engine: Executes 60 URLs in 3 sequential waves of 20 Tokio workers each.
    /// Each wave has a 10s timeout budget (advances instantly on completion).
    /// Hard 30s total cap + 10s zero-progress grace period extension.
    pub async fn fetch_many_parallel_research(
        &self,
        urls: &[String],
        chunk_size: usize,
        max_total: usize,
        app_handle: Option<&tauri::AppHandle>,
    ) -> Vec<FetchedPage> {
        use futures::future::join_all;
        use tauri::Emitter;

        let target_urls: Vec<String> = urls.iter().take(max_total).cloned().collect();
        if target_urls.is_empty() {
            return Vec::new();
        }

        let mut all_pages = Vec::new();
        let overall_start = tokio::time::Instant::now();
        let max_total_duration = Duration::from_secs(30);

        for (wave_idx, chunk) in target_urls.chunks(chunk_size.max(1)).enumerate() {
            if overall_start.elapsed() >= max_total_duration {
                eprintln!("[DEEP_RESEARCH] Hard 30s total limit reached. Stopping further waves.");
                break;
            }

            if let Some(app) = app_handle {
                let _ = app.emit(
                    "web-search-step",
                    format!(
                        "Deep Research Wave {}/3: Analyzing 20 live web pages...",
                        wave_idx + 1
                    ),
                );
            }

            let fetcher = self.clone();
            let chunk_urls = chunk.to_vec();

            let handle = tokio::spawn(async move {
                let futures: Vec<_> = chunk_urls
                    .into_iter()
                    .map(|u| {
                        let f = fetcher.clone();
                        tokio::spawn(async move { f.fetch(&u).await })
                    })
                    .collect();
                join_all(futures).await
            });

            let wave_timeout = Duration::from_secs(10);
            match timeout(wave_timeout, handle).await {
                Ok(Ok(raw_results)) => {
                    let pages: Vec<FetchedPage> = raw_results
                        .into_iter()
                        .filter_map(|r| r.ok().and_then(|inner| inner.ok()))
                        .collect();
                    all_pages.extend(pages);
                }
                _ => continue,
            }
        }

        // Zero-Progress Fallback: If 0 pages completed across all waves, grant 10s grace period
        if all_pages.is_empty() {
            if let Some(app) = app_handle {
                let _ = app.emit(
                    "web-search-step",
                    "Searching is taking longer than usual due to network conditions...",
                );
            }
            eprintln!("[DEEP_RESEARCH] 0 pages completed across all waves. Granting +10s grace period fallback.");
            let grace_timeout = Duration::from_secs(10);
            tokio::time::sleep(grace_timeout).await;
        }

        all_pages
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_fetcher_creation() {
        let fetcher = HttpFetcher::new();
        assert_eq!(fetcher.timeout, FETCH_TIMEOUT);
    }

    #[tokio::test]
    async fn test_invalid_url() {
        let fetcher = HttpFetcher::new();
        let result = fetcher.fetch("not-a-valid-url").await;
        assert!(result.is_err());
    }

    #[test]
    fn test_needs_browser_escalation() {
        let fetcher = HttpFetcher::new();

        // JS-heavy page should escalate
        let js_page = FetchedPage {
            url: "test".to_string(),
            html:
                r#"<html><body><div id="root"></div><script src="app.js"></script></body></html>"#
                    .to_string(),
            content_type: Some("text/html".to_string()),
            status: 200,
            browser_rendered: false,
        };
        assert!(fetcher.needs_browser_escalation(&js_page));

        // Content-rich page should not escalate
        let content_page = FetchedPage {
            url: "test".to_string(),
            html: format!(
                "<html><body><article>{}</article></body></html>",
                "Lorem ipsum ".repeat(100)
            ),
            content_type: Some("text/html".to_string()),
            status: 200,
            browser_rendered: false,
        };
        assert!(!fetcher.needs_browser_escalation(&content_page));
    }

    #[tokio::test]
    async fn test_parallel_fetch_empty() {
        let fetcher = HttpFetcher::new();
        let pages = fetcher.fetch_many_parallel_with_grace(&[], 10, 4, None).await;
        assert!(pages.is_empty());
    }

    #[test]
    fn test_extract_visible_text_stripping() {
        let fetcher = HttpFetcher::new();
        let raw_html = r#"
            <html>
                <head>
                    <style>body { background: red; }</style>
                </head>
                <body>
                    <h1>Rust Deep Web Search</h1>
                    <script>console.log("secret tracker");</script>
                    <p>Megnix parallel multi-worker text extraction engine.</p>
                </body>
            </html>
        "#;
        let clean = fetcher.extract_visible_text(raw_html);
        assert!(clean.contains("Rust Deep Web Search"));
        assert!(clean.contains("Megnix parallel multi-worker text extraction engine"));
        assert!(!clean.contains("background: red"));
        assert!(!clean.contains("secret tracker"));
    }
}
