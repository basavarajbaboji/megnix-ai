use anyhow::Result;
use futures::Stream;
use futures::StreamExt;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::pin::Pin;

#[derive(Clone)]
pub struct Backend {
    client: Client,
    ollama_url: String,
    api_key: String,
    custom_endpoint: String,
    secure_routes: bool,
}

#[derive(Serialize)]
struct OllamaRequest {
    model: String,
    messages: Vec<Message>,
    stream: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Message {
    pub role: String,
    pub content: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub images: Option<Vec<String>>, // Base64 encoded images for vision models
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct UIMessage {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<i64>,
    pub role: String,
    pub content: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub images: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tools: Option<Vec<crate::tools_db::ToolExecution>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub completion_status: Option<String>,
}

#[derive(Deserialize, Debug)]
struct OllamaResponse {
    message: Option<Message>,
    #[allow(dead_code)]
    done: bool,
}

impl Backend {
    pub fn new(api_key: String, custom_endpoint: String, secure_routes: bool) -> Self {
        // Load Ollama URL from external file or use default
        let url_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("ollama_url.txt");
        let ollama_url = std::fs::read_to_string(url_path)
            .unwrap_or_else(|_| "http://localhost:11434/api/chat".to_string())
            .trim()
            .to_string();

        println!("[Backend] Using Ollama URL: {}", ollama_url);

        Self {
            client: Client::new(),
            ollama_url,
            api_key,
            custom_endpoint,
            secure_routes,
        }
    }

    pub async fn list_models(&self) -> Result<Vec<String>> {
        let mut all_models: Vec<String> = Vec::new();

        // 1. Fetch from Ollama (local models)
        let tags_url = self.ollama_url.replace("/api/chat", "/api/tags");

        #[derive(Deserialize)]
        struct TagsResponse {
            models: Vec<ModelInfo>,
        }

        #[derive(Deserialize)]
        struct ModelInfo {
            name: String,
        }

        match self.client.get(&tags_url).send().await {
            Ok(response) => {
                if let Ok(tags) = response.json::<TagsResponse>().await {
                    let ollama_models: Vec<String> =
                        tags.models.into_iter().map(|m| m.name).collect();
                    println!("[Backend] Ollama models: {:?}", ollama_models);
                    all_models.extend(ollama_models);
                }
            }
            Err(e) => {
                println!("[Backend] Ollama not available: {}", e);
            }
        }

        // 2. Fetch from custom endpoint (OpenAI-compatible /models API)
        if !self.custom_endpoint.is_empty() {
            // Try to derive models endpoint from custom_endpoint
            // e.g., https://api.example.com/v1/chat/completions -> https://api.example.com/v1/models
            let models_url = if self.custom_endpoint.contains("/chat") {
                self.custom_endpoint
                    .replace("/chat/completions", "/models")
                    .replace("/chat", "/models")
            } else if self.custom_endpoint.ends_with("/v1") {
                format!("{}/models", self.custom_endpoint)
            } else {
                format!("{}/models", self.custom_endpoint.trim_end_matches('/'))
            };

            println!("[Backend] Trying custom endpoint models: {}", models_url);

            #[derive(Deserialize)]
            struct OpenAIModelsResponse {
                data: Option<Vec<OpenAIModel>>,
            }

            #[derive(Deserialize)]
            struct OpenAIModel {
                id: String,
            }

            match self
                .client
                .get(&models_url)
                .header("Authorization", format!("Bearer {}", self.api_key))
                .send()
                .await
            {
                Ok(response) => {
                    if let Ok(models_resp) = response.json::<OpenAIModelsResponse>().await {
                        if let Some(data) = models_resp.data {
                            let cloud_models: Vec<String> =
                                data.into_iter().map(|m| m.id).collect();
                            println!("[Backend] Cloud endpoint models: {:?}", cloud_models);
                            all_models.extend(cloud_models);
                        }
                    }
                }
                Err(e) => {
                    println!("[Backend] Custom endpoint models failed: {}", e);
                }
            }
        }

        // Deduplicate and sort. Do not inject hardcoded model names; the system
        // should only expose models actually detected from local or cloud APIs.
        all_models.sort();
        all_models.dedup();

        println!(
            "[Backend] Final model list ({} models): {:?}",
            all_models.len(),
            all_models
        );

        Ok(all_models)
    }

    pub fn send_message(
        &self,
        model: String,
        messages: Vec<Message>,
    ) -> Pin<Box<dyn Stream<Item = Result<String>> + Send>> {
        let client = self.client.clone();

        // Choose endpoint based on secure_routes setting
        let (url, use_auth) = if self.secure_routes && !self.custom_endpoint.is_empty() {
            (self.custom_endpoint.clone(), true)
        } else {
            // Default: Ollama's local API
            (self.ollama_url.clone(), false)
        };

        let api_key = self.api_key.clone();

        // Use the model name directly (trimmed)
        let final_model = model.trim().to_string();

        let request = OllamaRequest {
            model: final_model.clone(),
            messages,
            stream: true,
        };

        Box::pin(async_stream::try_stream! {
            let mut request_builder = client.post(&url).json(&request);

            // Add Authorization header for secure routes
            if use_auth {
                request_builder = request_builder.header("Authorization", format!("Bearer {}", api_key));
            }

            println!("[BACKEND] Sending request to: {}", url);
            println!("[BACKEND] Model: '{}'", request.model);

            let response = request_builder
                .send()
                .await?;

            if !response.status().is_success() {
                let error_text = response.text().await.unwrap_or_default();
                yield format!("Error: {}", error_text);
                return;
            }

            let mut stream = response.bytes_stream();

            while let Some(item) = stream.next().await {
                let bytes = item?;
                let text = String::from_utf8_lossy(&bytes);
                for line in text.lines() {
                    if line.is_empty() { continue; }
                    // Handle "data: " prefix for standard SSE (Cloud)
                    let line = line.strip_prefix("data: ").unwrap_or(line);
                    if line == "[DONE]" { break; }

                    if let Ok(response) = serde_json::from_str::<OllamaResponse>(line) {
                        if let Some(msg) = response.message {
                            yield msg.content;
                        }
                    } else if let Ok(cloud_response) = serde_json::from_value::<serde_json::Value>(serde_json::from_str(line).unwrap_or(serde_json::Value::Null)) {
                        // Handle OpenAI-style chunk format
                        if let Some(choices) = cloud_response.get("choices") {
                            if let Some(delta) = choices[0].get("delta") {
                                if let Some(content) = delta.get("content") {
                                    if let Some(s) = content.as_str() {
                                        yield s.to_string();
                                    }
                                }
                            }
                        }
                    }
                }
            }
        })
    }
}
