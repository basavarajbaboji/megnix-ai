use crate::google::state::SharedGoogleState;
use anyhow::Result;
use serde::{Deserialize, Serialize};

pub async fn get_spreadsheet(
    state: SharedGoogleState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let tokens = crate::google::auth::get_valid_tokens(state).await?;
    let spreadsheet_id = params["spreadsheet_id"].as_str().unwrap_or("");
    let url = format!(
        "https://sheets.googleapis.com/v4/spreadsheets/{}",
        spreadsheet_id
    );

    let client = reqwest::Client::new();
    let res = client
        .get(url)
        .bearer_auth(tokens.access_token)
        .send()
        .await?
        .json::<serde_json::Value>()
        .await?;

    Ok(res)
}

pub async fn get_values(
    state: SharedGoogleState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let tokens = crate::google::auth::get_valid_tokens(state).await?;
    let spreadsheet_id = params["spreadsheet_id"].as_str().unwrap_or("");
    let range = params["range"].as_str().unwrap_or("A1");
    let url = format!(
        "https://sheets.googleapis.com/v4/spreadsheets/{}/values/{}",
        spreadsheet_id, range
    );

    let client = reqwest::Client::new();
    let res = client
        .get(url)
        .bearer_auth(tokens.access_token)
        .send()
        .await?
        .json::<serde_json::Value>()
        .await?;

    Ok(res)
}

pub async fn update_values(
    state: SharedGoogleState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let tokens = crate::google::auth::get_valid_tokens(state).await?;
    let spreadsheet_id = params["spreadsheet_id"].as_str().unwrap_or("");
    let range = params["range"].as_str().unwrap_or("A1");
    let values = params
        .get("values")
        .cloned()
        .unwrap_or(serde_json::json!([]));

    let url = format!(
        "https://sheets.googleapis.com/v4/spreadsheets/{}/values/{}?valueInputOption=USER_ENTERED",
        spreadsheet_id, range
    );

    let body = serde_json::json!({
        "values": values,
    });

    let client = reqwest::Client::new();
    let response = client
        .put(url)
        .bearer_auth(tokens.access_token)
        .json(&body)
        .send()
        .await?
        .json::<serde_json::Value>()
        .await?;

    Ok(response)
}

pub async fn append_rows(
    state: SharedGoogleState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let tokens = crate::google::auth::get_valid_tokens(state).await?;
    let spreadsheet_id = params["spreadsheet_id"].as_str().unwrap_or("");
    let range = params["range"].as_str().unwrap_or("A1");
    let values = params
        .get("values")
        .cloned()
        .unwrap_or(serde_json::json!([]));

    let url = format!(
        "https://sheets.googleapis.com/v4/spreadsheets/{}/values/{}:append?valueInputOption=USER_ENTERED",
        spreadsheet_id, range
    );

    let body = serde_json::json!({
        "values": values,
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

pub async fn clear_values(
    state: SharedGoogleState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let tokens = crate::google::auth::get_valid_tokens(state).await?;
    let spreadsheet_id = params["spreadsheet_id"].as_str().unwrap_or("");
    let range = params["range"].as_str().unwrap_or("A1");

    let url = format!(
        "https://sheets.googleapis.com/v4/spreadsheets/{}/values/{}:clear",
        spreadsheet_id, range
    );

    let client = reqwest::Client::new();
    let response = client
        .post(url)
        .bearer_auth(tokens.access_token)
        .json(&serde_json::json!({}))
        .send()
        .await?
        .json::<serde_json::Value>()
        .await?;

    Ok(response)
}

pub async fn create_spreadsheet(
    state: SharedGoogleState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let tokens = crate::google::auth::get_valid_tokens(state).await?;
    let title = params["title"].as_str().unwrap_or("New Spreadsheet");

    let url = "https://sheets.googleapis.com/v4/spreadsheets";
    let body = serde_json::json!({
        "properties": {
            "title": title
        }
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
