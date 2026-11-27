use anyhow::{Context, Result};
use megnix_protocol::capabilities::DeviceCapabilities;
use megnix_protocol::identity::{NodeType, PermissionSet, TrustLevel, TrustRecord, WorkspaceRole};
use rusqlite::{params, Connection};
use sha2::{Digest, Sha256};
use std::path::Path;
use std::sync::{Arc, Mutex};

pub struct TrustStore {
    conn: Arc<Mutex<Connection>>,
}

impl TrustStore {
    pub fn new(conn: Connection) -> Result<Self> {
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS megnix_trust_records (
                device_id TEXT PRIMARY KEY,
                public_key BLOB NOT NULL,
                workspace_id TEXT NOT NULL,
                user_id TEXT NOT NULL,
                owner_id TEXT NOT NULL,
                organization_id TEXT NOT NULL,
                node_type TEXT NOT NULL,
                role TEXT NOT NULL,
                trust_level TEXT NOT NULL,
                permissions TEXT NOT NULL,
                last_seen INTEGER NOT NULL,
                trust_version INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS megnix_device_capabilities (
                device_id TEXT PRIMARY KEY,
                capabilities TEXT NOT NULL,
                updated_at INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS megnix_resume_tokens (
                device_id TEXT PRIMARY KEY,
                token_hash BLOB NOT NULL,
                issued_at INTEGER NOT NULL,
                expires_at INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS megnix_desktop_identity (
                singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
                secret_key BLOB NOT NULL
            );",
        )
        .context("Failed to initialize megnix_trust_records table")?;

        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    pub fn open_at_path<P: AsRef<Path>>(path: P) -> Result<Self> {
        let conn = Connection::open(path).context("Failed to open SQLite database")?;
        Self::new(conn)
    }

    pub fn save_record(&self, record: &TrustRecord) -> Result<()> {
        let node_type_str = serde_json::to_string(&record.node_type)?
            .trim_matches('"')
            .to_string();
        let role_str = serde_json::to_string(&record.role)?
            .trim_matches('"')
            .to_string();
        let trust_level_str = serde_json::to_string(&record.trust_level)?
            .trim_matches('"')
            .to_string();
        let permissions_json = serde_json::to_string(&record.permissions)?;

        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT OR REPLACE INTO megnix_trust_records (
                device_id, public_key, workspace_id, user_id, owner_id,
                organization_id, node_type, role, trust_level, permissions,
                last_seen, trust_version
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            params![
                record.device_id,
                record.public_key,
                record.workspace_id,
                record.user_id,
                record.owner_id,
                record.organization_id,
                node_type_str,
                role_str,
                trust_level_str,
                permissions_json,
                record.last_seen as i64,
                record.trust_version as i64
            ],
        )
        .context("Failed to save trust record")?;

        Ok(())
    }

    pub fn get_record(&self, device_id: &str) -> Result<Option<TrustRecord>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT device_id, public_key, workspace_id, user_id, owner_id,
                    organization_id, node_type, role, trust_level, permissions,
                    last_seen, trust_version
             FROM megnix_trust_records WHERE device_id = ?1",
        )?;

        let mut rows = stmt.query(params![device_id])?;

        if let Some(row) = rows.next()? {
            let device_id: String = row.get(0)?;
            let public_key: Vec<u8> = row.get(1)?;
            let workspace_id: String = row.get(2)?;
            let user_id: String = row.get(3)?;
            let owner_id: String = row.get(4)?;
            let organization_id: String = row.get(5)?;
            let node_type_str: String = row.get(6)?;
            let role_str: String = row.get(7)?;
            let trust_level_str: String = row.get(8)?;
            let permissions_json: String = row.get(9)?;
            let last_seen: i64 = row.get(10)?;
            let trust_version: i64 = row.get(11)?;

            let node_type: NodeType = serde_json::from_str(&format!("\"{}\"", node_type_str))
                .or_else(|_| serde_json::from_str(&node_type_str))?;
            let role: WorkspaceRole = serde_json::from_str(&format!("\"{}\"", role_str))
                .or_else(|_| serde_json::from_str(&role_str))?;
            let trust_level: TrustLevel = serde_json::from_str(&format!("\"{}\"", trust_level_str))
                .or_else(|_| serde_json::from_str(&trust_level_str))?;
            let permissions: PermissionSet = serde_json::from_str(&permissions_json)?;

            Ok(Some(TrustRecord {
                device_id,
                public_key,
                workspace_id,
                user_id,
                owner_id,
                organization_id,
                node_type,
                role,
                trust_level,
                permissions,
                last_seen: last_seen as u64,
                trust_version: trust_version as u32,
            }))
        } else {
            Ok(None)
        }
    }

    pub fn list_records(&self) -> Result<Vec<TrustRecord>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT device_id, public_key, workspace_id, user_id, owner_id,
                    organization_id, node_type, role, trust_level, permissions,
                    last_seen, trust_version
             FROM megnix_trust_records",
        )?;

