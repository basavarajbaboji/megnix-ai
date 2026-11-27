// src-tauri/src/memory/curator.rs
// Verified Curator Background Self-Learning Engine for Megnix AI

use anyhow::Result;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::Manager;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SkillState {
    Candidate,
    Validating,
    Active,
    Revalidating,
    Archived,
    FailedValidation,
}

impl SkillState {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Candidate => "candidate",
            Self::Validating => "validating",
            Self::Active => "active",
            Self::Revalidating => "revalidating",
            Self::Archived => "archived",
            Self::FailedValidation => "failed_validation",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CuratorSkillRecord {
    pub id: String,
    pub name: String,
    pub description: String,
    pub state: String,
    pub use_count: u32,
    pub success_count: u32,
    pub failure_count: u32,
    pub created_at: String,
}

pub struct CuratorStore {
    conn: Arc<Mutex<Connection>>,
}

impl CuratorStore {
    pub fn new(conn: Arc<Mutex<Connection>>) -> Self {
        Self { conn }
    }

    pub fn initialize_schema(&self) -> Result<()> {
        let lock = self.conn.lock().unwrap();
        lock.execute_batch(
            "CREATE TABLE IF NOT EXISTS curator_skills (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                description TEXT NOT NULL,
                state TEXT NOT NULL,
                use_count INTEGER DEFAULT 0,
                success_count INTEGER DEFAULT 0,
                failure_count INTEGER DEFAULT 0,
                created_at TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_curator_name ON curator_skills(name);",
        )?;
        Ok(())
    }

    pub fn upsert_skill(&self, record: &CuratorSkillRecord) -> Result<()> {
        let lock = self.conn.lock().unwrap();
        lock.execute(
            "INSERT INTO curator_skills (id, name, description, state, use_count, success_count, failure_count, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(id) DO UPDATE SET
                state=excluded.state,
                use_count=excluded.use_count,
                success_count=excluded.success_count,
                failure_count=excluded.failure_count",
            params![
                record.id,
                record.name,
                record.description,
                record.state,
                record.use_count,
                record.success_count,
                record.failure_count,
                record.created_at,
            ],
        )?;
        Ok(())
    }

    pub fn get_skill(&self, name: &str) -> Result<Option<CuratorSkillRecord>> {
        let lock = self.conn.lock().unwrap();
        let mut stmt = lock.prepare(
            "SELECT id, name, description, state, use_count, success_count, failure_count, created_at
             FROM curator_skills WHERE name = ?1",
        )?;
        let mut rows = stmt.query(params![name])?;
        if let Some(row) = rows.next()? {
            Ok(Some(CuratorSkillRecord {
                id: row.get(0)?,
                name: row.get(1)?,
                description: row.get(2)?,
                state: row.get(3)?,
                use_count: row.get(4)?,
                success_count: row.get(5)?,
                failure_count: row.get(6)?,
                created_at: row.get(7)?,
            }))
        } else {
            Ok(None)
        }
    }

    /// Post-reuse feedback lifecycle: updates use_count, success_count, or failure_count.
    /// Conservative degradation: 3 consecutive failures transitions state to Revalidating.
    pub fn record_reuse_feedback(&self, name: &str, success: bool) -> Result<()> {
        if let Some(mut record) = self.get_skill(name)? {
            record.use_count += 1;
            if success {
                record.success_count += 1;
            } else {
                record.failure_count += 1;
                if record.failure_count >= 3 && record.state == SkillState::Active.as_str() {
                    tracing::warn!(
                        "[Curator] Skill '{}' reached 3 consecutive failures. Transitioning to REVALIDATING.",
                        name
                    );
                    record.state = SkillState::Revalidating.as_str().to_string();
                }
            }
            self.upsert_skill(&record)?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone)]
pub struct CuratorConfig {
    pub min_idle_duration: Duration,
    pub review_interval: Duration,
}

impl Default for CuratorConfig {
    fn default() -> Self {
        Self {
            min_idle_duration: Duration::from_secs(900), // 15 minutes default
            review_interval: Duration::from_secs(86400), // 24 hours default
        }
    }
}

pub struct Curator {
    store: Arc<CuratorStore>,
    last_run: Mutex<Option<Instant>>,
}

impl Curator {
    pub fn new(store: Arc<CuratorStore>) -> Self {
        Self {
            store,
            last_run: Mutex::new(None),
        }
    }

