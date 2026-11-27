//! # Perplexity-Style Web AI Module
//!
//! Real-time web search and grounded answer generation system.
//!
//! ## Pipeline
//! ```text
//! Query → Intent → Source Route → Search → Fetch → Extract Facts
//!       → Deduplicate → Consensus → Confidence → Structured Evidence → Answer
//! ```
//!
//! ## Safety Rules (Critical)
//! - ❌ No answering without sources
//! - ❌ No guessing or making up facts  
//! - ✅ If not found in sources: "I couldn't find information about this in the search results."

pub mod http_fetcher;
pub mod reranker;
pub mod search_provider;

pub use http_fetcher::HttpFetcher;
pub use reranker::Reranker;
pub use search_provider::{SearchResult, WebSearcher};
