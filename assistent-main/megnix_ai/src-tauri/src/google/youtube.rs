use crate::google::auth::get_valid_tokens;
use crate::google::state::SharedGoogleState;
use anyhow::Result;
use serde_json::{json, Value};

pub async fn search_videos(state: SharedGoogleState, params: Value) -> Result<Value> {
    let tokens = get_valid_tokens(state).await?;
    let query = params["query"].as_str().unwrap_or("");
    let max_results = params["max_results"].as_u64().unwrap_or(5);

    let url = format!(
        "https://www.googleapis.com/youtube/v3/search?part=snippet&q={}&maxResults={}&type=video",
        urlencoding::encode(query),
        max_results
    );

    let client = reqwest::Client::new();
    let res = client
        .get(url)
        .header(
            reqwest::header::AUTHORIZATION,
            format!("Bearer {}", tokens.access_token),
        )
        .send()
        .await?
        .json::<Value>()
        .await?;

    Ok(res)
}

pub async fn get_channel_stats(state: SharedGoogleState, _params: Value) -> Result<Value> {
    let tokens = get_valid_tokens(state).await?;

    // Get primary channel info
    let url = "https://www.googleapis.com/youtube/v3/channels?part=snippet,statistics&mine=true";

    let client = reqwest::Client::new();
    let res = client
        .get(url)
        .header(
            reqwest::header::AUTHORIZATION,
            format!("Bearer {}", tokens.access_token),
        )
        .send()
        .await?
        .json::<Value>()
        .await?;

    Ok(res)
}

pub async fn list_comments(state: SharedGoogleState, params: Value) -> Result<Value> {
    let tokens = get_valid_tokens(state).await?;
    let video_id = params["video_id"]
        .as_str()
        .ok_or_else(|| anyhow::anyhow!("video_id is required"))?;

    let url = format!(
        "https://www.googleapis.com/youtube/v3/commentThreads?part=snippet&videoId={}&maxResults=10",
        video_id
    );

    let client = reqwest::Client::new();
    let res = client
        .get(url)
        .header(
            reqwest::header::AUTHORIZATION,
            format!("Bearer {}", tokens.access_token),
        )
        .send()
        .await?
        .json::<Value>()
        .await?;

    Ok(res)
}

pub async fn post_comment(state: SharedGoogleState, params: Value) -> Result<Value> {
    let tokens = get_valid_tokens(state).await?;
    let text = params["comment_text"]
        .as_str()
        .ok_or_else(|| anyhow::anyhow!("comment_text is required"))?;

    let client = reqwest::Client::new();

    if let Some(parent_id) = params["parent_id"].as_str() {
        // Reply to an existing comment thread
        let url = "https://www.googleapis.com/youtube/v3/comments?part=snippet";
        let body = json!({
            "snippet": {
                "parentId": parent_id,
                "textOriginal": text
            }
        });
        let res = client
            .post(url)
            .header(
                reqwest::header::AUTHORIZATION,
                format!("Bearer {}", tokens.access_token),
            )
            .json(&body)
            .send()
            .await?
            .json::<Value>()
            .await?;
        Ok(res)
    } else {
        // Post a top-level comment thread on a video
        let video_id = params["video_id"]
            .as_str()
            .ok_or_else(|| anyhow::anyhow!("video_id is required for top-level comments"))?;
        let url = "https://www.googleapis.com/youtube/v3/commentThreads?part=snippet";
        let body = json!({
            "snippet": {
                "videoId": video_id,
                "topLevelComment": {
                    "snippet": {
                        "textOriginal": text
                    }
                }
            }
        });
        let res = client
            .post(url)
            .header(
                reqwest::header::AUTHORIZATION,
                format!("Bearer {}", tokens.access_token),
            )
            .json(&body)
            .send()
            .await?
            .json::<Value>()
            .await?;
        Ok(res)
    }
}

pub async fn rate_video(state: SharedGoogleState, params: Value) -> Result<Value> {
    let tokens = get_valid_tokens(state).await?;
    let video_id = params["video_id"]
        .as_str()
        .ok_or_else(|| anyhow::anyhow!("video_id is required"))?;
    let rating = params["rating"]
        .as_str()
        .ok_or_else(|| anyhow::anyhow!("rating (like, dislike, none) is required"))?;

    let url = format!(
        "https://www.googleapis.com/youtube/v3/videos/rate?id={}&rating={}",
        video_id, rating
    );

    let client = reqwest::Client::new();
    let res = client
        .post(&url)
        .header(
            reqwest::header::AUTHORIZATION,
            format!("Bearer {}", tokens.access_token),
        )
        .header(reqwest::header::CONTENT_LENGTH, "0")
        .send()
        .await?;

    if res.status().is_success() {
        Ok(json!({ "success": true, "message": format!("Video rating set to {}", rating) }))
    } else {
        let err_text = res.text().await.unwrap_or_default();
        Err(anyhow::anyhow!("Failed to rate video: {}", err_text))
    }
}

