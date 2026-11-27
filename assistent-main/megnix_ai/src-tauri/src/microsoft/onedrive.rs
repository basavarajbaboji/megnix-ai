use crate::microsoft::auth;
use crate::microsoft::errors::{MicrosoftError, Result};
use crate::microsoft::state::SharedMicrosoftState;
use reqwest::header::AUTHORIZATION;
use serde::Deserialize;

#[derive(Debug, Deserialize)]
struct OneDriveFilesResponse {
    value: Option<Vec<OneDriveFile>>,
}

#[derive(Debug, Deserialize)]
struct OneDriveFile {
    id: String,
    name: Option<String>,
    #[serde(rename = "webUrl")]
    web_url: Option<String>,
    #[serde(rename = "lastModifiedDateTime")]
    last_modified_date_time: Option<String>,
    file: Option<serde_json::Value>,
}

pub async fn search_files(
    state: SharedMicrosoftState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let search = params
        .get("query")
        .and_then(|value| value.as_str())
        .unwrap_or("")
        .trim();

    let tokens = auth::get_valid_tokens(state).await?;
    let client = reqwest::Client::new();

    // Microsoft Graph search endpoint
    let url = format!(
        "https://graph.microsoft.com/v1.0/me/drive/root/search(q='{}')",
        urlencoding::encode(search)
    );

    let res = client
        .get(&url)
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .send()
        .await?;

    let text = res.text().await?;

    // Check for API errors
    if let Ok(error_val) = serde_json::from_str::<serde_json::Value>(&text) {
        if let Some(error) = error_val.get("error") {
            let msg = error
                .get("message")
                .and_then(|m| m.as_str())
                .unwrap_or("Unknown Microsoft API error");
            return Err(MicrosoftError::ApiError(msg.to_string()));
        }
    }

    let response: OneDriveFilesResponse =
        serde_json::from_str(&text).unwrap_or_else(|_| OneDriveFilesResponse { value: None });

    let results = response
        .value
        .unwrap_or_default()
        .into_iter()
        .filter(|f| f.file.is_some()) // Only include actual files, not folders
        .map(|file| {
            serde_json::json!({
                "id": file.id,
                "name": file.name.unwrap_or_else(|| "(Untitled file)".into()),
                "link": file.web_url,
                "modifiedTime": file.last_modified_date_time,
            })
        })
        .take(15) // Limit to 15 results
        .collect::<Vec<_>>();

    Ok(serde_json::json!({
        "query": search,
        "total": results.len(),
        "results": results
    }))
}

pub async fn list_recent(
    state: SharedMicrosoftState,
    _params: serde_json::Value,
) -> Result<serde_json::Value> {
    let tokens = auth::get_valid_tokens(state).await?;
    let client = reqwest::Client::new();

    let res = client
        .get("https://graph.microsoft.com/v1.0/me/drive/recent")
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .send()
        .await?;

    let text = res.text().await?;

    // Check for API errors
    if let Ok(error_val) = serde_json::from_str::<serde_json::Value>(&text) {
        if let Some(error) = error_val.get("error") {
            let msg = error
                .get("message")
                .and_then(|m| m.as_str())
                .unwrap_or("Unknown Microsoft API error");
            return Err(MicrosoftError::ApiError(msg.to_string()));
        }
    }

    let response: OneDriveFilesResponse =
        serde_json::from_str(&text).unwrap_or_else(|_| OneDriveFilesResponse { value: None });

    let results = response
        .value
        .unwrap_or_default()
        .into_iter()
        .filter(|f| f.file.is_some())
        .map(|file| {
            serde_json::json!({
                "id": file.id,
                "name": file.name.unwrap_or_else(|| "(Untitled file)".into()),
                "link": file.web_url,
                "modifiedTime": file.last_modified_date_time,
            })
        })
        .take(15)
        .collect::<Vec<_>>();

    Ok(serde_json::json!({
        "total": results.len(),
        "results": results
    }))
}

pub async fn upload_file(
    state: SharedMicrosoftState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let name = params
        .get("name")
        .and_then(|v| v.as_str())
        .ok_or_else(|| MicrosoftError::ApiError("Missing 'name'".into()))?;
    let content = params
        .get("content")
        .and_then(|v| v.as_str())
        .ok_or_else(|| MicrosoftError::ApiError("Missing 'content'".into()))?;
    let mime_type = params
        .get("mime_type")
        .and_then(|v| v.as_str())
        .unwrap_or("text/plain");

    let tokens = auth::get_valid_tokens(state).await?;
    let client = reqwest::Client::new();

    // Simple upload (up to 4MB) for Microsoft Graph API
    let url = format!(
        "https://graph.microsoft.com/v1.0/me/drive/root:/{}:/content",
        urlencoding::encode(name)
    );

    let res = client
        .put(&url)
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .header("Content-Type", mime_type)
        .body(content.to_string())
        .send()
        .await?;

    let text = res.text().await?;

    // Check for API errors
    if let Ok(error_val) = serde_json::from_str::<serde_json::Value>(&text) {
        if let Some(error) = error_val.get("error") {
            let msg = error
                .get("message")
                .and_then(|m| m.as_str())
                .unwrap_or("Unknown Microsoft API error");
            return Err(MicrosoftError::ApiError(msg.to_string()));
        }
    }

    Ok(serde_json::json!({
        "success": true,
        "message": "File uploaded successfully",
        "file": serde_json::from_str::<serde_json::Value>(&text).unwrap_or_default()
    }))
}

