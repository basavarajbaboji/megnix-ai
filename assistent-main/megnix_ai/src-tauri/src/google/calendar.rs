use crate::google::auth;
use crate::google::errors::{GoogleError, Result};
use crate::google::state::SharedGoogleState;
use reqwest::header::AUTHORIZATION;
use serde::Deserialize;

#[derive(Debug, Deserialize)]
struct CalendarEventsResponse {
    items: Option<Vec<CalendarEvent>>,
}

#[derive(Debug, Deserialize)]
struct CalendarEvent {
    id: String,
    summary: Option<String>,
    description: Option<String>,
    status: Option<String>,
    html_link: Option<String>,
    start: Option<CalendarEventDateTime>,
    end: Option<CalendarEventDateTime>,
}

#[derive(Debug, Deserialize)]
struct CalendarEventDateTime {
    #[serde(rename = "dateTime")]
    date_time: Option<String>,
    date: Option<String>,
}

pub async fn list_upcoming_events(
    state: SharedGoogleState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let max_results = params
        .get("max_results")
        .or_else(|| params.get("maxResults"))
        .and_then(|value| value.as_u64())
        .unwrap_or(10)
        .clamp(1, 25);
    let time_min = chrono::Utc::now().to_rfc3339();

    let tokens = auth::get_valid_tokens(state).await?;
    let client = reqwest::Client::new();
    let res = client
        .get("https://www.googleapis.com/calendar/v3/calendars/primary/events")
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .query(&[
            ("singleEvents", "true"),
            ("orderBy", "startTime"),
            ("timeMin", time_min.as_str()),
            ("maxResults", &max_results.to_string()),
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

    let response: CalendarEventsResponse =
        serde_json::from_str(&text).unwrap_or_else(|_| CalendarEventsResponse { items: None });

    let results = response
        .items
        .unwrap_or_default()
        .into_iter()
        .map(|event| {
            serde_json::json!({
                "id": event.id,
                "title": event.summary.unwrap_or_else(|| "(Untitled event)".into()),
                "description": event.description,
                "status": event.status,
                "link": event.html_link,
                "start": event.start.as_ref().and_then(event_date_time_value),
                "end": event.end.as_ref().and_then(event_date_time_value),
            })
        })
        .collect::<Vec<_>>();

    Ok(serde_json::json!({
        "total": results.len(),
        "results": results
    }))
}

pub async fn create_event(
    state: SharedGoogleState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let summary = params
        .get("summary")
        .and_then(|v| v.as_str())
        .ok_or_else(|| GoogleError::ApiError("Missing 'summary'".into()))?;
    let start = params
        .get("start")
        .and_then(|v| v.as_str())
        .ok_or_else(|| GoogleError::ApiError("Missing 'start' time (RFC3339)".into()))?;
    let end = params
        .get("end")
        .and_then(|v| v.as_str())
        .ok_or_else(|| GoogleError::ApiError("Missing 'end' time (RFC3339)".into()))?;
    let description = params
        .get("description")
        .and_then(|v| v.as_str())
        .unwrap_or("");

    let tokens = auth::get_valid_tokens(state).await?;
    let client = reqwest::Client::new();

    let mut event_json = serde_json::json!({
        "summary": summary,
        "description": description,
        "start": { "dateTime": start },
        "end": { "dateTime": end }
    });

    if let Some(att_val) = params.get("attendees") {
        if let Some(arr) = att_val.as_array() {
            let mapped_attendees: Vec<serde_json::Value> = arr
                .iter()
                .map(|item| {
                    if let Some(email_str) = item.as_str() {
                        serde_json::json!({ "email": email_str })
                    } else {
                        item.clone()
                    }
                })
                .collect();
            event_json["attendees"] = serde_json::json!(mapped_attendees);
        }
    }

    if let Some(rec_val) = params.get("recurrence") {
        if let Some(arr) = rec_val.as_array() {
            event_json["recurrence"] = serde_json::json!(arr);
        }
    }

    let res = client
        .post("https://www.googleapis.com/calendar/v3/calendars/primary/events")
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .json(&event_json)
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
        "message": "Event created successfully",
        "event": serde_json::from_str::<serde_json::Value>(&text).unwrap_or_default()
    }))
}

