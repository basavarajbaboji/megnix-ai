use crate::google::state::SharedGoogleState;
use anyhow::Result;
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize)]
pub struct TaskList {
    pub id: String,
    pub title: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Task {
    pub id: String,
    pub title: String,
    pub status: String,
    pub notes: Option<String>,
}

pub async fn list_task_lists(
    state: SharedGoogleState,
    _params: serde_json::Value,
) -> Result<serde_json::Value> {
    let tokens = crate::google::auth::get_valid_tokens(state).await?;
    let url = "https://tasks.googleapis.com/tasks/v1/users/@me/lists";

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

pub async fn list_tasks(
    state: SharedGoogleState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let tokens = crate::google::auth::get_valid_tokens(state).await?;
    let list_id = params["list_id"].as_str().unwrap_or("@default");
    let url = format!(
        "https://tasks.googleapis.com/tasks/v1/lists/{}/tasks",
        list_id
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

pub async fn create_task(
    state: SharedGoogleState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let tokens = crate::google::auth::get_valid_tokens(state).await?;
    let list_id = params["list_id"].as_str().unwrap_or("@default");
    let title = params["title"].as_str().unwrap_or("New Task");
    let url = format!(
        "https://tasks.googleapis.com/tasks/v1/lists/{}/tasks",
        list_id
    );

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

pub async fn update_task(
    state: SharedGoogleState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let tokens = crate::google::auth::get_valid_tokens(state).await?;
    let list_id = params["list_id"].as_str().unwrap_or("@default");
    let task_id = params["task_id"]
        .as_str()
        .ok_or_else(|| anyhow::anyhow!("Missing 'task_id'"))?;
    let url = format!(
        "https://tasks.googleapis.com/tasks/v1/lists/{}/tasks/{}",
        list_id, task_id
    );

    let mut body = serde_json::json!({
        "id": task_id,
    });
    if let Some(title) = params.get("title").and_then(|v| v.as_str()) {
        body["title"] = serde_json::json!(title);
    }
    if let Some(status) = params.get("status").and_then(|v| v.as_str()) {
        body["status"] = serde_json::json!(status); // "completed" or "needsAction"
    }

    let client = reqwest::Client::new();
    let response = client
        .patch(url)
        .bearer_auth(tokens.access_token)
        .json(&body)
        .send()
        .await?
        .json::<serde_json::Value>()
        .await?;

    Ok(response)
}

pub async fn delete_task(
    state: SharedGoogleState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let tokens = crate::google::auth::get_valid_tokens(state).await?;
    let list_id = params["list_id"].as_str().unwrap_or("@default");
    let task_id = params["task_id"]
        .as_str()
        .ok_or_else(|| anyhow::anyhow!("Missing 'task_id'"))?;
    let url = format!(
        "https://tasks.googleapis.com/tasks/v1/lists/{}/tasks/{}",
        list_id, task_id
    );

    let client = reqwest::Client::new();
    let res = client
        .delete(url)
        .bearer_auth(tokens.access_token)
        .send()
        .await?;

    if res.status().is_success() {
        Ok(serde_json::json!({ "success": true, "message": "Task deleted" }))
    } else {
        Err(anyhow::anyhow!("Failed to delete task: {}", res.status()))
    }
}

pub async fn get_task_details(
    state: SharedGoogleState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let tokens = crate::google::auth::get_valid_tokens(state).await?;
    let list_id = params["list_id"].as_str().unwrap_or("@default");
    let task_id = params["task_id"]
        .as_str()
        .ok_or_else(|| anyhow::anyhow!("Missing 'task_id'"))?;

    let url = format!(
        "https://tasks.googleapis.com/tasks/v1/lists/{}/tasks/{}",
        list_id, task_id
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

pub async fn create_task_list(
    state: SharedGoogleState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let tokens = crate::google::auth::get_valid_tokens(state).await?;
    let title = params["title"]
        .as_str()
        .ok_or_else(|| anyhow::anyhow!("Missing task list 'title'"))?;

    let url = "https://tasks.googleapis.com/tasks/v1/users/@me/lists";
    let body = serde_json::json!({ "title": title });

    let client = reqwest::Client::new();
    let res = client
        .post(url)
        .bearer_auth(tokens.access_token)
        .json(&body)
        .send()
        .await?
        .json::<serde_json::Value>()
        .await?;

    Ok(res)
}

pub async fn delete_task_list(
    state: SharedGoogleState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let tokens = crate::google::auth::get_valid_tokens(state).await?;
    let list_id = params["list_id"]
        .as_str()
        .ok_or_else(|| anyhow::anyhow!("Missing 'list_id'"))?;

    let url = format!("https://tasks.googleapis.com/tasks/v1/users/@me/lists/{}", list_id);
    let client = reqwest::Client::new();
    let res = client
        .delete(url)
        .bearer_auth(tokens.access_token)
        .send()
        .await?;

    if res.status().is_success() {
        Ok(serde_json::json!({ "success": true, "message": "Task list deleted" }))
    } else {
        Err(anyhow::anyhow!("Failed to delete task list: {}", res.status()))
    }
}

pub async fn clear_completed_tasks(
    state: SharedGoogleState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let tokens = crate::google::auth::get_valid_tokens(state).await?;
    let list_id = params["list_id"].as_str().unwrap_or("@default");

    let url = format!("https://tasks.googleapis.com/tasks/v1/lists/{}/clear", list_id);
    let client = reqwest::Client::new();
    let res = client
        .post(url)
        .bearer_auth(tokens.access_token)
        .json(&serde_json::json!({}))
        .send()
        .await?;

    if res.status().is_success() {
        Ok(serde_json::json!({ "success": true, "message": "Completed tasks cleared" }))
    } else {
        Err(anyhow::anyhow!("Failed to clear completed tasks: {}", res.status()))
    }
}