pub async fn delete_file(
    state: SharedMicrosoftState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let item_id = params
        .get("item_id")
        .or_else(|| params.get("file_id"))
        .and_then(|v| v.as_str())
        .ok_or_else(|| MicrosoftError::ApiError("Missing 'item_id'".into()))?;

    let tokens = auth::get_valid_tokens(state).await?;
    let client = reqwest::Client::new();
    let url = format!(
        "https://graph.microsoft.com/v1.0/me/drive/items/{}",
        item_id
    );

    let res = client
        .delete(&url)
        .header(reqwest::header::AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .send()
        .await?;

    if res.status().is_success() {
        Ok(serde_json::json!({ "success": true, "message": "File deleted from OneDrive" }))
    } else {
        Err(MicrosoftError::ApiError(format!("Failed to delete OneDrive item: {}", res.status())))
    }
}

pub async fn create_folder(
    state: SharedMicrosoftState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let name = params
        .get("name")
        .and_then(|v| v.as_str())
        .ok_or_else(|| MicrosoftError::ApiError("Missing folder 'name'".into()))?;

    let tokens = auth::get_valid_tokens(state).await?;
    let client = reqwest::Client::new();
    let url = "https://graph.microsoft.com/v1.0/me/drive/root/children";

    let payload = serde_json::json!({
        "name": name,
        "folder": {},
        "@microsoft.graph.conflictBehavior": "rename"
    });

    let res = client
        .post(url)
        .header(reqwest::header::AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .json(&payload)
        .send()
        .await?;

    let status = res.status();
    let text = res.text().await?;

    if !status.is_success() {
        return Err(MicrosoftError::ApiError(format!("Microsoft API error ({}): {}", status, text)));
    }

    let val: serde_json::Value = serde_json::from_str(&text)
        .map_err(|e| MicrosoftError::ApiError(e.to_string()))?;
    Ok(val)
}

pub async fn get_file_metadata(
    state: SharedMicrosoftState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let item_id = params
        .get("item_id")
        .or_else(|| params.get("file_id"))
        .and_then(|v| v.as_str())
        .ok_or_else(|| MicrosoftError::ApiError("Missing 'item_id'".into()))?;

    let tokens = auth::get_valid_tokens(state).await?;
    let client = reqwest::Client::new();
    let url = format!("https://graph.microsoft.com/v1.0/me/drive/items/{}", item_id);

    let res = client
        .get(&url)
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .send()
        .await?;

    let text = res.text().await?;
    let val: serde_json::Value = serde_json::from_str(&text)
        .map_err(|e| MicrosoftError::ApiError(e.to_string()))?;
    Ok(val)
}

pub async fn download_file(
    state: SharedMicrosoftState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let item_id = params
        .get("item_id")
        .or_else(|| params.get("file_id"))
        .and_then(|v| v.as_str())
        .ok_or_else(|| MicrosoftError::ApiError("Missing 'item_id'".into()))?;

    let tokens = auth::get_valid_tokens(state).await?;
    let client = reqwest::Client::new();
    let url = format!("https://graph.microsoft.com/v1.0/me/drive/items/{}/content", item_id);

    let res = client
        .get(&url)
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .send()
        .await?;

    let text = res.text().await?;
    Ok(serde_json::json!({
        "file_id": item_id,
        "content": text
    }))
}

pub async fn copy_file(
    state: SharedMicrosoftState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let item_id = params
        .get("item_id")
        .or_else(|| params.get("file_id"))
        .and_then(|v| v.as_str())
        .ok_or_else(|| MicrosoftError::ApiError("Missing 'item_id'".into()))?;

    let tokens = auth::get_valid_tokens(state).await?;
    let client = reqwest::Client::new();
    let url = format!("https://graph.microsoft.com/v1.0/me/drive/items/{}/copy", item_id);

    let res = client
        .post(&url)
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .json(&serde_json::json!({}))
        .send()
        .await?;

    let text = res.text().await?;
    Ok(serde_json::json!({
        "status": "success",
        "copied": true,
        "file_id": item_id,
        "result": text
    }))
}

pub async fn move_file(
    state: SharedMicrosoftState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let item_id = params
        .get("item_id")
        .or_else(|| params.get("file_id"))
        .and_then(|v| v.as_str())
        .ok_or_else(|| MicrosoftError::ApiError("Missing 'item_id'".into()))?;
    let folder_id = params
        .get("folder_id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| MicrosoftError::ApiError("Missing 'folder_id'".into()))?;

    let tokens = auth::get_valid_tokens(state).await?;
    let client = reqwest::Client::new();
    let url = format!("https://graph.microsoft.com/v1.0/me/drive/items/{}", item_id);

    let res = client
        .patch(&url)
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .json(&serde_json::json!({
            "parentReference": { "id": folder_id }
        }))
        .send()
        .await?;

    let text = res.text().await?;
    Ok(serde_json::json!({
        "status": "success",
        "moved": true,
        "file_id": item_id,
        "folder_id": folder_id,
        "result": text
    }))
}

pub async fn share_file(
    state: SharedMicrosoftState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let item_id = params
        .get("item_id")
        .or_else(|| params.get("file_id"))
        .and_then(|v| v.as_str())
        .ok_or_else(|| MicrosoftError::ApiError("Missing 'item_id'".into()))?;
    let email = params
        .get("email")
        .and_then(|v| v.as_str())
        .ok_or_else(|| MicrosoftError::ApiError("Missing 'email'".into()))?;

    let tokens = auth::get_valid_tokens(state).await?;
    let client = reqwest::Client::new();
    let url = format!("https://graph.microsoft.com/v1.0/me/drive/items/{}/invite", item_id);

    let res = client
        .post(&url)
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .json(&serde_json::json!({
            "recipients": [{ "email": email }],
            "roles": ["read"]
        }))
        .send()
        .await?;

    let text = res.text().await?;
    Ok(serde_json::json!({
        "status": "success",
        "shared": true,
        "file_id": item_id,
        "email": email,
        "result": text
    }))
}
