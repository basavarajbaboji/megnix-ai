use crate::google::auth;
use crate::google::errors::{GoogleError, Result};
use crate::google::state::SharedGoogleState;
use reqwest::header::{AUTHORIZATION, CONTENT_LENGTH, CONTENT_TYPE};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
struct GmailListResponse {
    messages: Option<Vec<GmailMessageRef>>,
    #[serde(rename = "resultSizeEstimate")]
    result_size_estimate: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct GmailMessageRef {
    id: String,
    #[serde(rename = "threadId")]
    thread_id: String,
}

#[derive(Debug, Deserialize)]
struct GmailMessageResponse {
    id: String,
    snippet: Option<String>,
    payload: Option<GmailPayload>,
    #[serde(rename = "internalDate")]
    internal_date: Option<String>,
    #[serde(rename = "threadId")]
    thread_id: String,
}

#[derive(Debug, Deserialize)]
struct GmailPayload {
    headers: Option<Vec<GmailHeader>>,
}

#[derive(Debug, Deserialize)]
struct GmailHeader {
    name: String,
    value: String,
}

fn decode_gmail_base64(data: &str) -> String {
    use base64::{engine::general_purpose::{URL_SAFE, URL_SAFE_NO_PAD}, Engine as _};
    let clean: String = data.chars().filter(|c| !c.is_whitespace()).collect();
    let bytes = URL_SAFE_NO_PAD
        .decode(&clean)
        .or_else(|_| URL_SAFE.decode(&clean))
        .unwrap_or_default();
    String::from_utf8_lossy(&bytes).into_owned()
}

fn extract_plain_body(payload: &serde_json::Value) -> String {
    let mime = payload.get("mimeType").and_then(|v| v.as_str()).unwrap_or("");
    if mime.eq_ignore_ascii_case("text/plain") {
        if let Some(data) = payload.get("body").and_then(|b| b.get("data")).and_then(|d| d.as_str()) {
            let decoded = decode_gmail_base64(data);
            if !decoded.trim().is_empty() {
                return decoded;
            }
        }
    }
    if let Some(parts) = payload.get("parts").and_then(|p| p.as_array()) {
        for part in parts {
            let found = extract_plain_body(part);
            if !found.trim().is_empty() {
                return found;
            }
        }
    }
    if mime.is_empty() || mime.starts_with("text/") {
        if let Some(data) = payload.get("body").and_then(|b| b.get("data")).and_then(|d| d.as_str()) {
            return decode_gmail_base64(data);
        }
    }
    String::new()
}

fn strip_quoted_reply(body: &str) -> String {
    // Trim trailing quoted email threads ("On <date> wrote:", "-----Original Message-----", "> ...")
    // so small local models focus on the latest inbound message instead of old quoted pitches.
    let mut out = Vec::new();
    for line in body.lines() {
        let trimmed = line.trim();
        if (trimmed.starts_with("On ") && trimmed.ends_with("wrote:"))
            || trimmed.starts_with("-----Original Message-----")
            || trimmed.starts_with("________________________________")
        {
            break;
        }
        out.push(line);
    }
    let joined = out.join("\n");
    let cleaned = joined.trim();
    if cleaned.chars().count() > 2500 {
        let truncated: String = cleaned.chars().take(2500).collect();
        format!("{}...", truncated)
    } else {
        cleaned.to_string()
    }
}

pub async fn search_emails(
    state: SharedGoogleState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let raw_query = params
        .get("query")
        .and_then(|value| value.as_str())
        .unwrap_or("is:unread");
    let include_sent = params
        .get("include_sent")
        .or_else(|| params.get("includeSent"))
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let lower_q = raw_query.to_lowercase();
    let query_owned = if !include_sent
        && !lower_q.contains("in:sent")
        && !lower_q.contains("from:me")
        && !lower_q.contains("in:anywhere")
        && !lower_q.contains("-in:sent")
    {
        format!("{} -in:sent", raw_query)
    } else {
        raw_query.to_string()
    };
    let query = query_owned.as_str();
    let max_results = params
        .get("max_results")
        .or_else(|| params.get("maxResults"))
        .and_then(|value| value.as_u64())
        .unwrap_or(10)
        .clamp(1, 25);

    let tokens = auth::get_valid_tokens(state).await?;
    let client = reqwest::Client::new();

    let list_res = client
        .get("https://gmail.googleapis.com/gmail/v1/users/me/messages")
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .query(&[("q", query), ("maxResults", &max_results.to_string())])
        .send()
        .await?;

    let list_text = list_res.text().await?;

    // Check for API errors
    if let Ok(error_val) = serde_json::from_str::<serde_json::Value>(&list_text) {
        if let Some(error) = error_val.get("error") {
            let msg = error
                .get("message")
                .and_then(|m| m.as_str())
                .unwrap_or("Unknown Google API error");
            return Err(GoogleError::ApiError(msg.to_string()));
        }
    }

    let list_response: GmailListResponse =
        serde_json::from_str(&list_text).unwrap_or_else(|_| GmailListResponse {
            messages: None,
            result_size_estimate: None,
        });

    let messages = list_response.messages.unwrap_or_default();
    let mut results = Vec::with_capacity(messages.len());

    for message in messages {
        let details = client
            .get(format!(
                "https://gmail.googleapis.com/gmail/v1/users/me/messages/{}",
                message.id
            ))
            .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
            .query(&[("format", "full")])
            .send()
            .await?
            .json::<serde_json::Value>()
            .await?;

        let payload = details.get("payload").unwrap_or(&serde_json::Value::Null);
        let headers_arr = payload.get("headers").and_then(|h| h.as_array());
        let mut sender = String::new();
        let mut to = String::new();
        let mut subject = String::new();
        let mut date = String::new();
        if let Some(arr) = headers_arr {
            for h in arr {
                let name = h.get("name").and_then(|n| n.as_str()).unwrap_or("");
                let value = h.get("value").and_then(|v| v.as_str()).unwrap_or("");
                match name.to_lowercase().as_str() {
                    "from" => sender = value.to_string(),
                    "to" => to = value.to_string(),
                    "subject" => subject = value.to_string(),
                    "date" => date = value.to_string(),
                    _ => {}
                }
            }
        }

        let is_sent = details
            .get("labelIds")
            .and_then(|l| l.as_array())
            .map(|arr| arr.iter().any(|v| v.as_str() == Some("SENT")))
            .unwrap_or(false);
        let raw_body = extract_plain_body(payload);
        let body = strip_quoted_reply(&raw_body);
        let snippet = details
            .get("snippet")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string();

        results.push(serde_json::json!({
            "id": details.get("id").and_then(|v| v.as_str()).unwrap_or(&message.id),
            "threadId": details.get("threadId").and_then(|v| v.as_str()).unwrap_or(&message.thread_id),
            "direction": if is_sent { "outbound_sent_by_user" } else { "inbound_from_sender" },
            "from": sender,
            "sender": sender,
            "to": to,
            "subject": subject,
            "snippet": snippet,
            "body": if body.is_empty() { snippet.clone() } else { body },
            "timestamp": date,
            "internalDate": details.get("internalDate"),
        }));
    }

    Ok(serde_json::json!({
        "query": query,
        "total": list_response.result_size_estimate.unwrap_or(results.len() as u64),
        "results": results
    }))
}

pub async fn send_email(
    state: SharedGoogleState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let encoded_message = encode_message(&build_raw_message(&params, None)?);
    let tokens = auth::get_valid_tokens(state).await?;
    let client = reqwest::Client::new();

    let res = client
        .post("https://gmail.googleapis.com/gmail/v1/users/me/messages/send")
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .header(reqwest::header::CONTENT_TYPE, "application/json")
        .json(&serde_json::json!({ "raw": encoded_message }))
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
        "message": "Email sent successfully"
    }))
}

