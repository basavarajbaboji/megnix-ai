//! Search Provider - Web search via Google Scraper with DuckDuckGo fallback
//!
//! Uses trait-based design for easy provider swapping.

use anyhow::{anyhow, Result};
use serde::{Deserialize, Serialize};
use std::env;

/// Search result from web search
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchResult {
    /// URL of the result
    pub url: String,
    /// Title of the page
    pub title: String,
    /// Snippet/description from search
    pub snippet: Option<String>,
    /// Position in search results (1-indexed)
    pub position: usize,
}

/// Trait for search providers - allows easy swapping
#[async_trait::async_trait]
pub trait SearchProvider: Send + Sync {
    async fn search(&self, query: &str, max_results: usize) -> Result<Vec<SearchResult>>;
}

// ============================================================================
// Helper for Browser-like Human Footprint Headers
// ============================================================================

fn get_browser_headers(referer: &str) -> reqwest::header::HeaderMap {
    let mut headers = reqwest::header::HeaderMap::new();
    headers.insert(
        "accept",
        "text/html,application/xhtml+xml,application/xml;q=0.9,image/avif,image/webp,image/apng,*/*;q=0.8,application/signed-exchange;v=b3;q=0.7"
            .parse()
            .unwrap(),
    );
    headers.insert("accept-language", "en-US,en;q=0.9".parse().unwrap());
    headers.insert("referer", referer.parse().unwrap());
    headers.insert("upgrade-insecure-requests", "1".parse().unwrap());

    // User-agent client hints to match a real modern Chrome browser on Windows
    headers.insert(
        "Sec-Ch-Ua",
        "\"Chromium\";v=\"124\", \"Google Chrome\";v=\"124\", \"Not-A.Brand\";v=\"99\""
            .parse()
            .unwrap(),
    );
    headers.insert("Sec-Ch-Ua-Mobile", "?0".parse().unwrap());
    headers.insert("Sec-Ch-Ua-Platform", "\"Windows\"".parse().unwrap());

    // Navigation metadata headers
    headers.insert("Sec-Fetch-Dest", "document".parse().unwrap());
    headers.insert("Sec-Fetch-Mode", "navigate".parse().unwrap());
    headers.insert("Sec-Fetch-Site", "none".parse().unwrap());
    headers.insert("Sec-Fetch-User", "?1".parse().unwrap());

    headers
}

// ============================================================================
// DuckDuckGo Fallback (No API key needed)
// ============================================================================

pub struct DuckDuckGoProvider {
    client: reqwest::Client,
}

impl Default for DuckDuckGoProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl DuckDuckGoProvider {
    pub fn new() -> Self {
        Self {
            client: reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(3))
                .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36")
                .default_headers(get_browser_headers("https://duckduckgo.com/"))
                .build()
                .unwrap_or_default(),
        }
    }
}

#[async_trait::async_trait]
impl SearchProvider for DuckDuckGoProvider {
    async fn search(&self, query: &str, max_results: usize) -> Result<Vec<SearchResult>> {
        // Use DuckDuckGo HTML search
        // &kp=-2 disables Safe Search
        let url = format!(
            "https://html.duckduckgo.com/html/?q={}&kp=-2",
            urlencoding::encode(query)
        );

        let html = self.client.get(&url).send().await?.text().await?;

        // Parse with scraper
        let document = scraper::Html::parse_document(&html);
        let result_selector = scraper::Selector::parse(".result").unwrap();
        let title_selector = scraper::Selector::parse(".result__a").unwrap();
        let snippet_selector = scraper::Selector::parse(".result__snippet").unwrap();

        let mut results = Vec::new();

        for (i, element) in document.select(&result_selector).enumerate() {
            if i >= max_results {
                break;
            }

            // Extract title and URL
            if let Some(title_el) = element.select(&title_selector).next() {
                let title = title_el.text().collect::<String>().trim().to_string();

                // Extract URL from href (DDG uses redirect URLs)
                if let Some(href) = title_el.value().attr("href") {
                    // DDG format: //duckduckgo.com/l/?uddg=<encoded_url>
                    let url = if href.contains("uddg=") {
                        href.split("uddg=")
                            .nth(1)
                            .and_then(|u| {
                                urlencoding::decode(u.split('&').next().unwrap_or(u)).ok()
                            })
                            .map(|s| s.to_string())
                            .unwrap_or_else(|| href.to_string())
                    } else {
                        href.to_string()
                    };

                    let snippet = element
                        .select(&snippet_selector)
                        .next()
                        .map(|s| s.text().collect::<String>().trim().to_string());

                    if !url.is_empty() && !title.is_empty() {
                        results.push(SearchResult {
                            url,
                            title,
                            snippet,
                            position: i + 1,
                        });
                    }
                }
            }
        }

        if results.is_empty() {
            // Log for debugging (internal only)
            tracing::warn!(
                "DDG: No results found for query '{}'. HTML length: {}",
                query,
                html.len()
            );
            return Err(anyhow!("No results found (DDG layout may have changed)"));
        }

        Ok(results)
    }
}

