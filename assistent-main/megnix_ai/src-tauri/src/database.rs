use crate::backend::Message;
use anyhow::Result;
use chrono::Utc;
use rusqlite::{params, Connection};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

#[derive(Clone)]
pub struct Database {
    pub conn: Arc<Mutex<Connection>>,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct DeletedPairInfo {
    pub user_id: Option<i64>,
    pub assistant_id: Option<i64>,
    pub user_content: String,
    pub assistant_content: String,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ScheduledTask {
    pub id: String,
    pub title: String,
    pub description: Option<String>,
    pub scheduled_time: String,
    pub priority: String, // "low", "medium", "high", "critical"
    pub situation: Option<String>,
    pub status: String, // "pending", "triggered", "in_progress", "completed", "cancelled", "postponed", "preponed"
    pub created_by: String, // "user", "ai"
    pub created_at: String,
    pub triggered_at: Option<String>,
    #[serde(default = "default_recurrence")]
    pub recurrence: String, // "none", "hourly", "every_2h", "every_6h", "every_12h", "daily", "weekly", or "custom_minutes:N"
    pub original_time: Option<String>,
    #[serde(default)]
    pub rescheduled_count: i64,
    pub last_run_at: Option<String>,
}

fn default_recurrence() -> String {
    "none".to_string()
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ScheduledTaskHistory {
    pub id: String,
    pub task_id: String,
    pub task_title: String,
    pub run_at: String,
    pub status: String, // "success", "failed", "postponed", "preponed", "in_progress"
    pub report: Option<String>,
    pub created_at: String,
}


impl Database {
    pub fn memory() -> Self {
        let conn = Connection::open_in_memory().expect("In-memory SQLite connection failed");
        let _ = conn.execute_batch("PRAGMA busy_timeout = 5000;");
        let _ = conn.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS sessions (
                id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL,
                current_model TEXT DEFAULT '',
                root_folder TEXT,
                current_goal TEXT,
                notes TEXT,
                variables TEXT,
                context_memory TEXT,
                template_name TEXT
            );
            
            CREATE TABLE IF NOT EXISTS messages (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                session_id TEXT NOT NULL,
                role TEXT NOT NULL,
                content TEXT NOT NULL,
                created_at TEXT NOT NULL,
                FOREIGN KEY (session_id) REFERENCES sessions(id) ON DELETE CASCADE
            );

            CREATE TABLE IF NOT EXISTS scheduled_tasks (
                id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                description TEXT,
                scheduled_time TEXT NOT NULL,
                priority TEXT NOT NULL DEFAULT 'medium',
                situation TEXT,
                status TEXT NOT NULL DEFAULT 'pending',
                created_by TEXT NOT NULL DEFAULT 'user',
                created_at TEXT NOT NULL,
                triggered_at TEXT,
                recurrence TEXT NOT NULL DEFAULT 'none',
                original_time TEXT,
                rescheduled_count INTEGER NOT NULL DEFAULT 0,
                last_run_at TEXT
            );
            CREATE INDEX IF NOT EXISTS idx_mem_scheduled_tasks_time ON scheduled_tasks(scheduled_time);
            CREATE INDEX IF NOT EXISTS idx_mem_scheduled_tasks_status ON scheduled_tasks(status);

            CREATE TABLE IF NOT EXISTS scheduled_task_history (
                id TEXT PRIMARY KEY,
                task_id TEXT NOT NULL,
                task_title TEXT NOT NULL,
                run_at TEXT NOT NULL,
                status TEXT NOT NULL,
                report TEXT,
                created_at TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_mem_task_history_task_id ON scheduled_task_history(task_id);
            ",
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
                    "[DB_OPEN_WARN] Failed to open disk database ({}). Using memory fallback.",
                    e
                );
                Self::memory()
            }
        }
    }

    pub fn new() -> Result<Self> {
        let path = get_db_path();
        let conn = Connection::open(&path)?;
        let _ = conn.execute_batch("PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL; PRAGMA busy_timeout = 5000;");

        // Create tables
        conn.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS sessions (
                id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL,
                current_model TEXT DEFAULT '',
                root_folder TEXT,
                current_goal TEXT,
                notes TEXT,
                variables TEXT,
                context_memory TEXT,
                template_name TEXT
            );
            
            CREATE TABLE IF NOT EXISTS messages (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                session_id TEXT NOT NULL,
                role TEXT NOT NULL,
                content TEXT NOT NULL,
                created_at TEXT NOT NULL,
                FOREIGN KEY (session_id) REFERENCES sessions(id) ON DELETE CASCADE
            );

            CREATE TABLE IF NOT EXISTS memory_store (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );
            
            CREATE TABLE IF NOT EXISTS kg_entities (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                type TEXT NOT NULL,
                description TEXT,
                origin_session_id TEXT,
                FOREIGN KEY (origin_session_id) REFERENCES sessions(id) ON DELETE SET NULL
            );

            CREATE TABLE IF NOT EXISTS kg_relationships (
                source TEXT NOT NULL,
                target TEXT NOT NULL,
                type TEXT NOT NULL,
                weight REAL DEFAULT 1.0,
                origin_session_id TEXT,
                PRIMARY KEY (source, target, type),
                FOREIGN KEY (source) REFERENCES kg_entities(id) ON DELETE CASCADE,
                FOREIGN KEY (target) REFERENCES kg_entities(id) ON DELETE CASCADE,
                FOREIGN KEY (origin_session_id) REFERENCES sessions(id) ON DELETE SET NULL
            );

            CREATE INDEX IF NOT EXISTS idx_messages_session ON messages(session_id);
            CREATE INDEX IF NOT EXISTS idx_messages_content ON messages(content);

            CREATE TABLE IF NOT EXISTS message_revisions (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                message_id INTEGER NOT NULL,
                revision_number INTEGER NOT NULL,
                content TEXT NOT NULL,
                timestamp TEXT NOT NULL,
                FOREIGN KEY (message_id) REFERENCES messages(id) ON DELETE CASCADE
            );

            CREATE TABLE IF NOT EXISTS session_resources (
                id TEXT PRIMARY KEY,
                session_id TEXT NOT NULL,
                resource_type TEXT NOT NULL,
                resource_path TEXT NOT NULL,
                alias TEXT,
                FOREIGN KEY(session_id) REFERENCES sessions(id) ON DELETE CASCADE
            );

            CREATE TABLE IF NOT EXISTS agent_tasks (
                task_id TEXT PRIMARY KEY,
                goal TEXT NOT NULL,
                current_objective TEXT,
                version INTEGER NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS agent_observations (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                task_id TEXT NOT NULL,
                source_step INTEGER NOT NULL,
                action_id TEXT NOT NULL,
                kind TEXT NOT NULL,
                source TEXT NOT NULL,
                content TEXT NOT NULL,
                timestamp INTEGER NOT NULL,
                evidence_status TEXT DEFAULT 'Active',
                FOREIGN KEY(task_id) REFERENCES agent_tasks(task_id) ON DELETE CASCADE
            );

            CREATE TABLE IF NOT EXISTS agent_execution_ledger (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                task_id TEXT NOT NULL,
                sequence INTEGER NOT NULL,
                step INTEGER NOT NULL,
                action_id TEXT NOT NULL,
                action_name TEXT NOT NULL,
                args TEXT NOT NULL,
                status TEXT NOT NULL,
                result_summary TEXT NOT NULL,
                timestamp INTEGER NOT NULL,
                FOREIGN KEY(task_id) REFERENCES agent_tasks(task_id) ON DELETE CASCADE
            );


            CREATE TABLE IF NOT EXISTS session_rollups (
                id TEXT PRIMARY KEY,
                session_id TEXT NOT NULL,
                start_turn_index INTEGER NOT NULL,
                end_turn_index INTEGER NOT NULL,
                user_goal TEXT NOT NULL,
                summary_text TEXT NOT NULL,
                created_at TEXT NOT NULL,
                FOREIGN KEY(session_id) REFERENCES sessions(id) ON DELETE CASCADE
            );

            CREATE INDEX IF NOT EXISTS idx_session_rollups_session ON session_rollups(session_id);

            CREATE TABLE IF NOT EXISTS session_widgets (
                id TEXT PRIMARY KEY,
                session_id TEXT NOT NULL,
                name TEXT NOT NULL,
                manifest TEXT NOT NULL,
                is_pinned INTEGER DEFAULT 1,
                FOREIGN KEY(session_id) REFERENCES sessions(id) ON DELETE CASCADE
            );

            CREATE TABLE IF NOT EXISTS session_timeline (
                id TEXT PRIMARY KEY,
                session_id TEXT NOT NULL,
                timestamp TEXT NOT NULL,
                event_type TEXT NOT NULL,
                description TEXT NOT NULL,
                metadata TEXT,
                FOREIGN KEY(session_id) REFERENCES sessions(id) ON DELETE CASCADE
            );

            CREATE TABLE IF NOT EXISTS session_tasks (
                id TEXT PRIMARY KEY,
                session_id TEXT NOT NULL,
                parent_id TEXT,
                title TEXT NOT NULL,
                description TEXT,
                capability_id TEXT NOT NULL,
                input_args TEXT,
                dependencies TEXT,
                status TEXT NOT NULL,
                error_msg TEXT,
                sequence_order INTEGER,
                FOREIGN KEY(session_id) REFERENCES sessions(id) ON DELETE CASCADE
            );

            CREATE TABLE IF NOT EXISTS scheduled_tasks (
                id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                description TEXT,
                scheduled_time TEXT NOT NULL,
                priority TEXT NOT NULL DEFAULT 'medium',
                situation TEXT,
                status TEXT NOT NULL DEFAULT 'pending',
                created_by TEXT NOT NULL DEFAULT 'user',
                created_at TEXT NOT NULL,
                triggered_at TEXT,
                recurrence TEXT NOT NULL DEFAULT 'none',
                original_time TEXT,
                rescheduled_count INTEGER NOT NULL DEFAULT 0,
                last_run_at TEXT
            );

            CREATE INDEX IF NOT EXISTS idx_scheduled_tasks_time ON scheduled_tasks(scheduled_time);
            CREATE INDEX IF NOT EXISTS idx_scheduled_tasks_status ON scheduled_tasks(status);

            CREATE TABLE IF NOT EXISTS scheduled_task_history (
                id TEXT PRIMARY KEY,
                task_id TEXT NOT NULL,
                task_title TEXT NOT NULL,
                run_at TEXT NOT NULL,
                status TEXT NOT NULL,
                report TEXT,
                created_at TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_task_history_task_id ON scheduled_task_history(task_id);
            ",
        )?;

        // Auto-migration: add recurrence, original_time, rescheduled_count, last_run_at to scheduled_tasks
        let _ = conn.execute("ALTER TABLE scheduled_tasks ADD COLUMN recurrence TEXT NOT NULL DEFAULT 'none'", []);
        let _ = conn.execute("ALTER TABLE scheduled_tasks ADD COLUMN original_time TEXT", []);
        let _ = conn.execute("ALTER TABLE scheduled_tasks ADD COLUMN rescheduled_count INTEGER NOT NULL DEFAULT 0", []);
        let _ = conn.execute("ALTER TABLE scheduled_tasks ADD COLUMN last_run_at TEXT", []);


        // Auto-migration: add completion_status to messages table if it doesn't exist
        let _ = conn.execute(
            "ALTER TABLE messages ADD COLUMN completion_status TEXT DEFAULT 'completed'",
            [],
        );

        // Auto-migration v6: add evidence_status to agent_observations table if it doesn't exist
        let _ = conn.execute(
            "ALTER TABLE agent_observations ADD COLUMN evidence_status TEXT DEFAULT 'Active'",
            [],
        );

        // Auto-migration v7: add agent_decisions table for cross-restart DecisionGraph persistence
        let _ = conn.execute(
            "CREATE TABLE IF NOT EXISTS agent_decisions (
                decision_id TEXT PRIMARY KEY,
                parent_decision_id TEXT,
                topic TEXT NOT NULL,
                selection_rationale TEXT NOT NULL,
                selected_choice TEXT NOT NULL,
                status TEXT NOT NULL,
                step INTEGER NOT NULL,
                created_at TEXT NOT NULL
            )",
            [],
        );

        // Auto-migration: add images column to messages table if it doesn't exist
        let _ = conn.execute("ALTER TABLE messages ADD COLUMN images TEXT", []);

        // Auto-migration: add Work Session columns to sessions table if they don't exist
        let _ = conn.execute("ALTER TABLE sessions ADD COLUMN root_folder TEXT", []);
        let _ = conn.execute("ALTER TABLE sessions ADD COLUMN current_goal TEXT", []);
        let _ = conn.execute("ALTER TABLE sessions ADD COLUMN notes TEXT", []);
        let _ = conn.execute("ALTER TABLE sessions ADD COLUMN variables TEXT", []);
        let _ = conn.execute("ALTER TABLE sessions ADD COLUMN context_memory TEXT", []);
        let _ = conn.execute("ALTER TABLE sessions ADD COLUMN template_name TEXT", []);

        // Auto-migration: create workspaces table
        let _ = conn.execute(
            "CREATE TABLE IF NOT EXISTS workspaces (
                id TEXT PRIMARY KEY,
                path TEXT UNIQUE NOT NULL,
                name TEXT NOT NULL,
                git_root TEXT,
                last_opened TEXT NOT NULL,
                trusted INTEGER DEFAULT 0
            )",
            [],
        );

        // Auto-migration: add workspace_id to sessions table
        let _ = conn.execute(
            "ALTER TABLE sessions ADD COLUMN workspace_id TEXT REFERENCES workspaces(id) ON DELETE SET NULL",
            [],
        );

        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    /// Execute a closure with a reference to the underlying connection
    pub fn with_conn<F, R>(&self, f: F) -> R
    where
        F: FnOnce(&Connection) -> R,
    {
        let conn = self.conn.lock().unwrap();
        f(&conn)
    }

    pub fn get_last_canonical_state(&self) -> Result<Option<crate::agent::CanonicalAgentState>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT task_id, goal, current_objective, version FROM agent_tasks ORDER BY updated_at DESC LIMIT 1",
        )?;
        let mut rows = stmt.query([])?;
        if let Some(row) = rows.next()? {
            let task_id: String = row.get(0)?;
            let goal: String = row.get(1)?;
            let current_obj: String = row.get(2)?;
            let version: u64 = row.get(3)?;

            let mut state = crate::agent::CanonicalAgentState::new(&task_id, &goal);
            state.task.current_objective = current_obj;
            state.version = version;

            // Load execution ledger steps into task.plan
            if let Ok(mut ledger_stmt) = conn.prepare(
                "SELECT action_name, status FROM agent_execution_ledger WHERE task_id = ?1 ORDER BY sequence ASC",
            ) {
                if let Ok(mut ledger_rows) = ledger_stmt.query(params![task_id]) {
                    let mut step_idx = 1;
                    while let Ok(Some(l_row)) = ledger_rows.next() {
                        let action_name: String = l_row.get(0).unwrap_or_default();
                        let status_str: String = l_row.get(1).unwrap_or_default();
                        let status = if status_str == "success" || status_str == "completed" {
                            crate::agent::StepStatus::Completed
                        } else {
                            crate::agent::StepStatus::Failed
                        };
                        state.task.plan.push(crate::agent::TaskStep {
                            step_id: format!("step-{}", step_idx),
                            objective: action_name,
                            status,
                        });
                        step_idx += 1;
                    }
                }
            }

            Ok(Some(state))
        } else {
            Ok(None)
        }
    }

    pub fn save_canonical_state(&self, state: &crate::agent::CanonicalAgentState) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let now = Utc::now().to_rfc3339();

        // 1. Upsert the task header
        conn.execute(
            "INSERT INTO agent_tasks (task_id, goal, current_objective, version, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(task_id) DO UPDATE SET
             current_objective = excluded.current_objective,
             version = excluded.version,
             updated_at = excluded.updated_at",
            params![
                state.task.task_id,
                state.task.goal,
                state.task.current_objective,
                state.version,
                now
            ],
        )?;

        // 2. Persist execution ledger entries so the Curator background worker can read them
        //    back via get_last_canonical_state() and build skill synthesis prompts.
        //    Uses INSERT OR IGNORE (idempotent) because the table PK is autoincrement
        //    and there is no unique constraint on (task_id, sequence).
        //    First clear existing entries for this task to keep the ledger current.
        conn.execute(
            "DELETE FROM agent_execution_ledger WHERE task_id = ?1",
            params![state.task.task_id],
        )?;
        for entry in &state.ledger.entries {
            let status = if entry.status == "success" {
                "success"
            } else {
                "failed"
            };
            conn.execute(
                "INSERT INTO agent_execution_ledger
                    (task_id, sequence, step, action_id, action_name, args, status, result_summary, timestamp)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    state.task.task_id,
                    entry.sequence as i64,
                    entry.step as i64,
                    entry.action_id,
                    entry.action_name,
                    entry.args.to_string(),
                    status,
                    entry.result_summary,
                    entry.timestamp as i64
                ],
            )?;
        }

        Ok(())
    }

    pub fn save_session_rollup(
        &self,
        rollup: &crate::agent::session_rollup::SessionRollup,
    ) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let now = Utc::now().to_rfc3339();
        conn.execute(
            "INSERT INTO session_rollups (id, session_id, start_turn_index, end_turn_index, user_goal, summary_text, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(id) DO UPDATE SET
             summary_text = excluded.summary_text,
             created_at = excluded.created_at",
            params![
                rollup.id,
                rollup.session_id,
                rollup.start_turn_index as i64,
                rollup.end_turn_index as i64,
                rollup.user_goal,
                rollup.summary_text,
                now
            ],
        )?;
        Ok(())
    }

    pub fn get_session_rollups(
        &self,
        session_id: &str,
    ) -> Result<Vec<crate::agent::session_rollup::SessionRollup>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, session_id, start_turn_index, end_turn_index, user_goal, summary_text, created_at
             FROM session_rollups
             WHERE session_id = ?1
             ORDER BY start_turn_index ASC",
        )?;
        let rows = stmt.query_map(params![session_id], |row| {
            Ok(crate::agent::session_rollup::SessionRollup {
                id: row.get(0)?,
                session_id: row.get(1)?,
                start_turn_index: row.get::<_, i64>(2)? as usize,
                end_turn_index: row.get::<_, i64>(3)? as usize,
                user_goal: row.get(4)?,
                summary_text: row.get(5)?,
                created_at: row.get(6)?,
            })
        })?;
        let mut rollups = Vec::new();
        for r in rows {
            rollups.push(r?);
        }
        Ok(rollups)
    }

    // Session operations
    pub fn create_session(&self, id: &str, title: &str) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO sessions (id, title, created_at, updated_at) VALUES (?1, ?2, ?3, ?4)",
            params![id, title, now, now],
        )?;
        Ok(())
    }

    pub fn update_session_title(&self, id: &str, title: &str) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE sessions SET title = ?1, updated_at = ?2 WHERE id = ?3",
            params![title, now, id],
        )?;
        Ok(())
    }

    pub fn update_session_model(&self, id: &str, model: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE sessions SET current_model = ?1 WHERE id = ?2",
            params![model, id],
        )?;
        Ok(())
    }

    pub fn delete_session(&self, id: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();

        // 1. Surgical Cleanup of Knowledge Graph
        // Delete relationships that originated from this session
        conn.execute(
            "DELETE FROM kg_relationships WHERE origin_session_id = ?1",
            params![id],
        )?;
        // Delete entities that originated from this session
        conn.execute(
            "DELETE FROM kg_entities WHERE origin_session_id = ?1",
            params![id],
        )?;

        // 2. Delete standard messages and the session
        conn.execute("DELETE FROM messages WHERE session_id = ?1", params![id])?;
        conn.execute("DELETE FROM sessions WHERE id = ?1", params![id])?;

        // 3. Clear long-term semantic memory from RAG vector store
        if let Ok(guard) = crate::rag_engine::RAG_ENGINE.lock() {
            if let Some(engine) = &*guard {
                let source_id = format!("session_{}", id);
                let _ = engine.vector_store.delete_source(&source_id);
            }
        }

        // Cleanup session scratch folder if needed
        let scratch_dir = crate::workspace::get_session_scratch_dir(id);
        if scratch_dir.exists() && scratch_dir.ends_with(id) {
            let _ = std::fs::remove_dir_all(scratch_dir);
        }

        Ok(())
    }

    /// Delete ALL sessions and messages permanently
    pub fn delete_all_sessions(&self) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM messages", [])?;
        conn.execute("DELETE FROM sessions", [])?;
        // VACUUM to actually reclaim disk space
        conn.execute("VACUUM", [])?;

        // Clear all RAG chat memories
        if let Ok(guard) = crate::rag_engine::RAG_ENGINE.lock() {
            if let Some(engine) = &*guard {
                let _ = engine.vector_store.delete_all_chat_memories();
            }
        }

        println!("[DB] All sessions permanently deleted");
        Ok(())
    }

    pub fn get_all_sessions(&self) -> Result<Vec<SessionInfo>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, title, created_at, updated_at FROM sessions ORDER BY updated_at DESC",
        )?;

        let sessions = stmt
            .query_map([], |row| {
                Ok(SessionInfo {
                    id: row.get(0)?,
                    title: row.get(1)?,
                    created_at: row.get(2)?,
                    updated_at: row.get(3)?,
                })
            })?
            .filter_map(|r| r.ok())
            .collect();

        Ok(sessions)
    }

    pub fn find_session_by_message_content(
        &self,
        content: &str,
        role: &str,
    ) -> Result<Option<String>> {
        use rusqlite::OptionalExtension;
        let conn = self.conn.lock().unwrap();
        let session_id: Option<String> = conn.query_row(
            "SELECT session_id FROM messages WHERE content = ?1 AND role = ?2 ORDER BY id DESC LIMIT 1",
            params![content, role],
            |row| row.get(0),
        ).optional()?;
        Ok(session_id)
    }

    pub fn session_exists(&self, id: &str) -> bool {
        let conn = self.conn.lock().unwrap();
        conn.query_row("SELECT 1 FROM sessions WHERE id = ?1", params![id], |_| {
            Ok(true)
        })
        .unwrap_or(false)
    }

    // Message operations
    pub fn add_message(&self, session_id: &str, role: &str, content: &str) -> Result<i64> {
        self.add_message_with_status(session_id, role, content, "completed")
    }

    pub fn add_message_with_status(
        &self,
        session_id: &str,
        role: &str,
        content: &str,
        completion_status: &str,
    ) -> Result<i64> {
        let now = Utc::now().to_rfc3339();
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO messages (session_id, role, content, created_at, completion_status) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![session_id, role, content, now, completion_status],
        )?;
        let id = conn.last_insert_rowid();

        // Update session title if it's the first user message
        if role == "user" {
            let count: i64 = conn.query_row(
                "SELECT COUNT(*) FROM messages WHERE session_id = ?1 AND role = 'user'",
                params![session_id],
                |row| row.get(0),
            )?;

            if count == 1 {
                let title = generate_title(content);
                let now = Utc::now().to_rfc3339();
                conn.execute(
                    "UPDATE sessions SET title = ?1, updated_at = ?2 WHERE id = ?3",
                    params![title, now, session_id],
                )?;
            }
        }

        Ok(id)
    }

    /// Add a message with attached images (base64 JSON array)
    pub fn add_message_with_images(
        &self,
        session_id: &str,
        role: &str,
        content: &str,
        images: Option<&Vec<String>>,
    ) -> Result<i64> {
        let images_json = images.and_then(|imgs| {
            if imgs.is_empty() {
                None
            } else {
                serde_json::to_string(imgs).ok()
            }
        });
        let now = Utc::now().to_rfc3339();
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO messages (session_id, role, content, created_at, completion_status, images) VALUES (?1, ?2, ?3, ?4, 'completed', ?5)",
            params![session_id, role, content, now, images_json],
        )?;
        let id = conn.last_insert_rowid();

        // Update session title if it's the first user message
        if role == "user" {
            let count: i64 = conn.query_row(
                "SELECT COUNT(*) FROM messages WHERE session_id = ?1 AND role = 'user'",
                params![session_id],
                |row| row.get(0),
            )?;

            if count == 1 {
                let title = generate_title(content);
                let now = Utc::now().to_rfc3339();
                conn.execute(
                    "UPDATE sessions SET title = ?1, updated_at = ?2 WHERE id = ?3",
                    params![title, now, session_id],
                )?;
            }
        }

        Ok(id)
    }

    pub fn get_session_messages_with_ids(
        &self,
        session_id: &str,
    ) -> Result<Vec<(i64, Message, Option<String>)>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn
            .prepare("SELECT id, role, content, completion_status, images FROM messages WHERE session_id = ?1 ORDER BY id ASC")?;

        let messages = stmt
            .query_map(params![session_id], |row| {
                let id: i64 = row.get(0)?;
                let images_json: Option<String> = row.get(4)?;
                let images = images_json.and_then(|j| serde_json::from_str::<Vec<String>>(&j).ok());
                let msg = Message {
                    role: row.get(1)?,
                    content: row.get(2)?,
                    images,
                };
                let status: Option<String> = row.get(3)?;
                Ok((id, msg, status))
            })?
            .filter_map(|r| r.ok())
            .collect();

        Ok(messages)
    }

    pub fn get_session_messages(&self, session_id: &str) -> Result<Vec<Message>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn
            .prepare("SELECT role, content FROM messages WHERE session_id = ?1 ORDER BY id ASC")?;

        let messages = stmt
            .query_map(params![session_id], |row| {
                Ok(Message {
                    role: row.get(0)?,
                    content: row.get(1)?,
                    images: None,
                })
            })?
            .filter_map(|r| r.ok())
            .collect();

        Ok(messages)
    }

    /// Get the ID of the last message in a session (for checkpointing)
    pub fn get_last_message_id(&self, session_id: &str) -> Result<i64> {
        let conn = self.conn.lock().unwrap();
        conn.query_row(
            "SELECT COALESCE(MAX(id), 0) FROM messages WHERE session_id = ?1",
            params![session_id],
            |row| row.get(0),
        )
        .map_err(|e| e.into())
    }

    /// Get session messages up to a checkpoint (inclusive)
    pub fn get_session_messages_until(
        &self,
        session_id: &str,
        max_id: i64,
    ) -> Result<Vec<Message>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT role, content FROM messages WHERE session_id = ?1 AND id <= ?2 ORDER BY id ASC",
        )?;
        let messages = stmt
            .query_map(params![session_id, max_id], |row| {
                Ok(Message {
                    role: row.get(0)?,
                    content: row.get(1)?,
                    images: None,
                })
            })?
            .filter_map(|r| r.ok())
            .collect();
        Ok(messages)
    }

    pub fn get_session_model(&self, id: &str) -> Result<Option<String>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare("SELECT current_model FROM sessions WHERE id = ?1")?;
        let mut rows = stmt.query(params![id])?;
        if let Some(row) = rows.next()? {
            let model: Option<String> = row.get(0)?;
            Ok(model)
        } else {
            Ok(None)
        }
    }

    pub fn get_session_title(&self, id: &str) -> Result<String> {
        let conn = self.conn.lock().unwrap();
        conn.query_row(
            "SELECT title FROM sessions WHERE id = ?1",
            params![id],
            |row| row.get(0),
        )
        .map_err(|e| e.into())
    }

    pub fn get_message_status(&self, message_id: i64) -> Result<String> {
        let conn = self.conn.lock().unwrap();
        conn.query_row(
            "SELECT COALESCE(completion_status, 'completed') FROM messages WHERE id = ?1",
            params![message_id],
            |row| row.get(0),
        )
        .map_err(|e| e.into())
    }

    pub fn get_message_content(&self, message_id: i64) -> Result<String> {
        let conn = self.conn.lock().unwrap();
        conn.query_row(
            "SELECT content FROM messages WHERE id = ?1",
            params![message_id],
            |row| row.get(0),
        )
        .map_err(|e| e.into())
    }

    pub fn get_session_messages_until_with_ids(
        &self,
        session_id: &str,
        max_id: i64,
    ) -> Result<Vec<(i64, Message, Option<String>)>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, role, content, completion_status, images FROM messages WHERE session_id = ?1 AND id <= ?2 ORDER BY id ASC"
        )?;
        let messages = stmt
            .query_map(params![session_id, max_id], |row| {
                let id: i64 = row.get(0)?;
                let images_json: Option<String> = row.get(4)?;
                let images = images_json.and_then(|j| serde_json::from_str::<Vec<String>>(&j).ok());
                let msg = Message {
                    role: row.get(1)?,
                    content: row.get(2)?,
                    images,
                };
                let status: Option<String> = row.get(3)?;
                Ok((id, msg, status))
            })?
            .filter_map(|r| r.ok())
            .collect();
        Ok(messages)
    }

    pub fn update_message_content(
        &self,
        message_id: i64,
        content: &str,
        completion_status: &str,
    ) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE messages SET content = ?1, completion_status = ?2 WHERE id = ?3",
            params![content, completion_status, message_id],
        )?;
        Ok(())
    }

    pub fn backup_message_revision(&self, message_id: i64) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let content: String = conn.query_row(
            "SELECT content FROM messages WHERE id = ?1",
            params![message_id],
            |row| row.get(0),
        )?;

        let count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM message_revisions WHERE message_id = ?1",
            params![message_id],
            |row| row.get(0),
        )?;

        let revision_number = count + 1;
        let now = Utc::now().to_rfc3339();

        conn.execute(
            "INSERT INTO message_revisions (message_id, revision_number, content, timestamp) VALUES (?1, ?2, ?3, ?4)",
            params![message_id, revision_number, content, now],
        )?;

        Ok(())
    }

    pub fn clear_session_messages(&self, session_id: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "DELETE FROM messages WHERE session_id = ?1",
            params![session_id],
        )?;
        let now = Utc::now().to_rfc3339();
        conn.execute(
            "UPDATE sessions SET title = 'New Chat', updated_at = ?1 WHERE id = ?2",
            params![now, session_id],
        )?;

        // Clear RAG memories for this session
        if let Ok(guard) = crate::rag_engine::RAG_ENGINE.lock() {
            if let Some(engine) = &*guard {
                let source_id = format!("session_{}", session_id);
                let _ = engine.vector_store.delete_source(&source_id);
            }
        }

        Ok(())
    }

    pub fn delete_message_pair(
        &self,
        session_id: &str,
        user_content: &str,
        assistant_content: &str,
    ) -> Result<DeletedPairInfo> {
        let clean_user = user_content.trim();

        let result = {
            let conn = self.conn.lock().unwrap();

            // 1. Find the ID of the user message we are deleting.
            let user_info: Option<(i64, String)> = if clean_user.is_empty() {
                conn.query_row(
                    "SELECT id, content FROM messages WHERE session_id = ?1 AND role = 'user' ORDER BY id DESC LIMIT 1",
                    params![session_id],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                ).ok()
            } else {
                conn.query_row(
                    "SELECT id, content FROM messages WHERE session_id = ?1 AND role = 'user' AND (content = ?2 OR content LIKE '%' || ?2 OR ?2 LIKE '%' || content) ORDER BY id DESC LIMIT 1",
                    params![session_id, clean_user],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                ).ok()
            };

            if let Some((uid, db_user_content)) = user_info {
                // 2. Find the ID of the assistant message immediately following this user message in the session.
                let assistant_info: Option<(i64, String)> = conn.query_row(
                    "SELECT id, content FROM messages WHERE session_id = ?1 AND id > ?2 AND role = 'assistant' ORDER BY id ASC LIMIT 1",
                    params![session_id, uid],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                ).ok();

                let (assistant_id, db_assistant_content) = match assistant_info {
                    Some((aid, content)) => (Some(aid), content),
                    None => (None, String::new()),
                };

                // 3. Delete the user message
                conn.execute("DELETE FROM messages WHERE id = ?1", params![uid])?;

                // 4. Delete the assistant message if found
                if let Some(aid) = assistant_id {
                    conn.execute("DELETE FROM messages WHERE id = ?1", params![aid])?;
                }

                DeletedPairInfo {
                    user_id: Some(uid),
                    assistant_id,
                    user_content: db_user_content,
                    assistant_content: db_assistant_content,
                }
            } else {
                // Fallback to delete matching rows
                conn.execute(
                    "DELETE FROM messages WHERE session_id = ?1 AND role = 'user' AND (content = ?2 OR content LIKE '%' || ?2)",
                    params![session_id, user_content],
                )?;
                conn.execute(
                    "DELETE FROM messages WHERE session_id = ?1 AND role = 'assistant' AND content = ?2",
                    params![session_id, assistant_content],
                )?;

                DeletedPairInfo {
                    user_id: None,
                    assistant_id: None,
                    user_content: user_content.to_string(),
                    assistant_content: assistant_content.to_string(),
                }
            }
        };

        // 5. Delete corresponding RAG memory outside conn lock to avoid deadlock
        if !result.user_content.is_empty() && !result.assistant_content.is_empty() {
            use sha2::{Digest, Sha256};
            let hash = Sha256::digest(
                format!(
                    "{}_{}_{}",
                    session_id, result.user_content, result.assistant_content
                )
                .as_bytes(),
            );
            let record_id = format!("{:x}", hash);

            if let Ok(guard) = crate::rag_engine::RAG_ENGINE.lock() {
                if let Some(engine) = &*guard {
                    let _ = engine.vector_store.delete_record(&record_id);
                }
            }
        }

        Ok(result)
    }

    pub fn delete_message_by_id(&self, message_id: i64, session_id: &str) -> Result<DeletedPairInfo> {
        let result = {
            let conn = self.conn.lock().unwrap();

            let msg_info: Option<(String, String)> = conn
                .query_row(
                    "SELECT role, content FROM messages WHERE id = ?1 AND session_id = ?2",
                    params![message_id, session_id],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .ok();

            if let Some((role, content)) = msg_info {
                if role == "user" {
                    let assistant_info: Option<(i64, String)> = conn
                        .query_row(
                            "SELECT id, content FROM messages WHERE session_id = ?1 AND id > ?2 AND role = 'assistant' ORDER BY id ASC LIMIT 1",
                            params![session_id, message_id],
                            |row| Ok((row.get(0)?, row.get(1)?)),
                        )
                        .ok();

                    let (aid, assistant_content) = match assistant_info {
                        Some((aid_val, a_content)) => (Some(aid_val), a_content),
                        None => (None, String::new()),
                    };

                    if let Some(aid_val) = aid {
                        conn.execute("DELETE FROM messages WHERE id = ?1", params![aid_val])?;
                    }

                    conn.execute("DELETE FROM messages WHERE id = ?1", params![message_id])?;

                    DeletedPairInfo {
                        user_id: Some(message_id),
                        assistant_id: aid,
                        user_content: content,
                        assistant_content,
                    }
                } else {
                    conn.execute("DELETE FROM messages WHERE id = ?1", params![message_id])?;
                    DeletedPairInfo {
                        user_id: None,
                        assistant_id: Some(message_id),
                        user_content: String::new(),
                        assistant_content: content,
                    }
                }
            } else {
                DeletedPairInfo::default()
            }
        };

        // Delete RAG memory outside conn lock
        if !result.user_content.is_empty() && !result.assistant_content.is_empty() {
            use sha2::{Digest, Sha256};
            let hash = Sha256::digest(
                format!("{}_{}_{}", session_id, result.user_content, result.assistant_content).as_bytes(),
            );
            let record_id = format!("{:x}", hash);
            if let Ok(guard) = crate::rag_engine::RAG_ENGINE.lock() {
                if let Some(engine) = &*guard {
                    let _ = engine.vector_store.delete_record(&record_id);
                }
            }
        }

        Ok(result)
    }

    // Context retrieval for model memory
    pub fn get_relevant_context(
        &self,
        current_session: &str,
        query: &str,
        limit: usize,
    ) -> Result<Vec<ContextItem>> {
        let conn = self.conn.lock().unwrap();
        let search_term = format!("%{}%", query.to_lowercase());

        let mut stmt = conn.prepare(
            "SELECT s.title, m.role, m.content, s.id 
             FROM messages m
             JOIN sessions s ON m.session_id = s.id
             WHERE s.id != ?1 
             AND LOWER(m.content) LIKE ?2
             ORDER BY m.created_at DESC
             LIMIT ?3",
        )?;

        let items = stmt
            .query_map(params![current_session, search_term, limit as i64], |row| {
                Ok(ContextItem {
                    session_title: row.get(0)?,
                    role: row.get(1)?,
                    content: row.get(2)?,
                    session_id: row.get(3)?,
                })
            })?
            .filter_map(|r| r.ok())
            .collect();

        Ok(items)
    }

    // Get summary of recent sessions for context
    pub fn get_session_summaries(
        &self,
        exclude_session: &str,
        limit: usize,
    ) -> Result<Vec<SessionSummary>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT s.id, s.title, 
                    (SELECT content FROM messages WHERE session_id = s.id AND role = 'user' LIMIT 1) as first_msg,
                    (SELECT COUNT(*) FROM messages WHERE session_id = s.id) as msg_count
             FROM sessions s
             WHERE s.id != ?1
             ORDER BY s.updated_at DESC
             LIMIT ?2"
        )?;

        let summaries = stmt
            .query_map(params![exclude_session, limit as i64], |row| {
                Ok(SessionSummary {
                    id: row.get(0)?,
                    title: row.get(1)?,
                    first_message: row.get::<_, Option<String>>(2)?.unwrap_or_default(),
                    message_count: row.get(3)?,
                })
            })?
            .filter_map(|r| r.ok())
            .collect();

        Ok(summaries)
    }

    // Graph Diagnostics
    pub fn get_provenance_stats(&self) -> Result<serde_json::Value> {
        let conn = self.conn.lock().unwrap();

        let sessions_with_memory: i64 = conn.query_row(
            "SELECT COUNT(DISTINCT origin_session_id) FROM kg_entities WHERE origin_session_id IS NOT NULL",
            [],
            |row| row.get(0),
        ).unwrap_or(0);

        let entities_per_session: f64 = conn.query_row(
            "SELECT CAST(COUNT(*) AS REAL) / NULLIF(COUNT(DISTINCT origin_session_id), 0) FROM kg_entities WHERE origin_session_id IS NOT NULL",
            [],
            |row| row.get(0),
        ).unwrap_or(0.0);

        let mut stmt = conn.prepare(
            "SELECT name, COUNT(*) as count FROM kg_entities GROUP BY name ORDER BY count DESC LIMIT 5"
        )?;
        let top_entities = stmt
            .query_map([], |row| {
                Ok(serde_json::json!({
                    "name": row.get::<_, String>(0)?,
                    "references": row.get::<_, i64>(1)?
                }))
            })?
            .filter_map(|r| r.ok())
            .collect::<Vec<_>>();

        Ok(serde_json::json!({
            "sessions_with_memory": sessions_with_memory,
            "avg_entities_per_session": entities_per_session,
            "top_referenced_entities": top_entities,
        }))
    }

    pub fn update_session_workspace(
        &self,
        session_id: &str,
        workspace_id: Option<&str>,
    ) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE sessions SET workspace_id = ?1 WHERE id = ?2",
            params![workspace_id, session_id],
        )?;
        Ok(())
    }

    pub fn get_session_workspace_path(&self, session_id: &str) -> Result<Option<String>> {
        use rusqlite::OptionalExtension;
        let conn = self.conn.lock().unwrap();
        let path: Option<String> = conn.query_row(
            "SELECT w.path FROM sessions s JOIN workspaces w ON s.workspace_id = w.id WHERE s.id = ?1",
            params![session_id],
            |row| row.get(0),
        ).optional()?;
        Ok(path)
    }

    pub fn save_workspace(
        &self,
        id: &str,
        path: &str,
        name: &str,
        git_root: Option<&str>,
        trusted: bool,
    ) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        let trusted_int = if trusted { 1 } else { 0 };
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO workspaces (id, path, name, git_root, last_opened, trusted)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(path) DO UPDATE SET
             last_opened = excluded.last_opened,
             trusted = excluded.trusted",
            params![id, path, name, git_root, now, trusted_int],
        )?;
        Ok(())
    }
}

