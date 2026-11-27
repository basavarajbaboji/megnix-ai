use crate::character_db::CharacterDatabase;
use anyhow::Result;
use chrono::Utc;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PersonaMemory {
    pub id: String,
    pub persona_id: String,
    pub content: String,
    pub embedding: Vec<f32>,
    pub importance_score: f32,
    pub is_archived: bool,
    pub created_at: String,
}

pub trait PersonaMemoryStore {
    fn initialize_memory_schema(&self) -> Result<()>;
    fn add_persona_memory(&self, mem: &PersonaMemory) -> Result<()>;
    fn get_active_memories(&self, persona_id: &str) -> Result<Vec<PersonaMemory>>;
    fn get_all_memories(&self, persona_id: &str) -> Result<Vec<PersonaMemory>>;
    fn delete_persona_memory(&self, memory_id: &str) -> Result<()>;
    fn archive_memories(&self, memory_ids: &[String]) -> Result<()>;
    fn count_active_memories(&self, persona_id: &str) -> Result<usize>;
}

// ENDIAN-SAFE FLOAT VECTOR SERIALIZATION
pub fn serialize_embedding(vec: &[f32]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(vec.len() * 4);
    for &val in vec {
        bytes.extend_from_slice(&val.to_le_bytes());
    }
    bytes
}

pub fn deserialize_embedding(bytes: &[u8]) -> Vec<f32> {
    let mut vec = Vec::with_capacity(bytes.len() / 4);
    for chunk in bytes.chunks_exact(4) {
        let mut array = [0u8; 4];
        array.copy_from_slice(chunk);
        vec.push(f32::from_le_bytes(array));
    }
    vec
}

impl PersonaMemoryStore for CharacterDatabase {
    fn initialize_memory_schema(&self) -> Result<()> {
        let conn = self.get_connection();
        let conn_lock = conn.lock().unwrap();
        conn_lock.execute_batch(
            "CREATE TABLE IF NOT EXISTS persona_memories (
                id TEXT PRIMARY KEY,
                persona_id TEXT NOT NULL,
                content TEXT NOT NULL,
                embedding BLOB NOT NULL,
                importance_score REAL DEFAULT 0.5,
                is_archived INTEGER DEFAULT 0,
                created_at TEXT NOT NULL,
                FOREIGN KEY(persona_id) REFERENCES characters(id) ON DELETE CASCADE
            );
            CREATE INDEX IF NOT EXISTS idx_persona_mem_persona ON persona_memories(persona_id);
            CREATE INDEX IF NOT EXISTS idx_persona_mem_active ON persona_memories(persona_id, is_archived);
            "
        )?;
        Ok(())
    }

    fn add_persona_memory(&self, mem: &PersonaMemory) -> Result<()> {
        let conn = self.get_connection();
        let conn_lock = conn.lock().unwrap();
        let serialized = serialize_embedding(&mem.embedding);
        conn_lock.execute(
            "INSERT INTO persona_memories (id, persona_id, content, embedding, importance_score, is_archived, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(id) DO UPDATE SET
                content=excluded.content,
                embedding=excluded.embedding,
                importance_score=excluded.importance_score,
                is_archived=excluded.is_archived,
                created_at=excluded.created_at",
            params![
                mem.id,
                mem.persona_id,
                mem.content,
                serialized,
                mem.importance_score,
                if mem.is_archived { 1 } else { 0 },
                mem.created_at
            ],
        )?;
        Ok(())
    }

    fn get_active_memories(&self, persona_id: &str) -> Result<Vec<PersonaMemory>> {
        let conn = self.get_connection();
        let conn_lock = conn.lock().unwrap();
        let mut stmt = conn_lock.prepare(
            "SELECT id, persona_id, content, embedding, importance_score, is_archived, created_at
             FROM persona_memories
             WHERE persona_id = ?1 AND is_archived = 0
             ORDER BY created_at DESC LIMIT 500",
        )?;

        let rows = stmt.query_map(params![persona_id], |row| {
            let emb_blob: Vec<u8> = row.get(3)?;
            let embedding = deserialize_embedding(&emb_blob);
            let is_archived_val: i32 = row.get(5)?;
            Ok(PersonaMemory {
                id: row.get(0)?,
                persona_id: row.get(1)?,
                content: row.get(2)?,
                embedding,
                importance_score: row.get(4)?,
                is_archived: is_archived_val != 0,
                created_at: row.get(6)?,
            })
        })?;

        let mut list = Vec::new();
        for r in rows {
            list.push(r?);
        }
        Ok(list)
    }

    fn get_all_memories(&self, persona_id: &str) -> Result<Vec<PersonaMemory>> {
        let conn = self.get_connection();
        let conn_lock = conn.lock().unwrap();
        let mut stmt = conn_lock.prepare(
            "SELECT id, persona_id, content, embedding, importance_score, is_archived, created_at
             FROM persona_memories
             WHERE persona_id = ?1
             ORDER BY created_at DESC LIMIT 500",
        )?;

        let rows = stmt.query_map(params![persona_id], |row| {
            let emb_blob: Vec<u8> = row.get(3)?;
            let embedding = deserialize_embedding(&emb_blob);
            let is_archived_val: i32 = row.get(5)?;
            Ok(PersonaMemory {
                id: row.get(0)?,
                persona_id: row.get(1)?,
                content: row.get(2)?,
                embedding,
                importance_score: row.get(4)?,
                is_archived: is_archived_val != 0,
                created_at: row.get(6)?,
            })
        })?;

        let mut list = Vec::new();
        for r in rows {
            list.push(r?);
        }
        Ok(list)
    }

    fn delete_persona_memory(&self, memory_id: &str) -> Result<()> {
        let conn = self.get_connection();
        let conn_lock = conn.lock().unwrap();
        conn_lock.execute(
            "DELETE FROM persona_memories WHERE id = ?1",
            params![memory_id],
        )?;
        Ok(())
    }

    fn archive_memories(&self, memory_ids: &[String]) -> Result<()> {
        let conn = self.get_connection();
        let mut conn_lock = conn.lock().unwrap();
        let tx = conn_lock.transaction()?;
        for id in memory_ids {
            tx.execute(
                "UPDATE persona_memories SET is_archived = 1 WHERE id = ?1",
                params![id],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    fn count_active_memories(&self, persona_id: &str) -> Result<usize> {
        let conn = self.get_connection();
        let conn_lock = conn.lock().unwrap();
        let count: i64 = conn_lock.query_row(
            "SELECT COUNT(*) FROM persona_memories WHERE persona_id = ?1 AND is_archived = 0",
            params![persona_id],
            |row| row.get(0),
        )?;
        Ok(count as usize)
    }
}
