use anyhow::Result;
use chrono::{Duration, Utc};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

// ============================================================================
// SECURITY: Database Configuration
// ============================================================================

/// Database folder path
const DB_FOLDER: &str = "../character_chat_db";

/// Maximum memories per character (prevents unbounded growth)
pub const MAX_MEMORIES_PER_CHARACTER: usize = 50;

/// Memory expiration in days (old memories auto-deleted)
pub const MEMORY_EXPIRATION_DAYS: i64 = 90;

/// VACUUM interval (run after this many operations)
const VACUUM_INTERVAL: u64 = 100;

/// Operation counter for periodic VACUUM
static OPERATION_COUNT: AtomicU64 = AtomicU64::new(0);

// ============================================================================
// SECURITY: Encryption Placeholder
// ============================================================================
// NOTE: For production, use SQLCipher for at-rest encryption
// This provides a placeholder interface for future encryption support

/// Check if database encryption is available (SQLCipher)
pub fn is_encryption_available() -> bool {
    // TODO: Link against SQLCipher and enable
    false
}

/// Configure encryption key for database (placeholder)
pub fn set_encryption_key(_key: &[u8]) -> Result<()> {
    if !is_encryption_available() {
        eprintln!("[CHAR_DB] WARNING: Encryption not available, using unencrypted SQLite");
    }
    // TODO: When SQLCipher is linked:
    // conn.execute("PRAGMA key = ?1", params![key])?;
    Ok(())
}

// ============================================================================
// SECURITY: Enhanced Database Configuration
// ============================================================================

/// Configure connection with security-hardened pragmas
fn configure_secure_connection(conn: &Connection) -> Result<()> {
    // WAL mode for crash recovery and concurrency
    let _: String = conn
        .query_row("PRAGMA journal_mode=WAL;", [], |row| row.get(0))
        .unwrap_or("delete".to_string());

    // v3.2 Production Safe SQLite configuration
    conn.execute_batch("PRAGMA synchronous=FULL;")?;
    conn.execute_batch("PRAGMA busy_timeout=5000;")?;
    conn.execute_batch("PRAGMA wal_autocheckpoint=1000;")?;
    conn.execute_batch("PRAGMA temp_store=MEMORY;")?;

    // Enable foreign keys for referential integrity
    conn.execute_batch("PRAGMA foreign_keys=ON;")?;

    Ok(())
}

/// Run periodic VACUUM if operation threshold reached
fn maybe_vacuum(conn: &Connection) {
    let count = OPERATION_COUNT.fetch_add(1, Ordering::Relaxed);
    if count % VACUUM_INTERVAL == 0 && count > 0 {
        if let Err(e) = conn.execute("VACUUM", []) {
            eprintln!("[CHAR_DB] VACUUM failed: {}", e);
        } else {
            eprintln!("[CHAR_DB] Periodic VACUUM completed (op #{})", count);
        }
    }
}

/// Enforce memory limits for a character
fn enforce_memory_limits(conn: &Connection) -> Result<()> {
    // Count current memories
    let count: i64 = conn
        .query_row("SELECT COUNT(*) FROM memories", [], |row| row.get(0))
        .unwrap_or(0);

    // Delete oldest if over limit
    if count > MAX_MEMORIES_PER_CHARACTER as i64 {
        let excess = count - MAX_MEMORIES_PER_CHARACTER as i64;
        conn.execute(
            "DELETE FROM memories WHERE id IN (
                SELECT id FROM memories ORDER BY importance ASC, created_at ASC LIMIT ?1
            )",
            params![excess],
        )?;
        eprintln!(
            "[CHAR_DB] Enforced memory limit: deleted {} old memories",
            excess
        );
    }

    Ok(())
}

/// Delete expired memories
fn expire_old_memories(conn: &Connection) -> Result<usize> {
    let cutoff = (Utc::now() - Duration::days(MEMORY_EXPIRATION_DAYS)).to_rfc3339();

    let deleted = conn.execute(
        "DELETE FROM memories WHERE created_at < ?1",
        params![cutoff],
    )?;

    if deleted > 0 {
        eprintln!(
            "[CHAR_DB] Expired {} memories older than {} days",
            deleted, MEMORY_EXPIRATION_DAYS
        );
    }

    Ok(deleted)
}