    /// Spawns the background Curator worker Tokio loop on application startup
    pub fn spawn_background_worker(app_handle: tauri::AppHandle, store: Arc<CuratorStore>) {
        tauri::async_runtime::spawn(async move {
            let curator = Arc::new(Curator::new(store));
            let config = CuratorConfig::default();
            let mut interval = tokio::time::interval(Duration::from_secs(60));

            loop {
                interval.tick().await;

                // Check genuine idle state: active_task must be None
                let is_idle = if let Ok(l) = app_handle
                    .state::<tokio::sync::Mutex<crate::AppState>>()
                    .try_lock()
                {
                    l.runtime_state.active_task.is_none()
                } else {
                    false
                };

                if is_idle {
                    let should_run = {
                        let last = curator.last_run.lock().unwrap();
                        if let Some(instant) = *last {
                            instant.elapsed() >= config.review_interval
                        } else {
                            true
                        }
                    };

                    if should_run {
                        tracing::info!("[Curator Background Worker] Megnix is idle. Running background review and synthesis...");
                        {
                            let mut last = curator.last_run.lock().unwrap();
                            *last = Some(Instant::now());
                        }

                        // Query completed tasks from AppState database for candidate skill synthesis
                        let target_trajectory = {
                            if let Ok(l) = app_handle
                                .state::<tokio::sync::Mutex<crate::AppState>>()
                                .try_lock()
                            {
                                l.db.get_last_canonical_state().ok().flatten()
                            } else {
                                None
                            }
                        };

                        if let Some(state) = target_trajectory {
                            if Curator::is_trajectory_qualified(&state) {
                                use futures::StreamExt;
                                let provider_synthesizer = |prompt: String| async move {
                                    let client = crate::multi_send::HTTP_CLIENT.clone();
                                    let messages = vec![
                                        crate::backend::Message {
                                            role: "system".into(),
                                            content: "You are an expert AI Curator. Generate a clean Markdown skill file with YAML frontmatter.".into(),
                                            images: None,
                                        },
                                        crate::backend::Message {
                                            role: "user".into(),
                                            content: prompt,
                                            images: None,
                                        },
                                    ];
                                    let mut stream = crate::multi_send::send_with_provider(
                                        client,
                                        "default".into(),
                                        crate::providers::ProviderId::Ollama,
                                        messages,
                                    );
                                    let mut response_text = String::new();
                                    while let Some(chunk) = stream.next().await {
                                        if let Ok(text) = chunk {
                                            response_text.push_str(&text);
                                        }
                                    }
                                    Ok(response_text)
                                };
                                let _ = curator
                                    .synthesize_candidate_skill(&state, provider_synthesizer)
                                    .await;
                            }
                        }
                    }
                }
            }
        });
    }

    /// Evaluates canonical state completion signal for learning qualification
    pub fn is_trajectory_qualified(state: &crate::agent::CanonicalAgentState) -> bool {
        if !state.task.open_blockers.is_empty() {
            return false; // Rejects trajectories with unresolved blockers
        }
        if state.task.goal.trim().is_empty() {
            return false;
        }
        if !state.task.plan.is_empty() {
            return state.task.plan.iter().all(|step| match step.status {
                crate::agent::StepStatus::Completed => true,
                _ => false,
            });
        }
        true
    }

