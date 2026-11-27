use anyhow::Result;
use rusqlite::{params, Connection};
use sha2::{Digest, Sha256};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditRecord {
    pub id: i64,
    pub timestamp: u64,
    pub node_id: String,
    pub event_type: String,
    pub metadata: String,
    pub previous_hash: String,
    pub event_hash: String,
}

pub struct AuditStore {
    conn: Connection,
}

impl AuditStore {
    pub fn new(conn: Connection) -> Result<Self> {
        conn.execute(
            "CREATE TABLE IF NOT EXISTS megnix_audit_log (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                timestamp INTEGER NOT NULL,
                node_id TEXT NOT NULL,
                event_type TEXT NOT NULL,
                metadata TEXT NOT NULL,
                previous_hash TEXT NOT NULL,
                event_hash TEXT NOT NULL
            );",
            [],
        )?;
        Ok(Self { conn })
    }

    /// Appends a new event and updates the hash chain.
    pub fn append_event(&self, node_id: &str, event_type: &str, metadata: &str) -> Result<()> {
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();

        // Retrieve last event's hash to chain it
        let mut stmt = self.conn.prepare(
            "SELECT event_hash FROM megnix_audit_log ORDER BY id DESC LIMIT 1"
        )?;
        let mut rows = stmt.query([])?;
        
        let previous_hash = if let Some(row) = rows.next()? {
            row.get::<_, String>(0)?
        } else {
            // Genesis block hash (all zeros)
            "0000000000000000000000000000000000000000000000000000000000000000".to_string()
        };

        let event_hash = Self::calculate_hash(timestamp, node_id, event_type, metadata, &previous_hash);

        self.conn.execute(
            "INSERT INTO megnix_audit_log (timestamp, node_id, event_type, metadata, previous_hash, event_hash)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![timestamp as i64, node_id, event_type, metadata, previous_hash, event_hash],
        )?;

        Ok(())
    }

    /// Verifies the integrity of the entire audit chain.
    pub fn verify_chain(&self) -> Result<bool> {
        let mut stmt = self.conn.prepare(
            "SELECT id, timestamp, node_id, event_type, metadata, previous_hash, event_hash
             FROM megnix_audit_log ORDER BY id ASC"
        )?;

        let rows = stmt.query_map([], |row| {
            let timestamp: i64 = row.get(1)?;
            Ok(AuditRecord {
                id: row.get(0)?,
                timestamp: timestamp as u64,
                node_id: row.get(2)?,
                event_type: row.get(3)?,
                metadata: row.get(4)?,
                previous_hash: row.get(5)?,
                event_hash: row.get(6)?,
            })
        })?;

        let mut expected_previous = "0000000000000000000000000000000000000000000000000000000000000000".to_string();

        for r in rows {
            let record = r?;
            if record.previous_hash != expected_previous {
                return Ok(false); // Hash chain broken
            }

            let calculated = Self::calculate_hash(
                record.timestamp,
                &record.node_id,
                &record.event_type,
                &record.metadata,
                &record.previous_hash,
            );

            if record.event_hash != calculated {
                return Ok(false); // Tamper detected in block contents
            }

            expected_previous = record.event_hash;
        }

        Ok(true)
    }

    /// Queries audit events matching an optional filter.
    pub fn search_events(&self, filter_event_type: Option<&str>) -> Result<Vec<AuditRecord>> {
        let mut query = "SELECT id, timestamp, node_id, event_type, metadata, previous_hash, event_hash FROM megnix_audit_log".to_string();
        if filter_event_type.is_some() {
            query.push_str(" WHERE event_type = ?1");
        }
        query.push_str(" ORDER BY id DESC");

        let mut stmt = self.conn.prepare(&query)?;
        let mut results = Vec::new();

        if let Some(evt) = filter_event_type {
            let rows = stmt.query_map(params![evt], |row| self.row_to_record(row))?;
            for r in rows {
                results.push(r?);
            }
        } else {
            let rows = stmt.query_map([], |row| self.row_to_record(row))?;
            for r in rows {
                results.push(r?);
            }
        }

        Ok(results)
    }

    fn row_to_record(&self, row: &rusqlite::Row) -> rusqlite::Result<AuditRecord> {
        let ts: i64 = row.get(1)?;
        Ok(AuditRecord {
            id: row.get(0)?,
            timestamp: ts as u64,
            node_id: row.get(2)?,
            event_type: row.get(3)?,
            metadata: row.get(4)?,
            previous_hash: row.get(5)?,
            event_hash: row.get(6)?,
        })
    }

    fn calculate_hash(
        timestamp: u64,
        node_id: &str,
        event_type: &str,
        metadata: &str,
        previous_hash: &str,
    ) -> String {
        let mut hasher = Sha256::new();
        hasher.update(timestamp.to_string().as_bytes());
        hasher.update(node_id.as_bytes());
        hasher.update(event_type.as_bytes());
        hasher.update(metadata.as_bytes());
        hasher.update(previous_hash.as_bytes());
        format!("{:x}", hasher.finalize())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_audit_store_hash_chaining() -> Result<()> {
        let conn = Connection::open_in_memory()?;
        let store = AuditStore::new(conn)?;

        // Append events
        store.append_event("device-1", "node_paired", "Device 1 paired successfully")?;
        store.append_event("device-1", "permission_changed", "Granted mouse control")?;

        // Verify clean chain
        assert!(store.verify_chain()?);

        // Search events
        let all = store.search_events(None)?;
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].event_type, "permission_changed");
        assert_eq!(all[1].event_type, "node_paired");

        let filtered = store.search_events(Some("node_paired"))?;
        assert_eq!(filtered.len(), 1);

        Ok(())
    }

    #[test]
    fn test_audit_chain_tampering_detection() -> Result<()> {
        let conn = rusqlite::Connection::open_in_memory()?;
        let store = AuditStore::new(conn)?;

        store.append_event("device-1", "node_paired", "Device 1 paired")?;
        store.append_event("device-1", "permission_changed", "Granted remote control")?;

        assert!(store.verify_chain()?);

        // Tamper with database contents manually
        store.conn.execute(
            "UPDATE megnix_audit_log SET metadata = 'Granted administrator permissions without authorization' WHERE id = 2",
            [],
        )?;

        // Chain verification must now fail
        assert!(!store.verify_chain()?);

        Ok(())
    }
}
