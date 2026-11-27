// src-tauri/src/context/token_counter.rs
// Model-Aware Full-Request Token Budgeting Engine for Megnix AI

use serde_json::Value;

pub trait TokenCounter: Send + Sync {
    /// Count tokens for raw string text
    fn count_text(&self, text: &str) -> usize;
    /// Count tokens for a full request payload (system, messages, tools, framing)
    fn count_full_request(
        &self,
        system_prompt: &str,
        messages: &[crate::backend::Message],
        tools_schema: Option<&[Value]>,
    ) -> usize;
}

pub enum ModelTokenStrategy {
    OpenAIProvider,
    AnthropicProvider,
    GeminiProvider,
    LocalModel(Option<usize>), // GGUF / Ollama metadata context window
    ConservativeFallback,
}

pub struct UnifiedTokenCounter {
    pub strategy: ModelTokenStrategy,
}

impl UnifiedTokenCounter {
    pub fn for_model(model_id: &str, provider_id: Option<&str>) -> Self {
        let model_lower = model_id.to_lowercase();
        let provider_lower = provider_id.unwrap_or_default().to_lowercase();

        if provider_lower.contains("openai")
            || model_lower.contains("gpt-4")
            || model_lower.contains("gpt-3.5")
        {
            return Self {
                strategy: ModelTokenStrategy::OpenAIProvider,
            };
        } else if provider_lower.contains("anthropic") || model_lower.contains("claude") {
            return Self {
                strategy: ModelTokenStrategy::AnthropicProvider,
            };
        } else if provider_lower.contains("google") || model_lower.contains("gemini") {
            return Self {
                strategy: ModelTokenStrategy::GeminiProvider,
            };
        } else if provider_lower.contains("ollama") || provider_lower.contains("local") {
            return Self {
                strategy: ModelTokenStrategy::LocalModel(None),
            };
        }

        Self {
            strategy: ModelTokenStrategy::ConservativeFallback,
        }
    }

    /// Conservative heuristic estimation as universal fallback
    fn fallback_estimate(text: &str) -> usize {
        let char_count = text.chars().count();
        let word_count = text.split_whitespace().count();
        let char_est = (char_count as f64 / 3.2) as usize;
        let word_est = (word_count as f64 * 1.4) as usize;
        char_est.max(word_est).max(1)
    }
}

impl TokenCounter for UnifiedTokenCounter {
    fn count_text(&self, text: &str) -> usize {
        if text.is_empty() {
            return 0;
        }

        match &self.strategy {
            ModelTokenStrategy::OpenAIProvider => {
                // OpenAI BPE estimate: ~3.7 chars/token for English/Code
                (text.chars().count() as f64 / 3.7).ceil() as usize
            }
            ModelTokenStrategy::AnthropicProvider => {
                // Anthropic BPE estimate: ~3.5 chars/token
                (text.chars().count() as f64 / 3.5).ceil() as usize
            }
            ModelTokenStrategy::GeminiProvider => {
                // Gemini SentencePiece estimate: ~3.8 chars/token
                (text.chars().count() as f64 / 3.8).ceil() as usize
            }
            ModelTokenStrategy::LocalModel(_) | ModelTokenStrategy::ConservativeFallback => {
                Self::fallback_estimate(text)
            }
        }
    }

    fn count_full_request(
        &self,
        system_prompt: &str,
        messages: &[crate::backend::Message],
        tools_schema: Option<&[Value]>,
    ) -> usize {
        let mut total_tokens = 0;

        // 1. System Prompt + Framing (<|im_start|>system ... <|im_end|>)
        if !system_prompt.is_empty() {
            total_tokens += self.count_text(system_prompt) + 6; // +6 framing tokens
        }

        // 2. Chat Messages & Attachments
        for msg in messages {
            total_tokens += 4; // per-message framing overhead (<|im_start|>role)
            total_tokens += self.count_text(&msg.content);

            if let Some(ref imgs) = msg.images {
                // Fixed 85-token overhead per high-res image tile
                total_tokens += imgs.len() * 85;
            }
        }

        // 3. Tool Schemas Overhead
        if let Some(tools) = tools_schema {
            for tool in tools {
                let tool_str = tool.to_string();
                total_tokens += self.count_text(&tool_str) + 4;
            }
        }

        total_tokens += 3; // assistant reply prime token overhead
        total_tokens
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_fallback_counter() {
        let counter = UnifiedTokenCounter::for_model("unknown-model", None);
        let count = counter.count_text("Hello world, this is a test string for token budgeting.");
        assert!(count > 5);
    }
}