// ============================================================================
// Google Scraper (Secondary Fallback)
// ============================================================================

pub struct GoogleProvider {
    client: reqwest::Client,
}

impl Default for GoogleProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl GoogleProvider {
    pub fn new() -> Self {
        Self {
            client: reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(3))
                .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36")
                .default_headers({
                    let mut headers = get_browser_headers("https://www.google.com/");
                    // Consent cookie to bypass Google's consent redirects
                    headers.insert(
                        "cookie",
                        "CONSENT=YES+cb.20230510-17-p0.en+FX+943".parse().unwrap(),
                    );
                    headers
                })
                .build()
                .unwrap_or_default(),
        }
    }
}

#[async_trait::async_trait]
impl SearchProvider for GoogleProvider {
    async fn search(&self, query: &str, max_results: usize) -> Result<Vec<SearchResult>> {
        let url = format!(
            "https://www.google.com/search?q={}&num={}&gbv=1",
            urlencoding::encode(query),
            max_results.max(10)
        );

        let html = self.client.get(&url).send().await?.text().await?;
        let document = scraper::Html::parse_document(&html);

        // Google selectors are dynamic but these are common fallbacks
        let result_selector = scraper::Selector::parse("div.g").unwrap();
        let title_selector = scraper::Selector::parse("h3").unwrap();
        let link_selector = scraper::Selector::parse("a").unwrap();
        let snippet_selector = scraper::Selector::parse("div.VwiC3b").unwrap();

        let mut results = Vec::new();

        for (i, element) in document.select(&result_selector).enumerate() {
            if i >= max_results {
                break;
            }

            if let Some(title_el) = element.select(&title_selector).next() {
                let title = title_el.text().collect::<String>();

                // `div.g` often contains navigation/tracking links before the
                // actual result. Select the anchor that owns this result's h3,
                // otherwise a valid title can be paired with an unrelated URL.
                if let Some(link_el) = element
                    .select(&link_selector)
                    .find(|link| link.select(&title_selector).next().is_some())
                {
                    if let Some(url) = link_el.value().attr("href") {
                        let mut final_url = url.to_string();
                        if final_url.starts_with("/url?q=") {
                            if let Some(target) = final_url.split("q=").nth(1) {
                                let decoded = target.split('&').next().unwrap_or(target);
                                if let Ok(decoded_url) = urlencoding::decode(decoded) {
                                    final_url = decoded_url.into_owned();
                                }
                            }
                        }

                        if !final_url.starts_with("http") {
                            continue;
                        }

                        let snippet = element
                            .select(&snippet_selector)
                            .next()
                            .map(|s| s.text().collect::<String>());

                        results.push(SearchResult {
                            url: final_url,
                            title,
                            snippet,
                            position: i + 1,
                        });
                    }
                }
            }
        }

        Ok(results)
    }
}

// ============================================================================
// Combined Provider (Google with DuckDuckGo fallback)
// ============================================================================

pub struct WebSearcher {
    ddg: DuckDuckGoProvider,
    google: GoogleProvider,
}

impl Default for WebSearcher {
    fn default() -> Self {
        Self::new()
    }
}

impl WebSearcher {
    pub fn new() -> Self {
        Self {
            ddg: DuckDuckGoProvider::new(),
            google: GoogleProvider::new(),
        }
    }

    pub async fn search(&self, query: &str, max_results: usize) -> Result<Vec<SearchResult>> {
        let mut errors = Vec::new();

        // 1. Try Google Search first by default
        let raw_results = match self.google.search(query, max_results).await {
            Ok(results) if !results.is_empty() => {
                tracing::info!("WebAI: Using Google results for accuracy");
                dedupe_results(results, max_results)
            }
            Ok(_) => {
                errors.push("Google search returned 0 results".to_string());
                match self.ddg.search(query, max_results).await {
                    Ok(results) if !results.is_empty() => {
                        tracing::info!("WebAI: Using DuckDuckGo fallback");
                        dedupe_results(results, max_results)
                    }
                    Ok(_) => {
                        return Err(anyhow!("Web search failed: 0 results returned from both Google and DuckDuckGo"));
                    }
                    Err(e) => return Err(anyhow!("Web search failed: Google returned 0, DDG error: {}", e)),
                }
            }
            Err(e) => {
                errors.push(format!("Google search error: {}", e));
                match self.ddg.search(query, max_results).await {
                    Ok(results) if !results.is_empty() => {
                        tracing::info!("WebAI: Using DuckDuckGo fallback");
                        dedupe_results(results, max_results)
                    }
                    Ok(_) => return Err(anyhow!("Web search failed: Google error, DDG 0 results")),
                    Err(ddg_err) => return Err(anyhow!("Web search failed. Google: {}, DDG: {}", e, ddg_err)),
                }
            }
        };

        // Wire Dormant Reranker: Lexically rerank merged search results for query relevance
        Ok(rerank_results(raw_results, query))
    }