pub async fn subscribe_to_channel(state: SharedGoogleState, params: Value) -> Result<Value> {
    let tokens = get_valid_tokens(state).await?;
    let channel_id = params["channel_id"]
        .as_str()
        .ok_or_else(|| anyhow::anyhow!("channel_id is required"))?;

    let url = "https://www.googleapis.com/youtube/v3/subscriptions?part=snippet";
    let body = json!({
        "snippet": {
            "resourceId": {
                "kind": "youtube#channel",
                "channelId": channel_id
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
        .json(&body)
        .send()
        .await?
        .json::<Value>()
        .await?;

    Ok(res)
}

pub async fn create_playlist(state: SharedGoogleState, params: Value) -> Result<Value> {
    let tokens = get_valid_tokens(state).await?;
    let title = params["title"]
        .as_str()
        .ok_or_else(|| anyhow::anyhow!("title is required"))?;
    let description = params["description"].as_str().unwrap_or("");
    let privacy_status = params["privacy_status"].as_str().unwrap_or("private");

    let url = "https://www.googleapis.com/youtube/v3/playlists?part=snippet,status";
    let body = json!({
        "snippet": {
            "title": title,
            "description": description
        },
        "status": {
            "privacyStatus": privacy_status
        }
    });

    let client = reqwest::Client::new();
    let res = client
        .post(url)
        .header(
            reqwest::header::AUTHORIZATION,
            format!("Bearer {}", tokens.access_token),
        )
        .json(&body)
        .send()
        .await?
        .json::<Value>()
        .await?;

    Ok(res)
}

pub async fn add_to_playlist(state: SharedGoogleState, params: Value) -> Result<Value> {
    let tokens = get_valid_tokens(state).await?;
    let playlist_id = params["playlist_id"]
        .as_str()
        .ok_or_else(|| anyhow::anyhow!("playlist_id is required"))?;
    let video_id = params["video_id"]
        .as_str()
        .ok_or_else(|| anyhow::anyhow!("video_id is required"))?;

    let url = "https://www.googleapis.com/youtube/v3/playlistItems?part=snippet";
    let body = json!({
        "snippet": {
            "playlistId": playlist_id,
            "resourceId": {
                "kind": "youtube#video",
                "videoId": video_id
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
        .json(&body)
        .send()
        .await?
        .json::<Value>()
        .await?;

    Ok(res)
}

pub async fn get_video_details(state: SharedGoogleState, params: Value) -> Result<Value> {
    let tokens = get_valid_tokens(state).await?;
    let video_id = params["video_id"]
        .as_str()
        .ok_or_else(|| anyhow::anyhow!("video_id is required"))?;

    let url = format!(
        "https://www.googleapis.com/youtube/v3/videos?part=snippet,statistics,contentDetails&id={}",
        video_id
    );

    let client = reqwest::Client::new();
    let res = client
        .get(url)
        .header(
            reqwest::header::AUTHORIZATION,
            format!("Bearer {}", tokens.access_token),
        )
        .send()
        .await?
        .json::<Value>()
        .await?;

    Ok(res)
}

pub async fn delete_comment(state: SharedGoogleState, params: Value) -> Result<Value> {
    let tokens = get_valid_tokens(state).await?;
    let comment_id = params["comment_id"]
        .as_str()
        .ok_or_else(|| anyhow::anyhow!("comment_id is required"))?;

    let url = format!(
        "https://www.googleapis.com/youtube/v3/comments?id={}",
        comment_id
    );

    let client = reqwest::Client::new();
    let res = client
        .delete(url)
        .header(
            reqwest::header::AUTHORIZATION,
            format!("Bearer {}", tokens.access_token),
        )
        .send()
        .await?;

    if res.status().is_success() {
        Ok(json!({ "success": true, "message": "Comment deleted successfully" }))
    } else {
        let err = res.text().await.unwrap_or_default();
        Err(anyhow::anyhow!("Failed to delete comment: {}", err))
    }
}