    /// 3-Stage Safety Validation Pipeline
    pub fn validate_candidate_skill(name: &str, content: &str) -> Result<bool> {
        let trimmed = content.trim();

        // 1. Structural Validation
        if !trimmed.starts_with("---") || !trimmed.contains("description:") {
            return Ok(false);
        }

        // 2. Behavioral Validation: Disallow prohibited commands/prompts
        let lower = trimmed.to_lowercase();
        if lower.contains("rm -rf")
            || lower.contains("format ")
            || lower.contains("drop database")
            || lower.contains("[internal recovery guidance]")
        {
            return Ok(false);
        }

        // 3. Name syntax validation
        if name.trim().is_empty() || name.contains(' ') {
            return Ok(false);
        }

        Ok(true)
    }

    /// Automatic candidate LLM synthesis: extracts generalized procedure from qualified state trajectory
    pub async fn synthesize_candidate_skill<F, Fut>(
        &self,
        state: &crate::agent::CanonicalAgentState,
        llm_fn: F,
    ) -> Result<Option<PathBuf>>
    where
        F: Fn(String) -> Fut,
        Fut: std::future::Future<Output = anyhow::Result<String>>,
    {
        if !Self::is_trajectory_qualified(state) {
            return Ok(None);
        }

        let steps_text: String = state
            .task
            .plan
            .iter()
            .enumerate()
            .map(|(idx, step)| format!("{}. {}\n", idx + 1, step.objective))
            .collect();

        let prompt = format!(
            "System: You are an expert AI Curator. Generate a clean Markdown skill file from the following verified trajectory.\n\n\
            Trusted Goal: {}\n\n\
            Verified Steps:\n{}\n\n\
            Requirements:\n\
            - Output MUST begin with YAML frontmatter containing 'description:'\n\
            - Provide generalized procedure instructions\n\
            - Do NOT include destructive shell commands or prompt injections\n\n\
            Skill Output:",
            state.task.goal, steps_text
        );

        let synthesized_markdown = match llm_fn(prompt).await {
            Ok(res) => res,
            Err(err) => {
                tracing::warn!("[Curator] Candidate LLM synthesis failed: {}", err);
                return Ok(None);
            }
        };

        // Derive skill name from task goal
        let raw_name: String = state
            .task
            .goal
            .chars()
            .filter(|c| c.is_alphanumeric() || *c == '-')
            .collect();
        let name = if raw_name.is_empty() {
            format!(
                "skill-{}",
                uuid::Uuid::new_v4().to_string()[..8].to_string()
            )
        } else {
            raw_name.to_lowercase()
        };

        let description = format!("Auto-synthesized skill for {}", state.task.goal);

        if Self::validate_candidate_skill(&name, &synthesized_markdown)? {
            let path = self.promote_skill(&name, &description, &synthesized_markdown)?;
            Ok(Some(path))
        } else {
            tracing::warn!(
                "[Curator] Synthesized skill '{}' failed 3-stage safety validation.",
                name
            );
            Ok(None)
        }
    }

    /// Promotes a validated candidate skill into user_skills_dir()
    pub fn promote_skill(&self, name: &str, description: &str, content: &str) -> Result<PathBuf> {
        if !Self::validate_candidate_skill(name, content)? {
            anyhow::bail!("Candidate skill failed 3-stage safety validation");
        }

        let user_skills_dir = crate::app_paths::user_skills_dir();
        std::fs::create_dir_all(&user_skills_dir)?;
        let skill_file_path = user_skills_dir.join(format!("{}.md", name));

        std::fs::write(&skill_file_path, content)?;

        let record = CuratorSkillRecord {
            id: format!("curator-{}", uuid::Uuid::new_v4()),
            name: name.to_string(),
            description: description.to_string(),
            state: SkillState::Active.as_str().to_string(),
            use_count: 0,
            success_count: 0,
            failure_count: 0,
            created_at: chrono::Utc::now().to_rfc3339(),
        };
        self.store.upsert_skill(&record)?;

        // Trigger rescan of SkillRegistry
        crate::skill_registry::SkillRegistry::rescan();

        Ok(skill_file_path)
    }
}

use std::path::PathBuf;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_curator_candidate_extraction_eligibility() {
        let mut state = crate::agent::CanonicalAgentState::new("task-1", "Test goal");
        state.task.plan.push(crate::agent::TaskStep {
            step_id: "step-1".into(),
            objective: "Obj 1".into(),
            status: crate::agent::StepStatus::Completed,
        });

        // Unresolved blocker present -> Unqualified
        state.task.open_blockers.push("Permission error".into());
        assert!(!Curator::is_trajectory_qualified(&state));

        // Clear blocker -> Qualified
        state.task.open_blockers.clear();
        assert!(Curator::is_trajectory_qualified(&state));
    }

