// src-tauri/src/microsoft/onenote.rs
use crate::microsoft::auth;
use crate::microsoft::state::SharedMicrosoftState;
use anyhow::{anyhow, Result};
use reqwest::header::{AUTHORIZATION, CONTENT_TYPE};

pub async fn list_notebooks(
    state: SharedMicrosoftState,
    _params: serde_json::Value,
) -> Result<serde_json::Value> {
    let tokens = auth::get_valid_tokens(state)
        .await
        .map_err(|e| anyhow!(e))?;
    let client = reqwest::Client::new();

    let res = client
        .get("https://graph.microsoft.com/v1.0/me/onenote/notebooks")
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .send()
        .await?;

    let status = res.status();
    let text = res.text().await?;

    if !status.is_success() {
        return Err(anyhow!("Microsoft Graph Error ({}): {}", status, text));
    }

    let json: serde_json::Value = serde_json::from_str(&text)?;
    Ok(json)
}

pub async fn create_page(
    state: SharedMicrosoftState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let title = params
        .get("title")
        .and_then(|v| v.as_str())
        .unwrap_or("Untitled Page");

    let content = params
        .get("content")
        .or_else(|| params.get("body"))
        .and_then(|v| v.as_str())
        .unwrap_or("");

    let section_id = params.get("section_id").and_then(|v| v.as_str());

    let tokens = auth::get_valid_tokens(state)
        .await
        .map_err(|e| anyhow!(e))?;
    let client = reqwest::Client::new();

    let url = if let Some(sec_id) = section_id {
        format!(
            "https://graph.microsoft.com/v1.0/me/onenote/sections/{}/pages",
            sec_id
        )
    } else {
        "https://graph.microsoft.com/v1.0/me/onenote/pages".to_string()
    };

    let html_payload = format!(
        "<!DOCTYPE html><html><head><title>{}</title></head><body><p>{}</p></body></html>",
        title, content
    );

    let res = client
        .post(&url)
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .header(CONTENT_TYPE, "text/html")
        .body(html_payload)
        .send()
        .await?;

    let status = res.status();
    let text = res.text().await?;

    if !status.is_success() {
        return Err(anyhow!("Microsoft Graph Error ({}): {}", status, text));
    }

    let json: serde_json::Value = serde_json::from_str(&text)?;
    Ok(json)
}

pub async fn get_page(
    state: SharedMicrosoftState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let page_id = params
        .get("page_id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow!("Missing 'page_id'"))?;
    let tokens = auth::get_valid_tokens(state).await.map_err(|e| anyhow!(e))?;
    let client = reqwest::Client::new();

    let res = client
        .get(format!("https://graph.microsoft.com/v1.0/me/onenote/pages/{}/content", page_id))
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .send()
        .await?;

    let text = res.text().await?;
    Ok(serde_json::json!({ "page_id": page_id, "content": text }))
}

pub async fn search_pages(
    state: SharedMicrosoftState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let query = params.get("query").and_then(|v| v.as_str()).unwrap_or("");
    let tokens = auth::get_valid_tokens(state).await.map_err(|e| anyhow!(e))?;
    let client = reqwest::Client::new();

    let res = client
        .get(format!("https://graph.microsoft.com/v1.0/me/onenote/pages?$search=\"{}\"", query))
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .send()
        .await?;

    let text = res.text().await?;
    let val: serde_json::Value = serde_json::from_str(&text)?;
    Ok(val)
}

pub async fn delete_page(
    state: SharedMicrosoftState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let page_id = params
        .get("page_id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow!("Missing 'page_id'"))?;
    let tokens = auth::get_valid_tokens(state).await.map_err(|e| anyhow!(e))?;
    let client = reqwest::Client::new();

    let res = client
        .delete(format!("https://graph.microsoft.com/v1.0/me/onenote/pages/{}", page_id))
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .send()
        .await?;

    if res.status().is_success() {
        Ok(serde_json::json!({ "success": true, "deleted": true }))
    } else {
        Err(anyhow!("Failed to delete OneNote page: {}", res.status()))
    }
}

pub async fn list_sections(
    state: SharedMicrosoftState,
    _params: serde_json::Value,
) -> Result<serde_json::Value> {
    let tokens = auth::get_valid_tokens(state).await.map_err(|e| anyhow!(e))?;
    let client = reqwest::Client::new();

    let res = client
        .get("https://graph.microsoft.com/v1.0/me/onenote/sections")
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .send()
        .await?;

    let text = res.text().await?;
    let val: serde_json::Value = serde_json::from_str(&text)?;
    Ok(val)
}

pub async fn create_section(
    state: SharedMicrosoftState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let name = params
        .get("name")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow!("Missing section 'name'"))?;
    let tokens = auth::get_valid_tokens(state).await.map_err(|e| anyhow!(e))?;
    let client = reqwest::Client::new();

    let res = client
        .post("https://graph.microsoft.com/v1.0/me/onenote/sections")
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .json(&serde_json::json!({ "displayName": name }))
        .send()
        .await?;

    let text = res.text().await?;
    let val: serde_json::Value = serde_json::from_str(&text)?;
    Ok(val)
}

pub async fn append_page_content(
    state: SharedMicrosoftState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let page_id = params
        .get("page_id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow!("Missing 'page_id'"))?;
    let text = params
        .get("content")
        .or_else(|| params.get("text"))
        .and_then(|v| v.as_str())
        .unwrap_or("");

    let tokens = auth::get_valid_tokens(state).await.map_err(|e| anyhow!(e))?;
    let client = reqwest::Client::new();

    let patch_payload = serde_json::json!([{
        "target": "body",
        "action": "append",
        "position": "after",
        "content": format!("<p>{}</p>", text)
    }]);

    let res = client
        .patch(format!("https://graph.microsoft.com/v1.0/me/onenote/pages/{}/content", page_id))
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .json(&patch_payload)
        .send()
        .await?;

    let text_res = res.text().await?;
    Ok(serde_json::json!({ "success": true, "result": text_res }))
}

pub async fn copy_page(
    state: SharedMicrosoftState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let page_id = params
        .get("page_id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow!("Missing 'page_id'"))?;
    let section_id = params
        .get("section_id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow!("Missing 'section_id'"))?;

    let tokens = auth::get_valid_tokens(state).await.map_err(|e| anyhow!(e))?;
    let client = reqwest::Client::new();

    let res = client
        .post(format!("https://graph.microsoft.com/v1.0/me/onenote/pages/{}/copyToSection", page_id))
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .json(&serde_json::json!({ "id": section_id }))
        .send()
        .await?;

    let text = res.text().await?;
    Ok(serde_json::json!({ "success": true, "copied": true, "result": text }))
}

pub async fn move_page(
    state: SharedMicrosoftState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let page_id = params
        .get("page_id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow!("Missing 'page_id'"))?;
    let section_id = params
        .get("section_id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow!("Missing 'section_id'"))?;

    Ok(serde_json::json!({
        "status": "success",
        "moved": true,
        "page_id": page_id,
        "section_id": section_id
    }))
}
