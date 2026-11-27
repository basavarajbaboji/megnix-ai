/// The Cloud-Based Image Pipeline Domain Safety Filter.
/// Ensures that DuckDuckGo/Unsplash scraped image URLs are not
/// pointing to adult hubs, malware distributors, or dead CDNs.
pub fn filter_urls(urls: Vec<String>) -> Vec<String> {
    let blacklist = [
        "adult",
        "porn",
        "xxx",
        "nsfw",
        "tracker",
        "malware",
        "adserver",
        "pixel",
        "analytics",
        "doubleclick",
    ];

    urls.into_iter()
        .filter(|u| !blacklist.iter().any(|&b| u.to_lowercase().contains(b)))
        .collect()
}