// Mark Database as Send + Sync since we're using Mutex internally
unsafe impl Send for Database {}
unsafe impl Sync for Database {}

#[derive(Debug, Clone)]
pub struct SessionInfo {
    pub id: String,
    pub title: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone)]
pub struct ContextItem {
    pub session_title: String,
    pub role: String,
    pub content: String,
    pub session_id: String,
}

#[derive(Debug, Clone)]
pub struct SessionSummary {
    pub id: String,
    pub title: String,
    pub first_message: String,
    pub message_count: i64,
}

pub fn get_db_path() -> PathBuf {
    if let Ok(path_str) = std::env::var("megnix_DB_PATH") {
        return PathBuf::from(path_str);
    }

    let app_dir = crate::app_paths::app_data_dir();
    let app_db = app_dir.join("megnix.db");
    if app_db.exists() {
        return app_db;
    }

    if let Ok(manifest_dir) = std::env::var("CARGO_MANIFEST_DIR") {
        let path = PathBuf::from(manifest_dir);
        if let Some(parent) = path.parent().and_then(|p| p.parent()) {
            let legacy_db = parent.join("megnix.db");
            if legacy_db.exists() {
                return legacy_db;
            }
        }
    }

    let _ = std::fs::create_dir_all(&app_dir);
    app_db
}

