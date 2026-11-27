use crate::google::auth;
use crate::google::errors::{GoogleError, Result};
use crate::google::state::SharedGoogleState;
use reqwest::header::AUTHORIZATION;
use serde::Deserialize;

#[derive(Debug, Deserialize)]
struct DriveFilesResponse {
    files: Option<Vec<DriveFile>>,
}

#[derive(Debug, Deserialize)]
struct DriveFile {
    id: String,
    name: Option<String>,
    #[serde(rename = "mimeType")]
    mime_type: Option<String>,
    #[serde(rename = "webViewLink")]
    web_view_link: Option<String>,
    #[serde(rename = "modifiedTime")]
    modified_time: Option<String>,
}

pub async fn search_files(
    state: SharedGoogleState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let search = params
        .get("query")
        .and_then(|value| value.as_str())
        .unwrap_or("")
        .trim();
    let page_size = params
        .get("max_results")
        .or_else(|| params.get("maxResults"))
        .and_then(|value| value.as_u64())
        .unwrap_or(10)
        .clamp(1, 25);

    let q = if search.is_empty() {
        "trashed = false".to_string()
    } else {
        format!(
            "trashed = false and name contains '{}'",
            search.replace('\'', "\\'")
        )
    };

    let tokens = auth::get_valid_tokens(state).await?;
    let client = reqwest::Client::new();
    let res = client
        .get("https://www.googleapis.com/drive/v3/files")
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .query(&[
            ("q", q.as_str()),
            ("pageSize", &page_size.to_string()),
            ("fields", "files(id,name,mimeType,webViewLink,modifiedTime)"),
        ])
        .send()
        .await?;

    let text = res.text().await?;

    // Check for API errors
    if let Ok(error_val) = serde_json::from_str::<serde_json::Value>(&text) {
        if let Some(error) = error_val.get("error") {
            let msg = error
                .get("message")
                .and_then(|m| m.as_str())
                .unwrap_or("Unknown Google API error");
            return Err(crate::google::errors::GoogleError::ApiError(
                msg.to_string(),
            ));
        }
    }

    let response: DriveFilesResponse =
        serde_json::from_str(&text).unwrap_or_else(|_| DriveFilesResponse { files: None });

    let results = response
        .files
        .unwrap_or_default()
        .into_iter()
        .map(|file| {
            serde_json::json!({
                "id": file.id,
                "name": file.name.unwrap_or_else(|| "(Untitled file)".into()),
                "mimeType": file.mime_type,
                "link": file.web_view_link,
                "modifiedTime": file.modified_time,
            })
        })
        .collect::<Vec<_>>();

    Ok(serde_json::json!({
        "query": search,
        "total": results.len(),
        "results": results
    }))
}

pub async fn upload_file(
    state: SharedGoogleState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let name = params
        .get("name")
        .and_then(|v| v.as_str())
        .ok_or_else(|| GoogleError::ApiError("Missing 'name'".into()))?;
    let content = params
        .get("content")
        .and_then(|v| v.as_str())
        .ok_or_else(|| GoogleError::ApiError("Missing 'content'".into()))?;
    let mime_type = params
        .get("mime_type")
        .and_then(|v| v.as_str())
        .unwrap_or("text/plain");

    let tokens = auth::get_valid_tokens(state).await?;
    let client = reqwest::Client::new();

    // Multipart upload
    let metadata = serde_json::json!({ "name": name, "mimeType": mime_type });

    use reqwest::multipart;
    let form = multipart::Form::new()
        .part(
            "metadata",
            multipart::Part::text(metadata.to_string())
                .mime_str("application/json; charset=UTF-8")
                .unwrap(),
        )
        .part(
            "media",
            multipart::Part::text(content.to_string())
                .mime_str(mime_type)
                .unwrap(),
        );

    let res = client
        .post("https://www.googleapis.com/upload/drive/v3/files?uploadType=multipart")
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .multipart(form)
        .send()
        .await?;

    let text = res.text().await?;

    // Check for API errors
    if let Ok(error_val) = serde_json::from_str::<serde_json::Value>(&text) {
        if let Some(error) = error_val.get("error") {
            let msg = error
                .get("message")
                .and_then(|m| m.as_str())
                .unwrap_or("Unknown Google API error");
            return Err(GoogleError::ApiError(msg.to_string()));
        }
    }

    Ok(serde_json::json!({
        "success": true,
        "message": "File uploaded successfully",
        "file": serde_json::from_str::<serde_json::Value>(&text).unwrap_or_default()
    }))
}

