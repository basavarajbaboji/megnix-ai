use once_cell::sync::Lazy;
use parking_lot::RwLock;
use std::collections::HashMap;

pub mod cache;
pub mod providers;
pub mod ranking;
pub mod safety;

/// Orchestrate the entire <200ms Rich Media Image Fetching Pipeline
pub async fn search_images(query: &str) -> Vec<String> {
    // 1. Optimize query for better image retrieval
    let optimized = query_optimizer(query);

    // 2. Check ultra-fast memory cache
    if let Some(results) = cache::get(&optimized) {
        println!(
            "[IMAGE_PIPELINE] Cache HIT for '{}' ({} images)",
            optimized,
            results.len()
        );
        if !results.is_empty() {
            return results;
        }
    }

    println!("[IMAGE_PIPELINE] Cache MISS. Fetching '{}'...", optimized);

    // 3. Attempt Primary Provider (Unsplash)
    let mut images = providers::unsplash(&optimized).await;

    // 4. Attempt Zero-Cost Fallback (Bing Image Search extraction)
    // If Unsplash rate limits, API keys are missing, or results are dry
    if images.is_empty() {
        println!("[IMAGE_PIPELINE] Unsplash failed/empty. Falling back to Bing Images Scraping...");
        images = providers::bing_images(&optimized).await;
    }

    // 5. Safety Filtering
    let filtered = safety::filter_urls(images);

    // 6. Ranking (Basic resolution/trust pass, though providers often pre-sort)
    let ranked = ranking::rank(filtered);

    // 7. Siphon Top 4 for the UI Grid Carousel
    let final_images: Vec<String> = ranked.into_iter().take(4).collect();

    // 8. Cache for 24H TTL
    if !final_images.is_empty() {
        cache::store(&optimized, final_images.clone());
    }

    final_images
}

/// Optimizes conversational queries like "show me golden retriever puppies"
/// into strict photographic DB keywords like "golden retriever puppies high quality photo"
fn query_optimizer(q: &str) -> String {
    // Strip conversational filler the LLM might have leaked
    let clean = q
        .replace("show me ", "")
        .replace("images of ", "")
        .replace("pictures of ", "")
        .replace("a picture of ", "");

    let trimmed = clean.trim();

    // Append powerful aesthetic modifiers for the image DBs
    format!("{} high quality photo", trimmed)
}