fn generate_title(content: &str) -> String {
    let clean_content = if content.starts_with("[System Context:") {
        if let Some(pos) = content.find("]\n\n") {
            &content[pos + 3..]
        } else if let Some(pos) = content.find("]") {
            &content[pos + 1..]
        } else {
            content
        }
    } else {
        content
    };

    let title: String = clean_content.trim().chars().take(30).collect();
    if clean_content.len() > 30 {
        format!("{}...", title)
    } else {
        title
    }
}

/// Build the compact, durable context for the active chat session.
///
/// Recent messages are supplied separately by the chat command. This adds the
/// session data that is not part of the message transcript (goal, notes,
/// saved context, variables, and resources), with strict bounds so a long
/// session cannot crowd out the user's current request.
pub fn build_context_prompt(db: &Database, current_session: &str, _user_message: &str) -> String {
    const MAX_FIELD_CHARS: usize = 1_200;
    const MAX_VARIABLES: usize = 12;
    const MAX_RESOURCES: usize = 8;

    let metadata = match db.get_session_metadata(current_session) {
        Ok(metadata) => metadata,
        Err(error) => {
            eprintln!("[SESSION CONTEXT] Could not load metadata: {}", error);
            return String::new();
        }
    };

    let mut sections = Vec::new();
    if let Some(goal) = metadata
        .current_goal
        .filter(|value| !value.trim().is_empty())
    {
        sections.push(format!("Goal: {}", truncate(goal.trim(), MAX_FIELD_CHARS)));
    }
    if let Some(notes) = metadata.notes.filter(|value| !value.trim().is_empty()) {
        sections.push(format!(
            "Notes: {}",
            truncate(notes.trim(), MAX_FIELD_CHARS)
        ));
    }
    if let Some(memory) = metadata
        .context_memory
        .filter(|value| !value.trim().is_empty())
    {
        sections.push(format!(
            "Saved session memory: {}",
            truncate(memory.trim(), MAX_FIELD_CHARS)
        ));
    }
    if let Some(variables) = metadata.variables.filter(|value| !value.trim().is_empty()) {
        sections.push(format!(
            "Saved variables: {}",
            truncate(variables.trim(), MAX_FIELD_CHARS)
        ));
    }

    match db.get_session_variables(current_session) {
        Ok(variables) if !variables.is_empty() => {
            let values = variables
                .iter()
                .take(MAX_VARIABLES)
                .map(|variable| {
                    format!(
                        "{}={}",
                        truncate(variable.var_key.trim(), 120),
                        truncate(variable.var_value.trim(), 360)
                    )
                })
                .collect::<Vec<_>>()
                .join(", ");
            sections.push(format!("Session variables: {}", values));
        }
        Ok(_) => {}
        Err(error) => eprintln!("[SESSION CONTEXT] Could not load variables: {}", error),
    }

    match db.get_session_resources(current_session) {
        Ok(resources) if !resources.is_empty() => {
            let values = resources
                .iter()
                .take(MAX_RESOURCES)
                .map(|resource| {
                    let label = resource.alias.as_deref().unwrap_or(&resource.resource_type);
                    format!("{}: {}", label, truncate(&resource.resource_path, 360))
                })
                .collect::<Vec<_>>()
                .join("; ");
            sections.push(format!("Session resources: {}", values));
        }
        Ok(_) => {}
        Err(error) => eprintln!("[SESSION CONTEXT] Could not load resources: {}", error),
    }

    if sections.is_empty() {
        String::new()
    } else {
        sections.join("\n")
    }
}

