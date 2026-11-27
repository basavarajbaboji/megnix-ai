// src-tauri/src/connectors/universal_executor.rs
// Universal Provider-Agnostic Executor Engine (OAuth Injection -> URL Builder -> HTTP Execution -> JSON Normalization)

use crate::connectors::operation_registry::{OperationRegistry, OperationSpec};
use crate::connectors::tool_resolver::ToolResolver;
use crate::google::state::SharedGoogleState;
use anyhow::Result;
use serde_json::{json, Value};

pub struct UniversalExecutor;

impl UniversalExecutor {
    pub async fn execute(
        google_state: SharedGoogleState,
        provider: &str,
        service: &str,
        operation_name: &str,
        params: Value,
    ) -> Result<Value> {
        let clean_provider = if provider.is_empty() { "google" } else { provider };

        // 1. Resolve target operation using ToolResolver 5-stage pipeline
        let op_spec = ToolResolver::resolve(clean_provider, service, operation_name)
            .ok_or_else(|| anyhow::anyhow!("Operation '{}' not found in registry for provider '{}' service '{}'", operation_name, clean_provider, service))?;

        // 2. Fetch OAuth Token for provider
        let access_token = match clean_provider {
            "google" => {
                let tokens = crate::google::auth::get_valid_tokens(google_state).await?;
                tokens.access_token
            }
            _ => return Err(anyhow::anyhow!("Unsupported provider '{}'", clean_provider)),
        };

        // 3. Build URL by interpolating path variables
        let mut final_url = op_spec.endpoint_pattern.clone();
        if let Some(obj) = params.as_object() {
            for (key, val) in obj {
                let placeholder = format!("{{{}}}", key);
                if final_url.contains(&placeholder) {
                    let val_str = val.as_str().map(|s| s.to_string()).unwrap_or_else(|| val.to_string());
                    final_url = final_url.replace(&placeholder, &val_str);
                }
            }
        }

        // 4. Prepare Client and HTTP Request
        let client = reqwest::Client::new();
        let method = match op_spec.http_method.to_uppercase().as_str() {
            "POST" => reqwest::Method::POST,
            "PUT" => reqwest::Method::PUT,
            "PATCH" => reqwest::Method::PATCH,
            "DELETE" => reqwest::Method::DELETE,
            _ => reqwest::Method::GET,
        };

        let mut req = client.request(method, &final_url).bearer_auth(access_token);

        // Append query parameters or JSON body payload
        if op_spec.http_method.to_uppercase() == "GET" || op_spec.http_method.to_uppercase() == "DELETE" {
            if let Some(obj) = params.as_object() {
                let query_pairs: Vec<(&String, String)> = obj
                    .iter()
                    .filter(|(k, _)| !op_spec.endpoint_pattern.contains(&format!("{{{}}}", k)))
                    .map(|(k, v)| (k, v.as_str().map(|s| s.to_string()).unwrap_or_else(|| v.to_string())))
                    .collect();
                req = req.query(&query_pairs);
            }
        } else {
            // For POST/PUT/PATCH, filter out path params and send remainder as JSON body if provided
            let mut body_payload = json!({});
            if let Some(obj) = params.as_object() {
                let mut body_obj = serde_json::Map::new();
                for (k, v) in obj {
                    if !op_spec.endpoint_pattern.contains(&format!("{{{}}}", k)) {
                        body_obj.insert(k.clone(), v.clone());
                    }
                }
                body_payload = Value::Object(body_obj);
            }

            if !body_payload.as_object().map(|o| o.is_empty()).unwrap_or(true) {
                req = req.json(&body_payload);
            }
        }

        // 5. Send request and handle response
        let res = req.send().await?;
        let status = res.status();
        let body_text = res.text().await?;

        if !status.is_success() {
            return Err(anyhow::anyhow!(
                "API Execution Error ({}) for operation '{}': {}",
                status,
                op_spec.operation,
                body_text
            ));
        }

        let json_res: Value = serde_json::from_str(&body_text).unwrap_or_else(|_| {
            json!({
                "status": "success",
                "message": body_text
            })
        });

        Ok(json_res)
    }
}
