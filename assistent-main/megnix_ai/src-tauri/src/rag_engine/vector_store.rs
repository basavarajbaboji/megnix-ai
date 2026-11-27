use anyhow::{Context, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocumentRecord {
    pub id: String,
    pub source_id: String,
    pub text: String,
    pub metadata: String,
    pub embedding: Vec<f32>,
}

#[derive(Debug, Clone)]
pub struct SearchResult {
    pub record: DocumentRecord,
    pub score: f32,
}

pub struct VectorStore {
    db_path: PathBuf,
}

impl VectorStore {
    /// Open or create the vector store database
    pub fn new(db_path: PathBuf) -> Result<Self> {
        let conn = Connection::open(&db_path).context("Failed to open vector store database")?;

        // Initialize table
        conn.execute(
            "CREATE TABLE IF NOT EXISTS vector_store (
                id TEXT PRIMARY KEY,
                source_id TEXT NOT NULL,
                text TEXT NOT NULL,
                metadata TEXT NOT NULL,
                embedding BLOB NOT NULL
            )",
            [],
        )?;

        // Index on source_id for fast deletion/updates of a specific file
        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_source_id ON vector_store (source_id)",
            [],
        )?;

        Ok(Self { db_path })
    }

    /// Insert or update a document record
    pub fn upsert(&self, record: &DocumentRecord) -> Result<()> {
        let conn = Connection::open(&self.db_path)?;

        // Convert f32 vector to byte array for BLOB storage
        let embedding_bytes: Vec<u8> = record
            .embedding
            .iter()
            .flat_map(|&f| f.to_ne_bytes().to_vec())
            .collect();

        conn.execute(
            "INSERT INTO vector_store (id, source_id, text, metadata, embedding) 
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(id) DO UPDATE SET 
                source_id=excluded.source_id,
                text=excluded.text,
                metadata=excluded.metadata,
                embedding=excluded.embedding",
            params![
                record.id,
                record.source_id,
                record.text,
                record.metadata,
                embedding_bytes
            ],
        )?;

        Ok(())
    }

    /// Remove all records associated with a specific source (e.g. file path)
    pub fn delete_source(&self, source_id: &str) -> Result<usize> {
        let conn = Connection::open(&self.db_path)?;
        let count = conn.execute(
            "DELETE FROM vector_store WHERE source_id = ?1",
            params![source_id],
        )?;
        Ok(count)
    }

    /// Remove a specific record by its ID
    pub fn delete_record(&self, id: &str) -> Result<usize> {
        let conn = Connection::open(&self.db_path)?;
        let count = conn.execute("DELETE FROM vector_store WHERE id = ?1", params![id])?;
        Ok(count)
    }

    /// Clear all chat memory from vector store
    pub fn delete_all_chat_memories(&self) -> Result<usize> {
        let conn = Connection::open(&self.db_path)?;
        let count = conn.execute(
            "DELETE FROM vector_store WHERE metadata LIKE '%\"type\":\"chat_memory\"%'",
            [],
        )?;
        Ok(count)
    }

    /// Perform a highly optimized brute-force cosine similarity search.
    /// Fast enough for up to ~100k chunks in pure Rust without external C dependencies.
    pub fn search(&self, query_embedding: &[f32], limit: usize) -> Result<Vec<SearchResult>> {
        let conn = Connection::open(&self.db_path)?;
        let mut stmt =
            conn.prepare("SELECT id, source_id, text, metadata, embedding FROM vector_store")?;

        let mut results = Vec::new();

        // Calculate query magnitude once
        let q_mag = query_embedding.iter().map(|&x| x * x).sum::<f32>().sqrt();
        if q_mag == 0.0 {
            return Ok(vec![]);
        }

        let rows = stmt.query_map([], |row| {
            let id: String = row.get(0)?;
            let source_id: String = row.get(1)?;
            let text: String = row.get(2)?;
            let metadata: String = row.get(3)?;
            let embedding_bytes: Vec<u8> = row.get(4)?;

            // Convert bytes back to f32
            let embedding: Vec<f32> = embedding_bytes
                .chunks_exact(4)
                .map(|b| f32::from_ne_bytes([b[0], b[1], b[2], b[3]]))
                .collect();

            Ok(DocumentRecord {
                id,
                source_id,
                text,
                metadata,
                embedding,
            })
        })?;

        for record_res in rows {
            if let Ok(record) = record_res {
                // Cosine Similarity
                let mut dot_product = 0.0;
                let mut d_mag_sq = 0.0;

                // SIMD unrolls this loop in release mode naturally
                for (q, d) in query_embedding.iter().zip(record.embedding.iter()) {
                    dot_product += q * d;
                    d_mag_sq += d * d;
                }

                let d_mag = d_mag_sq.sqrt();
                if d_mag > 0.0 {
                    let score = dot_product / (q_mag * d_mag);
                    results.push(SearchResult { record, score });
                }
            }
        }

        // Sort descending by score
        results.sort_by(|a, b| {
            b.score
                .partial_cmp(&a.score)
                .unwrap_or(std::cmp::Ordering::Equal)
        });

        // Truncate to limit
        results.truncate(limit);

        Ok(results)
    }

    /// Perform similarity search filtering results based on a predicate before calculating cosine similarity.
    pub fn search_filtered<F>(
        &self,
        query_embedding: &[f32],
        limit: usize,
        filter: F,
    ) -> Result<Vec<SearchResult>>
    where
        F: Fn(&DocumentRecord) -> bool,
    {
        let conn = Connection::open(&self.db_path)?;
        let mut stmt =
            conn.prepare("SELECT id, source_id, text, metadata, embedding FROM vector_store")?;

        let mut results = Vec::new();

        // Calculate query magnitude once
        let q_mag = query_embedding.iter().map(|&x| x * x).sum::<f32>().sqrt();
        if q_mag == 0.0 {
            return Ok(vec![]);
        }

        let rows = stmt.query_map([], |row| {
            let id: String = row.get(0)?;
            let source_id: String = row.get(1)?;
            let text: String = row.get(2)?;
            let metadata: String = row.get(3)?;
            let embedding_bytes: Vec<u8> = row.get(4)?;

            // Convert bytes back to f32
            let embedding: Vec<f32> = embedding_bytes
                .chunks_exact(4)
                .map(|b| f32::from_ne_bytes([b[0], b[1], b[2], b[3]]))
                .collect();

            Ok(DocumentRecord {
                id,
                source_id,
                text,
                metadata,
                embedding,
            })
        })?;

        for record_res in rows {
            if let Ok(record) = record_res {
                if filter(&record) {
                    // Cosine Similarity
                    let mut dot_product = 0.0;
                    let mut d_mag_sq = 0.0;

                    for (q, d) in query_embedding.iter().zip(record.embedding.iter()) {
                        dot_product += q * d;
                        d_mag_sq += d * d;
                    }

                    let d_mag = d_mag_sq.sqrt();
                    if d_mag > 0.0 {
                        let score = dot_product / (q_mag * d_mag);
                        results.push(SearchResult { record, score });
                    }
                }
            }
        }

        // Sort descending by score
        results.sort_by(|a, b| {
            b.score
                .partial_cmp(&a.score)
                .unwrap_or(std::cmp::Ordering::Equal)
        });

        // Truncate to limit
        results.truncate(limit);

        Ok(results)
    }
}