fn is_casual_recall_query(message: &str) -> bool {
    let normalized = message
        .trim()
        .to_lowercase()
        .chars()
        .filter(|ch| ch.is_alphanumeric() || ch.is_whitespace())
        .collect::<String>();
    let normalized = normalized.split_whitespace().collect::<Vec<_>>().join(" ");

    matches!(
        normalized.as_str(),
        "hi" | "hello" | "hey" | "yo" | "sup" | "howdy"
            | "good morning" | "good afternoon" | "good evening" | "good night"
            | "how are you" | "how are you doing" | "whats up" | "what is up"
            | "thanks" | "thank you" | "ok" | "okay" | "bye" | "goodbye"
            | "test" | "testing"
    )
}

/// Automatically searches across ALL past sessions and persistent memory for relevant facts/turns
/// matching the current user message, returning pre-injected automated context so the model doesn't
/// need manual tool search commands for basic cross-session recall.
pub fn auto_recall_cross_session_context(
    db: &Database,
    current_session: &str,
    user_message: &str,
    existing_context_to_exclude: Option<&str>,
) -> String {
    if user_message.trim().len() < 2 || is_casual_recall_query(user_message) {
        return String::new();
    }

    let conn_guard = match db.conn.lock() {
        Ok(guard) => guard,
        Err(_) => return String::new(),
    };

    // Common non-content stop words to filter out
    let stop_words: std::collections::HashSet<&'static str> = [
        "what", "how", "why", "when", "where", "who", "which", "whose", "whom",
        "the", "a", "an", "and", "or", "but", "in", "on", "at", "to", "for", "with",
        "about", "against", "between", "into", "through", "during", "before", "after",
        "above", "below", "from", "up", "down", "out", "off", "over", "under", "again",
        "further", "then", "once", "here", "there", "all", "any", "both", "each",
        "few", "more", "most", "other", "some", "such", "no", "nor", "not", "only",
        "own", "same", "so", "than", "too", "very", "can", "will", "just", "don",
        "should", "now", "you", "your", "yours", "yourself", "yourselves", "he",
        "him", "his", "himself", "she", "her", "hers", "herself", "it", "its",
        "itself", "they", "them", "their", "theirs", "themselves", "i", "me", "my",
        "myself", "we", "our", "ours", "ourselves", "is", "are", "was", "were", "be",
        "been", "being", "have", "has", "had", "having", "do", "does", "did", "doing",
        "tell", "know", "think", "remember", "recall", "find", "search", "show", "give",
        "previous", "session", "chat", "conversation", "yesterday", "earlier", "past",
        "last", "talked", "discussed", "would", "could",
        // Casual greetings, fillers, and conversational tokens
        "hi", "hello", "hey", "yo", "sup", "howdy", "good", "morning", "afternoon",
        "evening", "night", "bye", "goodbye", "please", "pls", "thanks", "thank",
        "welcome", "ok", "okay", "yes", "yeah", "yep", "sure", "fine", "cool", "alright",
        "nope", "nah", "want", "need", "like", "let", "make", "take", "go", "get", "got",
        "come", "see", "look", "say", "said", "ask", "asked", "talk", "talking",
        "discuss", "discussing", "today", "tomorrow", "tonight", "this", "that", "these",
        "those", "something", "anything", "nothing", "everything", "someone", "anyone",
        "help", "test", "testing", "try", "trying", "use", "using", "work", "working",
        "much", "many", "well", "also", "really", "already"
    ].into_iter().collect();

    // Extract content keywords (length >= 2, e.g. "ai", "db", "project", "laptop", "megnix")
    let raw_keywords: Vec<String> = user_message
        .to_lowercase()
        .split_whitespace()
        .map(|s| s.trim_matches(|c: char| !c.is_alphanumeric()).to_string())
        .filter(|s| s.len() >= 2 && !stop_words.contains(s.as_str()))
        .collect();

    // Deduplicate keywords while preserving order
    let mut keywords = Vec::new();
    for kw in raw_keywords {
        if !keywords.contains(&kw) {
            keywords.push(kw);
        }
    }

    // Gating rule: If no substantive keywords remain after filtering, return empty.
    // Never inject random messages, fallback highlights, or persistent facts into casual or empty queries.
    if keywords.is_empty() {
        return String::new();
    }

    let existing_lower = existing_context_to_exclude.map(|s| s.to_lowercase());

    let mut result_sections = Vec::new();

    // 1. Search persistent key-value memory_store for matching keys or values (strictly when match_count > 0)
    let mut matching_facts = Vec::new();
    if let Ok(mut stmt) = conn_guard.prepare("SELECT key, value FROM memory_store") {
        if let Ok(rows) = stmt.query_map([], |row| {
            let key: String = row.get(0)?;
            let value: String = row.get(1)?;
            Ok((key, value))
        }) {
            for (key, value) in rows.flatten() {
                // If this exact fact value is already in existing user details/notes, skip it
                if let Some(ref known) = existing_lower {
                    if known.contains(&value.to_lowercase()) {
                        continue;
                    }
                }

                let lower_k = key.to_lowercase();
                let lower_v = value.to_lowercase();
                let match_count = keywords
                    .iter()
                    .filter(|&k| lower_k.contains(k) || lower_v.contains(k))
                    .count();

                if match_count > 0 {
                    matching_facts.push((match_count, key, value));
                }
            }
        }
    }

    matching_facts.sort_by(|a, b| b.0.cmp(&a.0));
    let top_facts: Vec<String> = matching_facts
        .into_iter()
        .take(5)
        .map(|(_, k, v)| format!("- [Fact '{}']: {}", k, v))
        .collect();

    if !top_facts.is_empty() {
        result_sections.push(format!(
            "[RECALLED PERSISTENT MEMORY FACTS]:\n{}",
            top_facts.join("\n")
        ));
    }

    // 2. Search past messages across all other sessions strictly matching the keywords
    let search_terms: Vec<&String> = keywords.iter().take(5).collect();
    let mut sql_conditions = Vec::new();
    let mut params_vec: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();
    params_vec.push(Box::new(current_session.to_string()));

    for (idx, term) in search_terms.iter().enumerate() {
        sql_conditions.push(format!("LOWER(m.content) LIKE ?{}", idx + 2));
        params_vec.push(Box::new(format!("%{}%", term)));
    }

    let query_sql = format!(
        "SELECT m.id, m.session_id, COALESCE(s.title, 'Past Session'), m.role, m.content 
         FROM messages m 
         LEFT JOIN sessions s ON m.session_id = s.id 
         WHERE m.session_id != ?1 AND ({})
         ORDER BY m.id DESC LIMIT 60",
        sql_conditions.join(" OR ")
    );

    let params_slice: Vec<&dyn rusqlite::ToSql> = params_vec.iter().map(|p| p.as_ref()).collect();

    if let Ok(mut stmt) = conn_guard.prepare(&query_sql) {
        if let Ok(rows) = stmt.query_map(params_slice.as_slice(), |row| {
            let msg_id: i64 = row.get(0)?;
            let session_id: String = row.get(1)?;
            let session_title: String = row.get(2)?;
            let role: String = row.get(3)?;
            let content: String = row.get(4)?;
            Ok((msg_id, session_id, session_title, role, content))
        }) {
            let mut scored_candidates: Vec<(usize, i64, String, String, String, String)> = Vec::new();

            for item in rows.flatten() {
                let (msg_id, sid, stitle, role, content) = item;

                // Skip internal tool call syntax or empty turns
                if content.trim().starts_with("<cmd>") || content.trim().is_empty() {
                    continue;
                }

                // If exact content is already known in user profile/system notes, skip to avoid duplicate noise
                if let Some(ref known) = existing_lower {
                    if known.contains(&content.to_lowercase()) {
                        continue;
                    }
                }

                let lower_content = content.to_lowercase();
                // Score by keyword match count
                let mut score = 0;
                let mut matches_found = 0;
                for kw in &keywords {
                    if lower_content.contains(kw) {
                        score += 15;
                        matches_found += 1;
                    }
                }

                if matches_found == 0 {
                    continue;
                }

                // Bonus for multiple keywords appearing together
                if keywords.len() >= 2 {
                    let combined_phrase = keywords.join(" ");
                    if lower_content.contains(&combined_phrase) {
                        score += 20;
                    }
                }

                // Slight preference for user statements which contain primary user facts/requests
                if role == "user" {
                    score += 2;
                }

                if score >= 15 {
                    scored_candidates.push((score, msg_id, sid, stitle, role, content));
                }
            }

            // Sort descending by relevance score
            scored_candidates.sort_by(|a, b| b.0.cmp(&a.0));

            let mut top_turns: Vec<String> = Vec::new();
            let mut seen_pairs: std::collections::HashSet<(String, i64)> = std::collections::HashSet::new();

            for (_, msg_id, sid, stitle, role, content) in scored_candidates.into_iter().take(4) {
                if seen_pairs.contains(&(sid.clone(), msg_id)) {
                    continue;
                }
                seen_pairs.insert((sid.clone(), msg_id));

                if role == "user" {
                    // Try to fetch the following assistant response in that session to give the full turn
                    let mut companion_reply: Option<String> = None;
                    if let Ok(mut reply_stmt) = conn_guard.prepare(
                        "SELECT id, content FROM messages WHERE session_id = ?1 AND id > ?2 AND role = 'assistant' ORDER BY id ASC LIMIT 1"
                    ) {
                        if let Ok(mut r_rows) = reply_stmt.query(params![sid, msg_id]) {
                            if let Ok(Some(r_row)) = r_rows.next() {
                                let comp_id: i64 = r_row.get(0).unwrap_or(0);
                                let comp_text: String = r_row.get(1).unwrap_or_default();
                                if !comp_text.trim().starts_with("<cmd>") && !comp_text.trim().is_empty() {
                                    seen_pairs.insert((sid.clone(), comp_id));
                                    companion_reply = Some(comp_text);
                                }
                            }
                        }
                    }

                    if let Some(reply) = companion_reply {
                        top_turns.push(format!(
                            "* [Session: \"{}\"] User asked: \"{}\" -> Assistant replied: \"{}\"",
                            stitle,
                            truncate(&content, 220),
                            truncate(&reply, 260)
                        ));
                    } else {
                        top_turns.push(format!(
                            "* [Session: \"{}\" | User]: {}",
                            stitle,
                            truncate(&content, 300)
                        ));
                    }
                } else {
                    // Assistant response matched: try to fetch preceding user prompt
                    let mut companion_prompt: Option<String> = None;
                    if let Ok(mut prompt_stmt) = conn_guard.prepare(
                        "SELECT id, content FROM messages WHERE session_id = ?1 AND id < ?2 AND role = 'user' ORDER BY id DESC LIMIT 1"
                    ) {
                        if let Ok(mut p_rows) = prompt_stmt.query(params![sid, msg_id]) {
                            if let Ok(Some(p_row)) = p_rows.next() {
                                let comp_id: i64 = p_row.get(0).unwrap_or(0);
                                let comp_text: String = p_row.get(1).unwrap_or_default();
                                if !comp_text.trim().starts_with("<cmd>") && !comp_text.trim().is_empty() {
                                    seen_pairs.insert((sid.clone(), comp_id));
                                    companion_prompt = Some(comp_text);
                                }
                            }
                        }
                    }

                    if let Some(user_q) = companion_prompt {
                        top_turns.push(format!(
                            "* [Session: \"{}\"] User asked: \"{}\" -> Assistant replied: \"{}\"",
                            stitle,
                            truncate(&user_q, 220),
                            truncate(&content, 260)
                        ));
                    } else {
                        top_turns.push(format!(
                            "* [Session: \"{}\" | Assistant]: {}",
                            stitle,
                            truncate(&content, 300)
                        ));
                    }
                }
            }

            if !top_turns.is_empty() {
                result_sections.push(format!(
                    "[AUTOMATED CROSS-SESSION RECALL - RELEVANT PAST MESSAGES]:\n{}",
                    top_turns.join("\n")
                ));
            }
        }
    }

    if result_sections.is_empty() {
        String::new()
    } else {
        format!("\n{}\n", result_sections.join("\n\n"))
    }
}

