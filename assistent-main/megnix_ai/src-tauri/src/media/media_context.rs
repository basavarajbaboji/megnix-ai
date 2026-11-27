// src-tauri/src/media/media_context.rs

use std::collections::HashMap;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct MediaContext {
    pub metadata: HashMap<String, String>,
    pub markdown: String,
    pub timeline: Option<String>,
    pub images: Vec<String>, // Base64-encoded images
    pub warnings: Vec<String>,
    pub confidence: f32, // Average confidence (0.0 to 1.0)
    pub estimated_tokens: usize,
    pub processing_time: std::time::Duration,
    pub cache_key: String, // Hashed identifying signature
    pub source: String,    // Original path/name
}

impl MediaContext {
    /// Combine multiple independent/parallel contexts together immutably
    pub fn merge(contexts: &[MediaContext]) -> Self {
        let mut metadata = HashMap::new();
        let mut markdown = String::new();
        let mut timeline_parts = Vec::new();
        let mut images = Vec::new();
        let mut warnings = Vec::new();
        let mut total_confidence = 0.0;
        let mut confidence_count = 0;
        let mut estimated_tokens = 0;
        let mut processing_time = std::time::Duration::from_secs(0);
        let mut source_parts = Vec::new();

        for ctx in contexts {
            metadata.extend(ctx.metadata.clone());
            if !ctx.markdown.is_empty() {
                if !markdown.is_empty() {
                    markdown.push_str("\n\n");
                }
                markdown.push_str(&ctx.markdown);
            }
            if let Some(ref t) = ctx.timeline {
                timeline_parts.push(t.clone());
            }
            images.extend(ctx.images.clone());
            warnings.extend(ctx.warnings.clone());
            if ctx.confidence > 0.0 {
                total_confidence += ctx.confidence;
                confidence_count += 1;
            }
            estimated_tokens += ctx.estimated_tokens;
            processing_time += ctx.processing_time;
            if !ctx.source.is_empty() {
                source_parts.push(ctx.source.clone());
            }
        }

        let timeline = if timeline_parts.is_empty() {
            None
        } else {
            Some(timeline_parts.join("\n\n"))
        };

        let confidence = if confidence_count > 0 {
            total_confidence / confidence_count as f32
        } else {
            1.0
        };

        Self {
            metadata,
            markdown,
            timeline,
            images,
            warnings,
            confidence,
            estimated_tokens,
            processing_time,
            cache_key: String::new(),
            source: source_parts.join(", "),
        }
    }
}