#[derive(Clone)]
pub struct CharacterDatabase {
    /// Index database connection (character metadata)
    index_conn: Arc<Mutex<Connection>>,
    /// Path to the database folder
    db_folder: PathBuf,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Character {
    pub id: String,
    pub name: String,
    pub avatar: String, // Emoji
    pub description: String,
    pub system_prompt: String,
    pub greeting: String,
    #[serde(default)]
    pub is_default: bool,
    #[serde(default)]
    pub avatar_image: Option<String>, // Base64 or Path
    #[serde(default)]
    pub tags: Vec<String>,
    pub category_id: Option<String>,
    #[serde(default)]
    pub tts_engine: Option<String>,
    #[serde(default)]
    pub tts_voice: Option<String>,
    #[serde(default)]
    pub tts_speed: Option<f32>,
    #[serde(default)]
    pub tts_pitch: Option<f32>,
    #[serde(default)]
    pub traits: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CharacterMessage {
    pub role: String,
    pub content: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CharacterSession {
    pub id: String,
    pub name: String,
    pub last_active: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryQueueJob {
    pub id: i64,
    pub session_id: String,
    pub content: String,
    pub priority: i32,
    pub status: String,
    pub worker_id: Option<String>,
    pub lease_until: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PersonaVersion {
    pub id: i32,
    pub persona_id: String,
    pub version_number: i32,
    pub system_prompt: String,
    pub traits: String,
    pub created_at: String,
}

fn get_character_db_folder() -> PathBuf {
    if let Ok(path_str) = std::env::var("CHARACTER_DB_FOLDER") {
        return PathBuf::from(path_str);
    }

    let app_dir = crate::app_paths::app_data_dir().join("character_chat_db");
    if app_dir.exists() {
        return app_dir;
    }

    if let Ok(manifest_dir) = std::env::var("CARGO_MANIFEST_DIR") {
        let path = PathBuf::from(manifest_dir);
        if let Some(parent) = path.parent().and_then(|p| p.parent()) {
            let legacy_folder = parent.join("character_chat_db");
            if legacy_folder.exists() {
                return legacy_folder;
            }
        }
    }

    let _ = std::fs::create_dir_all(&app_dir);
    app_dir
}

impl CharacterDatabase {
    pub fn open_or_fallback() -> Self {
        match Self::new() {
            Ok(db) => db,
            Err(e) => {
                eprintln!(
                    "[CHAR_DB_WARN] Failed to open disk character db ({}). Falling back...",
                    e
                );
                let db_folder = get_character_db_folder();
                let _ = std::fs::create_dir_all(&db_folder);
                let conn = Connection::open_in_memory().expect("In-memory character_db failed");
                Self {
                    index_conn: Arc::new(Mutex::new(conn)),
                    db_folder,
                }
            }
        }
    }

    pub fn new() -> Result<Self> {
        let db_folder = get_character_db_folder();

        // Create folder if not exists
        if !db_folder.exists() {
            fs::create_dir_all(&db_folder)?;
            println!("[CHAR_DB] Created database folder: {:?}", db_folder);
        }

        // Initialize index database
        let index_path = db_folder.join("index.db");
        let conn = Connection::open(&index_path)?;
        configure_secure_connection(&conn)?;

        // Create tables
        conn.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS app_meta (
                key TEXT PRIMARY KEY,
                value TEXT
            );

            CREATE TABLE IF NOT EXISTS characters (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                avatar TEXT NOT NULL,
                description TEXT NOT NULL,
                system_prompt TEXT NOT NULL,
                greeting TEXT NOT NULL,
                is_default BOOLEAN NOT NULL DEFAULT 0,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS persona_versions (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                persona_id TEXT NOT NULL,
                version_number INTEGER NOT NULL,
                system_prompt TEXT NOT NULL,
                traits TEXT NOT NULL,
                created_at TEXT NOT NULL,
                FOREIGN KEY(persona_id) REFERENCES characters(id) ON DELETE CASCADE
            );
            ",
        )?;

        // MIGRATION: Add new character columns if they don't exist
        {
            let mut stmt = conn.prepare("PRAGMA table_info(characters)")?;
            let rows = stmt.query_map([], |row| row.get::<_, String>(1))?;
            let mut has_avatar_img = false;
            let mut has_tags = false;
            let mut has_category_id = false;
            let mut has_tts_engine = false;
            let mut has_tts_voice = false;
            let mut has_tts_speed = false;
            let mut has_tts_pitch = false;
            let mut has_traits = false;
            for name in rows {
                let n = name?;
                if n == "avatar_image" {
                    has_avatar_img = true;
                }
                if n == "tags" {
                    has_tags = true;
                }
                if n == "category_id" {
                    has_category_id = true;
                }
                if n == "tts_engine" {
                    has_tts_engine = true;
                }
                if n == "tts_voice" {
                    has_tts_voice = true;
                }
                if n == "tts_speed" {
                    has_tts_speed = true;
                }
                if n == "tts_pitch" {
                    has_tts_pitch = true;
                }
                if n == "traits" {
                    has_traits = true;
                }
            }
            if !has_avatar_img {
                conn.execute("ALTER TABLE characters ADD COLUMN avatar_image TEXT", [])?;
                println!("[CHAR_DB] Migrated: added avatar_image column");
            }
            if !has_tags {
                conn.execute("ALTER TABLE characters ADD COLUMN tags TEXT", [])?;
                println!("[CHAR_DB] Migrated: added tags column");
            }
            if !has_category_id {
                conn.execute("ALTER TABLE characters ADD COLUMN category_id INTEGER", [])?;
                println!("[CHAR_DB] Migrated: added category_id column");
            }
            if !has_tts_engine {
                conn.execute("ALTER TABLE characters ADD COLUMN tts_engine TEXT", [])?;
                println!("[CHAR_DB] Migrated: added tts_engine column");
            }
            if !has_tts_voice {
                conn.execute("ALTER TABLE characters ADD COLUMN tts_voice TEXT", [])?;
                println!("[CHAR_DB] Migrated: added tts_voice column");
            }
            if !has_tts_speed {
                conn.execute("ALTER TABLE characters ADD COLUMN tts_speed REAL", [])?;
                println!("[CHAR_DB] Migrated: added tts_speed column");
            }
            if !has_tts_pitch {
                conn.execute("ALTER TABLE characters ADD COLUMN tts_pitch REAL", [])?;
                println!("[CHAR_DB] Migrated: added tts_pitch column");
            }
            if !has_traits {
                conn.execute("ALTER TABLE characters ADD COLUMN traits TEXT", [])?;
                println!("[CHAR_DB] Migrated: added traits column");
            }
        }

        let db = Self {
            index_conn: Arc::new(Mutex::new(conn)),
            db_folder,
        };

        // Initialize schema for persona memory store
        use crate::memory::memory_store::PersonaMemoryStore;
        db.initialize_memory_schema()?;

        // Automatically sync native Rust personas into SQLite
        if let Err(e) = db.sync_native_roster() {
            eprintln!("[CHAR_DB_ERROR] Failed to sync native persona roster: {}", e);
        }

        Ok(db)
    }

    pub fn get_connection(&self) -> Arc<Mutex<Connection>> {
        self.index_conn.clone()
    }

    /// Get path to a character's database file
    fn get_char_db_path(&self, character_id: &str) -> PathBuf {
        // Sanitize ID to be filesystem-safe
        let safe_id =
            character_id.replace(|c: char| !c.is_alphanumeric() && c != '-' && c != '_', "_");
        self.db_folder.join(format!("{}.db", safe_id))
    }

    /// Initialize a character's database (sessions, messages, memories)
    fn init_char_db(&self, character_id: &str) -> Result<Connection> {
        let path = self.get_char_db_path(character_id);
        let conn = Connection::open(&path)?;

        // Enable v3.2 pragma configuration
        configure_secure_connection(&conn)?;

        conn.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS sessions (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL DEFAULT 'Default Session',
                last_active TEXT NOT NULL,
                created_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS messages (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                session_id TEXT NOT NULL,
                role TEXT NOT NULL,
                content TEXT NOT NULL,
                created_at TEXT NOT NULL,
                FOREIGN KEY (session_id) REFERENCES sessions(id) ON DELETE CASCADE
            );

            CREATE TABLE IF NOT EXISTS memories (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                content_hash TEXT UNIQUE,
                content TEXT NOT NULL,
                embedding BLOB,
                embedding_hash TEXT,
                vector_version TEXT,
                importance INTEGER DEFAULT 1,
                access_count INTEGER DEFAULT 0,
                last_accessed TEXT,
                version TEXT,
                created_at TEXT NOT NULL
            );
            
            CREATE TABLE IF NOT EXISTS memory_queue (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                session_id TEXT NOT NULL,
                content TEXT NOT NULL,
                priority INTEGER DEFAULT 0,
                status TEXT DEFAULT 'pending', -- pending, processing, completed, failed
                worker_id TEXT,
                lease_until TEXT,
                created_at TEXT NOT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_messages_session ON messages(session_id);
            CREATE INDEX IF NOT EXISTS idx_memqueue_claim ON memory_queue(status, priority DESC, created_at ASC);
            ",
        )?;

        // MIGRATION: Handle adding v3.2 columns to existing memories table
        {
            let mut stmt = conn.prepare("PRAGMA table_info(memories)")?;
            let rows = stmt.query_map([], |row| row.get::<_, String>(1))?;
            let mut has_content_hash = false;
            for name in rows {
                if name? == "content_hash" {
                    has_content_hash = true;
                }
            }
            if !has_content_hash {
                // If it doesn't have content_hash, it's an old v2.1 DB, we will migrate it by adding the columns
                conn.execute_batch(
                    "
                    ALTER TABLE memories ADD COLUMN content_hash TEXT UNIQUE;
                    ALTER TABLE memories ADD COLUMN embedding BLOB;
                    ALTER TABLE memories ADD COLUMN embedding_hash TEXT;
                    ALTER TABLE memories ADD COLUMN vector_version TEXT;
                    ALTER TABLE memories ADD COLUMN access_count INTEGER DEFAULT 0;
                    ALTER TABLE memories ADD COLUMN last_accessed TEXT;
                    ALTER TABLE memories ADD COLUMN version TEXT;
                ",
                )
                .unwrap_or_else(|e| eprintln!("[CHAR_DB] Failed to migrate memories table: {}", e));
            }
        }

        println!("[CHAR_DB] Initialized DB for character: {}", character_id);
        Ok(conn)
    }

    /// Open a character's existing database
    fn open_char_db(&self, character_id: &str) -> Result<Connection> {
        let path = self.get_char_db_path(character_id);
        if !path.exists() {
            return self.init_char_db(character_id);
        }
        let conn = Connection::open(&path)?;
        configure_secure_connection(&conn)?;
        Ok(conn)
    }

    // === Character Management (uses index.db) ===

    pub fn get_all_characters(&self) -> Result<Vec<Character>> {
        let conn = self.index_conn.lock().unwrap();
        let mut stmt = conn.prepare("SELECT id, name, avatar, description, system_prompt, greeting, is_default, avatar_image, tags, category_id, tts_engine, tts_voice, tts_speed, tts_pitch, traits FROM characters ORDER BY is_default DESC, name ASC")?;

        let chars = stmt
            .query_map([], |row| {
                let tags_str: Option<String> = match row.get_ref(8)? {
                    rusqlite::types::ValueRef::Text(s) => Some(String::from_utf8_lossy(s).to_string()),
                    _ => None,
                };
                let tags: Vec<String> = match tags_str {
                    Some(s) => serde_json::from_str(&s).unwrap_or_default(),
                    None => Vec::new(),
                };

                let category_id: Option<String> = match row.get_ref(9)? {
                    rusqlite::types::ValueRef::Text(s) => Some(String::from_utf8_lossy(s).to_string()),
                    rusqlite::types::ValueRef::Integer(i) => Some(i.to_string()),
                    _ => None,
                };

                let tts_speed: Option<f32> = match row.get_ref(12)? {
                    rusqlite::types::ValueRef::Real(f) => Some(f as f32),
                    rusqlite::types::ValueRef::Integer(i) => Some(i as f32),
                    _ => None,
                };

                let tts_pitch: Option<f32> = match row.get_ref(13)? {
                    rusqlite::types::ValueRef::Real(f) => Some(f as f32),
                    rusqlite::types::ValueRef::Integer(i) => Some(i as f32),
                    _ => None,
                };

                Ok(Character {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    avatar: row.get(2)?,
                    description: row.get(3)?,
                    system_prompt: row.get(4)?,
                    greeting: row.get(5)?,
                    is_default: row.get(6)?,
                    avatar_image: row.get(7)?,
                    tags,
                    category_id,
                    tts_engine: row.get(10)?,
                    tts_voice: row.get(11)?,
                    tts_speed,
                    tts_pitch,
                    traits: row.get(14)?,
                })
            })?
            .filter_map(|r| match r {
                Ok(c) => Some(c),
                Err(e) => {
                    eprintln!("[CHAR_DB] Error deserializing character row: {}", e);
                    None
                }
            })
            .collect();
        Ok(chars)
    }

    pub fn get_character(&self, id: &str) -> Result<Option<Character>> {
        let conn = self.index_conn.lock().unwrap();
        let mut stmt = conn.prepare("SELECT id, name, avatar, description, system_prompt, greeting, is_default, avatar_image, tags, category_id, tts_engine, tts_voice, tts_speed, tts_pitch, traits FROM characters WHERE id = ?1")?;

        let mut rows = stmt.query_map(params![id], |row| {
            let tags_str: Option<String> = match row.get_ref(8)? {
                rusqlite::types::ValueRef::Text(s) => Some(String::from_utf8_lossy(s).to_string()),
                _ => None,
            };
            let tags: Vec<String> = match tags_str {
                Some(s) => serde_json::from_str(&s).unwrap_or_default(),
                None => Vec::new(),
            };

            let category_id: Option<String> = match row.get_ref(9)? {
                rusqlite::types::ValueRef::Text(s) => Some(String::from_utf8_lossy(s).to_string()),
                rusqlite::types::ValueRef::Integer(i) => Some(i.to_string()),
                _ => None,
            };

            let tts_speed: Option<f32> = match row.get_ref(12)? {
                rusqlite::types::ValueRef::Real(f) => Some(f as f32),
                rusqlite::types::ValueRef::Integer(i) => Some(i as f32),
                _ => None,
            };

            let tts_pitch: Option<f32> = match row.get_ref(13)? {
                rusqlite::types::ValueRef::Real(f) => Some(f as f32),
                rusqlite::types::ValueRef::Integer(i) => Some(i as f32),
                _ => None,
            };

            Ok(Character {
                id: row.get(0)?,
                name: row.get(1)?,
                avatar: row.get(2)?,
                description: row.get(3)?,
                system_prompt: row.get(4)?,
                greeting: row.get(5)?,
                is_default: row.get(6)?,
                avatar_image: row.get(7)?,
                tags,
                category_id,
                tts_engine: row.get(10)?,
                tts_voice: row.get(11)?,
                tts_speed,
                tts_pitch,
                traits: row.get(14)?,
            })
        })?;

        if let Some(res) = rows.next() {
            Ok(Some(res?))
        } else {
            Ok(None)
        }
    }

    pub fn save_character(&self, c: &Character) -> Result<()> {
        let now = Utc::now().to_rfc3339();

        // Save to index.db
        {
            let tags_json = serde_json::to_string(&c.tags).unwrap_or_else(|_| "[]".to_string());
            let conn = self.index_conn.lock().unwrap();
            conn.execute(
                "INSERT INTO characters (id, name, avatar, description, system_prompt, greeting, is_default, avatar_image, tags, category_id, tts_engine, tts_voice, tts_speed, tts_pitch, traits, created_at, updated_at) 
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)
                 ON CONFLICT(id) DO UPDATE SET 
                    name=excluded.name, 
                    avatar=excluded.avatar, 
                    description=excluded.description, 
                    system_prompt=excluded.system_prompt, 
                    greeting=excluded.greeting,
                    avatar_image=excluded.avatar_image,
                    tags=excluded.tags,
                    category_id=excluded.category_id,
                    tts_engine=excluded.tts_engine,
                    tts_voice=excluded.tts_voice,
                    tts_speed=excluded.tts_speed,
                    tts_pitch=excluded.tts_pitch,
                    traits=excluded.traits,
                    updated_at=excluded.updated_at",
                params![
                    c.id, c.name, c.avatar, c.description, c.system_prompt, c.greeting, c.is_default, c.avatar_image, tags_json, c.category_id,
                    c.tts_engine, c.tts_voice, c.tts_speed, c.tts_pitch, c.traits,
                    now.clone(), now
                ]
            )?;

            // Snapshot version history in persona_versions
            let latest_version: i32 = conn.query_row(
                "SELECT COALESCE(MAX(version_number), 0) FROM persona_versions WHERE persona_id = ?1",
                params![c.id],
                |row| row.get(0)
            ).unwrap_or(0);

            conn.execute(
                "INSERT INTO persona_versions (persona_id, version_number, system_prompt, traits, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    c.id,
                    latest_version + 1,
                    c.system_prompt,
                    c.traits.as_ref().cloned().unwrap_or_else(|| "{}".to_string()),
                    now.clone()
                ]
            ).ok(); // ignore snapshot error to ensure main save works safely
        }

        // Initialize character's database file if it doesn't exist
        let char_db_path = self.get_char_db_path(&c.id);
        if !char_db_path.exists() {
            let _ = self.init_char_db(&c.id)?;
        }

        Ok(())
    }

    pub fn get_persona_versions(&self, persona_id: &str) -> Result<Vec<PersonaVersion>> {
        let conn = self.index_conn.lock().unwrap();
        let mut stmt = conn.prepare("SELECT id, persona_id, version_number, system_prompt, traits, created_at FROM persona_versions WHERE persona_id = ?1 ORDER BY version_number DESC")?;
        let versions = stmt
            .query_map(params![persona_id], |row| {
                Ok(PersonaVersion {
                    id: row.get(0)?,
                    persona_id: row.get(1)?,
                    version_number: row.get(2)?,
                    system_prompt: row.get(3)?,
                    traits: row.get(4)?,
                    created_at: row.get(5)?,
                })
            })?
            .filter_map(|r| r.ok())
            .collect();
        Ok(versions)
    }

    pub fn delete_character(&self, id: &str) -> Result<()> {
        // Delete from index
        {
            let conn = self.index_conn.lock().unwrap();
            conn.execute("DELETE FROM characters WHERE id = ?1", params![id])?;
        }

        // Delete character's database file
        let char_db_path = self.get_char_db_path(id);
        if char_db_path.exists() {
            fs::remove_file(&char_db_path)?;
            println!("[CHAR_DB] Deleted DB file for character: {}", id);
        }

        Ok(())
    }

    // === Session & Messaging (uses per-character DB) ===

    pub fn get_or_create_session(&self, character_id: &str) -> Result<String> {
        let conn = self.open_char_db(character_id)?;

        // Check for existing session
        let existing: Option<String> = conn
            .query_row(
                "SELECT id FROM sessions ORDER BY last_active DESC LIMIT 1",
                [],
                |row| row.get(0),
            )
            .ok();

        if let Some(id) = existing {
            Ok(id)
        } else {
            let new_id = uuid::Uuid::new_v4().to_string();
            let now = Utc::now().to_rfc3339();
            conn.execute(
                "INSERT INTO sessions (id, name, last_active, created_at) VALUES (?1, ?2, ?3, ?4)",
                params![new_id, "Default Session", now.clone(), now],
            )?;
            Ok(new_id)
        }
    }

    /// Get all sessions for a character
    pub fn get_all_sessions(&self, character_id: &str) -> Result<Vec<CharacterSession>> {
        let conn = self.open_char_db(character_id)?;
        let mut stmt = conn.prepare(
            "SELECT id, name, last_active, created_at FROM sessions ORDER BY last_active DESC",
        )?;

        let sessions = stmt
            .query_map([], |row| {
                Ok(CharacterSession {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    last_active: row.get(2)?,
                    created_at: row.get(3)?,
                })
            })?
            .filter_map(|r| r.ok())
            .collect();
        Ok(sessions)
    }

    /// Create a new session for a character
    pub fn create_session(&self, character_id: &str, name: &str) -> Result<String> {
        let conn = self.open_char_db(character_id)?;
        let new_id = uuid::Uuid::new_v4().to_string();
        let now = Utc::now().to_rfc3339();
        conn.execute(
            "INSERT INTO sessions (id, name, last_active, created_at) VALUES (?1, ?2, ?3, ?4)",
            params![new_id, name, now.clone(), now],
        )?;
        println!(
            "[CHAR_DB] Created session '{}' for character: {}",
            name, character_id
        );
        Ok(new_id)
    }

    /// Delete a session and its messages
    pub fn delete_session(&self, character_id: &str, session_id: &str) -> Result<()> {
        let conn = self.open_char_db(character_id)?;

        // 1. Query all user messages in this session before deleting them
        let mut user_messages = Vec::new();
        if let Ok(mut stmt) =
            conn.prepare("SELECT content FROM messages WHERE session_id = ?1 AND role = 'user'")
        {
            if let Ok(mut rows) = stmt.query(params![session_id]) {
                while let Ok(Some(row)) = rows.next() {
                    if let Ok(content) = row.get::<_, String>(0) {
                        user_messages.push(content);
                    }
                }
            }
        }

        // 2. Delete corresponding memories from index.db (persona_memories) and local memories table
        {
            let index_conn = self.get_connection();
            let index_lock = index_conn.lock().unwrap();
            for user_content in user_messages {
                let clean_prompt = {
                    let trimmed = user_content.trim();
                    if trimmed.starts_with("[System Context:") {
                        if let Some(pos) = trimmed.find("]\n\n") {
                            trimmed[pos + 3..].trim().to_string()
                        } else if let Some(pos) = trimmed.find("]") {
                            trimmed[pos + 1..].trim().to_string()
                        } else {
                            trimmed.to_string()
                        }
                    } else {
                        trimmed.to_string()
                    }
                };
                let sanitized = clean_prompt.trim().to_string();
                if !sanitized.is_empty() {
                    // Delete from index.db persona_memories
                    let _ = index_lock.execute(
                        "DELETE FROM persona_memories WHERE persona_id = ?1 AND (content = ?2 OR ?2 LIKE '%' || content || '%')",
                        params![character_id, sanitized],
                    );
                    // Delete from local memories table
                    let _ = conn.execute(
                        "DELETE FROM memories WHERE content LIKE '%' || ?1 || '%'",
                        params![sanitized],
                    );
                }
            }
        }

        // 3. Delete messages first, then session
        conn.execute(
            "DELETE FROM messages WHERE session_id = ?1",
            params![session_id],
        )?;
        conn.execute("DELETE FROM sessions WHERE id = ?1", params![session_id])?;
        // VACUUM to reclaim disk space
        conn.execute("VACUUM", [])?;
        println!("[CHAR_DB] Permanently deleted session: {}", session_id);
        Ok(())
    }

    /// Delete ALL sessions and messages for a character (removes the DB file)
    pub fn delete_all_sessions(&self, character_id: &str) -> Result<()> {
        let db_path = self.get_char_db_path(character_id);

        // Delete the physical database file
        if db_path.exists() {
            std::fs::remove_file(&db_path)?;
            println!("[CHAR_DB] Deleted database file: {:?}", db_path);
        }

        // Also delete any WAL/SHM files
        let wal_path = db_path.with_extension("db-wal");
        let shm_path = db_path.with_extension("db-shm");
        let _ = std::fs::remove_file(&wal_path);
        let _ = std::fs::remove_file(&shm_path);

        // Delete all memories for this character from index.db (persona_memories)
        {
            let index_conn = self.get_connection();
            let index_lock = index_conn.lock().unwrap();
            let _ = index_lock.execute(
                "DELETE FROM persona_memories WHERE persona_id = ?1",
                params![character_id],
            );
        }

        println!(
            "[CHAR_DB] All sessions permanently deleted for character: {}",
            character_id
        );
        Ok(())
    }

    /// Delete a single message pair (user message and subsequent assistant response) and corresponding memories
    pub fn delete_message_pair(
        &self,
        character_id: &str,
        session_id: &str,
        user_content: &str,
    ) -> Result<()> {
        let conn = self.open_char_db(character_id)?;

        // 1. Find the ID of the user message we are deleting.
        // We order by id DESC to get the latest one (if there are duplicates).
        let user_id: Option<i64> = conn.query_row(
            "SELECT id FROM messages WHERE session_id = ?1 AND role = 'user' AND (content = ?2 OR content LIKE '%' || ?2) ORDER BY id DESC LIMIT 1",
            params![session_id, user_content],
            |row| row.get(0)
        ).ok();

        if let Some(uid) = user_id {
            // 2. Find the ID of the assistant message immediately following this user message in the session.
            let assistant_id: Option<i64> = conn.query_row(
                "SELECT id FROM messages WHERE session_id = ?1 AND id > ?2 AND role = 'assistant' ORDER BY id ASC LIMIT 1",
                params![session_id, uid],
                |row| row.get(0)
            ).ok();

            // 3. Delete corresponding memories from index.db (persona_memories) and local memories
            {
                let index_conn = self.get_connection();
                let index_lock = index_conn.lock().unwrap();

                let clean_prompt = {
                    let trimmed = user_content.trim();
                    if trimmed.starts_with("[System Context:") {
                        if let Some(pos) = trimmed.find("]\n\n") {
                            trimmed[pos + 3..].trim().to_string()
                        } else if let Some(pos) = trimmed.find("]") {
                            trimmed[pos + 1..].trim().to_string()
                        } else {
                            trimmed.to_string()
                        }
                    } else {
                        trimmed.to_string()
                    }
                };
                let sanitized = clean_prompt.trim().to_string();

                if !sanitized.is_empty() {
                    // Delete from persona_memories
                    let _ = index_lock.execute(
                        "DELETE FROM persona_memories WHERE persona_id = ?1 AND (content = ?2 OR ?2 LIKE '%' || content || '%')",
                        params![character_id, sanitized],
                    );
                    // Delete from memories in character-specific db
                    let _ = conn.execute(
                        "DELETE FROM memories WHERE content LIKE '%' || ?1 || '%'",
                        params![sanitized],
                    );
                }
            }

            // 4. Delete the user message
            conn.execute("DELETE FROM messages WHERE id = ?1", params![uid])?;

            // 5. Delete the assistant message if found
            if let Some(aid) = assistant_id {
                conn.execute("DELETE FROM messages WHERE id = ?1", params![aid])?;
            }
        }

        Ok(())
    }

    /// Rename a session
    pub fn rename_session(
        &self,
        character_id: &str,
        session_id: &str,
        new_name: &str,
    ) -> Result<()> {
        let conn = self.open_char_db(character_id)?;
        conn.execute(
            "UPDATE sessions SET name = ?1 WHERE id = ?2",
            params![new_name, session_id],
        )?;
        println!("[CHAR_DB] Renamed session {} to: {}", session_id, new_name);
        Ok(())
    }

    pub fn add_message(
        &self,
        character_id: &str,
        session_id: &str,
        role: &str,
        content: &str,
    ) -> Result<()> {
        let conn = self.open_char_db(character_id)?;
        let now = Utc::now().to_rfc3339();
        conn.execute(
            "INSERT INTO messages (session_id, role, content, created_at) VALUES (?1, ?2, ?3, ?4)",
            params![session_id, role, content, now],
        )?;
        Ok(())
    }

    pub fn get_messages(
        &self,
        character_id: &str,
        session_id: &str,
    ) -> Result<Vec<CharacterMessage>> {
        let conn = self.open_char_db(character_id)?;
        let mut stmt = conn.prepare(
            "SELECT role, content, created_at FROM messages WHERE session_id = ?1 ORDER BY id ASC",
        )?;

        let msgs = stmt
            .query_map(params![session_id], |row| {
                Ok(CharacterMessage {
                    role: row.get(0)?,
                    content: row.get(1)?,
                    created_at: row.get(2)?,
                })
            })?
            .filter_map(|r| r.ok())
            .collect();
        Ok(msgs)
    }

    // === Memory System (uses per-character DB) ===

    pub fn add_memory(&self, character_id: &str, content: &str, importance: i32) -> Result<()> {
        let conn = self.open_char_db(character_id)?;
        let now = Utc::now().to_rfc3339();

        // V3.2 Strict Idempotency & Vector Version
        use sha2::{Digest, Sha256};
        let mut hasher = Sha256::new();
        hasher.update(content.as_bytes());
        let content_hash = format!("{:x}", hasher.finalize());
        let vector_version = "v3.2_model_1"; // Pinned version for active model

        conn.execute(
            "INSERT INTO memories (content_hash, content, importance, vector_version, created_at) 
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(content_hash) DO UPDATE SET 
                importance=MAX(importance, excluded.importance),
                version='merged'",
            params![content_hash, content, importance, vector_version, now],
        )?;
        Ok(())
    }

    pub fn get_relevant_memories(
        &self,
        character_id: &str,
        _query: &str,
        limit: usize,
    ) -> Result<Vec<String>> {
        let conn = self.open_char_db(character_id)?;
        let active_vector_version = "v3.2_model_1";

        // V3.2 Vector Version drift protection filter
        let mut stmt = conn.prepare(
            "SELECT content FROM memories 
             WHERE vector_version = ?1 OR vector_version IS NULL
             ORDER BY importance DESC, created_at DESC LIMIT ?2",
        )?;
        let memories = stmt
            .query_map(params![active_vector_version, limit as i64], |row| {
                row.get(0)
            })?
            .filter_map(|r| r.ok())
            .collect();
        Ok(memories)
    }

    /// V3.2 Graceful Shutdown: Release all active leases held by this worker
    /// Prevents jobs from stalling until timeout if worker exits cleanly
    pub fn release_all_leases(&self, character_id: &str, worker_id: &str) -> Result<()> {
        let conn = self.open_char_db(character_id)?;
        conn.execute(
            "UPDATE memory_queue 
              SET status = 'pending', worker_id = NULL, lease_until = NULL 
              WHERE worker_id = ?1 AND status = 'processing'",
            params![worker_id],
        )?;
        Ok(())
    }

    // === V3.2 Memory Queue System ===

    pub fn push_memory_job(
        &self,
        character_id: &str,
        session_id: &str,
        content: &str,
        priority: i32,
    ) -> Result<()> {
        let conn = self.open_char_db(character_id)?;
        let now = Utc::now().to_rfc3339();
        conn.execute(
            "INSERT INTO memory_queue (session_id, content, priority, created_at) VALUES (?1, ?2, ?3, ?4)",
            params![session_id, content, priority, now],
        )?;
        Ok(())
    }

    pub fn claim_memory_job(
        &self,
        character_id: &str,
        worker_id: &str,
        max_jobs_per_worker: i32,
    ) -> Result<Option<MemoryQueueJob>> {
        let conn = self.open_char_db(character_id)?;

        // V3.2 SRE Check: Prevent worker monopolization
        let processing_count: i32 = conn.query_row(
            "SELECT count(*) FROM memory_queue WHERE worker_id = ?1 AND status = 'processing'",
            params![worker_id],
            |row| row.get(0),
        )?;

        if processing_count >= max_jobs_per_worker {
            return Ok(None); // Worker is completely saturated, force backpressure
        }

        // Use v3.2 safe atomic claim: UPDATE ... RETURNING *
        let lease_until = (Utc::now() + Duration::seconds(120)).to_rfc3339(); // 120s max lease limit
        let sql = "
            UPDATE memory_queue
            SET status = 'processing',
                lease_until = ?1,
                worker_id = ?2
            WHERE id = (
                SELECT id FROM memory_queue
                WHERE status = 'pending'
                   OR (status = 'processing' AND lease_until < ?3)
                ORDER BY priority DESC, created_at ASC
                LIMIT 1
            )
            RETURNING id, session_id, content, priority, status, worker_id, lease_until, created_at;
        ";

        let now = Utc::now().to_rfc3339();
        let mut stmt = conn.prepare(sql)?;
        let mut jobs = stmt.query_map(params![lease_until, worker_id, now], |row| {
            Ok(MemoryQueueJob {
                id: row.get(0)?,
                session_id: row.get(1)?,
                content: row.get(2)?,
                priority: row.get(3)?,
                status: row.get(4)?,
                worker_id: row.get(5)?,
                lease_until: row.get(6)?,
                created_at: row.get(7)?,
            })
        })?;

        if let Some(job_res) = jobs.next() {
            Ok(Some(job_res?))
        } else {
            Ok(None)
        }
    }

    pub fn complete_memory_job(&self, character_id: &str, job_id: i64, status: &str) -> Result<()> {
        let conn = self.open_char_db(character_id)?;
        // status typically 'completed' or 'failed'
        conn.execute(
            "UPDATE memory_queue SET status = ?1 WHERE id = ?2",
            params![status, job_id],
        )?;
        Ok(())
    }

    pub fn sweep_expired_leases(&self, character_id: &str) -> Result<usize> {
        let conn = self.open_char_db(character_id)?;
        let now = Utc::now().to_rfc3339();
        let count = conn.execute(
            "UPDATE memory_queue SET status = 'pending', worker_id = NULL WHERE status = 'processing' AND lease_until < ?1",
            params![now],
        )?;
        Ok(count)
    }

    // === Self Healing ===

    pub fn verify_integrity(&self) -> Result<String> {
        let conn = self.index_conn.lock().unwrap();
        let integrity: String = conn.query_row("PRAGMA integrity_check", [], |row| row.get(0))?;
        if integrity != "ok" {
            return Ok(format!("Index DB integrity check failed: {}", integrity));
        }
        Ok("Database Integrity OK".to_string())
    }

    // === App Meta (Metadata Table) ===

    pub fn get_app_meta(&self, key: &str) -> Result<Option<String>> {
        let conn = self.index_conn.lock().unwrap();
        let val: Option<String> = conn
            .query_row(
                "SELECT value FROM app_meta WHERE key = ?1",
                params![key],
                |row| row.get(0),
            )
            .ok();
        Ok(val)
    }

    pub fn set_app_meta(&self, key: &str, value: &str) -> Result<()> {
        let conn = self.index_conn.lock().unwrap();
        conn.execute(
            "INSERT INTO app_meta (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    /// Atomic synchronization of native Rust default personas into SQLite
    pub fn sync_native_roster(&self) -> Result<()> {
        let current_version = self
            .get_app_meta("NATIVE_ROSTER_VERSION")?
            .unwrap_or_else(|| "0.0".to_string());
        let target_version = crate::persona_roster::ROSTER_VERSION;

        if current_version == target_version {
            return Ok(());
        }

        println!(
            "[CHAR_DB] Synchronizing native persona roster: v{} -> v{}",
            current_version, target_version
        );

        let default_personas = crate::persona_roster::get_default_personas();
        let mut conn_lock = self.index_conn.lock().unwrap();
        let tx = conn_lock.transaction()?;

        // Clean out previous default characters so persona_roster.rs is the exact, plug-and-play source of truth
        tx.execute("DELETE FROM characters WHERE is_default = 1", [])?;

        for c in default_personas {
            let tags_json = serde_json::to_string(&c.tags).unwrap_or_else(|_| "[]".to_string());
            let now = Utc::now().to_rfc3339();

            let query = "INSERT INTO characters (
                id, name, avatar, description, system_prompt, greeting,
                is_default, avatar_image, tags, category_id,
                tts_engine, tts_voice, tts_speed, tts_pitch, traits,
                created_at, updated_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)
            ON CONFLICT(id) DO UPDATE SET
                name = excluded.name,
                avatar = excluded.avatar,
                description = excluded.description,
                system_prompt = excluded.system_prompt,
                greeting = excluded.greeting,
                is_default = excluded.is_default,
                avatar_image = excluded.avatar_image,
                tags = excluded.tags,
                category_id = excluded.category_id,
                tts_engine = excluded.tts_engine,
                tts_voice = excluded.tts_voice,
                tts_speed = excluded.tts_speed,
                tts_pitch = excluded.tts_pitch,
                traits = excluded.traits,
                updated_at = excluded.updated_at";

            tx.execute(
                query,
                params![
                    c.id,
                    c.name,
                    c.avatar,
                    c.description,
                    c.system_prompt,
                    c.greeting,
                    c.is_default,
                    c.avatar_image,
                    tags_json,
                    c.category_id,
                    c.tts_engine,
                    c.tts_voice,
                    c.tts_speed,
                    c.tts_pitch,
                    c.traits,
                    now.clone(),
                    now
                ],
            )?;
        }

        // Update version record
        tx.execute(
            "INSERT INTO app_meta (key, value) VALUES ('NATIVE_ROSTER_VERSION', ?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            params![target_version],
        )?;

        tx.commit()?;
        println!("[CHAR_DB] Native persona roster sync complete (v{}).", target_version);

        Ok(())
    }
}

// Thread safety
unsafe impl Send for CharacterDatabase {}
unsafe impl Sync for CharacterDatabase {}