fn truncate(s: &str, max_len: usize) -> String {
    if s.len() <= max_len {
        s.to_string()
    } else {
        format!("{}...", s.chars().take(max_len).collect::<String>())
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct SessionMetadata {
    pub id: String,
    pub title: String,
    pub root_folder: Option<String>,
    pub current_goal: Option<String>,
    pub notes: Option<String>,
    pub variables: Option<String>,
    pub context_memory: Option<String>,
    pub template_name: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct SessionResource {
    pub id: String,
    pub session_id: String,
    pub resource_type: String,
    pub resource_path: String,
    pub alias: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct SessionVariable {
    pub id: String,
    pub session_id: String,
    pub var_key: String,
    pub var_value: String,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct TimelineEvent {
    pub id: String,
    pub session_id: String,
    pub timestamp: String,
    pub event_type: String,
    pub description: String,
    pub metadata: Option<String>,
}

impl Database {
    pub fn get_session_metadata(&self, session_id: &str) -> Result<SessionMetadata> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, title, root_folder, current_goal, notes, variables, context_memory, template_name FROM sessions WHERE id = ?1"
        )?;
        let meta = stmt.query_row([session_id], |row| {
            Ok(SessionMetadata {
                id: row.get(0)?,
                title: row.get(1)?,
                root_folder: row.get(2)?,
                current_goal: row.get(3)?,
                notes: row.get(4)?,
                variables: row.get(5)?,
                context_memory: row.get(6)?,
                template_name: row.get(7)?,
            })
        })?;
        Ok(meta)
    }

    pub fn update_session_metadata(
        &self,
        session_id: &str,
        root_folder: Option<String>,
        current_goal: Option<String>,
        notes: Option<String>,
        variables: Option<String>,
        context_memory: Option<String>,
        template_name: Option<String>,
    ) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE sessions SET root_folder = ?1, current_goal = ?2, notes = ?3, variables = ?4, context_memory = ?5, template_name = ?6, updated_at = ?7 WHERE id = ?8",
            rusqlite::params![
                root_folder,
                current_goal,
                notes,
                variables,
                context_memory,
                template_name,
                Utc::now().to_rfc3339(),
                session_id
            ],
        )?;
        Ok(())
    }

    pub fn get_session_resources(&self, session_id: &str) -> Result<Vec<SessionResource>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, session_id, resource_type, resource_path, alias FROM session_resources WHERE session_id = ?1"
        )?;
        let mapped = stmt.query_map([session_id], |row| {
            Ok(SessionResource {
                id: row.get(0)?,
                session_id: row.get(1)?,
                resource_type: row.get(2)?,
                resource_path: row.get(3)?,
                alias: row.get(4)?,
            })
        })?;
        let mut res = Vec::new();
        for r in mapped {
            res.push(r?);
        }
        Ok(res)
    }

    pub fn add_session_resource(
        &self,
        session_id: &str,
        resource_type: &str,
        resource_path: &str,
        alias: Option<&str>,
    ) -> Result<String> {
        let id = uuid::Uuid::new_v4().to_string();
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO session_resources (id, session_id, resource_type, resource_path, alias) VALUES (?1, ?2, ?3, ?4, ?5)",
            rusqlite::params![id, session_id, resource_type, resource_path, alias],
        )?;
        Ok(id)
    }

    pub fn delete_session_resource(&self, resource_id: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM session_resources WHERE id = ?1", [resource_id])?;
        Ok(())
    }

    pub fn get_session_variables(&self, session_id: &str) -> Result<Vec<SessionVariable>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, session_id, var_key, var_value FROM session_variables WHERE session_id = ?1"
        )?;
        let mapped = stmt.query_map([session_id], |row| {
            Ok(SessionVariable {
                id: row.get(0)?,
                session_id: row.get(1)?,
                var_key: row.get(2)?,
                var_value: row.get(3)?,
            })
        })?;
        let mut res = Vec::new();
        for r in mapped {
            res.push(r?);
        }
        Ok(res)
    }

    pub fn set_session_variable(&self, session_id: &str, key: &str, value: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT OR REPLACE INTO session_variables (id, session_id, var_key, var_value) VALUES (
                COALESCE((SELECT id FROM session_variables WHERE session_id = ?1 AND var_key = ?2), ?3), ?1, ?2, ?4)",
            rusqlite::params![session_id, key, uuid::Uuid::new_v4().to_string(), value],
        )?;
        Ok(())
    }

    pub fn delete_session_variable(&self, session_id: &str, key: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "DELETE FROM session_variables WHERE session_id = ?1 AND var_key = ?2",
            [session_id, key],
        )?;
        Ok(())
    }

    pub fn get_session_timeline(&self, session_id: &str) -> Result<Vec<TimelineEvent>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, session_id, timestamp, event_type, description, metadata FROM session_timeline WHERE session_id = ?1 ORDER BY timestamp ASC"
        )?;
        let mapped = stmt.query_map([session_id], |row| {
            Ok(TimelineEvent {
                id: row.get(0)?,
                session_id: row.get(1)?,
                timestamp: row.get(2)?,
                event_type: row.get(3)?,
                description: row.get(4)?,
                metadata: row.get(5)?,
            })
        })?;
        let mut res = Vec::new();
        for r in mapped {
            res.push(r?);
        }
        Ok(res)
    }

    pub fn add_session_timeline_event(
        &self,
        session_id: &str,
        event_type: &str,
        description: &str,
        metadata: Option<&str>,
    ) -> Result<String> {
        let id = uuid::Uuid::new_v4().to_string();
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO session_timeline (id, session_id, timestamp, event_type, description, metadata) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            rusqlite::params![id, session_id, Utc::now().to_rfc3339(), event_type, description, metadata],
        )?;
        Ok(id)
    }

    pub fn get_session_tasks(&self, session_id: &str) -> Result<Vec<TaskNode>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, parent_id, title, description, capability_id, input_args, dependencies, status, error_msg FROM session_tasks WHERE session_id = ?1 ORDER BY sequence_order ASC"
        )?;
        let mapped = stmt.query_map([session_id], |row| {
            let input_args_str: String = row.get(5)?;
            let input_args =
                serde_json::from_str(&input_args_str).unwrap_or(serde_json::Value::Null);

            let deps_str: String = row.get(6)?;
            let dependencies = serde_json::from_str(&deps_str).unwrap_or_else(|_| Vec::new());

            let status_str: String = row.get(7)?;
            let status = TaskStatus::from_str(&status_str);

            Ok(TaskNode {
                id: row.get(0)?,
                parent_id: row.get(1)?,
                title: row.get(2)?,
                description: row.get(3)?,
                capability_id: row.get(4)?,
                input_args,
                dependencies,
                status,
                error_msg: row.get(8)?,
            })
        })?;
        let mut res = Vec::new();
        for r in mapped {
            res.push(r?);
        }
        Ok(res)
    }

    pub fn save_session_tasks(&self, session_id: &str, nodes: &[TaskNode]) -> Result<()> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        tx.execute(
            "DELETE FROM session_tasks WHERE session_id = ?1",
            [session_id],
        )?;
        for (i, node) in nodes.iter().enumerate() {
            let input_args_str = serde_json::to_string(&node.input_args).unwrap_or_default();
            let deps_str = serde_json::to_string(&node.dependencies).unwrap_or_default();
            tx.execute(
                "INSERT INTO session_tasks (id, session_id, parent_id, title, description, capability_id, input_args, dependencies, status, error_msg, sequence_order)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                rusqlite::params![
                    node.id,
                    session_id,
                    node.parent_id,
                    node.title,
                    node.description,
                    node.capability_id,
                    input_args_str,
                    deps_str,
                    node.status.to_string(),
                    node.error_msg,
                    i as i64
                ],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn update_task_status(
        &self,
        task_id: &str,
        status: &str,
        error_msg: Option<&str>,
    ) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE session_tasks SET status = ?1, error_msg = ?2 WHERE id = ?3",
            rusqlite::params![status, error_msg, task_id],
        )?;
        Ok(())
    }

    pub fn update_task_input_args(&self, task_id: &str, input_args: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE session_tasks SET input_args = ?1 WHERE id = ?2",
            [input_args, task_id],
        )?;
        Ok(())
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
pub enum TaskStatus {
    Pending,
    Running,
    AwaitingApproval,
    Completed,
    Failed,
    Skipped,
}

