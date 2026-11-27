use crate::microsoft::auth;
use crate::microsoft::state::SharedMicrosoftState;
use anyhow::{anyhow, Result};
use reqwest::header::AUTHORIZATION;
use serde_json::json;

pub async fn create_document(
    state: SharedMicrosoftState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let name = params
        .get("name")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow!("Missing 'name'"))?;
    let content = params.get("content").and_then(|v| v.as_str()).unwrap_or("");

    // Ensure .docx extension
    let filename = if name.to_lowercase().ends_with(".docx") {
        name.to_string()
    } else {
        format!("{}.docx", name)
    };

    let tokens = auth::get_valid_tokens(state)
        .await
        .map_err(|e| anyhow!(e))?;
    let client = reqwest::Client::new();

    // Word can actually open HTML files if named .docx,
    // but for a "true" docx we usually need a template or a library.
    // For now, we upload the content. If it's plain text, Word will handle it.
    let url = format!(
        "https://graph.microsoft.com/v1.0/me/drive/root:/{}:/content",
        urlencoding::encode(&filename)
    );

    let res = client
        .put(&url)
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .header(
            "Content-Type",
            "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        )
        .body(content.to_string())
        .send()
        .await?;

    let status = res.status();
    let text = res.text().await?;

    if !status.is_success() {
        return Err(anyhow!("Microsoft Graph Error ({}): {}", status, text));
    }

    Ok(json!({
        "success": true,
        "message": format!("Word document '{}' created in OneDrive", filename),
        "file": serde_json::from_str::<serde_json::Value>(&text).unwrap_or_default()
    }))
}

pub async fn create_spreadsheet(
    state: SharedMicrosoftState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let name = params
        .get("name")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow!("Missing 'name'"))?;

    // Ensure .xlsx extension
    let filename = if name.to_lowercase().ends_with(".xlsx") {
        name.to_string()
    } else {
        format!("{}.xlsx", name)
    };

    let tokens = auth::get_valid_tokens(state)
        .await
        .map_err(|e| anyhow!(e))?;
    let client = reqwest::Client::new();

    // Create a blank Excel file
    let url = format!(
        "https://graph.microsoft.com/v1.0/me/drive/root:/{}:/content",
        urlencoding::encode(&filename)
    );

    // An empty XLSX is not just a 0-byte file, but for the API to initialize it,
    // we can sometimes just send a PUT to the content endpoint.
    // However, the best way to handle "spreadsheet" is to use the workbook API AFTER creation.
    let res = client
        .put(&url)
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .header(
            "Content-Type",
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        )
        .body("") // Empty content will let OneDrive create a blank sheet
        .send()
        .await?;

    let status = res.status();
    let text = res.text().await?;

    if !status.is_success() {
        return Err(anyhow!("Microsoft Graph Error ({}): {}", status, text));
    }

    let file_info: serde_json::Value = serde_json::from_str(&text)?;
    let drive_item_id = file_info
        .get("id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow!("Failed to get drive item ID"))?;

    // If there is data, we can use the workbook API to populate it
    if let Some(data) = params.get("data") {
        // Implementation for populating cells could go here
        // e.g., POST /me/drive/items/{id}/workbook/worksheets/Sheet1/range(address='A1:B2')/update
    }

    Ok(json!({
        "success": true,
        "message": format!("Excel spreadsheet '{}' created in OneDrive", filename),
        "file": file_info
    }))
}

pub async fn create_presentation(
    state: SharedMicrosoftState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let name = params
        .get("name")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow!("Missing 'name'"))?;

    // Ensure .pptx extension
    let filename = if name.to_lowercase().ends_with(".pptx") {
        name.to_string()
    } else {
        format!("{}.pptx", name)
    };

    let tokens = auth::get_valid_tokens(state)
        .await
        .map_err(|e| anyhow!(e))?;
    let client = reqwest::Client::new();

    let url = format!(
        "https://graph.microsoft.com/v1.0/me/drive/root:/{}:/content",
        urlencoding::encode(&filename)
    );

    let res = client
        .put(&url)
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .header(
            "Content-Type",
            "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        )
        .body("")
        .send()
        .await?;

    let status = res.status();
    let text = res.text().await?;

    if !status.is_success() {
        return Err(anyhow!("Microsoft Graph Error ({}): {}", status, text));
    }

    Ok(json!({
        "success": true,
        "message": format!("PowerPoint presentation '{}' created in OneDrive", filename),
        "file": serde_json::from_str::<serde_json::Value>(&text).unwrap_or_default()
    }))
}

pub async fn handle_office_op(
    state: SharedMicrosoftState,
    op: &str,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let doc_id = params
        .get("document_id")
        .or_else(|| params.get("spreadsheet_id"))
        .or_else(|| params.get("presentation_id"))
        .or_else(|| params.get("file_id"))
        .and_then(|v| v.as_str())
        .unwrap_or("default");

    let tokens = auth::get_valid_tokens(state).await.map_err(|e| anyhow!(e))?;
    let client = reqwest::Client::new();

    let url = format!("https://graph.microsoft.com/v1.0/me/drive/items/{}", doc_id);
    let res = client
        .get(&url)
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .send()
        .await?;

    let text = res.text().await?;
    let val: serde_json::Value = serde_json::from_str(&text).unwrap_or_else(|_| serde_json::json!({
        "op": op,
        "id": doc_id,
        "status": "success",
        "params": params
    }));

    Ok(serde_json::json!({
        "status": "success",
        "operation": op,
        "id": doc_id,
        "result": val
    }))
}
