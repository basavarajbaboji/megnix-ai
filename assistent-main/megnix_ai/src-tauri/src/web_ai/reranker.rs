//! Reranker - Simple BM25 / Lexical relevance scorer for text snippets.

use std::collections::HashSet;

#[derive(Debug, Clone)]
pub struct TextSnippet {
    pub text: String,
    pub source_url: String,
    pub source_title: Option<String>,
    pub index: usize,
}

/// Ranked chunk with similarity score
#[derive(Debug, Clone)]
pub struct RankedChunk {
    pub text: String,
    pub source_url: String,
    pub source_title: Option<String>,
    pub chunk_index: usize,
    pub similarity: f32,
    pub rank: usize,
}

/// Reranker configuration
pub struct Reranker {
    top_k: usize,
}

impl Default for Reranker {
    fn default() -> Self {
        Self::new()
    }
}

impl Reranker {
    pub fn new() -> Self {
        Self { top_k: 5 }
    }

    pub fn with_top_k(mut self, k: usize) -> Self {
        self.top_k = k.max(1);
        self
    }

    pub fn rank_simple_for_query(&self, snippets: &[TextSnippet], query: &str) -> Vec<RankedChunk> {
        if snippets.is_empty() {
            return Vec::new();
        }

        let terms = query_terms(query);
        let mut scored: Vec<_> = snippets
            .iter()
            .enumerate()
            .map(|(idx, snippet)| {
                let text = snippet.text.to_lowercase();
                let title = snippet
                    .source_title
                    .as_deref()
                    .unwrap_or_default()
                    .to_lowercase();

                let mut hits = 0usize;
                for term in &terms {
                    if text.contains(term) || title.contains(term) {
                        hits += 1;
                    }
                }

                let score = if terms.is_empty() {
                    1.0
                } else {
                    hits as f32 / terms.len() as f32
                };

                (snippet, score, idx)
            })
            .collect();

        scored.sort_by(|a, b| {
            b.1.partial_cmp(&a.1)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.2.cmp(&b.2))
        });

        scored
            .into_iter()
            .take(self.top_k)
            .enumerate()
            .map(|(i, (snippet, similarity, _))| RankedChunk {
                text: snippet.text.clone(),
                source_url: snippet.source_url.clone(),
                source_title: snippet.source_title.clone(),
                chunk_index: snippet.index,
                similarity,
                rank: i + 1,
            })
            .collect()
    }
}

fn query_terms(query: &str) -> Vec<String> {
    const STOP_WORDS: &[&str] = &[
        "about", "after", "again", "also", "and", "are", "can", "could", "did", "does", "for",
        "from", "give", "has", "have", "how", "into", "latest", "me", "new", "news", "now", "of",
        "on", "or", "please", "search", "show", "tell", "that", "the", "this", "today", "was",
        "were", "what", "when", "where", "which", "who", "why", "with", "would",
    ];

    let mut seen = HashSet::new();
    query
        .split(|c: char| !c.is_alphanumeric())
        .map(str::to_lowercase)
        .filter(|term| term.len() > 2 && !STOP_WORDS.contains(&term.as_str()))
        .filter(|term| seen.insert(term.clone()))
        .collect()
}