        let rows = stmt.query_map([], |row| {
            let device_id: String = row.get(0)?;
            let public_key: Vec<u8> = row.get(1)?;
            let workspace_id: String = row.get(2)?;
            let user_id: String = row.get(3)?;
            let owner_id: String = row.get(4)?;
            let organization_id: String = row.get(5)?;
            let node_type_str: String = row.get(6)?;
            let role_str: String = row.get(7)?;
            let trust_level_str: String = row.get(8)?;
            let permissions_json: String = row.get(9)?;
            let last_seen: i64 = row.get(10)?;
            let trust_version: i64 = row.get(11)?;

            let node_type: NodeType = serde_json::from_str(&format!("\"{}\"", node_type_str))
                .unwrap_or(NodeType::Desktop);
            let role: WorkspaceRole =
                serde_json::from_str(&format!("\"{}\"", role_str)).unwrap_or(WorkspaceRole::Viewer);
            let trust_level: TrustLevel = serde_json::from_str(&format!("\"{}\"", trust_level_str))
                .unwrap_or(TrustLevel::Revoked);
            let permissions: PermissionSet =
                serde_json::from_str(&permissions_json).unwrap_or_default();

            Ok(TrustRecord {
                device_id,
                public_key,
                workspace_id,
                user_id,
                owner_id,
                organization_id,
                node_type,
                role,
                trust_level,
                permissions,
                last_seen: last_seen as u64,
                trust_version: trust_version as u32,
            })
        })?;

