// src-tauri/src/tools_db.rs
use anyhow::Result;
use chrono::Utc;
use rusqlite::{params, Connection};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

#[derive(Clone)]
pub struct ToolsDatabase {
    conn: Arc<Mutex<Connection>>,
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
pub struct ToolExecution {
    pub id: String,
    pub session_id: String,
    pub message_id: Option<i64>,
    pub turn_id: String,
    pub tool_name: String,
    pub tool_args: String,
    pub tool_result: String,
    pub status: String,
    pub created_at: String,
}

impl ToolsDatabase {
    pub fn memory() -> Self {
        let conn = Connection::open_in_memory().expect("In-memory ToolsDatabase connection failed");
        let _ = conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS tool_executions (
                id TEXT PRIMARY KEY,
                session_id TEXT NOT NULL,
                message_id INTEGER,
                turn_id TEXT NOT NULL,
                tool_name TEXT NOT NULL,
                tool_args TEXT NOT NULL,
                tool_result TEXT NOT NULL,
                status TEXT NOT NULL,
                created_at TEXT NOT NULL
            );",
        );
        Self {
            conn: Arc::new(Mutex::new(conn)),
        }
    }

    pub fn open_or_fallback() -> Self {
        match Self::new() {
            Ok(db) => db,
            Err(e) => {
                eprintln!(
                    "[TOOLS_DB_WARN] Failed to open disk tools db ({}). Using memory fallback.",
                    e
                );
                Self::memory()
            }
        }
    }