pub async fn download_file(
    state: SharedGoogleState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let file_id = params
        .get("file_id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| GoogleError::ApiError("Missing 'file_id'".into()))?;

    let tokens = auth::get_valid_tokens(state).await?;
    let client = reqwest::Client::new();

    let res = client
        .get(format!(
            "https://www.googleapis.com/drive/v3/files/{}?alt=media",
            file_id
        ))
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .send()
        .await?;

    let status = res.status();
    let text = res.text().await?;

    if status.is_client_error() || status.is_server_error() {
        if let Ok(error_val) = serde_json::from_str::<serde_json::Value>(&text) {
            if let Some(error) = error_val.get("error") {
                let msg = error
                    .get("message")
                    .and_then(|m| m.as_str())
                    .unwrap_or("Unknown Google API error");
                return Err(GoogleError::ApiError(msg.to_string()));
            }
        }
        return Err(GoogleError::ApiError(format!(
            "API returned error status: {}",
            status
        )));
    }

    Ok(serde_json::json!({
        "success": true,
        "content": text
    }))
}

pub async fn delete_file(
    state: SharedGoogleState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let file_id = params
        .get("file_id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| GoogleError::ApiError("Missing 'file_id'".into()))?;
    let permanent = params
        .get("permanent")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);

    let tokens = auth::get_valid_tokens(state).await?;
    let client = reqwest::Client::new();

    if permanent {
        let res = client
            .delete(format!(
                "https://www.googleapis.com/drive/v3/files/{}",
                file_id
            ))
            .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
            .send()
            .await?;

        if res.status().is_success() {
            Ok(serde_json::json!({
                "success": true,
                "message": format!("File {} permanently deleted", file_id)
            }))
        } else {
            let text = res.text().await?;
            if let Ok(error_val) = serde_json::from_str::<serde_json::Value>(&text) {
                if let Some(error) = error_val.get("error") {
                    let msg = error
                        .get("message")
                        .and_then(|m| m.as_str())
                        .unwrap_or("Unknown Google API error");
                    return Err(GoogleError::ApiError(msg.to_string()));
                }
            }
            Err(GoogleError::ApiError(format!(
                "Failed to delete file: {}",
                text
            )))
        }
    } else {
        let body = serde_json::json!({ "trashed": true });
        let res = client
            .patch(format!(
                "https://www.googleapis.com/drive/v3/files/{}",
                file_id
            ))
            .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
            .json(&body)
            .send()
            .await?;

        let text = res.text().await?;

        if let Ok(error_val) = serde_json::from_str::<serde_json::Value>(&text) {
            if let Some(error) = error_val.get("error") {
                let msg = error
                    .get("message")
                    .and_then(|m| m.as_str())
                    .unwrap_or("Unknown Google API error");
                return Err(GoogleError::ApiError(msg.to_string()));
            }
        }

        Ok(serde_json::json!({
            "success": true,
            "message": format!("File {} moved to trash", file_id),
            "file": serde_json::from_str::<serde_json::Value>(&text).unwrap_or_default()
        }))
    }
}

pub async fn create_folder(
    state: SharedGoogleState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let name = params
        .get("name")
        .and_then(|v| v.as_str())
        .ok_or_else(|| GoogleError::ApiError("Missing 'name'".into()))?;

    let tokens = auth::get_valid_tokens(state).await?;
    let client = reqwest::Client::new();

    let body = serde_json::json!({
        "name": name,
        "mimeType": "application/vnd.google-apps.folder"
    });

    let res = client
        .post("https://www.googleapis.com/drive/v3/files")
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .json(&body)
        .send()
        .await?;

    let text = res.text().await?;

    if let Ok(error_val) = serde_json::from_str::<serde_json::Value>(&text) {
        if let Some(error) = error_val.get("error") {
            let msg = error
                .get("message")
                .and_then(|m| m.as_str())
                .unwrap_or("Unknown Google API error");
            return Err(GoogleError::ApiError(msg.to_string()));
        }
    }

    Ok(serde_json::json!({
        "success": true,
        "message": "Folder created successfully",
        "file": serde_json::from_str::<serde_json::Value>(&text).unwrap_or_default()
    }))
}

pub async fn share_file(
    state: SharedGoogleState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let file_id = params
        .get("file_id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| GoogleError::ApiError("Missing 'file_id'".into()))?;
    let email = params
        .get("email")
        .and_then(|v| v.as_str())
        .ok_or_else(|| GoogleError::ApiError("Missing 'email'".into()))?;
    let role = params
        .get("role")
        .and_then(|v| v.as_str())
        .unwrap_or("reader");

    let tokens = auth::get_valid_tokens(state).await?;
    let client = reqwest::Client::new();

    let body = serde_json::json!({
        "role": role,
        "type": "user",
        "emailAddress": email
    });

    let res = client
        .post(format!(
            "https://www.googleapis.com/drive/v3/files/{}/permissions",
            file_id
        ))
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .json(&body)
        .send()
        .await?;

    let text = res.text().await?;

    if let Ok(error_val) = serde_json::from_str::<serde_json::Value>(&text) {
        if let Some(error) = error_val.get("error") {
            let msg = error
                .get("message")
                .and_then(|m| m.as_str())
                .unwrap_or("Unknown Google API error");
            return Err(GoogleError::ApiError(msg.to_string()));
        }
    }

    Ok(serde_json::json!({
        "success": true,
        "message": format!("File shared successfully with {}", email),
        "permission": serde_json::from_str::<serde_json::Value>(&text).unwrap_or_default()
    }))
}

pub async fn get_file_metadata(
    state: SharedGoogleState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let file_id = params
        .get("file_id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| GoogleError::ApiError("Missing 'file_id'".into()))?;

    let tokens = auth::get_valid_tokens(state).await?;
    let client = reqwest::Client::new();
    let res = client
        .get(format!(
            "https://www.googleapis.com/drive/v3/files/{}?fields=id,name,mimeType,size,owners,createdTime,modifiedTime,webViewLink,parents,trashed",
            file_id
        ))
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .send()
        .await?;

    let text = res.text().await?;
    Ok(serde_json::from_str::<serde_json::Value>(&text).unwrap_or_default())
}

pub async fn list_folder_contents(
    state: SharedGoogleState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let folder_id = params
        .get("folder_id")
        .and_then(|v| v.as_str())
        .unwrap_or("root");
    let page_size = params
        .get("max_results")
        .and_then(|v| v.as_u64())
        .unwrap_or(20)
        .clamp(1, 100);

    let q = format!("'{}' in parents and trashed = false", folder_id.replace('\'', "\\'"));

    let tokens = auth::get_valid_tokens(state).await?;
    let client = reqwest::Client::new();
    let res = client
        .get("https://www.googleapis.com/drive/v3/files")
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .query(&[
            ("q", q.as_str()),
            ("pageSize", &page_size.to_string()),
            ("fields", "files(id,name,mimeType,size,modifiedTime,webViewLink)"),
        ])
        .send()
        .await?;

    let text = res.text().await?;
    Ok(serde_json::from_str::<serde_json::Value>(&text).unwrap_or_default())
}

pub async fn copy_file(
    state: SharedGoogleState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let file_id = params
        .get("file_id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| GoogleError::ApiError("Missing 'file_id'".into()))?;
    let new_name = params.get("name").and_then(|v| v.as_str());

    let tokens = auth::get_valid_tokens(state).await?;
    let client = reqwest::Client::new();
    let mut body = serde_json::json!({});
    if let Some(name) = new_name {
        body["name"] = serde_json::json!(name);
    }

    let res = client
        .post(format!(
            "https://www.googleapis.com/drive/v3/files/{}/copy",
            file_id
        ))
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .json(&body)
        .send()
        .await?;

    let text = res.text().await?;
    Ok(serde_json::from_str::<serde_json::Value>(&text).unwrap_or_default())
}

pub async fn move_file(
    state: SharedGoogleState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let file_id = params
        .get("file_id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| GoogleError::ApiError("Missing 'file_id'".into()))?;
    let folder_id = params
        .get("folder_id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| GoogleError::ApiError("Missing 'folder_id'".into()))?;

    // First get current parents
    let current_meta = get_file_metadata(state.clone(), serde_json::json!({ "file_id": file_id })).await?;
    let previous_parents = current_meta
        .get("parents")
        .and_then(|p| p.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str())
                .collect::<Vec<_>>()
                .join(",")
        })
        .unwrap_or_default();

    let tokens = auth::get_valid_tokens(state).await?;
    let client = reqwest::Client::new();
    let res = client
        .patch(format!(
            "https://www.googleapis.com/drive/v3/files/{}?addParents={}&removeParents={}",
            file_id, folder_id, previous_parents
        ))
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .send()
        .await?;

    let text = res.text().await?;
    Ok(serde_json::from_str::<serde_json::Value>(&text).unwrap_or_default())
}
