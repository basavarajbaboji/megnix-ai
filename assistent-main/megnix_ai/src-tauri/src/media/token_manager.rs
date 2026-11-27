// src-tauri/src/media/token_manager.rs

use crate::media::media_context::MediaContext;

pub struct TokenManager;

impl TokenManager {
    /// Rough estimate of tokens for a given string text block
    pub fn estimate_tokens(text: &str) -> usize {
        let words = text.split_whitespace().count();
        // Standard rule of thumb: ~1.3 tokens per word for English / code
        ((words as f32) * 1.3) as usize
    }

    /// Manage overall token budget across a list of media contexts, compressing or truncating if needed
    pub fn enforce_budget(
        mut contexts: Vec<MediaContext>,
        max_tokens: usize,
    ) -> (Vec<MediaContext>, Vec<String>) {
        let mut total_tokens = 0;
        let mut warnings = Vec::new();

        // First, pass through and sum existing tokens
        for ctx in &contexts {
            total_tokens += ctx.estimated_tokens;
        }

        if total_tokens <= max_tokens {
            return (contexts, warnings);
        }

        tracing::warn!(
            "[TokenManager] Cumulative tokens (estimated {}) exceeds budget ({}). Truncating documents.",
            total_tokens,
            max_tokens
        );

        // If exceeded, we must compress/truncate contexts.
        // We will allocate a budget to each context proportionally, or prioritize.
        // Let's divide the token budget evenly among contexts that have content.
        let content_ctx_count = contexts.iter().filter(|c| !c.markdown.is_empty()).count();
        if content_ctx_count == 0 {
            return (contexts, warnings);
        }

        let budget_per_context = max_tokens / content_ctx_count;

        for ctx in &mut contexts {
            if ctx.markdown.is_empty() {
                continue;
            }

            if ctx.estimated_tokens > budget_per_context {
                // Truncate markdown text to fit within budget
                let lines: Vec<&str> = ctx.markdown.lines().collect();
                let mut truncated = String::new();
                let mut current_tokens = 0;

                for line in lines {
                    let line_tokens = Self::estimate_tokens(line) + 1; // +1 for newline
                    if current_tokens + line_tokens > budget_per_context {
                        break;
                    }
                    truncated.push_str(line);
                    truncated.push('\n');
                    current_tokens += line_tokens;
                }

                let warning_msg = format!(
                    "File '{}' was truncated because the overall input size exceeded the model's budget.",
                    ctx.source
                );
                ctx.warnings.push(warning_msg.clone());
                warnings.push(warning_msg);

                truncated.push_str("\n\n* [TRUNCATED - CONTEXT BUDGET EXCEEDED] *\n");
                ctx.markdown = truncated;
                ctx.estimated_tokens = current_tokens + 10; // add padding for warning text
            }
        }

        (contexts, warnings)
    }
}
