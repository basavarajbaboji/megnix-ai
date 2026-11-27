// src-tauri/src/microsoft/outlook.rs
use crate::microsoft::auth;
use crate::microsoft::state::SharedMicrosoftState;
use anyhow::{anyhow, Result};
use reqwest::header::AUTHORIZATION;
use serde::Deserialize;

#[derive(Debug, Deserialize)]
struct OutlookListResponse {
    #[serde(rename = "value")]
    messages: Vec<OutlookMessage>,
}

#[derive(Debug, Deserialize)]
struct OutlookMessage {
    id: String,
    subject: Option<String>,
    body_preview: Option<String>,
    #[serde(rename = "receivedDateTime")]
    received_date_time: Option<String>,
    from: Option<OutlookRecipient>,
    #[serde(rename = "isRead")]
    is_read: Option<bool>,
}

#[derive(Debug, Deserialize)]
struct OutlookRecipient {
    #[serde(rename = "emailAddress")]
    email_address: OutlookEmailAddress,
}

#[derive(Debug, Deserialize)]
struct OutlookEmailAddress {
    name: Option<String>,
    address: Option<String>,
}

pub async fn search_emails(
    state: SharedMicrosoftState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let query = params.get("query").and_then(|v| v.as_str()).unwrap_or("");
    let tokens = auth::get_valid_tokens(state)
        .await
        .map_err(|e| anyhow!(e))?;
    let client = reqwest::Client::new();

    let mut request = client
        .get("https://graph.microsoft.com/v1.0/me/messages")
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token));

    if !query.is_empty() {
        request = request.query(&[("$search", format!("\"{}\"", query))]);
    }

    let res = request.send().await?;
    let status = res.status();
    let text = res.text().await?;

    if !status.is_success() {
        return Err(anyhow!("Microsoft Graph Error ({}): {}", status, text));
    }

    let response: OutlookListResponse = serde_json::from_str(&text)?;
    let results: Vec<serde_json::Value> = response.messages.into_iter().map(|m| {
        serde_json::json!({
            "id": m.id,
            "subject": m.subject.unwrap_or_default(),
            "snippet": m.body_preview.unwrap_or_default(),
            "sender": m.from.and_then(|f| f.email_address.address).unwrap_or_else(|| "Unknown".to_string()),
            "timestamp": m.received_date_time.unwrap_or_default(),
            "is_read": m.is_read.unwrap_or(true),
        })
    }).collect();

    Ok(serde_json::json!({
        "query": query,
        "results": results
    }))
}

pub async fn send_email(
    state: SharedMicrosoftState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let to = params
        .get("to")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow!("Missing recipient 'to'"))?;
    let subject = params
        .get("subject")
        .and_then(|v| v.as_str())
        .unwrap_or("(No Subject)");
    let raw_body = params.get("body").and_then(|v| v.as_str()).unwrap_or("");
    let mut html_body = params
        .get("html_body")
        .or_else(|| params.get("htmlBody"))
        .and_then(|v| v.as_str());

    // Auto-detect HTML
    if html_body.is_none()
        && (raw_body.contains("<html>")
            || raw_body.contains("<!DOCTYPE html>")
            || raw_body.contains("<div")
            || raw_body.contains("<body"))
    {
        html_body = Some(raw_body);
    }

    let tokens = auth::get_valid_tokens(state)
        .await
        .map_err(|e| anyhow!(e))?;
    let client = reqwest::Client::new();

    let body_content = html_body.unwrap_or(raw_body);
    let body_type = if html_body.is_some() { "html" } else { "text" };

    let message = serde_json::json!({
        "message": {
            "subject": subject,
            "body": {
                "contentType": body_type,
                "content": body_content
            },
            "toRecipients": [
                {
                    "emailAddress": {
                        "address": to
                    }
                }
            ]
        }
    });

    let res = client
        .post("https://graph.microsoft.com/v1.0/me/sendMail")
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .json(&message)
        .send()
        .await?;

    let status = res.status();
    if !status.is_success() {
        let text = res.text().await?;
        return Err(anyhow!("Microsoft Graph Error ({}): {}", status, text));
    }

    Ok(serde_json::json!({ "success": true, "message": "Email sent successfully" }))
}

pub async fn create_draft(
    state: SharedMicrosoftState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let to = params.get("to").and_then(|v| v.as_str());
    let subject = params
        .get("subject")
        .and_then(|v| v.as_str())
        .unwrap_or("(No Subject)");
    let raw_body = params.get("body").and_then(|v| v.as_str()).unwrap_or("");
    let mut html_body = params
        .get("html_body")
        .or_else(|| params.get("htmlBody"))
        .and_then(|v| v.as_str());

    // Auto-detect HTML
    if html_body.is_none()
        && (raw_body.contains("<html>")
            || raw_body.contains("<!DOCTYPE html>")
            || raw_body.contains("<div")
            || raw_body.contains("<body"))
    {
        html_body = Some(raw_body);
    }

    let tokens = auth::get_valid_tokens(state)
        .await
        .map_err(|e| anyhow!(e))?;
    let client = reqwest::Client::new();

    let body_content = html_body.unwrap_or(raw_body);
    let body_type = if html_body.is_some() { "html" } else { "text" };

    let mut message = serde_json::json!({
        "subject": subject,
        "body": {
            "contentType": body_type,
            "content": body_content
        }
    });

    if let Some(recipient) = to {
        message["toRecipients"] = serde_json::json!([
            {
                "emailAddress": {
                    "address": recipient
                }
            }
        ]);
    }

    let res = client
        .post("https://graph.microsoft.com/v1.0/me/messages")
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .json(&message)
        .send()
        .await?;

    let status = res.status();
    let text = res.text().await?;

    if !status.is_success() {
        return Err(anyhow!("Microsoft Graph Error ({}): {}", status, text));
    }

    Ok(serde_json::json!({
        "success": true,
        "message": "Draft created successfully",
        "draft": serde_json::from_str::<serde_json::Value>(&text).unwrap_or_default()
    }))
}