pub async fn create_draft(
    state: SharedGoogleState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let thread_id = params.get("thread_id").and_then(|v| v.as_str());
    let encoded_message = encode_message(&build_raw_message(&params, thread_id)?);

    let tokens = auth::get_valid_tokens(state).await?;
    let client = reqwest::Client::new();

    let mut message_json = serde_json::json!({ "raw": encoded_message });
    if let Some(tid) = thread_id {
        message_json["threadId"] = serde_json::json!(tid);
    }

    let res = client
        .post("https://gmail.googleapis.com/gmail/v1/users/me/drafts")
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .json(&serde_json::json!({ "message": message_json }))
        .send()
        .await?;

    let status = res.status();
    let text = res.text().await?;
    if !status.is_success() {
        if let Ok(error_val) = serde_json::from_str::<serde_json::Value>(&text) {
            if let Some(error) = error_val.get("error") {
                let msg = error
                    .get("message")
                    .and_then(|m| m.as_str())
                    .unwrap_or("Unknown Google API error");
                return Err(GoogleError::ApiError(format!(
                    "Google API Error ({}): {}",
                    status, msg
                )));
            }
        }
        return Err(GoogleError::ApiError(format!(
            "Google API Error ({}): {}",
            status, text
        )));
    }

    Ok(serde_json::json!({
        "success": true,
        "message": "Draft created successfully",
        "draft": serde_json::from_str::<serde_json::Value>(&text).unwrap_or_default()
    }))
}

pub async fn reply_email(
    state: SharedGoogleState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    send_thread_response(state, params, false, false).await
}

pub async fn reply_all_email(
    state: SharedGoogleState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    send_thread_response(state, params, true, false).await
}

pub async fn create_reply_draft(
    state: SharedGoogleState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    send_thread_response(state, params, false, true).await
}

pub async fn create_reply_all_draft(
    state: SharedGoogleState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    send_thread_response(state, params, true, true).await
}