pub async fn update_event(
    state: SharedGoogleState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let event_id = params
        .get("event_id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| GoogleError::ApiError("Missing 'event_id'".into()))?;

    let summary = params.get("summary").and_then(|v| v.as_str());
    let start = params.get("start").and_then(|v| v.as_str());
    let end = params.get("end").and_then(|v| v.as_str());
    let description = params.get("description").and_then(|v| v.as_str());

    let tokens = auth::get_valid_tokens(state).await?;
    let client = reqwest::Client::new();

    let mut event_json = serde_json::json!({});
    if let Some(s) = summary {
        event_json["summary"] = serde_json::json!(s);
    }
    if let Some(d) = description {
        event_json["description"] = serde_json::json!(d);
    }
    if let Some(st) = start {
        event_json["start"] = serde_json::json!({ "dateTime": st });
    }
    if let Some(en) = end {
        event_json["end"] = serde_json::json!({ "dateTime": en });
    }

    if let Some(att_val) = params.get("attendees") {
        if let Some(arr) = att_val.as_array() {
            let mapped_attendees: Vec<serde_json::Value> = arr
                .iter()
                .map(|item| {
                    if let Some(email_str) = item.as_str() {
                        serde_json::json!({ "email": email_str })
                    } else {
                        item.clone()
                    }
                })
                .collect();
            event_json["attendees"] = serde_json::json!(mapped_attendees);
        }
    }

    if let Some(rec_val) = params.get("recurrence") {
        if let Some(arr) = rec_val.as_array() {
            event_json["recurrence"] = serde_json::json!(arr);
        }
    }

    let res = client
        .patch(format!(
            "https://www.googleapis.com/calendar/v3/calendars/primary/events/{}",
            event_id
        ))
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .json(&event_json)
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
        "message": "Event updated successfully",
        "event": serde_json::from_str::<serde_json::Value>(&text).unwrap_or_default()
    }))
}