    pub fn new() -> Result<Self> {
        let path = get_tools_db_path();
        let conn = Connection::open(&path)?;
        let _ = conn.execute_batch("PRAGMA journal_mode = WAL; PRAGMA busy_timeout = 5000;");
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS tool_executions (
                id TEXT PRIMARY KEY,
                session_id TEXT NOT NULL,
                message_id INTEGER,
                turn_id TEXT NOT NULL,
                tool_name TEXT NOT NULL,
                tool_args TEXT NOT NULL,
                tool_result TEXT NOT NULL,
                status TEXT NOT NULL,
                created_at TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_tool_executions_session ON tool_executions(session_id);
            CREATE INDEX IF NOT EXISTS idx_tool_executions_message ON tool_executions(message_id);
            CREATE INDEX IF NOT EXISTS idx_tool_executions_name ON tool_executions(tool_name);
            ",
        )?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    pub fn record_tool_execution(&self, exec: &ToolExecution) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT OR REPLACE INTO tool_executions (id, session_id, message_id, turn_id, tool_name, tool_args, tool_result, status, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                exec.id,
                exec.session_id,
                exec.message_id,
                exec.turn_id,
                exec.tool_name,
                exec.tool_args,
                exec.tool_result,
                exec.status,
                exec.created_at,
            ],
        )?;
        Ok(())
    }

    pub fn associate_pending_tools_with_message(
        &self,
        session_id: &str,
        message_id: i64,
    ) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE tool_executions SET message_id = ?1 WHERE session_id = ?2 AND message_id IS NULL",
            params![message_id, session_id],
        )?;
        Ok(())
    }

    pub fn get_session_tools(&self, session_id: &str) -> Result<Vec<ToolExecution>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, session_id, message_id, turn_id, tool_name, tool_args, tool_result, status, created_at 
             FROM tool_executions 
             WHERE session_id = ?1 
             ORDER BY created_at ASC"
        )?;
        let rows = stmt.query_map(params![session_id], |row| {
            Ok(ToolExecution {
                id: row.get(0)?,
                session_id: row.get(1)?,
                message_id: row.get(2)?,
                turn_id: row.get(3)?,
                tool_name: row.get(4)?,
                tool_args: row.get(5)?,
                tool_result: row.get(6)?,
                status: row.get(7)?,
                created_at: row.get(8)?,
            })
        })?;
        let mut results = Vec::new();
        for r in rows {
            if let Ok(item) = r {
                results.push(item);
            }
        }
        Ok(results)
    }

    pub fn get_message_tools(&self, message_id: i64) -> Result<Vec<ToolExecution>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, session_id, message_id, turn_id, tool_name, tool_args, tool_result, status, created_at 
             FROM tool_executions 
             WHERE message_id = ?1 
             ORDER BY created_at ASC"
        )?;
        let rows = stmt.query_map(params![message_id], |row| {
            Ok(ToolExecution {
                id: row.get(0)?,
                session_id: row.get(1)?,
                message_id: row.get(2)?,
                turn_id: row.get(3)?,
                tool_name: row.get(4)?,
                tool_args: row.get(5)?,
                tool_result: row.get(6)?,
                status: row.get(7)?,
                created_at: row.get(8)?,
            })
        })?;
        let mut results = Vec::new();
        for r in rows {
            if let Ok(item) = r {
                results.push(item);
            }
        }
        Ok(results)
    }

    pub fn search_tools(
        &self,
        query: &str,
        session_id: Option<&str>,
        limit: usize,
    ) -> Result<Vec<ToolExecution>> {
        let conn = self.conn.lock().unwrap();
        let search_term = format!("%{}%", query.to_lowercase());
        let mut query_str = "SELECT id, session_id, message_id, turn_id, tool_name, tool_args, tool_result, status, created_at 
                             FROM tool_executions 
                             WHERE (LOWER(tool_name) LIKE ?1 OR LOWER(tool_args) LIKE ?1 OR LOWER(tool_result) LIKE ?1)".to_string();

        let mut params_vec: Vec<rusqlite::types::Value> =
            vec![rusqlite::types::Value::Text(search_term)];

        if let Some(sid) = session_id {
            query_str.push_str(" AND session_id = ?2");
            params_vec.push(rusqlite::types::Value::Text(sid.to_string()));
        }

        query_str.push_str(" ORDER BY created_at DESC LIMIT ?");
        let limit_idx = params_vec.len() + 1;
        query_str.push_str(&limit_idx.to_string());
        params_vec.push(rusqlite::types::Value::Integer(limit as i64));

        let mut stmt = conn.prepare(&query_str)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(params_vec), |row| {
            Ok(ToolExecution {
                id: row.get(0)?,
                session_id: row.get(1)?,
                message_id: row.get(2)?,
                turn_id: row.get(3)?,
                tool_name: row.get(4)?,
                tool_args: row.get(5)?,
                tool_result: row.get(6)?,
                status: row.get(7)?,
                created_at: row.get(8)?,
            })
        })?;

        let mut results = Vec::new();
        for r in rows {
            if let Ok(item) = r {
                results.push(item);
            }
        }
        Ok(results)
    }

    pub fn search_tools_exclude(
        &self,
        query: &str,
        exclude_session_id: &str,
        limit: usize,
    ) -> Result<Vec<ToolExecution>> {
        let conn = self.conn.lock().unwrap();
        let search_term = format!("%{}%", query.to_lowercase());
        let mut stmt = conn.prepare(
            "SELECT id, session_id, message_id, turn_id, tool_name, tool_args, tool_result, status, created_at 
             FROM tool_executions 
             WHERE session_id != ?1 
             AND (LOWER(tool_name) LIKE ?2 OR LOWER(tool_args) LIKE ?2 OR LOWER(tool_result) LIKE ?2) 
             ORDER BY created_at DESC 
             LIMIT ?3"
        )?;
        let rows = stmt.query_map(
            params![exclude_session_id, search_term, limit as i64],
            |row| {
                Ok(ToolExecution {
                    id: row.get(0)?,
                    session_id: row.get(1)?,
                    message_id: row.get(2)?,
                    turn_id: row.get(3)?,
                    tool_name: row.get(4)?,
                    tool_args: row.get(5)?,
                    tool_result: row.get(6)?,
                    status: row.get(7)?,
                    created_at: row.get(8)?,
                })
            },
        )?;
        let mut results = Vec::new();
        for r in rows {
            if let Ok(item) = r {
                results.push(item);
            }
        }
        Ok(results)
    }

    pub fn clone_tool_execution(
        &self,
        old_id: &str,
        new_session_id: &str,
        new_message_id: Option<i64>,
    ) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT turn_id, tool_name, tool_args, tool_result, status, created_at 
             FROM tool_executions 
             WHERE id = ?1",
        )?;
        let row = stmt.query_row(params![old_id], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, String>(5)?,
            ))
        })?;

        let new_id = uuid::Uuid::new_v4().to_string();

        conn.execute(
            "INSERT OR REPLACE INTO tool_executions (id, session_id, message_id, turn_id, tool_name, tool_args, tool_result, status, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                new_id,
                new_session_id,
                new_message_id,
                row.0,
                row.1,
                row.2,
                row.3,
                row.4,
                row.5,
            ],
        )?;

        Ok(())
    }

    pub fn delete_session_tools(&self, session_id: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "DELETE FROM tool_executions WHERE session_id = ?1",
            params![session_id],
        )?;
        Ok(())
    }

    pub fn delete_message_tools(&self, message_id: i64) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "DELETE FROM tool_executions WHERE message_id = ?1",
            params![message_id],
        )?;
        Ok(())
    }

    pub fn delete_all_tools(&self) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM tool_executions", [])?;
        conn.execute("VACUUM", [])?;
        Ok(())
    }
}