pub async fn forward_email(
    state: SharedGoogleState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let message_id = params
        .get("message_id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| GoogleError::ApiError("Missing 'message_id'".into()))?;
    let original = fetch_message_metadata(state.clone(), message_id).await?;
    let subject = params
        .get("subject")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .unwrap_or_else(|| format!("Fwd: {}", original.subject));
    let intro = params.get("body").and_then(|v| v.as_str()).unwrap_or("");
    let body = format!(
        "{}\r\n\r\n---------- Forwarded message ---------\r\nFrom: {}\r\nDate: {}\r\nSubject: {}\r\n\r\n{}",
        intro, original.from, original.date, original.subject, original.snippet
    );
    let mut forward_params = params.clone();
    forward_params["subject"] = serde_json::json!(subject);
    forward_params["body"] = serde_json::json!(body);
    send_email(state, forward_params).await
}

pub async fn create_forward_draft(
    state: SharedGoogleState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let message_id = params
        .get("message_id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| GoogleError::ApiError("Missing 'message_id'".into()))?;
    let original = fetch_message_metadata(state.clone(), message_id).await?;
    let subject = params
        .get("subject")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .unwrap_or_else(|| format!("Fwd: {}", original.subject));
    let intro = params.get("body").and_then(|v| v.as_str()).unwrap_or("");
    let body = format!(
        "{}\r\n\r\n---------- Forwarded message ---------\r\nFrom: {}\r\nDate: {}\r\nSubject: {}\r\n\r\n{}",
        intro, original.from, original.date, original.subject, original.snippet
    );
    let mut draft_params = params.clone();
    draft_params["subject"] = serde_json::json!(subject);
    draft_params["body"] = serde_json::json!(body);
    create_draft(state, draft_params).await
}

pub async fn list_filters(
    state: SharedGoogleState,
    _params: serde_json::Value,
) -> Result<serde_json::Value> {
    let tokens = auth::get_valid_tokens(state).await?;
    let client = reqwest::Client::new();
    let res = client
        .get("https://gmail.googleapis.com/gmail/v1/users/me/settings/filters")
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .send()
        .await?;
    parse_google_json_response(res).await
}

pub async fn create_filter(
    state: SharedGoogleState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let criteria = params
        .get("criteria")
        .cloned()
        .unwrap_or_else(|| serde_json::json!({}));
    let action = params
        .get("action")
        .or_else(|| params.get("actions"))
        .cloned()
        .unwrap_or_else(|| serde_json::json!({}));
    if criteria.as_object().map(|o| o.is_empty()).unwrap_or(true)
        || action.as_object().map(|o| o.is_empty()).unwrap_or(true)
    {
        return Err(GoogleError::ApiError(
            "Filter requires non-empty criteria and action".into(),
        ));
    }

    let tokens = auth::get_valid_tokens(state).await?;
    let client = reqwest::Client::new();
    let res = client
        .post("https://gmail.googleapis.com/gmail/v1/users/me/settings/filters")
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .json(&serde_json::json!({
            "criteria": criteria,
            "action": action
        }))
        .send()
        .await?;
    parse_google_json_response(res).await
}

pub async fn send_draft(
    state: SharedGoogleState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let draft_id = params
        .get("draft_id")
        .or_else(|| params.get("draftId"))
        .and_then(|v| v.as_str())
        .ok_or_else(|| GoogleError::ApiError("Missing 'draft_id'".into()))?;
    let tokens = auth::get_valid_tokens(state).await?;
    let client = reqwest::Client::new();
    let res = client
        .post("https://gmail.googleapis.com/gmail/v1/users/me/drafts/send")
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .json(&serde_json::json!({ "id": draft_id }))
        .send()
        .await?;
    parse_google_json_response(res).await
}

pub async fn update_draft(
    state: SharedGoogleState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let draft_id = params
        .get("draft_id")
        .or_else(|| params.get("draftId"))
        .and_then(|v| v.as_str())
        .ok_or_else(|| GoogleError::ApiError("Missing 'draft_id'".into()))?;
    let thread_id = params.get("thread_id").and_then(|v| v.as_str());
    let encoded_message = encode_message(&build_raw_message(&params, thread_id)?);
    let tokens = auth::get_valid_tokens(state).await?;
    let client = reqwest::Client::new();

    let mut message_json = serde_json::json!({ "raw": encoded_message });
    if let Some(tid) = thread_id {
        message_json["threadId"] = serde_json::json!(tid);
    }

    let res = client
        .put(format!(
            "https://gmail.googleapis.com/gmail/v1/users/me/drafts/{}",
            draft_id
        ))
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .json(&serde_json::json!({ "id": draft_id, "message": message_json }))
        .send()
        .await?;
    parse_google_json_response(res).await
}

pub async fn refine_draft(
    state: SharedGoogleState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let iteration = params
        .get("iteration")
        .or_else(|| params.get("iteration_count"))
        .and_then(|v| v.as_u64())
        .unwrap_or(1);
    if iteration > 5 {
        return Err(GoogleError::ApiError(
            "Draft refinement loop limit exceeded".into(),
        ));
    }
    update_draft(state, params).await
}

pub async fn schedule_email(
    state: SharedGoogleState,
    mut params: serde_json::Value,
) -> Result<serde_json::Value> {
    let scheduled_at = params
        .get("scheduled_at")
        .or_else(|| params.get("schedule_at"))
        .or_else(|| params.get("send_at"))
        .and_then(|v| v.as_str())
        .ok_or_else(|| GoogleError::ApiError("Missing scheduled_at".into()))?
        .to_string();
    params["subject"] = serde_json::json!(params
        .get("subject")
        .and_then(|v| v.as_str())
        .unwrap_or("(Scheduled email)"));
    let draft = create_draft(state, params).await?;
    Ok(serde_json::json!({
        "success": true,
        "message": "Scheduled email staged as a draft. A runtime scheduler must send it at the requested time.",
        "scheduled_at": scheduled_at,
        "draft": draft
    }))
}

pub async fn resolve_recipients(
    _state: SharedGoogleState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    Ok(serde_json::json!({
        "to": recipients(params.get("to")),
        "cc": recipients(params.get("cc")),
        "bcc": recipients(params.get("bcc")),
        "needs_user_review": true
    }))
}

pub async fn suggest_attachments(
    _state: SharedGoogleState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let candidates = params
        .get("candidates")
        .or_else(|| params.get("files"))
        .cloned()
        .unwrap_or_else(|| serde_json::json!([]));
    Ok(serde_json::json!({
        "candidates": candidates,
        "auto_attach": false,
        "needs_user_review": true
    }))
}

pub async fn permanent_delete_email(
    state: SharedGoogleState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let message_id = params
        .get("message_id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| GoogleError::ApiError("Missing 'message_id'".into()))?;
    let tokens = auth::get_valid_tokens(state).await?;
    let client = reqwest::Client::new();
    let res = client
        .delete(format!(
            "https://gmail.googleapis.com/gmail/v1/users/me/messages/{}",
            message_id
        ))
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .send()
        .await?;
    let status = res.status();
    let text = res.text().await?;
    if !status.is_success() {
        return Err(GoogleError::ApiError(format!(
            "Google API Error ({}): {}",
            status, text
        )));
    }
    Ok(serde_json::json!({ "success": true, "message": "Email permanently deleted" }))
}

pub async fn bulk_trash_by_query(
    state: SharedGoogleState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let ids = message_ids_for_query(state.clone(), &params).await?;
    batch_trash_emails(state, serde_json::json!({ "message_ids": ids })).await
}

pub async fn bulk_archive_by_query(
    state: SharedGoogleState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let ids = message_ids_for_query(state.clone(), &params).await?;
    batch_modify_emails(
        state,
        serde_json::json!({ "message_ids": ids, "remove_labels": ["INBOX"] }),
    )
    .await
}

pub async fn bulk_label_by_query(
    state: SharedGoogleState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let ids = message_ids_for_query(state.clone(), &params).await?;
    let add_labels = params
        .get("add_labels")
        .cloned()
        .unwrap_or_else(|| serde_json::json!([]));
    let remove_labels = params
        .get("remove_labels")
        .cloned()
        .unwrap_or_else(|| serde_json::json!([]));
    batch_modify_emails(
        state,
        serde_json::json!({
            "message_ids": ids,
            "add_labels": add_labels,
            "remove_labels": remove_labels
        }),
    )
    .await
}

pub async fn bulk_delete_by_query(
    state: SharedGoogleState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let ids = message_ids_for_query(state.clone(), &params).await?;
    let mut successes = 0;
    let mut failures = 0;
    let mut errors = Vec::new();
    for id in ids {
        match permanent_delete_email(state.clone(), serde_json::json!({ "message_id": id })).await {
            Ok(_) => successes += 1,
            Err(e) => {
                failures += 1;
                errors.push(e.to_string());
            }
        }
    }
    Ok(serde_json::json!({
        "success": failures == 0,
        "count": successes,
        "failures": failures,
        "errors": errors
    }))
}

pub async fn list_forwarding_addresses(
    state: SharedGoogleState,
    _params: serde_json::Value,
) -> Result<serde_json::Value> {
    let tokens = auth::get_valid_tokens(state).await?;
    let client = reqwest::Client::new();
    let res = client
        .get("https://gmail.googleapis.com/gmail/v1/users/me/settings/forwardingAddresses")
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .send()
        .await?;
    parse_google_json_response(res).await
}

pub async fn create_forwarding_address(
    state: SharedGoogleState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let email = params
        .get("email")
        .or_else(|| params.get("forwarding_email"))
        .and_then(|v| v.as_str())
        .ok_or_else(|| GoogleError::ApiError("Missing forwarding email".into()))?;
    let tokens = auth::get_valid_tokens(state).await?;
    let client = reqwest::Client::new();
    let res = client
        .post("https://gmail.googleapis.com/gmail/v1/users/me/settings/forwardingAddresses")
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .json(&serde_json::json!({ "forwardingEmail": email }))
        .send()
        .await?;
    parse_google_json_response(res).await
}

pub async fn get_auto_forwarding(
    state: SharedGoogleState,
    _params: serde_json::Value,
) -> Result<serde_json::Value> {
    let tokens = auth::get_valid_tokens(state).await?;
    let client = reqwest::Client::new();
    let res = client
        .get("https://gmail.googleapis.com/gmail/v1/users/me/settings/autoForwarding")
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .send()
        .await?;
    parse_google_json_response(res).await
}

pub async fn update_auto_forwarding(
    state: SharedGoogleState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let tokens = auth::get_valid_tokens(state).await?;
    let client = reqwest::Client::new();
    let enabled = params
        .get("enabled")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    let email = params
        .get("email")
        .or_else(|| params.get("forwarding_email"))
        .and_then(|v| v.as_str());
    let disposition = params
        .get("disposition")
        .and_then(|v| v.as_str())
        .unwrap_or("leaveInInbox");
    let body = if enabled {
        serde_json::json!({
            "enabled": true,
            "emailAddress": email.ok_or_else(|| GoogleError::ApiError("Missing forwarding email".into()))?,
            "disposition": disposition
        })
    } else {
        serde_json::json!({ "enabled": false })
    };
    let res = client
        .put("https://gmail.googleapis.com/gmail/v1/users/me/settings/autoForwarding")
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .json(&body)
        .send()
        .await?;
    parse_google_json_response(res).await
}

pub async fn list_send_as(
    state: SharedGoogleState,
    _params: serde_json::Value,
) -> Result<serde_json::Value> {
    let tokens = auth::get_valid_tokens(state).await?;
    let client = reqwest::Client::new();
    let res = client
        .get("https://gmail.googleapis.com/gmail/v1/users/me/settings/sendAs")
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .send()
        .await?;
    parse_google_json_response(res).await
}

pub async fn update_signature(
    state: SharedGoogleState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let send_as_email = params
        .get("send_as_email")
        .or_else(|| params.get("sendAsEmail"))
        .and_then(|v| v.as_str())
        .ok_or_else(|| GoogleError::ApiError("Missing send_as_email".into()))?;
    let signature = params
        .get("signature")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let tokens = auth::get_valid_tokens(state).await?;
    let client = reqwest::Client::new();
    let res = client
        .patch(format!(
            "https://gmail.googleapis.com/gmail/v1/users/me/settings/sendAs/{}",
            urlencoding::encode(send_as_email)
        ))
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .json(&serde_json::json!({ "signature": signature }))
        .send()
        .await?;
    parse_google_json_response(res).await
}

pub async fn get_email_details(
    state: SharedGoogleState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let message_id = params
        .get("message_id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| GoogleError::ApiError("Missing 'message_id'".into()))?;

    let tokens = auth::get_valid_tokens(state).await?;
    let client = reqwest::Client::new();

    let res = client
        .get(format!(
            "https://gmail.googleapis.com/gmail/v1/users/me/messages/{}",
            message_id
        ))
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .query(&[("format", "full")])
        .send()
        .await?;

    let status = res.status();
    let text = res.text().await?;
    if !status.is_success() {
        if let Ok(error_val) = serde_json::from_str::<serde_json::Value>(&text) {
            if let Some(error) = error_val.get("error") {
                let msg = error
                    .get("message")
                    .and_then(|m| m.as_str())
                    .unwrap_or("Unknown Google API error");
                return Err(GoogleError::ApiError(format!(
                    "Google API Error ({}): {}",
                    status, msg
                )));
            }
        }
        return Err(GoogleError::ApiError(format!(
            "Google API Error ({}): {}",
            status, text
        )));
    }

    let details: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();

    // Extract metadata
    let snippet = details
        .get("snippet")
        .and_then(|v| v.as_str())
        .unwrap_or_default();
    let headers = details
        .get("payload")
        .and_then(|p| p.get("headers"))
        .and_then(|h| h.as_array());

    let mut from = String::new();
    let mut to = String::new();
    let mut subject = String::new();
    let mut date = String::new();

    if let Some(headers) = headers {
        for h in headers {
            let name = h.get("name").and_then(|n| n.as_str()).unwrap_or("");
            let value = h.get("value").and_then(|v| v.as_str()).unwrap_or("");
            match name.to_lowercase().as_str() {
                "from" => from = value.to_string(),
                "to" => to = value.to_string(),
                "subject" => subject = value.to_string(),
                "date" => date = value.to_string(),
                _ => {}
            }
        }
    }

    let payload = details.get("payload").unwrap_or(&serde_json::Value::Null);
    let body = strip_quoted_reply(&extract_plain_body(payload));

    Ok(serde_json::json!({
        "id": message_id,
        "from": from,
        "to": to,
        "subject": subject,
        "date": date,
        "snippet": snippet,
        "body": if body.is_empty() { snippet.to_string() } else { body },
        "threadId": details.get("threadId")
    }))
}

pub async fn modify_email_labels(
    state: SharedGoogleState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let message_id = params
        .get("message_id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| GoogleError::ApiError("Missing 'message_id'".into()))?;
    let add_labels = params.get("add_labels").and_then(|v| v.as_array());
    let remove_labels = params.get("remove_labels").and_then(|v| v.as_array());

    let tokens = auth::get_valid_tokens(state).await?;
    let client = reqwest::Client::new();

    let mut body = serde_json::json!({});
    if let Some(add) = add_labels {
        body["addLabelIds"] = serde_json::json!(add);
    }
    if let Some(remove) = remove_labels {
        body["removeLabelIds"] = serde_json::json!(remove);
    }

    let res = client
        .post(format!(
            "https://gmail.googleapis.com/gmail/v1/users/me/messages/{}/modify",
            message_id
        ))
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .json(&body)
        .send()
        .await?;

    let status = res.status();
    let text = res.text().await?;
    if !status.is_success() {
        if let Ok(error_val) = serde_json::from_str::<serde_json::Value>(&text) {
            if let Some(error) = error_val.get("error") {
                let msg = error
                    .get("message")
                    .and_then(|m| m.as_str())
                    .unwrap_or("Unknown Google API error");
                return Err(GoogleError::ApiError(format!(
                    "Google API Error ({}): {}",
                    status, msg
                )));
            }
        }
        return Err(GoogleError::ApiError(format!(
            "Google API Error ({}): {}",
            status, text
        )));
    }

    Ok(serde_json::json!({
        "success": true,
        "message": "Labels modified successfully"
    }))
}

pub async fn trash_email(
    state: SharedGoogleState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let message_id = params
        .get("message_id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| GoogleError::ApiError("Missing 'message_id'".into()))?;

    let tokens = auth::get_valid_tokens(state).await?;
    let client = reqwest::Client::new();

    let res = client
        .post(format!(
            "https://gmail.googleapis.com/gmail/v1/users/me/messages/{}/trash",
            message_id
        ))
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .header(CONTENT_LENGTH, 0)
        .send()
        .await?;

    let status = res.status();
    let text = res.text().await?;
    if !status.is_success() {
        if let Ok(error_val) = serde_json::from_str::<serde_json::Value>(&text) {
            if let Some(error) = error_val.get("error") {
                let msg = error
                    .get("message")
                    .and_then(|m| m.as_str())
                    .unwrap_or("Unknown Google API error");
                return Err(GoogleError::ApiError(format!(
                    "Google API Error ({}): {}",
                    status, msg
                )));
            }
        }
        return Err(GoogleError::ApiError(format!(
            "Google API Error ({}): {}",
            status, text
        )));
    }

    Ok(serde_json::json!({
        "success": true,
        "message": "Email moved to trash"
    }))
}

fn header_value(headers: &[GmailHeader], name: &str) -> String {
    headers
        .iter()
        .find(|header| header.name.eq_ignore_ascii_case(name))
        .map(|header| header.value.clone())
        .unwrap_or_else(|| match name {
            "From" => "Unknown sender".into(),
            "Subject" => "(No subject)".into(),
            _ => String::new(),
        })
}

#[derive(Clone, Debug)]
struct MessageMetadata {
    from: String,
    to: String,
    cc: String,
    reply_to: String,
    subject: String,
    date: String,
    message_id: String,
    references: String,
    thread_id: String,
    snippet: String,
}

fn encode_message(raw_message: &str) -> String {
    use base64::{engine::general_purpose::URL_SAFE_NO_PAD as BASE64, Engine as _};
    BASE64.encode(raw_message.as_bytes())
}

fn build_raw_message(params: &serde_json::Value, thread_id: Option<&str>) -> Result<String> {
    let to = recipients(params.get("to"))
        .ok_or_else(|| GoogleError::ApiError("Missing 'to' recipient".into()))?;
    let cc = recipients(params.get("cc"));
    let bcc = recipients(params.get("bcc"));
    let from = params
        .get("from")
        .or_else(|| params.get("send_as"))
        .and_then(|v| v.as_str());
    let reply_to = params
        .get("reply_to")
        .or_else(|| params.get("replyTo"))
        .and_then(|v| v.as_str());
    let subject = params
        .get("subject")
        .and_then(|v| v.as_str())
        .unwrap_or("(No Subject)");
    let raw_body = params.get("body").and_then(|v| v.as_str()).unwrap_or("");
    let mut html_body = params
        .get("html_body")
        .or_else(|| params.get("htmlBody"))
        .and_then(|v| v.as_str());

    // Auto-detect HTML if provided in the body field
    if html_body.is_none()
        && (raw_body.contains("<html>")
            || raw_body.contains("<!DOCTYPE html>")
            || raw_body.contains("<div")
            || raw_body.contains("<body"))
    {
        html_body = Some(raw_body);
    }

    let in_reply_to = params
        .get("in_reply_to")
        .or_else(|| params.get("inReplyTo"))
        .and_then(|v| v.as_str());
    let references = params.get("references").and_then(|v| v.as_str());

    let mut headers = vec![
        format!("To: {}", to),
        format!("Subject: {}", sanitize_header(subject)),
        "MIME-Version: 1.0".to_string(),
    ];
    if let Some(value) = from {
        headers.push(format!("From: {}", sanitize_header(value)));
    }
    if let Some(value) = reply_to {
        headers.push(format!("Reply-To: {}", sanitize_header(value)));
    }
    if let Some(cc) = cc {
        headers.push(format!("Cc: {}", cc));
    }
    if let Some(bcc) = bcc {
        headers.push(format!("Bcc: {}", bcc));
    }
    if let Some(id) = in_reply_to {
        headers.push(format!("In-Reply-To: {}", sanitize_header(id)));
    }
    if let Some(value) = references {
        headers.push(format!("References: {}", sanitize_header(value)));
    }
    if let Some(id) = thread_id {
        headers.push(format!("X-megnix-Thread-ID: {}", sanitize_header(id)));
    }

    let mut body_parts = Vec::new();
    let main_content_type;
    let alternative_boundary = "megnix-alternative-boundary";

    if let (Some(html), b) = (html_body, raw_body) {
        // Multipart Alternative: both text and html
        main_content_type = format!(
            "multipart/alternative; boundary=\"{}\"",
            alternative_boundary
        );
        let sanitized_html = sanitize_email_html(html)?;

        let mut text_part = b.to_string();
        if text_part.contains("<html") || text_part.contains("<!DOCTYPE") {
            text_part =
                "This is an HTML email. Please use an HTML-compatible email client.".to_string();
        }

        body_parts.push(format!("--{}\r\nContent-Type: text/plain; charset=\"UTF-8\"\r\nContent-Transfer-Encoding: 7bit\r\n\r\n{}", alternative_boundary, text_part));
        body_parts.push(format!("--{}\r\nContent-Type: text/html; charset=\"UTF-8\"\r\nContent-Transfer-Encoding: 7bit\r\n\r\n{}", alternative_boundary, sanitized_html));
        body_parts.push(format!("--{}--", alternative_boundary));
    } else if let Some(html) = html_body {
        // Pure HTML
        main_content_type = "text/html; charset=\"UTF-8\"".to_string();
        body_parts.push(sanitize_email_html(html)?);
    } else {
        // Pure Text
        main_content_type = "text/plain; charset=\"UTF-8\"".to_string();
        body_parts.push(raw_body.to_string());
    }

    let attachments = attachment_parts(params)?;
    if attachments.is_empty() {
        headers.push(format!("Content-Type: {}", main_content_type));
        return Ok(format!(
            "{}\r\n\r\n{}",
            headers.join("\r\n"),
            body_parts.join("\r\n")
        ));
    }

    let mixed_boundary = "megnix-mixed-boundary";
    headers.push(format!(
        "Content-Type: multipart/mixed; boundary=\"{}\"",
        mixed_boundary
    ));

    let mut mime = format!("{}\r\n\r\n", headers.join("\r\n"));
    mime.push_str(&format!(
        "--{}\r\nContent-Type: {}\r\n\r\n{}\r\n",
        mixed_boundary,
        main_content_type,
        body_parts.join("\r\n")
    ));

    for part in attachments {
        mime.push_str(&format!(
            "--{}\r\nContent-Type: {}; name=\"{}\"\r\nContent-Disposition: attachment; filename=\"{}\"\r\nContent-Transfer-Encoding: base64\r\n\r\n{}\r\n",
            mixed_boundary, part.mime_type, part.filename, part.filename, part.content_base64
        ));
    }
    mime.push_str(&format!("--{}--", mixed_boundary));
    Ok(mime)
}

fn recipients(value: Option<&serde_json::Value>) -> Option<String> {
    match value {
        Some(serde_json::Value::String(s)) if !s.trim().is_empty() => Some(sanitize_header(s)),
        Some(serde_json::Value::Array(items)) => {
            let list = items
                .iter()
                .filter_map(|item| item.as_str())
                .filter(|item| !item.trim().is_empty())
                .map(sanitize_header)
                .collect::<Vec<_>>();
            if list.is_empty() {
                None
            } else {
                Some(list.join(", "))
            }
        }
        _ => None,
    }
}

fn sanitize_header(value: &str) -> String {
    value.replace(['\r', '\n'], " ").trim().to_string()
}

fn sanitize_email_html(html: &str) -> Result<String> {
    let lower = html.to_lowercase();
    let blocked = [
        "<script",
        "</script",
        "<iframe",
        "<object",
        "<embed",
        "<form",
        "javascript:",
        "data:text/html",
        "onerror=",
        "onclick=",
        "onload=",
        "onmouseover=",
        "tracking_pixel",
    ];
    if blocked.iter().any(|token| lower.contains(token)) {
        return Err(GoogleError::ApiError(
            "Unsafe HTML email content (scripts/iframes) was blocked".into(),
        ));
    }
    Ok(html.to_string())
}

struct AttachmentPart {
    filename: String,
    mime_type: String,
    content_base64: String,
}

fn attachment_parts(params: &serde_json::Value) -> Result<Vec<AttachmentPart>> {
    let Some(items) = params.get("attachments").and_then(|v| v.as_array()) else {
        return Ok(Vec::new());
    };

    let mut parts = Vec::new();
    for item in items {
        let filename = item
            .get("filename")
            .or_else(|| item.get("name"))
            .and_then(|v| v.as_str())
            .ok_or_else(|| GoogleError::ApiError("Attachment missing filename".into()))?;
        let mime_type = item
            .get("mime_type")
            .or_else(|| item.get("mimeType"))
            .and_then(|v| v.as_str())
            .unwrap_or("application/octet-stream");
        let content_base64 = if let Some(encoded) = item
            .get("content_base64")
            .or_else(|| item.get("contentBase64"))
            .and_then(|v| v.as_str())
        {
            encoded.to_string()
        } else if let Some(content) = item.get("content").and_then(|v| v.as_str()) {
            use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
            BASE64.encode(content.as_bytes())
        } else if let Some(path) = item.get("path").and_then(|v| v.as_str()) {
            use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
            let bytes = std::fs::read(path).map_err(|e| {
                GoogleError::ApiError(format!("Failed to read attachment '{}': {}", path, e))
            })?;
            BASE64.encode(bytes)
        } else {
            return Err(GoogleError::ApiError(
                "Attachment missing content, content_base64, or path".into(),
            ));
        };
        parts.push(AttachmentPart {
            filename: sanitize_header(filename),
            mime_type: sanitize_header(mime_type),
            content_base64,
        });
    }
    Ok(parts)
}

async fn fetch_message_metadata(
    state: SharedGoogleState,
    message_id: &str,
) -> Result<MessageMetadata> {
    let tokens = auth::get_valid_tokens(state).await?;
    let client = reqwest::Client::new();
    let details = client
        .get(format!(
            "https://gmail.googleapis.com/gmail/v1/users/me/messages/{}",
            message_id
        ))
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .query(&[
            ("format", "metadata"),
            ("metadataHeaders", "From"),
            ("metadataHeaders", "To"),
            ("metadataHeaders", "Cc"),
            ("metadataHeaders", "Reply-To"),
            ("metadataHeaders", "Subject"),
            ("metadataHeaders", "Date"),
            ("metadataHeaders", "Message-ID"),
            ("metadataHeaders", "References"),
        ])
        .send()
        .await?
        .json::<GmailMessageResponse>()
        .await?;

    let headers = details
        .payload
        .and_then(|payload| payload.headers)
        .unwrap_or_default();
    Ok(MessageMetadata {
        from: header_value(&headers, "From"),
        to: header_value(&headers, "To"),
        cc: header_value(&headers, "Cc"),
        reply_to: header_value(&headers, "Reply-To"),
        subject: header_value(&headers, "Subject"),
        date: header_value(&headers, "Date"),
        message_id: header_value(&headers, "Message-ID"),
        references: header_value(&headers, "References"),
        thread_id: details.thread_id,
        snippet: details.snippet.unwrap_or_default(),
    })
}

async fn send_thread_response(
    state: SharedGoogleState,
    params: serde_json::Value,
    reply_all: bool,
    draft: bool,
) -> Result<serde_json::Value> {
    let message_id = params
        .get("message_id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| GoogleError::ApiError("Missing 'message_id'".into()))?;
    let original = fetch_message_metadata(state.clone(), message_id).await?;
    let target = if !original.reply_to.is_empty() && original.reply_to != "Unknown sender" {
        original.reply_to.clone()
    } else {
        original.from.clone()
    };
    let mut reply_params = params.clone();
    reply_params["to"] = serde_json::json!(if reply_all && !original.to.is_empty() {
        format!("{}, {}", target, original.to)
    } else {
        target
    });
    if reply_all && !original.cc.is_empty() {
        reply_params["cc"] = serde_json::json!(original.cc);
    }
    reply_params["subject"] = serde_json::json!(ensure_prefix(&original.subject, "Re:"));
    if !original.message_id.is_empty() {
        reply_params["in_reply_to"] = serde_json::json!(original.message_id);
    }
    let references = if original.references.is_empty() {
        original.message_id.clone()
    } else {
        format!("{} {}", original.references, original.message_id)
    };
    if !references.trim().is_empty() {
        reply_params["references"] = serde_json::json!(references);
    }
    reply_params["thread_id"] = serde_json::json!(original.thread_id);

    if draft {
        create_draft(state, reply_params).await
    } else {
        send_email(state, reply_params).await
    }
}

fn ensure_prefix(subject: &str, prefix: &str) -> String {
    if subject.to_lowercase().starts_with(&prefix.to_lowercase()) {
        subject.to_string()
    } else {
        format!("{} {}", prefix, subject)
    }
}

async fn parse_google_json_response(res: reqwest::Response) -> Result<serde_json::Value> {
    let status = res.status();
    let text = res.text().await?;
    if !status.is_success() {
        if let Ok(error_val) = serde_json::from_str::<serde_json::Value>(&text) {
            if let Some(error) = error_val.get("error") {
                let msg = error
                    .get("message")
                    .and_then(|m| m.as_str())
                    .unwrap_or("Unknown Google API error");
                return Err(GoogleError::ApiError(format!(
                    "Google API Error ({}): {}",
                    status, msg
                )));
            }
        }
        return Err(GoogleError::ApiError(format!(
            "Google API Error ({}): {}",
            status, text
        )));
    }
    Ok(serde_json::from_str::<serde_json::Value>(&text).unwrap_or_default())
}

async fn message_ids_for_query(
    state: SharedGoogleState,
    params: &serde_json::Value,
) -> Result<Vec<String>> {
    let query = params
        .get("query")
        .and_then(|value| value.as_str())
        .ok_or_else(|| GoogleError::ApiError("Missing query".into()))?;
    let max_results = params
        .get("max_results")
        .or_else(|| params.get("maxResults"))
        .and_then(|value| value.as_u64())
        .unwrap_or(25)
        .clamp(1, 100);
    let tokens = auth::get_valid_tokens(state).await?;
    let client = reqwest::Client::new();
    let res = client
        .get("https://gmail.googleapis.com/gmail/v1/users/me/messages")
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .query(&[("q", query), ("maxResults", &max_results.to_string())])
        .send()
        .await?;
    let status = res.status();
    let text = res.text().await?;
    if !status.is_success() {
        return Err(GoogleError::ApiError(format!(
            "Google API Error ({}): {}",
            status, text
        )));
    }
    let list_response: GmailListResponse =
        serde_json::from_str(&text).unwrap_or_else(|_| GmailListResponse {
            messages: None,
            result_size_estimate: None,
        });
    Ok(list_response
        .messages
        .unwrap_or_default()
        .into_iter()
        .map(|message| message.id)
        .collect())
}

pub async fn trash_thread(
    state: SharedGoogleState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let thread_id = params
        .get("thread_id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| GoogleError::ApiError("Missing 'thread_id'".into()))?;

    let tokens = auth::get_valid_tokens(state).await?;
    let client = reqwest::Client::new();

    let res = client
        .post(format!(
            "https://gmail.googleapis.com/gmail/v1/users/me/threads/{}/trash",
            thread_id
        ))
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .header(CONTENT_LENGTH, 0)
        .send()
        .await?;

    let status = res.status();
    let text = res.text().await?;
    if !status.is_success() {
        if let Ok(error_val) = serde_json::from_str::<serde_json::Value>(&text) {
            if let Some(error) = error_val.get("error") {
                let msg = error
                    .get("message")
                    .and_then(|m| m.as_str())
                    .unwrap_or("Unknown Google API error");
                return Err(GoogleError::ApiError(format!(
                    "Google API Error ({}): {}",
                    status, msg
                )));
            }
        }
        return Err(GoogleError::ApiError(format!(
            "Google API Error ({}): {}",
            status, text
        )));
    }

    Ok(serde_json::json!({
        "success": true,
        "message": "Thread moved to trash"
    }))
}

pub async fn batch_trash_emails(
    state: SharedGoogleState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let ids = params
        .get("message_ids")
        .and_then(|v| v.as_array())
        .ok_or_else(|| GoogleError::ApiError("Missing 'message_ids' array".into()))?;

    let mut successes = 0;
    let mut failures = 0;
    let mut errors = Vec::new();

    for id_val in ids {
        if let Some(id) = id_val.as_str() {
            let res = trash_email(state.clone(), serde_json::json!({ "message_id": id })).await;
            match res {
                Ok(_) => successes += 1,
                Err(e) => {
                    failures += 1;
                    errors.push(format!("{}: {}", id, e));
                }
            }
        }
    }

    Ok(serde_json::json!({
        "success": failures == 0,
        "count": successes,
        "failures": failures,
        "errors": if errors.is_empty() { None } else { Some(errors) }
    }))
}

pub async fn batch_modify_emails(
    state: SharedGoogleState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let ids = params
        .get("message_ids")
        .and_then(|v| v.as_array())
        .ok_or_else(|| GoogleError::ApiError("Missing 'message_ids' array".into()))?;
    let add_labels = params.get("add_labels").and_then(|v| v.as_array());
    let remove_labels = params.get("remove_labels").and_then(|v| v.as_array());

    let tokens = auth::get_valid_tokens(state).await?;
    let client = reqwest::Client::new();

    let mut body = serde_json::json!({
        "ids": ids
    });
    if let Some(add) = add_labels {
        body["addLabelIds"] = serde_json::json!(add);
    }
    if let Some(remove) = remove_labels {
        body["removeLabelIds"] = serde_json::json!(remove);
    }

    let res = client
        .post("https://gmail.googleapis.com/gmail/v1/users/me/messages/batchModify")
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .json(&body)
        .send()
        .await?;

    let status = res.status();
    if !status.is_success() {
        let text = res.text().await?;
        if let Ok(error_val) = serde_json::from_str::<serde_json::Value>(&text) {
            if let Some(error) = error_val.get("error") {
                let msg = error
                    .get("message")
                    .and_then(|m| m.as_str())
                    .unwrap_or("Unknown Google API error");
                return Err(GoogleError::ApiError(format!(
                    "Google API Error ({}): {}",
                    status, msg
                )));
            }
        }
        return Err(GoogleError::ApiError(format!(
            "Google API Error ({}): {}",
            status, text
        )));
    }

    Ok(serde_json::json!({
        "success": true,
        "message": format!("Successfully modified {} emails", ids.len())
    }))
}