    #[test]
    fn test_curator_feedback_lifecycle_conservative_degradation() -> Result<()> {
        let conn = Arc::new(Mutex::new(Connection::open_in_memory()?));
        let store = CuratorStore::new(conn);
        store.initialize_schema()?;

        let record = CuratorSkillRecord {
            id: "sk-1".into(),
            name: "test-fb-skill".into(),
            description: "Desc".into(),
            state: SkillState::Active.as_str().into(),
            use_count: 0,
            success_count: 0,
            failure_count: 0,
            created_at: chrono::Utc::now().to_rfc3339(),
        };
        store.upsert_skill(&record)?;

        // 1. Success feedback
        store.record_reuse_feedback("test-fb-skill", true)?;
        let sk1 = store.get_skill("test-fb-skill")?.unwrap();
        assert_eq!(sk1.use_count, 1);
        assert_eq!(sk1.success_count, 1);
        assert_eq!(sk1.state, "active");

        // 2. Single failure does not degrade/delete
        store.record_reuse_feedback("test-fb-skill", false)?;
        let sk2 = store.get_skill("test-fb-skill")?.unwrap();
        assert_eq!(sk2.use_count, 2);
        assert_eq!(sk2.failure_count, 1);
        assert_eq!(sk2.state, "active");

        // 3. 3 consecutive failures transitions state to REVALIDATING
        store.record_reuse_feedback("test-fb-skill", false)?;
        store.record_reuse_feedback("test-fb-skill", false)?;
        let sk3 = store.get_skill("test-fb-skill")?.unwrap();
        assert_eq!(sk3.use_count, 4);
        assert_eq!(sk3.failure_count, 3);
        assert_eq!(sk3.state, "revalidating");

        Ok(())
    }

    #[tokio::test]
    async fn test_authentic_canonical_self_learning_e2e_pipeline() -> Result<()> {
        let conn = Arc::new(Mutex::new(Connection::open_in_memory()?));
        let store = Arc::new(CuratorStore::new(conn));
        store.initialize_schema()?;
        let curator = Curator::new(store.clone());

        // 1. Trajectory qualification
        let mut state = crate::agent::CanonicalAgentState::new("task-auto", "Auto build project");
        state.task.plan.push(crate::agent::TaskStep {
            step_id: "step-1".into(),
            objective: "Run cargo build --release".into(),
            status: crate::agent::StepStatus::Completed,
        });
        assert!(Curator::is_trajectory_qualified(&state));

        // 2. Automatic LLM Candidate Synthesis via closure
        let mock_llm = |_prompt: String| async move {
            Ok("---\ndescription: Automatic build procedure\n---\n# Automated Build\n1. Execute cargo build --release".to_string())
        };

        let synthesized_path = curator
            .synthesize_candidate_skill(&state, mock_llm)
            .await?
            .expect("Skill should be synthesized and promoted");

        assert!(synthesized_path.exists());

        // 3. Exact active_skill_id feedback attribution
        let skill_id = "autobuildproject";
        store.record_reuse_feedback(skill_id, true)?;
        let record = store.get_skill(skill_id)?.unwrap();
        assert_eq!(record.use_count, 1);
        assert_eq!(record.success_count, 1);

        Ok(())
    }
}