    /// Deep Search mode: Executes search and uses HttpFetcher parallel multi-worker engine to extract visible page text
    pub async fn search_deep(
        &self,
        query: &str,
        max_results: usize,
        app_handle: Option<&tauri::AppHandle>,
    ) -> Result<Vec<SearchResult>> {
        let mut results = self.search(query, max_results).await?;
        enrich_results_with_page_text(&mut results, max_results, app_handle).await;
        Ok(results)
    }
}

/// Multi-Query Search Engine: Executes multiple search queries concurrently in parallel,
/// deduplicates target URLs via HashSet, and runs parallel page text extractions (10-worker or 3-wave 60-URL research) with BM25 reranking.
pub async fn search_multi_query(
    queries: &[String],
    max_results_per_query: usize,
    deep_search: bool,
    research_mode: bool,
    app_handle: Option<&tauri::AppHandle>,
) -> Result<Vec<SearchResult>> {
    let mut expanded_queries = Vec::new();
    for q in queries {
        expanded_queries.push(q.clone());
        if research_mode {
            expanded_queries.push(format!("{} overview documentation analysis", q));
            expanded_queries.push(format!("{} technical specifications benchmarks", q));
            expanded_queries.push(format!("{} latest updates news releases", q));
            expanded_queries.push(format!("{} comparison github reddit paper", q));
            expanded_queries.push(format!("{} architecture details guide", q));
        } else if deep_search {
            expanded_queries.push(format!("{} overview guide", q));
            expanded_queries.push(format!("{} documentation details", q));
        }
    }

    let searcher = WebSearcher::new();

    // 1. Run search engine queries for all sub-queries concurrently in parallel
    let search_futures: Vec<_> = expanded_queries
        .iter()
        .map(|q| searcher.search(q, max_results_per_query))
        .collect();
    let raw_query_results = futures::future::join_all(search_futures).await;

    // 2. Aggregate and deduplicate URLs across all sub-queries
    let mut seen_urls = std::collections::HashSet::new();
    let mut aggregated_results = Vec::new();

    for res in raw_query_results.into_iter().flatten() {
        for item in res {
            if seen_urls.insert(item.url.clone()) {
                aggregated_results.push(item);
            }
        }
    }

    if aggregated_results.is_empty() {
        return Ok(Vec::new());
    }

    // 3. Perform text extraction based on research_mode / deep_search
    if research_mode {
        enrich_results_research_mode(&mut aggregated_results, 60, app_handle).await;
    } else if deep_search {
        enrich_results_with_page_text(&mut aggregated_results, max_results_per_query, app_handle).await;
    }

    // 4. BM25 Lexical Rerank aggregated evidence pool
    let primary_query = queries.join(" ");
    Ok(rerank_results(aggregated_results, &primary_query))
}

/// Deep Research Engine: Uses HttpFetcher 3-wave chunked parallel worker pipeline (60 URLs max, 20 workers/wave)
pub async fn enrich_results_research_mode(
    results: &mut [SearchResult],
    max_fetch: usize,
    app_handle: Option<&tauri::AppHandle>,
) {
    let urls_to_fetch: Vec<String> = results
        .iter()
        .take(max_fetch)
        .map(|r| r.url.clone())
        .collect();

    let fetcher = super::http_fetcher::HttpFetcher::fast();
    let pages = fetcher
        .fetch_many_parallel_research(&urls_to_fetch, 20, max_fetch, app_handle)
        .await;

    for page in pages {
        if let Some(res) = results.iter_mut().find(|r| r.url == page.url) {
            let visible_text = fetcher.extract_visible_text(&page.html);
            if visible_text.len() > 100 {
                let text_snippet = if visible_text.len() > 4000 {
                    format!("{}...", crate::safe_truncate_str(&visible_text, 4000))
                } else {
                    visible_text
                };
                res.snippet = Some(text_snippet);
            }
        }
    }
}

