use scraper::{Html, Selector};
use serde_json::Value;
use std::env;

/// Primary Provider: Unsplash Premium High-Res
pub async fn unsplash(query: &str) -> Vec<String> {
    // Attempt to load UNSPLASH_ACCESS_KEY. If absent, abort to DDG fallback.
    let access_key = match env::var("UNSPLASH_ACCESS_KEY") {
        Ok(key) => key,
        Err(_) => return Vec::new(),
    };

    let url = format!(
        "https://api.unsplash.com/search/photos?query={}&per_page=6&client_id={}",
        urlencoding::encode(query),
        access_key
    );

    let client = reqwest::Client::new();
    let res = match client.get(&url).send().await {
        Ok(r) => r,
        Err(_) => return Vec::new(),
    };

    let json: Value = match res.json().await {
        Ok(j) => j,
        Err(_) => return Vec::new(),
    };

    json["results"]
        .as_array()
        .unwrap_or(&vec![])
        .iter()
        .filter_map(|v| v["urls"]["small"].as_str())
        .map(String::from)
        .collect()
}

/// Fallback Zero-Cost Provider: Bing Images HTML Scraper
pub async fn bing_images(query: &str) -> Vec<String> {
    let url = format!(
        "https://www.bing.com/images/search?q={}",
        urlencoding::encode(query)
    );

    let client = reqwest::Client::builder()
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36")
        .build()
        .unwrap();

    let res = match client.get(&url).send().await {
        Ok(r) => {
            eprintln!("[BING_SCRAPE] Response status: {}", r.status());
            if let Ok(text) = r.text().await {
                eprintln!(
                    "[BING_SCRAPE] Downloaded HTML payload size: {} bytes",
                    text.len()
                );
                text
            } else {
                eprintln!("[BING_SCRAPE] Failed to extract text from response.");
                return Vec::new(); // Invalid text body
            }
        }
        // We silently eat network errors and return empty, the orchestrator handles fallback
        Err(e) => {
            eprintln!("[BING_SCRAPE] Network request failed: {}", e);
            return Vec::new();
        }
    };

    // Very fast HTML parse matching image thumbnail URLs injected by Bing
    let document = Html::parse_document(&res);
    let selector = Selector::parse("img.mimg").unwrap();

    let extracted: Vec<String> = document
        .select(&selector)
        .filter_map(|e| {
            // Bing often defers loading with data-src
            e.value().attr("data-src").or_else(|| e.value().attr("src"))
        })
        .filter_map(|src| {
            if src.starts_with("//") {
                Some(format!("https:{}", src))
            } else if src.starts_with("http") || src.starts_with("https") {
                Some(src.to_string())
            } else {
                None
            }
        })
        .collect();

    eprintln!(
        "[BING_SCRAPE] Successfully extracted {} images.",
        extracted.len()
    );
    if !extracted.is_empty() {
        eprintln!("[BING_SCRAPE] First image: {}", extracted[0]);
    }

    extracted
}
