use crate::google::state::SharedGoogleState;
use anyhow::Result;
use serde::{Deserialize, Serialize};

pub async fn get_document(
    state: SharedGoogleState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let tokens = crate::google::auth::get_valid_tokens(state).await?;
    let document_id = params["document_id"].as_str().unwrap_or("");
    let url = format!("https://docs.googleapis.com/v1/documents/{}", document_id);

    let client = reqwest::Client::new();
    let doc = client
        .get(url)
        .bearer_auth(tokens.access_token)
        .send()
        .await?
        .json::<serde_json::Value>()
        .await?;

    Ok(doc)
}

pub async fn create_document(
    state: SharedGoogleState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let tokens = crate::google::auth::get_valid_tokens(state).await?;
    let title = params["title"].as_str().unwrap_or("Untitled Document");
    let url = "https://docs.googleapis.com/v1/documents";

    let body = serde_json::json!({
        "title": title,
    });

    let client = reqwest::Client::new();
    let response = client
        .post(url)
        .bearer_auth(tokens.access_token)
        .json(&body)
        .send()
        .await?
        .json::<serde_json::Value>()
        .await?;

    Ok(response)
}

pub async fn append_doc_text(
    state: SharedGoogleState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let tokens = crate::google::auth::get_valid_tokens(state).await?;
    let document_id = params["document_id"]
        .as_str()
        .ok_or_else(|| anyhow::anyhow!("Missing 'document_id'"))?;
    let text = params["text"]
        .as_str()
        .ok_or_else(|| anyhow::anyhow!("Missing 'text'"))?;

    let url = format!(
        "https://docs.googleapis.com/v1/documents/{}:batchUpdate",
        document_id
    );

    let body = serde_json::json!({
        "requests": [{
            "insertText": {
                "endOfSegmentLocation": {},
                "text": text
            }
        }]
    });

    let client = reqwest::Client::new();
    let response = client
        .post(url)
        .bearer_auth(tokens.access_token)
        .json(&body)
        .send()
        .await?
        .json::<serde_json::Value>()
        .await?;

    Ok(response)
}

pub async fn replace_doc_text(
    state: SharedGoogleState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let tokens = crate::google::auth::get_valid_tokens(state).await?;
    let document_id = params["document_id"]
        .as_str()
        .ok_or_else(|| anyhow::anyhow!("Missing 'document_id'"))?;
    let target_text = params["target_text"]
        .as_str()
        .ok_or_else(|| anyhow::anyhow!("Missing 'target_text'"))?;
    let replacement_text = params["replacement_text"]
        .as_str()
        .unwrap_or("");

    let url = format!(
        "https://docs.googleapis.com/v1/documents/{}:batchUpdate",
        document_id
    );

    let body = serde_json::json!({
        "requests": [{
            "replaceAllText": {
                "containsText": {
                    "text": target_text,
                    "matchCase": true
                },
                "replaceText": replacement_text
            }
        }]
    });

    let client = reqwest::Client::new();
    let response = client
        .post(url)
        .bearer_auth(tokens.access_token)
        .json(&body)
        .send()
        .await?
        .json::<serde_json::Value>()
        .await?;

    Ok(response)
}

pub async fn insert_doc_header(
    state: SharedGoogleState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let tokens = crate::google::auth::get_valid_tokens(state).await?;
    let document_id = params["document_id"]
        .as_str()
        .ok_or_else(|| anyhow::anyhow!("Missing 'document_id'"))?;
    let header_text = params["header_text"]
        .as_str()
        .ok_or_else(|| anyhow::anyhow!("Missing 'header_text'"))?;

    let url = format!(
        "https://docs.googleapis.com/v1/documents/{}:batchUpdate",
        document_id
    );

    let body = serde_json::json!({
        "requests": [{
            "insertText": {
                "location": { "index": 1 },
                "text": format!("{}\n\n", header_text)
            }
        }]
    });

    let client = reqwest::Client::new();
    let response = client
        .post(url)
        .bearer_auth(tokens.access_token)
        .json(&body)
        .send()
        .await?
        .json::<serde_json::Value>()
        .await?;

    Ok(response)
}
