use anyhow::{Context, Result};
use rusqlite::{params, Connection};
use std::time::{SystemTime, UNIX_EPOCH};

pub struct SyncEngine;

impl SyncEngine {
    pub fn initialize_db(conn: &Connection) -> Result<()> {
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS megnix_sync_event_log (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                event_id TEXT NOT NULL,
                event_type TEXT NOT NULL,
                payload TEXT NOT NULL,
                created_at INTEGER NOT NULL,
                replicated INTEGER DEFAULT 0
            );
            
            CREATE TABLE IF NOT EXISTS sessions (
                id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL,
                current_model TEXT DEFAULT ''
            );
            
            CREATE TABLE IF NOT EXISTS messages (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                session_id TEXT NOT NULL,
                role TEXT NOT NULL,
                content TEXT NOT NULL,
                created_at TEXT NOT NULL,
                completion_status TEXT DEFAULT 'completed'
            );"
        ).context("Failed to initialize sync tables")?;
        Ok(())
    }

    pub fn append_event(
        conn: &Connection,
        event_id: &str,
        event_type: &str,
        payload: &str,
    ) -> Result<()> {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
        conn.execute(
            "INSERT INTO megnix_sync_event_log (event_id, event_type, payload, created_at)
             VALUES (?1, ?2, ?3, ?4)",
            params![event_id, event_type, payload, now as i64],
        )?;
        Ok(())
    }

    pub fn get_unreplicated_events(
        conn: &Connection,
    ) -> Result<Vec<(i64, String, String, String, u64)>> {
        let mut stmt = conn.prepare(
            "SELECT id, event_id, event_type, payload, created_at
             FROM megnix_sync_event_log WHERE replicated = 0 ORDER BY id ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            let id: i64 = row.get(0)?;
            let event_id: String = row.get(1)?;
            let event_type: String = row.get(2)?;
            let payload: String = row.get(3)?;
            let created_at: i64 = row.get(4)?;
            Ok((id, event_id, event_type, payload, created_at as u64))
        })?;

        let mut events = Vec::new();
        for r in rows {
            events.push(r?);
        }
        Ok(events)
    }

    pub fn mark_replicated(conn: &Connection, log_id: i64) -> Result<()> {
        conn.execute(
            "UPDATE megnix_sync_event_log SET replicated = 1 WHERE id = ?1",
            params![log_id],
        )?;
        Ok(())
    }

    pub fn apply_replicated_event(
        conn: &Connection,
        event_type: &str,
        payload: &str,
    ) -> Result<()> {
        if event_type == "chat_message" {
            #[derive(serde::Deserialize)]
            struct ChatPayload {
                session_id: String,
                role: String,
                content: String,
            }
            let chat: ChatPayload = serde_json::from_str(payload)?;
            
            conn.execute(
                "INSERT OR IGNORE INTO sessions (id, title, created_at, updated_at)
                 VALUES (?1, ?2, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)",
                params![chat.session_id, "Replicated Chat"],
            )?;

            conn.execute(
                "INSERT INTO messages (session_id, role, content, created_at)
                 VALUES (?1, ?2, ?3, CURRENT_TIMESTAMP)",
                params![chat.session_id, chat.role, chat.content],
            )?;
        }
        Ok(())
    }
}