fn get_tools_db_path() -> PathBuf {
    if let Ok(path_str) = std::env::var("megnix_TOOLS_DB_PATH") {
        return PathBuf::from(path_str);
    }

    let db_path = super::database::get_db_path();
    if let Some(parent) = db_path.parent() {
        return parent.join("megnix_tools.db");
    }
    PathBuf::from("../megnix_tools.db")
}

pub fn strip_commands(content: &str) -> String {
    // Completely remove <cmd>...</cmd> blocks from the response.
    // Tool call results are already displayed via the streaming UI during execution;
    // saving action markers to the DB causes ugly raw text on session reload.
    let mut result = String::new();
    let mut current = content;
    while let Some(start_idx) = current.find("<cmd>") {
        result.push_str(&current[..start_idx]);
        if let Some(end_idx) = current.find("</cmd>") {
            current = &current[end_idx + 6..];
        } else {
            // Unclosed <cmd> tag — discard everything after it
            current = "";
            break;
        }
    }
    result.push_str(current);
    result.trim().to_string()
}

pub fn format_tool_result_for_llm(raw_json: &str) -> String {
    if let Ok(val) = serde_json::from_str::<serde_json::Value>(raw_json) {
        if val.is_object() {
            let success = val.get("success").and_then(|s| s.as_bool()).unwrap_or(true);
            let message = val.get("message").and_then(|m| m.as_str()).unwrap_or("");
            let error = val.get("error").and_then(|e| e.as_str());
            let data = val.get("data");

            if !success {
                if let Some(err) = error {
                    return format!("ERROR: {}", err);
                } else if !message.is_empty() {
                    return format!("ERROR: {}", message);
                }
            }

            if let Some(d) = data {
                if !d.is_null() {
                    if let Some(sources) = d.get("sources").and_then(|s| s.as_array()) {
                        let formatted: Vec<String> = sources
                            .iter()
                            .enumerate()
                            .map(|(idx, s)| {
                                let title = s.get("title").and_then(|t| t.as_str()).unwrap_or("Untitled");
                                let url = s.get("url").and_then(|u| u.as_str()).unwrap_or("N/A");
                                let snippet = s.get("snippet").and_then(|sn| sn.as_str()).unwrap_or("");
                                format!("[{}] {}\nURL: {}\nSnippet: {}", idx + 1, title, url, snippet)
                            })
                            .collect();
                        if !formatted.is_empty() {
                            return formatted.join("\n\n");
                        }
                    }
                    if let Some(stdout) = d.get("stdout").and_then(|s| s.as_str()) {
                        let stderr = d.get("stderr").and_then(|s| s.as_str()).unwrap_or("");
                        if !stderr.is_empty() {
                            return format!("{}\n[STDERR]\n{}", stdout, stderr);
                        }
                        return stdout.to_string();
                    }
                    if let Ok(json_str) = serde_json::to_string_pretty(d) {
                        return json_str;
                    }
                }
            }

            if !message.is_empty() {
                return message.to_string();
            }
        }
    }
    raw_json.to_string()
}