impl TaskStatus {
    pub fn to_string(&self) -> String {
        match self {
            TaskStatus::Pending => "Pending".to_string(),
            TaskStatus::Running => "Running".to_string(),
            TaskStatus::AwaitingApproval => "AwaitingApproval".to_string(),
            TaskStatus::Completed => "Completed".to_string(),
            TaskStatus::Failed => "Failed".to_string(),
            TaskStatus::Skipped => "Skipped".to_string(),
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s {
            "Running" => TaskStatus::Running,
            "AwaitingApproval" => TaskStatus::AwaitingApproval,
            "Completed" => TaskStatus::Completed,
            "Failed" => TaskStatus::Failed,
            "Skipped" => TaskStatus::Skipped,
            _ => TaskStatus::Pending,
        }
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct TaskNode {
    pub id: String,
    pub parent_id: Option<String>,
    pub title: String,
    pub description: String,
    pub capability_id: String,
    pub input_args: serde_json::Value,
    pub dependencies: Vec<String>,
    pub status: TaskStatus,
    pub error_msg: Option<String>,
}

impl Database {
    pub fn get_mcp_servers(&self) -> Result<Vec<crate::mcp::mcp_protocol::McpServerConfig>> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "CREATE TABLE IF NOT EXISTS mcp_servers (
                name TEXT PRIMARY KEY,
                command TEXT NOT NULL,
                args_json TEXT NOT NULL,
                env_json TEXT,
                enabled INTEGER DEFAULT 1,
                config_json TEXT
            )",
            [],
        )?;
        let _ = conn.execute("ALTER TABLE mcp_servers ADD COLUMN config_json TEXT", []);

        let mut stmt = conn.prepare(
            "SELECT name, command, args_json, env_json, enabled, config_json FROM mcp_servers",
        )?;
        let mapped = stmt.query_map([], |row| {
            let name: String = row.get(0)?;
            let command: String = row.get(1)?;
            let args_json: String = row.get(2)?;
            let env_json: Option<String> = row.get(3)?;
            let enabled_int: i32 = row.get(4)?;
            let config_json: Option<String> = row.get(5)?;

            if let Some(cfg_str) = config_json {
                if let Ok(cfg) =
                    serde_json::from_str::<crate::mcp::mcp_protocol::McpServerConfig>(&cfg_str)
                {
                    return Ok(cfg);
                }
            }

            let args: Vec<String> = serde_json::from_str(&args_json).unwrap_or_default();
            let env: Option<std::collections::HashMap<String, String>> =
                env_json.and_then(|s| serde_json::from_str(&s).ok());

            Ok(crate::mcp::mcp_protocol::McpServerConfig {
                name,
                transport: crate::mcp::mcp_protocol::McpTransportType::Stdio,
                command,
                args,
                env,
                cwd: None,
                url: None,
                headers: None,
                connection_timeout_ms: None,
                request_timeout_ms: None,
                tool_filter: None,
                enabled: enabled_int != 0,
            })
        })?;

        let mut res = Vec::new();
        for r in mapped {
            res.push(r?);
        }
        Ok(res)
    }

