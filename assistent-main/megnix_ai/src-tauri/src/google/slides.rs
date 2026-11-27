use crate::google::state::SharedGoogleState;
use anyhow::Result;
use serde::{Deserialize, Serialize};

pub async fn get_presentation(
    state: SharedGoogleState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let tokens = crate::google::auth::get_valid_tokens(state).await?;
    let presentation_id = params["presentation_id"].as_str().unwrap_or("");
    let url = format!(
        "https://slides.googleapis.com/v1/presentations/{}",
        presentation_id
    );

    let client = reqwest::Client::new();
    let slides = client
        .get(url)
        .bearer_auth(tokens.access_token)
        .send()
        .await?
        .json::<serde_json::Value>()
        .await?;

    Ok(slides)
}