        let mut records = Vec::new();
        for record in rows {
            records.push(record?);
        }
        Ok(records)
    }

    pub fn delete_record(&self, device_id: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "DELETE FROM megnix_trust_records WHERE device_id = ?1",
            params![device_id],
        )?;
        Ok(())
    }

    pub fn get_active_peer_count(&self) -> Result<usize> {
        let conn = self.conn.lock().unwrap();
        let count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM megnix_trust_records WHERE trust_level != 'revoked'",
            [],
            |row| row.get(0),
        )?;
        Ok(count as usize)
    }

    pub fn save_capabilities(
        &self,
        device_id: &str,
        capabilities: &DeviceCapabilities,
        updated_at: u64,
    ) -> Result<()> {
        let capabilities_json = serde_json::to_string(capabilities)?;
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT OR REPLACE INTO megnix_device_capabilities
             (device_id, capabilities, updated_at) VALUES (?1, ?2, ?3)",
            params![device_id, capabilities_json, updated_at as i64],
        )?;
        Ok(())
    }

    pub fn get_capabilities(&self, device_id: &str) -> Result<Option<DeviceCapabilities>> {
        let conn = self.conn.lock().unwrap();
        let result = conn.query_row(
            "SELECT capabilities FROM megnix_device_capabilities WHERE device_id = ?1",
            params![device_id],
            |row| row.get::<_, String>(0),
        );

        match result {
            Ok(json) => Ok(Some(serde_json::from_str(&json)?)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    pub fn save_resume_token(
        &self,
        device_id: &str,
        token: &str,
        issued_at: u64,
        expires_at: u64,
    ) -> Result<()> {
        let token_hash = Sha256::digest(token.as_bytes()).to_vec();
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT OR REPLACE INTO megnix_resume_tokens
             (device_id, token_hash, issued_at, expires_at) VALUES (?1, ?2, ?3, ?4)",
            params![device_id, token_hash, issued_at as i64, expires_at as i64],
        )?;
        Ok(())
    }

    pub fn validate_resume_token(&self, device_id: &str, token: &str, now: u64) -> Result<bool> {
        let conn = self.conn.lock().unwrap();
        let result = conn.query_row(
            "SELECT token_hash, expires_at FROM megnix_resume_tokens WHERE device_id = ?1",
            params![device_id],
            |row| Ok((row.get::<_, Vec<u8>>(0)?, row.get::<_, i64>(1)?)),
        );

        match result {
            Ok((stored_hash, expires_at)) => {
                let supplied_hash = Sha256::digest(token.as_bytes());
                Ok(expires_at >= now as i64 && stored_hash == supplied_hash.as_slice())
            }
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(false),
            Err(error) => Err(error.into()),
        }
    }

    pub fn revoke_resume_token(&self, device_id: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "DELETE FROM megnix_resume_tokens WHERE device_id = ?1",
            params![device_id],
        )?;
        Ok(())
    }

    pub fn set_trust_level(&self, device_id: &str, trust_level: TrustLevel) -> Result<()> {
        let permissions = match trust_level {
            TrustLevel::Trusted => PermissionSet::full(),
            TrustLevel::Restricted => PermissionSet::view_only(),
            TrustLevel::Pending | TrustLevel::Revoked => PermissionSet::none(),
        };
        let trust_level = serde_json::to_string(&trust_level)?
            .trim_matches('"')
            .to_string();
        let permissions = serde_json::to_string(&permissions)?;
        let conn = self.conn.lock().unwrap();
        let changed = conn.execute(
            "UPDATE megnix_trust_records
             SET trust_level = ?1, permissions = ?2, trust_version = trust_version + 1
             WHERE device_id = ?3",
            params![trust_level, permissions, device_id],
        )?;
        if changed == 0 {
            anyhow::bail!("Unknown device: {}", device_id);
        }
        if trust_level == "revoked" {
            conn.execute(
                "DELETE FROM megnix_resume_tokens WHERE device_id = ?1",
                params![device_id],
            )?;
        }
        Ok(())
    }

    pub fn get_or_create_desktop_public_key(&self) -> Result<String> {
        use ed25519_dalek::SigningKey;
        use rand::{rngs::OsRng, RngCore};

        let conn = self.conn.lock().unwrap();
        let stored = conn.query_row(
            "SELECT secret_key FROM megnix_desktop_identity WHERE singleton = 1",
            [],
            |row| row.get::<_, Vec<u8>>(0),
        );
        let secret = match stored {
            Ok(secret) => secret,
            Err(rusqlite::Error::QueryReturnedNoRows) => {
                let mut secret = [0u8; 32];
                OsRng.fill_bytes(&mut secret);
                conn.execute(
                    "INSERT INTO megnix_desktop_identity (singleton, secret_key) VALUES (1, ?1)",
                    params![secret.as_slice()],
                )?;
                secret.to_vec()
            }
            Err(error) => return Err(error.into()),
        };
        let secret: [u8; 32] = secret
            .try_into()
            .map_err(|_| anyhow::anyhow!("Stored desktop identity is invalid"))?;
        let public_key = SigningKey::from_bytes(&secret).verifying_key().to_bytes();
        Ok(public_key
            .iter()
            .map(|byte| format!("{:02x}", byte))
            .collect())
    }
}