    pub fn save_mcp_server(
        &self,
        config: &crate::mcp::mcp_protocol::McpServerConfig,
    ) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let _ = conn.execute(
            "CREATE TABLE IF NOT EXISTS mcp_servers (
                name TEXT PRIMARY KEY,
                command TEXT NOT NULL,
                args_json TEXT NOT NULL,
                env_json TEXT,
                enabled INTEGER DEFAULT 1,
                config_json TEXT
            )",
            [],
        );
        let _ = conn.execute("ALTER TABLE mcp_servers ADD COLUMN config_json TEXT", []);

        let args_json = serde_json::to_string(&config.args)?;
        let env_json = config
            .env
            .as_ref()
            .and_then(|e| serde_json::to_string(e).ok());
        let config_json = serde_json::to_string(config)?;

        conn.execute(
            "INSERT INTO mcp_servers (name, command, args_json, env_json, enabled, config_json) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(name) DO UPDATE SET command=excluded.command, args_json=excluded.args_json, env_json=excluded.env_json, enabled=excluded.enabled, config_json=excluded.config_json",
            rusqlite::params![config.name, config.command, args_json, env_json, if config.enabled { 1 } else { 0 }, config_json],
        )?;
        Ok(())
    }

    pub fn delete_mcp_server(&self, name: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM mcp_servers WHERE name = ?1", [name])?;
        Ok(())
    }

    pub fn memory_save(&self, key: &str, value: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let now = chrono::Utc::now().to_rfc3339();
        conn.execute(
            "INSERT INTO memory_store (key, value, updated_at) VALUES (?1, ?2, ?3)
             ON CONFLICT(key) DO UPDATE SET value = ?2, updated_at = ?3",
            params![key, value, now],
        )?;
        Ok(())
    }

    pub fn memory_recall(&self, key: &str) -> Result<Option<String>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare("SELECT value FROM memory_store WHERE key = ?1")?;
        let mut rows = stmt.query(params![key])?;
        if let Some(row) = rows.next()? {
            let val: String = row.get(0)?;
            Ok(Some(val))
        } else {
            Ok(None)
        }
    }

    pub fn memory_clear(&self, key: Option<&str>) -> Result<usize> {
        let conn = self.conn.lock().unwrap();
        if let Some(k) = key {
            let count = conn.execute("DELETE FROM memory_store WHERE key = ?1", params![k])?;
            Ok(count)
        } else {
            let count = conn.execute("DELETE FROM memory_store", [])?;
            Ok(count)
        }
    }

    pub fn memory_list(&self) -> Result<Vec<(String, String)>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare("SELECT key, value FROM memory_store ORDER BY key ASC")?;
        let rows = stmt.query_map([], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })?;
        let mut results = Vec::new();
        for r in rows {
            if let Ok(pair) = r {
                results.push(pair);
            }
        }
        Ok(results)
    }

    pub fn create_scheduled_task(&self, task: &ScheduledTask) -> Result<ScheduledTask> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO scheduled_tasks (id, title, description, scheduled_time, priority, situation, status, created_by, created_at, triggered_at, recurrence, original_time, rescheduled_count, last_run_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
            params![
                task.id,
                task.title,
                task.description,
                task.scheduled_time,
                task.priority,
                task.situation,
                task.status,
                task.created_by,
                task.created_at,
                task.triggered_at,
                task.recurrence,
                task.original_time,
                task.rescheduled_count,
                task.last_run_at,
            ],
        )?;
        Ok(task.clone())
    }

    pub fn list_scheduled_tasks(&self, status_filter: Option<&str>) -> Result<Vec<ScheduledTask>> {
        let conn = self.conn.lock().unwrap();
        let map_row = |row: &rusqlite::Row| {
            Ok(ScheduledTask {
                id: row.get(0)?,
                title: row.get(1)?,
                description: row.get(2)?,
                scheduled_time: row.get(3)?,
                priority: row.get(4)?,
                situation: row.get(5)?,
                status: row.get(6)?,
                created_by: row.get(7)?,
                created_at: row.get(8)?,
                triggered_at: row.get(9)?,
                recurrence: row.get(10).unwrap_or_else(|_| "none".to_string()),
                original_time: row.get(11).ok(),
                rescheduled_count: row.get(12).unwrap_or(0),
                last_run_at: row.get(13).ok(),
            })
        };

        let mut tasks = Vec::new();
        if let Some(filter) = status_filter {
            let mut stmt = conn.prepare(
                "SELECT id, title, description, scheduled_time, priority, situation, status, created_by, created_at, triggered_at, recurrence, original_time, rescheduled_count, last_run_at FROM scheduled_tasks WHERE status = ?1 ORDER BY scheduled_time ASC"
            )?;
            let rows = stmt.query_map(params![filter], map_row)?;
            for row in rows {
                if let Ok(t) = row {
                    tasks.push(t);
                }
            }
        } else {
            let mut stmt = conn.prepare(
                "SELECT id, title, description, scheduled_time, priority, situation, status, created_by, created_at, triggered_at, recurrence, original_time, rescheduled_count, last_run_at FROM scheduled_tasks ORDER BY scheduled_time ASC"
            )?;
            let rows = stmt.query_map([], map_row)?;
            for row in rows {
                if let Ok(t) = row {
                    tasks.push(t);
                }
            }
        }
        Ok(tasks)
    }

    pub fn get_due_scheduled_tasks(&self, now_iso: &str) -> Result<Vec<ScheduledTask>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, title, description, scheduled_time, priority, situation, status, created_by, created_at, triggered_at, recurrence, original_time, rescheduled_count, last_run_at
             FROM scheduled_tasks
             WHERE status = 'pending' AND scheduled_time <= ?1
             ORDER BY scheduled_time ASC",
        )?;
        let rows = stmt.query_map(params![now_iso], |row| {
            Ok(ScheduledTask {
                id: row.get(0)?,
                title: row.get(1)?,
                description: row.get(2)?,
                scheduled_time: row.get(3)?,
                priority: row.get(4)?,
                situation: row.get(5)?,
                status: row.get(6)?,
                created_by: row.get(7)?,
                created_at: row.get(8)?,
                triggered_at: row.get(9)?,
                recurrence: row.get(10).unwrap_or_else(|_| "none".to_string()),
                original_time: row.get(11).ok(),
                rescheduled_count: row.get(12).unwrap_or(0),
                last_run_at: row.get(13).ok(),
            })
        })?;

        let mut due = Vec::new();
        for row in rows {
            if let Ok(t) = row {
                due.push(t);
            }
        }
        Ok(due)
    }

    pub fn update_scheduled_task_status(&self, id: &str, status: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let now = chrono::Utc::now().to_rfc3339();
        if status == "triggered" || status == "in_progress" {
            conn.execute(
                "UPDATE scheduled_tasks SET status = ?1, triggered_at = ?2 WHERE id = ?3",
                params![status, now, id],
            )?;
        } else {
            conn.execute(
                "UPDATE scheduled_tasks SET status = ?1 WHERE id = ?2",
                params![status, id],
            )?;
        }
        Ok(())
    }

    pub fn reschedule_task(
        &self,
        id: &str,
        new_time: &str,
        kind: &str,
        reason: Option<&str>,
    ) -> Result<ScheduledTask> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, title, description, scheduled_time, priority, situation, status, created_by, created_at, triggered_at, recurrence, original_time, rescheduled_count, last_run_at FROM scheduled_tasks WHERE id = ?1"
        )?;
        let mut current_task = stmt.query_row(params![id], |row| {
            Ok(ScheduledTask {
                id: row.get(0)?,
                title: row.get(1)?,
                description: row.get(2)?,
                scheduled_time: row.get(3)?,
                priority: row.get(4)?,
                situation: row.get(5)?,
                status: row.get(6)?,
                created_by: row.get(7)?,
                created_at: row.get(8)?,
                triggered_at: row.get(9)?,
                recurrence: row.get(10).unwrap_or_else(|_| "none".to_string()),
                original_time: row.get(11).ok(),
                rescheduled_count: row.get(12).unwrap_or(0),
                last_run_at: row.get(13).ok(),
            })
        })?;

        let orig = current_task.original_time.unwrap_or_else(|| current_task.scheduled_time.clone());
        let new_count = current_task.rescheduled_count + 1;
        let new_status = if kind == "preponed" { "preponed" } else { "postponed" };

        conn.execute(
            "UPDATE scheduled_tasks SET scheduled_time = ?1, original_time = ?2, rescheduled_count = ?3, status = 'pending' WHERE id = ?4",
            params![new_time, orig, new_count, id],
        )?;

        // Record entry in scheduled_task_history
        let history_id = format!("hist-{}", uuid::Uuid::new_v4());
        let now_iso = chrono::Utc::now().to_rfc3339();
        let report_msg = format!(
            "Task {} from {} to {}{}",
            new_status,
            current_task.scheduled_time,
            new_time,
            reason.map(|r| format!(" (Reason: {})", r)).unwrap_or_default()
        );
        let _ = conn.execute(
            "INSERT INTO scheduled_task_history (id, task_id, task_title, run_at, status, report, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![history_id, id, current_task.title, now_iso, new_status, report_msg, now_iso],
        );

        current_task.scheduled_time = new_time.to_string();
        current_task.original_time = Some(orig);
        current_task.rescheduled_count = new_count;
        current_task.status = "pending".to_string();
        Ok(current_task)
    }

    pub fn advance_recurring_task(&self, id: &str, next_time: &str, last_run: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE scheduled_tasks SET scheduled_time = ?1, last_run_at = ?2, status = 'pending', triggered_at = NULL WHERE id = ?3",
            params![next_time, last_run, id],
        )?;
        Ok(())
    }

    pub fn record_task_history(&self, history: &ScheduledTaskHistory) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO scheduled_task_history (id, task_id, task_title, run_at, status, report, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                history.id,
                history.task_id,
                history.task_title,
                history.run_at,
                history.status,
                history.report,
                history.created_at,
            ],
        )?;
        Ok(())
    }

    pub fn get_task_history(&self, task_id: Option<&str>, limit: usize) -> Result<Vec<ScheduledTaskHistory>> {
        let conn = self.conn.lock().unwrap();
        let map_row = |row: &rusqlite::Row| {
            Ok(ScheduledTaskHistory {
                id: row.get(0)?,
                task_id: row.get(1)?,
                task_title: row.get(2)?,
                run_at: row.get(3)?,
                status: row.get(4)?,
                report: row.get(5)?,
                created_at: row.get(6)?,
            })
        };

        let mut results = Vec::new();
        if let Some(tid) = task_id {
            let mut stmt = conn.prepare(
                "SELECT id, task_id, task_title, run_at, status, report, created_at FROM scheduled_task_history WHERE task_id = ?1 ORDER BY run_at DESC LIMIT ?2"
            )?;
            let rows = stmt.query_map(params![tid, limit as i64], map_row)?;
            for r in rows {
                if let Ok(entry) = r {
                    results.push(entry);
                }
            }
        } else {
            let mut stmt = conn.prepare(
                "SELECT id, task_id, task_title, run_at, status, report, created_at FROM scheduled_task_history ORDER BY run_at DESC LIMIT ?1"
            )?;
            let rows = stmt.query_map(params![limit as i64], map_row)?;
            for r in rows {
                if let Ok(entry) = r {
                    results.push(entry);
                }
            }
        }
        Ok(results)
    }

    pub fn delete_scheduled_task(&self, id: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM scheduled_tasks WHERE id = ?1", params![id])?;
        Ok(())
    }
}