/// Reranks search results using the dormant BM25 Reranker module
pub fn rerank_results(results: Vec<SearchResult>, query: &str) -> Vec<SearchResult> {
    if results.is_empty() {
        return results;
    }
    let snippets: Vec<super::reranker::TextSnippet> = results
        .iter()
        .enumerate()
        .map(|(idx, r)| super::reranker::TextSnippet {
            text: format!("{} {}", r.title, r.snippet.as_deref().unwrap_or_default()),
            source_url: r.url.clone(),
            source_title: Some(r.title.clone()),
            index: idx,
        })
        .collect();

    let reranker = super::reranker::Reranker::new().with_top_k(results.len());
    let ranked_chunks = reranker.rank_simple_for_query(&snippets, query);

    let mut reranked = Vec::new();
    for (i, chunk) in ranked_chunks.into_iter().enumerate() {
        if let Some(orig) = results.get(chunk.chunk_index) {
            let mut updated = orig.clone();
            updated.position = i + 1;
            reranked.push(updated);
        }
    }

    if reranked.is_empty() {
        results
    } else {
        reranked
    }
}

/// Deep Search mode: Uses HttpFetcher parallel multi-worker engine to extract actual page text from target search URLs
pub async fn enrich_results_with_page_text(
    results: &mut [SearchResult],
    max_fetch: usize,
    app_handle: Option<&tauri::AppHandle>,
) {
    let urls_to_fetch: Vec<String> = results
        .iter()
        .take(max_fetch)
        .map(|r| r.url.clone())
        .collect();

    let fetcher = super::http_fetcher::HttpFetcher::fast();
    let pages = fetcher
        .fetch_many_parallel_with_grace(&urls_to_fetch, max_fetch, 4, app_handle)
        .await;

    for page in pages {
        if let Some(res) = results.iter_mut().find(|r| r.url == page.url) {
            let visible_text = fetcher.extract_visible_text(&page.html);
            if visible_text.len() > 100 {
                let text_snippet = if visible_text.len() > 2000 {
                    format!("{}...", crate::safe_truncate_str(&visible_text, 2000))
                } else {
                    visible_text
                };
                res.snippet = Some(text_snippet);
            }
        }
    }
}

/// Formats SearchResult slice into clean, standardized markdown blocks
pub fn format_search_results(results: &[SearchResult], query: &str) -> String {
    if results.is_empty() {
        return format!(
            "WEB SEARCH for '{}' returned 0 results. Answer based on your knowledge and clearly state you could not verify via web sources.",
            query
        );
    }

    let mut entries = Vec::new();
    for (idx, r) in results.iter().enumerate() {
        let snippet = r.snippet.as_deref().unwrap_or("(no content extracted)");
        entries.push(format!(
            "[{}] {}\n    URL: {}\n    Content: {}",
            idx + 1,
            r.title,
            r.url,
            snippet
        ));
    }

    format!(
        "WEB EVIDENCE for '{query}' ({count} sources):\n\n{entries}\n\n\
         DIRECTIVE:\n\
         - Use this web evidence to fulfill or inform the user's objective.\n\
         - Cite sources inline as [1], [2], etc., when referencing web facts.\n\
         - If subsequent tool actions or execution steps are needed to accomplish the user's overall goal (e.g. creating files, scripts, or executing commands), emit the next <cmd>[...]</cmd> block immediately.\n\
         - Only synthesize the final Markdown answer once all necessary actions are completed.",
        query = query,
        count = results.len(),
        entries = entries.join("\n\n"),
    )
}

fn dedupe_results(results: Vec<SearchResult>, max_results: usize) -> Vec<SearchResult> {
    let mut seen = std::collections::HashSet::new();
    let mut deduped = Vec::new();

    for mut result in results {
        let key = result.url.trim_end_matches('/').to_lowercase();
        if seen.insert(key) {
            result.position = deduped.len() + 1;
            deduped.push(result);
        }
        if deduped.len() >= max_results {
            break;
        }
    }

    deduped
}

// Needed for async trait
use async_trait::async_trait;

// URL encoding helper
mod urlencoding {
    pub fn encode(s: &str) -> String {
        url::form_urlencoded::byte_serialize(s.as_bytes()).collect()
    }

    pub fn decode(s: &str) -> Result<std::borrow::Cow<'_, str>, std::str::Utf8Error> {
        url::form_urlencoded::parse(s.as_bytes())
            .next()
            .map(|(k, _)| k)
            .ok_or_else(|| std::str::from_utf8(&[]).unwrap_err())
            .or_else(|_| Ok(std::borrow::Cow::Borrowed(s)))
    }
}