pub async fn get_email_details(
    state: SharedMicrosoftState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let message_id = params
        .get("message_id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow!("Missing 'message_id'"))?;
    let tokens = auth::get_valid_tokens(state)
        .await
        .map_err(|e| anyhow!(e))?;
    let client = reqwest::Client::new();

    let res = client
        .get(format!(
            "https://graph.microsoft.com/v1.0/me/messages/{}",
            message_id
        ))
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .send()
        .await?;

    let status = res.status();
    let text = res.text().await?;

    if !status.is_success() {
        return Err(anyhow!("Microsoft Graph Error ({}): {}", status, text));
    }

    Ok(serde_json::from_str(&text)?)
}

pub async fn delete_email(
    state: SharedMicrosoftState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let message_id = params
        .get("message_id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow!("Missing 'message_id'"))?;
    let tokens = auth::get_valid_tokens(state)
        .await
        .map_err(|e| anyhow!(e))?;
    let client = reqwest::Client::new();

    let res = client
        .delete(format!(
            "https://graph.microsoft.com/v1.0/me/messages/{}",
            message_id
        ))
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .send()
        .await?;

    let status = res.status();
    if !status.is_success() {
        let text = res.text().await?;
        return Err(anyhow!("Microsoft Graph Error ({}): {}", status, text));
    }

    Ok(serde_json::json!({ "success": true, "message": "Email deleted" }))
}

pub async fn get_thread(
    state: SharedMicrosoftState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let thread_id = params
        .get("thread_id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow!("Missing 'thread_id'"))?;
    let tokens = auth::get_valid_tokens(state).await.map_err(|e| anyhow!(e))?;
    let client = reqwest::Client::new();

    let res = client
        .get(format!("https://graph.microsoft.com/v1.0/me/messages?$filter=conversationId eq '{}'", thread_id))
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .send()
        .await?;

    let text = res.text().await?;
    let val: serde_json::Value = serde_json::from_str(&text)?;
    Ok(val)
}

pub async fn archive_email(
    state: SharedMicrosoftState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let message_id = params
        .get("message_id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow!("Missing 'message_id'"))?;
    let tokens = auth::get_valid_tokens(state).await.map_err(|e| anyhow!(e))?;
    let client = reqwest::Client::new();

    let res = client
        .post(format!("https://graph.microsoft.com/v1.0/me/messages/{}/move", message_id))
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .json(&serde_json::json!({ "destinationId": "archive" }))
        .send()
        .await?;

    let text = res.text().await?;
    Ok(serde_json::json!({ "success": true, "archived": true, "result": text }))
}

pub async fn mark_as_read(
    state: SharedMicrosoftState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let message_id = params
        .get("message_id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow!("Missing 'message_id'"))?;
    let is_read = params.get("is_read").and_then(|v| v.as_bool()).unwrap_or(true);
    let tokens = auth::get_valid_tokens(state).await.map_err(|e| anyhow!(e))?;
    let client = reqwest::Client::new();

    let res = client
        .patch(format!("https://graph.microsoft.com/v1.0/me/messages/{}", message_id))
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .json(&serde_json::json!({ "isRead": is_read }))
        .send()
        .await?;

    let text = res.text().await?;
    Ok(serde_json::json!({ "success": true, "is_read": is_read, "result": text }))
}

pub async fn flag_email(
    state: SharedMicrosoftState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let message_id = params
        .get("message_id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow!("Missing 'message_id'"))?;
    let tokens = auth::get_valid_tokens(state).await.map_err(|e| anyhow!(e))?;
    let client = reqwest::Client::new();

    let res = client
        .patch(format!("https://graph.microsoft.com/v1.0/me/messages/{}", message_id))
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .json(&serde_json::json!({ "flag": { "flagStatus": "flagged" } }))
        .send()
        .await?;

    let text = res.text().await?;
    Ok(serde_json::json!({ "success": true, "flagged": true, "result": text }))
}

pub async fn list_categories(
    state: SharedMicrosoftState,
    _params: serde_json::Value,
) -> Result<serde_json::Value> {
    let tokens = auth::get_valid_tokens(state).await.map_err(|e| anyhow!(e))?;
    let client = reqwest::Client::new();

    let res = client
        .get("https://graph.microsoft.com/v1.0/me/outlook/masterCategories")
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .send()
        .await?;

    let text = res.text().await?;
    let val: serde_json::Value = serde_json::from_str(&text)?;
    Ok(val)
}
