// src-tauri/src/google/contacts.rs
use crate::google::auth;
use crate::google::errors::{GoogleError, Result};
use crate::google::state::SharedGoogleState;
use reqwest::header::AUTHORIZATION;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContactPhone {
    pub value: String,
    pub phone_type: Option<String>,
    pub normalized: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContactEmail {
    pub value: String,
    pub email_type: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContactInfo {
    pub resource_name: String,
    pub etag: Option<String>,
    pub name: String,
    pub given_name: Option<String>,
    pub family_name: Option<String>,
    pub email: Option<String>,
    pub emails: Vec<ContactEmail>,
    pub phone: Option<String>,
    pub phones: Vec<ContactPhone>,
    pub organization: Option<String>,
    pub job_title: Option<String>,
    pub notes: Option<String>,
    pub starred: bool,
}

fn normalize_phone(raw: &str) -> String {
    raw.chars().filter(|c| c.is_ascii_digit()).collect()
}

fn parse_person(conn: &Value) -> Option<ContactInfo> {
    let resource_name = conn.get("resourceName")?.as_str()?.to_string();
    let etag = conn.get("etag").and_then(|e| e.as_str()).map(String::from);

    let mut name = "Unknown".to_string();
    let mut given_name = None;
    let mut family_name = None;

    if let Some(names) = conn.get("names").and_then(|n| n.as_array()) {
        if let Some(first) = names.first() {
            if let Some(dn) = first.get("displayName").and_then(|v| v.as_str()) {
                name = dn.to_string();
            }
            given_name = first.get("givenName").and_then(|v| v.as_str()).map(String::from);
            family_name = first.get("familyName").and_then(|v| v.as_str()).map(String::from);
        }
    }

    let mut emails = Vec::new();
    if let Some(email_arr) = conn.get("emailAddresses").and_then(|e| e.as_array()) {
        for em in email_arr {
            if let Some(val) = em.get("value").and_then(|v| v.as_str()) {
                let email_type = em.get("type").and_then(|v| v.as_str()).map(String::from);
                emails.push(ContactEmail {
                    value: val.to_string(),
                    email_type,
                });
            }
        }
    }
    let primary_email = emails.first().map(|e| e.value.clone());

    let mut phones = Vec::new();
    if let Some(phone_arr) = conn.get("phoneNumbers").and_then(|p| p.as_array()) {
        for ph in phone_arr {
            if let Some(val) = ph.get("value").and_then(|v| v.as_str()) {
                let phone_type = ph.get("type").and_then(|v| v.as_str()).map(String::from);
                let normalized = normalize_phone(val);
                phones.push(ContactPhone {
                    value: val.to_string(),
                    phone_type,
                    normalized,
                });
            }
        }
    }
    let primary_phone = phones.first().map(|p| p.value.clone());

    let mut organization = None;
    let mut job_title = None;
    if let Some(org_arr) = conn.get("organizations").and_then(|o| o.as_array()) {
        if let Some(first) = org_arr.first() {
            organization = first.get("name").and_then(|v| v.as_str()).map(String::from);
            job_title = first.get("title").and_then(|v| v.as_str()).map(String::from);
        }
    }

    let mut notes = None;
    if let Some(bio_arr) = conn.get("biographies").and_then(|b| b.as_array()) {
        if let Some(first) = bio_arr.first() {
            notes = first.get("value").and_then(|v| v.as_str()).map(String::from);
        }
    }

    let mut starred = false;
    if let Some(groups) = conn.get("memberships").and_then(|m| m.as_array()) {
        for g in groups {
            if let Some(group_id) = g.get("contactGroupMembership").and_then(|c| c.get("contactGroupId")).and_then(|v| v.as_str()) {
                if group_id == "starred" {
                    starred = true;
                }
            }
        }
    }

    Some(ContactInfo {
        resource_name,
        etag,
        name,
        given_name,
        family_name,
        email: primary_email,
        emails,
        phone: primary_phone,
        phones,
        organization,
        job_title,
        notes,
        starred,
    })
}

async fn fetch_all_connections(tokens: &crate::security::credentials::GoogleTokens) -> Result<Vec<ContactInfo>> {
    let url = "https://people.googleapis.com/v1/people/me/connections?pageSize=1000&personFields=names,emailAddresses,phoneNumbers,organizations,biographies,memberships,userDefined";
    let client = reqwest::Client::new();
    let res = client
        .get(url)
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .send()
        .await?;

    let text = res.text().await?;
    let val: Value = serde_json::from_str(&text).unwrap_or_default();

    if let Some(err) = val.get("error") {
        let msg = err.get("message").and_then(|m| m.as_str()).unwrap_or("Unknown People API error");
        return Err(GoogleError::ApiError(msg.to_string()));
    }

    let mut contacts = Vec::new();
    if let Some(connections) = val.get("connections").and_then(|c| c.as_array()) {
        for conn in connections {
            if let Some(contact) = parse_person(conn) {
                contacts.push(contact);
            }
        }
    }

    Ok(contacts)
}

/// Search contacts by name, email, phone number (formatted or digits-only), organization, or notes.
pub async fn search_contacts(state: SharedGoogleState, params: Value) -> Result<Value> {
    let tokens = auth::get_valid_tokens(state).await?;
    let query = params.get("query")
        .or_else(|| params.get("name"))
        .or_else(|| params.get("phone"))
        .or_else(|| params.get("email"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();

    let all_contacts = fetch_all_connections(&tokens).await?;

    if query.is_empty() {
        return Ok(json!({
            "total": all_contacts.len(),
            "results": all_contacts
        }));
    }

    let query_lower = query.to_lowercase();
    let query_digits = normalize_phone(query);

    let filtered: Vec<ContactInfo> = all_contacts
        .into_iter()
        .filter(|c| {
            // 1. Match full name, given name, family name
            if c.name.to_lowercase().contains(&query_lower) {
                return true;
            }
            if let Some(ref gn) = c.given_name {
                if gn.to_lowercase().contains(&query_lower) {
                    return true;
                }
            }
            if let Some(ref fn_) = c.family_name {
                if fn_.to_lowercase().contains(&query_lower) {
                    return true;
                }
            }

            // 2. Match emails
            for em in &c.emails {
                if em.value.to_lowercase().contains(&query_lower) {
                    return true;
                }
            }

            // 3. Match phone numbers (both verbatim formatted and normalized digits)
            for ph in &c.phones {
                if ph.value.contains(query) || ph.value.to_lowercase().contains(&query_lower) {
                    return true;
                }
                if !query_digits.is_empty() && (ph.normalized.contains(&query_digits) || query_digits.contains(&ph.normalized)) {
                    return true;
                }
            }

            // 4. Match organization or job title
            if let Some(ref org) = c.organization {
                if org.to_lowercase().contains(&query_lower) {
                    return true;
                }
            }
            if let Some(ref title) = c.job_title {
                if title.to_lowercase().contains(&query_lower) {
                    return true;
                }
            }

            // 5. Match notes
            if let Some(ref note) = c.notes {
                if note.to_lowercase().contains(&query_lower) {
                    return true;
                }
            }

            false
        })
        .collect();

    Ok(json!({
        "query": query,
        "total": filtered.len(),
        "results": filtered
    }))
}

/// List contacts with optional pagination
pub async fn list_contacts(state: SharedGoogleState, params: Value) -> Result<Value> {
    let tokens = auth::get_valid_tokens(state).await?;
    let max_results = params
        .get("max_results")
        .or_else(|| params.get("pageSize"))
        .and_then(|v| v.as_u64())
        .unwrap_or(100)
        .clamp(1, 1000) as usize;

    let mut contacts = fetch_all_connections(&tokens).await?;
    contacts.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    contacts.truncate(max_results);

    Ok(json!({
        "total": contacts.len(),
        "contacts": contacts
    }))
}

/// Get detailed contact profile by resource name (e.g. "people/c12345")
pub async fn get_contact_details(state: SharedGoogleState, params: Value) -> Result<Value> {
    let tokens = auth::get_valid_tokens(state).await?;
    let raw_resource = params.get("resource_name")
        .or_else(|| params.get("resourceName"))
        .or_else(|| params.get("contact_id"))
        .and_then(|v| v.as_str())
        .ok_or_else(|| GoogleError::ApiError("Missing 'resource_name'".into()))?;

    let resource_name = if raw_resource.starts_with("people/") {
        raw_resource.to_string()
    } else {
        format!("people/{}", raw_resource)
    };

    let url = format!(
        "https://people.googleapis.com/v1/{}?personFields=names,emailAddresses,phoneNumbers,organizations,biographies,memberships,userDefined",
        resource_name
    );

    let client = reqwest::Client::new();
    let res = client
        .get(&url)
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .send()
        .await?;

    let text = res.text().await?;
    let val: Value = serde_json::from_str(&text).unwrap_or_default();

    if let Some(err) = val.get("error") {
        let msg = err.get("message").and_then(|m| m.as_str()).unwrap_or("Contact not found");
        return Err(GoogleError::ApiError(msg.to_string()));
    }

    if let Some(contact) = parse_person(&val) {
        Ok(json!({ "contact": contact }))
    } else {
        Err(GoogleError::ApiError("Failed to parse contact details".into()))
    }
}

/// Create a new contact
pub async fn create_contact(state: SharedGoogleState, params: Value) -> Result<Value> {
    let tokens = auth::get_valid_tokens(state).await?;
    let name = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
    let given_name = params.get("given_name").and_then(|v| v.as_str()).unwrap_or(name);
    let family_name = params.get("family_name").and_then(|v| v.as_str()).unwrap_or("");
    let email = params.get("email").and_then(|v| v.as_str());
    let phone = params.get("phone").and_then(|v| v.as_str());
    let organization = params.get("organization").and_then(|v| v.as_str());
    let job_title = params.get("job_title").and_then(|v| v.as_str());
    let notes = params.get("notes").and_then(|v| v.as_str());

    let mut body = json!({
        "names": [{
            "givenName": given_name,
            "familyName": family_name,
        }]
    });

    if let Some(em) = email {
        if !em.trim().is_empty() {
            body["emailAddresses"] = json!([{ "value": em.trim(), "type": "work" }]);
        }
    }

    if let Some(ph) = phone {
        if !ph.trim().is_empty() {
            body["phoneNumbers"] = json!([{ "value": ph.trim(), "type": "mobile" }]);
        }
    }

    if organization.is_some() || job_title.is_some() {
        body["organizations"] = json!([{
            "name": organization.unwrap_or(""),
            "title": job_title.unwrap_or(""),
        }]);
    }

    if let Some(n) = notes {
        if !n.trim().is_empty() {
            body["biographies"] = json!([{ "value": n.trim(), "contentType": "TEXT_PLAIN" }]);
        }
    }

    let url = "https://people.googleapis.com/v1/people:createContact";
    let client = reqwest::Client::new();
    let res = client
        .post(url)
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .json(&body)
        .send()
        .await?;

    let text = res.text().await?;
    let val: Value = serde_json::from_str(&text).unwrap_or_default();

    if let Some(err) = val.get("error") {
        let msg = err.get("message").and_then(|m| m.as_str()).unwrap_or("Failed to create contact");
        return Err(GoogleError::ApiError(msg.to_string()));
    }

    let parsed = parse_person(&val);
    Ok(json!({
        "success": true,
        "message": format!("Contact '{}' created successfully", name),
        "contact": parsed.map(|p| json!(p)).unwrap_or_else(|| json!(val))
    }))
}

/// Update an existing contact
pub async fn update_contact(state: SharedGoogleState, params: Value) -> Result<Value> {
    let tokens = auth::get_valid_tokens(state).await?;
    let raw_resource = params.get("resource_name")
        .or_else(|| params.get("resourceName"))
        .or_else(|| params.get("contact_id"))
        .and_then(|v| v.as_str())
        .ok_or_else(|| GoogleError::ApiError("Missing 'resource_name'".into()))?;

    let resource_name = if raw_resource.starts_with("people/") {
        raw_resource.to_string()
    } else {
        format!("people/{}", raw_resource)
    };

    // First fetch current person to obtain valid etag
    let get_url = format!(
        "https://people.googleapis.com/v1/{}?personFields=names,emailAddresses,phoneNumbers,organizations,biographies,memberships",
        resource_name
    );
    let client = reqwest::Client::new();
    let cur_res = client
        .get(&get_url)
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .send()
        .await?;
    let cur_val: Value = cur_res.json().await.unwrap_or_default();

    let etag = cur_val.get("etag").and_then(|e| e.as_str()).unwrap_or("");

    let mut body = json!({
        "etag": etag,
    });

    let mut update_fields = Vec::new();

    if let Some(name) = params.get("name").and_then(|v| v.as_str()) {
        body["names"] = json!([{
            "givenName": name,
        }]);
        update_fields.push("names");
    }

    if let Some(email) = params.get("email").and_then(|v| v.as_str()) {
        body["emailAddresses"] = json!([{
            "value": email,
            "type": "work",
        }]);
        update_fields.push("emailAddresses");
    }

    if let Some(phone) = params.get("phone").and_then(|v| v.as_str()) {
        body["phoneNumbers"] = json!([{
            "value": phone,
            "type": "mobile",
        }]);
        update_fields.push("phoneNumbers");
    }

    if let Some(org) = params.get("organization").and_then(|v| v.as_str()) {
        body["organizations"] = json!([{
            "name": org,
        }]);
        update_fields.push("organizations");
    }

    if let Some(notes) = params.get("notes").and_then(|v| v.as_str()) {
        body["biographies"] = json!([{
            "value": notes,
            "contentType": "TEXT_PLAIN",
        }]);
        update_fields.push("biographies");
    }

    if update_fields.is_empty() {
        return Ok(json!({ "success": true, "message": "No fields to update" }));
    }

    let update_url = format!(
        "https://people.googleapis.com/v1/{}:updateContact?updatePersonFields={}",
        resource_name,
        update_fields.join(",")
    );

    let res = client
        .patch(&update_url)
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .json(&body)
        .send()
        .await?;

    let text = res.text().await?;
    let val: Value = serde_json::from_str(&text).unwrap_or_default();

    if let Some(err) = val.get("error") {
        let msg = err.get("message").and_then(|m| m.as_str()).unwrap_or("Failed to update contact");
        return Err(GoogleError::ApiError(msg.to_string()));
    }

    Ok(json!({
        "success": true,
        "message": "Contact updated successfully",
        "contact": parse_person(&val).map(|p| json!(p)).unwrap_or_else(|| json!(val))
    }))
}

/// Delete a contact
pub async fn delete_contact(state: SharedGoogleState, params: Value) -> Result<Value> {
    let tokens = auth::get_valid_tokens(state).await?;
    let raw_resource = params.get("resource_name")
        .or_else(|| params.get("resourceName"))
        .or_else(|| params.get("contact_id"))
        .and_then(|v| v.as_str())
        .ok_or_else(|| GoogleError::ApiError("Missing 'resource_name'".into()))?;

    let resource_name = if raw_resource.starts_with("people/") {
        raw_resource.to_string()
    } else {
        format!("people/{}", raw_resource)
    };

    let url = format!("https://people.googleapis.com/v1/{}:deleteContact", resource_name);
    let client = reqwest::Client::new();
    let res = client
        .delete(&url)
        .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
        .send()
        .await?;

    if res.status().is_success() {
        Ok(json!({
            "success": true,
            "message": format!("Contact '{}' deleted successfully", resource_name)
        }))
    } else {
        let text = res.text().await.unwrap_or_default();
        Err(GoogleError::ApiError(format!("Failed to delete contact: {}", text)))
    }
}