pub async fn delete_event(
    state: SharedGoogleState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let event_id = params
        .get("event_id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| GoogleError::ApiError("Missing 'event_id'".into()))?;
    let calendar_id = params
        .get("calendar_id")
        .and_then(|v| v.as_str())
        .unwrap_or("primary");

    let tokens = auth::get_valid_tokens(state).await?;
    let client = reqwest::Client::new();

    let res = client
        .delete(format!(
            "https://www.googleapis.com/calendar/v3/calendars/{}/events/{}",
            calendar_id, event_id
        ))
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .send()
        .await?;

    if res.status().is_success() {
        Ok(serde_json::json!({
            "success": true,
            "message": format!("Event {} deleted successfully", event_id)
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
            "Failed to delete event: {}",
            text
        )))
    }
}

pub async fn get_event(
    state: SharedGoogleState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let event_id = params
        .get("event_id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| GoogleError::ApiError("Missing 'event_id'".into()))?;
    let calendar_id = params
        .get("calendar_id")
        .and_then(|v| v.as_str())
        .unwrap_or("primary");

    let tokens = auth::get_valid_tokens(state).await?;
    let client = reqwest::Client::new();

    let res = client
        .get(format!(
            "https://www.googleapis.com/calendar/v3/calendars/{}/events/{}",
            calendar_id, event_id
        ))
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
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

    Ok(serde_json::from_str::<serde_json::Value>(&text).unwrap_or_default())
}

pub async fn list_calendars(
    state: SharedGoogleState,
    _params: serde_json::Value,
) -> Result<serde_json::Value> {
    let tokens = auth::get_valid_tokens(state).await?;
    let client = reqwest::Client::new();

    let res = client
        .get("https://www.googleapis.com/calendar/v3/users/me/calendarList")
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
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

    Ok(serde_json::from_str::<serde_json::Value>(&text).unwrap_or_default())
}

pub async fn search_events(
    state: SharedGoogleState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let query = params
        .get("query")
        .or_else(|| params.get("q"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let max_results = params
        .get("max_results")
        .or_else(|| params.get("maxResults"))
        .and_then(|v| v.as_u64())
        .unwrap_or(15)
        .clamp(1, 50);
    let calendar_id = params
        .get("calendar_id")
        .and_then(|v| v.as_str())
        .unwrap_or("primary");

    let tokens = auth::get_valid_tokens(state).await?;
    let client = reqwest::Client::new();
    let res = client
        .get(format!(
            "https://www.googleapis.com/calendar/v3/calendars/{}/events",
            calendar_id
        ))
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .query(&[
            ("q", query),
            ("maxResults", &max_results.to_string()),
            ("singleEvents", "true"),
        ])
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

    let response: CalendarEventsResponse =
        serde_json::from_str(&text).unwrap_or_else(|_| CalendarEventsResponse { items: None });

    let results = response
        .items
        .unwrap_or_default()
        .into_iter()
        .map(|event| {
            serde_json::json!({
                "id": event.id,
                "title": event.summary.unwrap_or_else(|| "(Untitled event)".into()),
                "description": event.description,
                "status": event.status,
                "link": event.html_link,
                "start": event.start.as_ref().and_then(event_date_time_value),
                "end": event.end.as_ref().and_then(event_date_time_value),
            })
        })
        .collect::<Vec<_>>();

    Ok(serde_json::json!({
        "query": query,
        "total": results.len(),
        "results": results
    }))
}

pub async fn respond_to_event(
    state: SharedGoogleState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let event_id = params
        .get("event_id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| GoogleError::ApiError("Missing 'event_id'".into()))?;
    let response_status = params
        .get("response")
        .or_else(|| params.get("status"))
        .and_then(|v| v.as_str())
        .unwrap_or("accepted"); // accepted, declined, tentative

    let tokens = auth::get_valid_tokens(state.clone()).await?;
    let client = reqwest::Client::new();

    // Fetch user's primary email to locate their attendee entry
    let event_data = get_event(state, serde_json::json!({ "event_id": event_id })).await?;
    let mut attendees = event_data
        .get("attendees")
        .and_then(|a| a.as_array())
        .cloned()
        .unwrap_or_default();

    let mut found = false;
    for att in &mut attendees {
        if att.get("self").and_then(|v| v.as_bool()).unwrap_or(false) {
            att["responseStatus"] = serde_json::json!(response_status);
            found = true;
            break;
        }
    }
    if !found {
        attendees.push(serde_json::json!({
            "responseStatus": response_status,
            "self": true
        }));
    }

    let body = serde_json::json!({
        "attendees": attendees
    });

    let res = client
        .patch(format!(
            "https://www.googleapis.com/calendar/v3/calendars/primary/events/{}",
            event_id
        ))
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .json(&body)
        .send()
        .await?;

    let text = res.text().await?;
    Ok(serde_json::json!({
        "success": true,
        "message": format!("RSVP response '{}' recorded", response_status),
        "event": serde_json::from_str::<serde_json::Value>(&text).unwrap_or_default()
    }))
}

pub async fn create_calendar(
    state: SharedGoogleState,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let summary = params
        .get("summary")
        .or_else(|| params.get("title"))
        .and_then(|v| v.as_str())
        .ok_or_else(|| GoogleError::ApiError("Missing calendar 'summary'".into()))?;

    let tokens = auth::get_valid_tokens(state).await?;
    let client = reqwest::Client::new();
    let body = serde_json::json!({ "summary": summary });

    let res = client
        .post("https://www.googleapis.com/calendar/v3/calendars")
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .json(&body)
        .send()
        .await?;

    let text = res.text().await?;
    Ok(serde_json::json!({
        "success": true,
        "calendar": serde_json::from_str::<serde_json::Value>(&text).unwrap_or_default()
    }))
}

pub async fn clear_primary_calendar(
    state: SharedGoogleState,
    _params: serde_json::Value,
) -> Result<serde_json::Value> {
    let tokens = auth::get_valid_tokens(state).await?;
    let client = reqwest::Client::new();

    let res = client
        .post("https://www.googleapis.com/calendar/v3/calendars/primary/clear")
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .send()
        .await?;

    if res.status().is_success() {
        Ok(serde_json::json!({
            "success": true,
            "message": "Primary calendar cleared successfully"
        }))
    } else {
        let text = res.text().await.unwrap_or_default();
        Err(GoogleError::ApiError(format!("Failed to clear calendar: {}", text)))
    }
}

fn event_date_time_value(value: &CalendarEventDateTime) -> Option<String> {
    value.date_time.clone().or_else(|| value.date.clone())
}