pub fn compute_next_recurring_time(base_time: &str, recurrence: &str) -> Option<String> {
    let dt = chrono::DateTime::parse_from_rfc3339(base_time)
        .or_else(|_| {
            chrono::NaiveDateTime::parse_from_str(base_time, "%Y-%m-%d %H:%M:%S")
                .map(|ndt| ndt.and_utc().fixed_offset())
        })
        .ok()?;

    let next_dt = match recurrence.to_lowercase().as_str() {
        "hourly" | "every_hour" | "1h" => dt + chrono::Duration::hours(1),
        "every_2h" | "2h" => dt + chrono::Duration::hours(2),
        "every_6h" | "6h" => dt + chrono::Duration::hours(6),
        "every_12h" | "12h" => dt + chrono::Duration::hours(12),
        "daily" | "every_day" | "24h" => dt + chrono::Duration::days(1),
        "weekly" => dt + chrono::Duration::weeks(1),
        rec if rec.starts_with("custom_minutes:") => {
            let mins: i64 = rec.trim_start_matches("custom_minutes:").parse().unwrap_or(60);
            dt + chrono::Duration::minutes(mins)
        }
        rec if rec.starts_with("custom_hours:") => {
            let hrs: i64 = rec.trim_start_matches("custom_hours:").parse().unwrap_or(1);
            dt + chrono::Duration::hours(hrs)
        }
        _ => return None,
    };

    Some(next_dt.to_rfc3339())
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_auto_recall_cross_session_multi_keyword() -> Result<()> {
        let db = Database::memory();
        db.create_session("sess-1", "Past Project Discussion")?;
        db.create_session("sess-2", "Current Chat")?;
        db.create_session("sess-laptop", "Hardware Discussions")?;

        // Save a fact in memory_store
        db.memory_save("project_tech", "Megnix AI is built with Tauri v2 and Rust")?;

        // Add historical messages in sess-1
        db.add_message("sess-1", "user", "How should we architect the Megnix AI project?")?;
        db.add_message("sess-1", "assistant", "We use a dual-ledger transcript engine for Megnix AI project state.")?;

        // Add historical messages in sess-laptop
        db.add_message("sess-laptop", "user", "What laptop should I get for 4K video editing?")?;
        db.add_message("sess-laptop", "assistant", "The MacBook Pro M3 Max or Dell XPS 16 are ideal for 4K video editing.")?;

        // 1. Query in sess-2 with multi-keyword query
        let query = "what you know about my project megnix ai";
        let recall = auto_recall_cross_session_context(&db, "sess-2", query, None);

        // Assert that both the saved fact and the relevant past turns were recalled
        assert!(recall.contains("Megnix AI is built with Tauri v2 and Rust"), "Should recall persistent fact");
        assert!(recall.contains("dual-ledger transcript engine") || recall.contains("How should we architect"), "Should recall matching past turn");

        // 2. Test deduplication against existing user details
        let existing = "Megnix AI is built with Tauri v2 and Rust";
        let dedup_recall = auto_recall_cross_session_context(&db, "sess-2", query, Some(existing));
        assert!(!dedup_recall.contains("[Fact 'project_tech']"), "Should deduplicate facts already in user context");

        // 3. Test casual greetings return EMPTY context (no random fallback dumps!)
        let casual_recall_1 = auto_recall_cross_session_context(&db, "sess-2", "hi", None);
        assert!(casual_recall_1.is_empty(), "Casual greeting 'hi' must return empty context");

        let casual_recall_2 = auto_recall_cross_session_context(&db, "sess-2", "hello, how are you today?", None);
        assert!(casual_recall_2.is_empty(), "Casual greeting 'hello, how are you today?' must return empty context");

        // 4. Test non-matching query returns EMPTY context
        let no_match_recall = auto_recall_cross_session_context(&db, "sess-2", "quantum gravity computation", None);
        assert!(no_match_recall.is_empty(), "Unrelated query with no matches must return empty context");

        // 5. Test specific keyword retrieval like laptop discussions
        let laptop_recall = auto_recall_cross_session_context(&db, "sess-2", "what laptop did you recommend earlier?", None);
        assert!(laptop_recall.contains("MacBook Pro M3 Max"), "Should recall laptop discussion from sess-laptop");
        assert!(laptop_recall.contains("Hardware Discussions"), "Should include session title for contextual grounding");

        Ok(())
    }

    #[test]
    fn test_scheduled_tasks_crud_and_due_query() -> Result<()> {
        let db = Database::memory();

        let task1 = ScheduledTask {
            id: "task-101".to_string(),
            title: "Meeting with Team".to_string(),
            description: Some("Q3 Roadmap alignment".to_string()),
            scheduled_time: "2026-09-15T14:00:00Z".to_string(),
            priority: "high".to_string(),
            situation: Some("Remind user to bring slides".to_string()),
            status: "pending".to_string(),
            created_by: "ai".to_string(),
            created_at: "2026-09-15T12:00:00Z".to_string(),
            triggered_at: None,
            recurrence: "none".to_string(),
            original_time: None,
            rescheduled_count: 0,
            last_run_at: None,
        };

        let task2 = ScheduledTask {
            id: "task-102".to_string(),
            title: "Dinner reservation".to_string(),
            description: None,
            scheduled_time: "2026-09-15T20:00:00Z".to_string(),
            priority: "medium".to_string(),
            situation: None,
            status: "pending".to_string(),
            created_by: "user".to_string(),
            created_at: "2026-09-15T12:00:00Z".to_string(),
            triggered_at: None,
            recurrence: "none".to_string(),
            original_time: None,
            rescheduled_count: 0,
            last_run_at: None,
        };

        // Create
        db.create_scheduled_task(&task1)?;
        db.create_scheduled_task(&task2)?;

        // List
        let all_tasks = db.list_scheduled_tasks(None)?;
        assert_eq!(all_tasks.len(), 2);

        // Due check at 15:00:00Z -> task1 is due, task2 is not
        let due = db.get_due_scheduled_tasks("2026-09-15T15:00:00Z")?;
        assert_eq!(due.len(), 1);
        assert_eq!(due[0].id, "task-101");

        // Mark task1 triggered
        db.update_scheduled_task_status("task-101", "triggered")?;
        let due_after = db.get_due_scheduled_tasks("2026-09-15T15:00:00Z")?;
        assert_eq!(due_after.len(), 0, "Triggered task should not be returned as pending due");

        // Delete task2
        db.delete_scheduled_task("task-102")?;
        let remaining = db.list_scheduled_tasks(None)?;
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].id, "task-101");

        Ok(())
    }

    #[test]
    fn test_scheduled_tasks_continuous_and_reschedule() -> Result<()> {
        let db = Database::memory();

        let recurring_task = ScheduledTask {
            id: "recur-1".to_string(),
            title: "Check System Health".to_string(),
            description: Some("Monitor CPU and logs".to_string()),
            scheduled_time: "2026-09-15T10:00:00Z".to_string(),
            priority: "medium".to_string(),
            situation: Some("Run diagnostic report".to_string()),
            status: "pending".to_string(),
            created_by: "ai".to_string(),
            created_at: "2026-09-15T08:00:00Z".to_string(),
            triggered_at: None,
            recurrence: "every_2h".to_string(),
            original_time: None,
            rescheduled_count: 0,
            last_run_at: None,
        };

        db.create_scheduled_task(&recurring_task)?;

        // Test computing next recurrence
        let next_time = compute_next_recurring_time(&recurring_task.scheduled_time, "every_2h");
        assert_eq!(next_time, Some("2026-09-15T12:00:00+00:00".to_string()));

        // Advance recurring task to next time
        db.advance_recurring_task("recur-1", &next_time.unwrap(), "2026-09-15T10:00:05Z")?;
        let tasks = db.list_scheduled_tasks(None)?;
        assert_eq!(tasks[0].scheduled_time, "2026-09-15T12:00:00+00:00");
        assert_eq!(tasks[0].last_run_at.as_deref(), Some("2026-09-15T10:00:05Z"));
        assert_eq!(tasks[0].status, "pending");

        // Test Postpone
        let postponed = db.reschedule_task("recur-1", "2026-09-15T13:00:00+00:00", "postponed", Some("User in lunch"))?;
        assert_eq!(postponed.scheduled_time, "2026-09-15T13:00:00+00:00");
        assert_eq!(postponed.rescheduled_count, 1);
        assert_eq!(postponed.original_time.as_deref(), Some("2026-09-15T12:00:00+00:00"));

        // Check history was logged
        let history = db.get_task_history(Some("recur-1"), 10)?;
        assert_eq!(history.len(), 1);
        assert_eq!(history[0].status, "postponed");
        assert!(history[0].report.as_ref().unwrap().contains("User in lunch"));

        // Record a finished work report
        let run_history = ScheduledTaskHistory {
            id: "hist-101".to_string(),
            task_id: "recur-1".to_string(),
            task_title: "Check System Health".to_string(),
            run_at: "2026-09-15T13:00:05Z".to_string(),
            status: "success".to_string(),
            report: Some("CPU usage: 12%, Memory: 4.2GB, All systems green.".to_string()),
            created_at: "2026-09-15T13:00:05Z".to_string(),
        };
        db.record_task_history(&run_history)?;

        let full_history = db.get_task_history(None, 10)?;
        assert_eq!(full_history.len(), 2);
        assert_eq!(full_history[0].status, "success");
        assert!(full_history[0].report.as_ref().unwrap().contains("All systems green"));

        Ok(())
    }
}


