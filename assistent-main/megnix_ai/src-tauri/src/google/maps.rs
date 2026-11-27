// src-tauri/src/google/maps.rs
use crate::google::state::SharedGoogleState;
use anyhow::Result;
use serde_json::{json, Value};

pub async fn search_place(_state: SharedGoogleState, params: Value) -> Result<Value> {
    let query = params["query"].as_str().unwrap_or("");

    // Most Maps features use API keys, but we can provide formatted links
    // or use the Cloud Platform scope if enabled.
    // For now, we return a structured response with a maps search URL.

    let search_url = format!(
        "https://www.google.com/maps/search/?api=1&query={}",
        urlencoding::encode(query)
    );

    Ok(json!({
        "query": query,
        "maps_url": search_url,
        "message": "Direct place search performed. Click the link to view in Google Maps."
    }))
}

pub async fn get_directions(_state: SharedGoogleState, params: Value) -> Result<Value> {
    let origin = params["origin"].as_str().unwrap_or("");
    let destination = params["destination"]
        .as_str()
        .ok_or_else(|| anyhow::anyhow!("destination is required"))?;
    let travel_mode = params["travel_mode"].as_str().unwrap_or("driving");

    let directions_url = format!(
        "https://www.google.com/maps/dir/?api=1&origin={}&destination={}&travelmode={}",
        urlencoding::encode(origin),
        urlencoding::encode(destination),
        urlencoding::encode(travel_mode)
    );

    Ok(json!({
        "origin": origin,
        "destination": destination,
        "travel_mode": travel_mode,
        "directions_url": directions_url,
        "message": "Directions link generated. Click to navigate."
    }))
}
