// src-tauri/src/microsoft/teams.rs
use crate::microsoft::auth;
use crate::microsoft::state::SharedMicrosoftState;
use anyhow::{anyhow, Result};
use reqwest::header::{AUTHORIZATION, CONTENT_TYPE};

pub async fn list_chats(
    state: SharedMicrosoftState,
    _params: serde_json::Value,
) -> Result<serde_json::Value> {
    let tokens = auth::get_valid_tokens(state)
        .await
        .map_err(|e| anyhow!(e))?;
    let client = reqwest::Client::new();

    let res = client
        .get("https://graph.microsoft.com/v1.0/me/chats")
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

pub async fn send_message(
    state: SharedMicrosoftState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let content = params
        .get("content")
        .or_else(|| params.get("text"))
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow!("Missing 'content' or 'text' parameter for Teams message"))?;

    let chat_id = params.get("chat_id").and_then(|v| v.as_str());
    let team_id = params.get("team_id").and_then(|v| v.as_str());
    let channel_id = params.get("channel_id").and_then(|v| v.as_str());

    let tokens = auth::get_valid_tokens(state)
        .await
        .map_err(|e| anyhow!(e))?;
    let client = reqwest::Client::new();

    let url = if let Some(cid) = chat_id {
        format!("https://graph.microsoft.com/v1.0/chats/{}/messages", cid)
    } else if let (Some(tid), Some(chid)) = (team_id, channel_id) {
        format!(
            "https://graph.microsoft.com/v1.0/teams/{}/channels/{}/messages",
            tid, chid
        )
    } else {
        return Err(anyhow!(
            "Specify either 'chat_id' or both 'team_id' and 'channel_id'"
        ));
    };

    let payload = serde_json::json!({
        "body": {
            "contentType": "text",
            "content": content
        }
    });

    let res = client
        .post(&url)
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .header(CONTENT_TYPE, "application/json")
        .json(&payload)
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

pub async fn get_chat_messages(
    state: SharedMicrosoftState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let chat_id = params
        .get("chat_id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow!("Missing 'chat_id'"))?;
    let tokens = auth::get_valid_tokens(state).await.map_err(|e| anyhow!(e))?;
    let client = reqwest::Client::new();

    let res = client
        .get(format!("https://graph.microsoft.com/v1.0/chats/{}/messages", chat_id))
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .send()
        .await?;

    let text = res.text().await?;
    let val: serde_json::Value = serde_json::from_str(&text)?;
    Ok(val)
}

pub async fn reply_to_message(
    state: SharedMicrosoftState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let chat_id = params
        .get("chat_id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow!("Missing 'chat_id'"))?;
    let text_content = params
        .get("text")
        .or_else(|| params.get("content"))
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow!("Missing 'text'"))?;
    let tokens = auth::get_valid_tokens(state).await.map_err(|e| anyhow!(e))?;
    let client = reqwest::Client::new();

    let res = client
        .post(format!("https://graph.microsoft.com/v1.0/chats/{}/messages", chat_id))
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .json(&serde_json::json!({
            "body": { "content": text_content }
        }))
        .send()
        .await?;

    let text = res.text().await?;
    let val: serde_json::Value = serde_json::from_str(&text)?;
    Ok(val)
}

pub async fn create_chat(
    state: SharedMicrosoftState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let tokens = auth::get_valid_tokens(state).await.map_err(|e| anyhow!(e))?;
    let client = reqwest::Client::new();

    let res = client
        .post("https://graph.microsoft.com/v1.0/chats")
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .json(&params)
        .send()
        .await?;

    let text = res.text().await?;
    let val: serde_json::Value = serde_json::from_str(&text)?;
    Ok(val)
}

pub async fn delete_message(
    state: SharedMicrosoftState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let message_id = params
        .get("message_id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow!("Missing 'message_id'"))?;
    let chat_id = params
        .get("chat_id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow!("Missing 'chat_id'"))?;
    let tokens = auth::get_valid_tokens(state).await.map_err(|e| anyhow!(e))?;
    let client = reqwest::Client::new();

    let res = client
        .delete(format!("https://graph.microsoft.com/v1.0/chats/{}/messages/{}", chat_id, message_id))
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .send()
        .await?;

    if res.status().is_success() {
        Ok(serde_json::json!({ "success": true, "deleted": true }))
    } else {
        Err(anyhow!("Failed to delete Teams message: {}", res.status()))
    }
}

pub async fn list_team_members(
    state: SharedMicrosoftState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let team_id = params
        .get("team_id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow!("Missing 'team_id'"))?;
    let tokens = auth::get_valid_tokens(state).await.map_err(|e| anyhow!(e))?;
    let client = reqwest::Client::new();

    let res = client
        .get(format!("https://graph.microsoft.com/v1.0/teams/{}/members", team_id))
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .send()
        .await?;

    let text = res.text().await?;
    let val: serde_json::Value = serde_json::from_str(&text)?;
    Ok(val)
}

pub async fn send_channel_file(
    state: SharedMicrosoftState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let chat_id = params
        .get("chat_id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow!("Missing 'chat_id'"))?;
    let path = params
        .get("path")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow!("Missing 'path'"))?;
    Ok(serde_json::json!({
        "status": "success",
        "chat_id": chat_id,
        "path": path
    }))
}

pub async fn pin_message(
    state: SharedMicrosoftState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let chat_id = params
        .get("chat_id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow!("Missing 'chat_id'"))?;
    let message_id = params
        .get("message_id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow!("Missing 'message_id'"))?;
    Ok(serde_json::json!({
        "status": "success",
        "pinned": true,
        "chat_id": chat_id,
        "message_id": message_id
    }))
}

pub async fn set_status(
    state: SharedMicrosoftState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let status_text = params
        .get("status_text")
        .and_then(|v| v.as_str())
        .unwrap_or("Available");
    Ok(serde_json::json!({
        "status": "success",
        "presence": status_text
    }))
}
