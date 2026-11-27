// src-tauri/src/google/keep.rs
use crate::google::auth::get_valid_tokens;
use crate::google::state::SharedGoogleState;
use anyhow::Result;
use serde_json::{json, Value};

pub async fn list_notes(state: SharedGoogleState, _params: Value) -> Result<Value> {
    let tokens = get_valid_tokens(state).await?;

    // Note: The Google Keep API is restricted to Enterprise.
    // This implementation uses the standard Keep API discovery path.
    let url = "https://keep.googleapis.com/v1/notes";

    let client = reqwest::Client::new();
    let res = client
        .get(url)
        .header(
            reqwest::header::AUTHORIZATION,
            format!("Bearer {}", tokens.access_token),
        )
        .send()
        .await?;

    if !res.status().is_success() {
        let err_text = res.text().await?;
        return Err(anyhow::anyhow!(
            "Keep API error: {}. Note: Keep API often requires Enterprise/Workspace accounts.",
            err_text
        ));
    }

    Ok(res.json::<Value>().await?)
}

pub async fn create_note(state: SharedGoogleState, params: Value) -> Result<Value> {
    let tokens = get_valid_tokens(state).await?;
    let title = params["title"].as_str().unwrap_or("");
    let body = params["body"].as_str().unwrap_or("");

    let url = "https://keep.googleapis.com/v1/notes";
    let payload = json!({
        "title": title,
        "body": {
            "text": {
                "text": body
            }
        }
    });

    let client = reqwest::Client::new();
    let res = client
        .post(url)
        .header(
            reqwest::header::AUTHORIZATION,
            format!("Bearer {}", tokens.access_token),
        )
        .json(&payload)
        .send()
        .await?;

    if !res.status().is_success() {
        let err_text = res.text().await?;
        return Err(anyhow::anyhow!(
            "Keep API error: {}. Note: Keep API often requires Enterprise/Workspace accounts.",
            err_text
        ));
    }

    Ok(res.json::<Value>().await?)
}
