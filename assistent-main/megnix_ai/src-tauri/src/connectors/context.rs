// src-tauri/src/connectors/context.rs
use anyhow::Result;
use reqwest::Client;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::RwLock;

/// Centralized Config Service carrying OAuth Client IDs, secrets, and fallback endpoints
#[derive(Debug, Clone)]
pub struct ConfigService {
    config: HashMap<String, String>,
}

impl ConfigService {
    pub fn new() -> Self {
        let config = HashMap::new();
        Self { config }
    }

    pub fn get(&self, key: &str) -> Option<String> {
        self.config.get(key).cloned()
    }
}

/// Centralized Task Scheduler for background refresh & health monitoring
#[derive(Clone)]
pub struct TaskScheduler {
    tasks: Arc<RwLock<Vec<tokio::task::JoinHandle<()>>>>,
}

impl TaskScheduler {
    pub fn new() -> Self {
        Self {
            tasks: Arc::new(RwLock::new(Vec::new())),
        }
    }

    pub async fn spawn<F>(&self, task: F)
    where
        F: std::future::Future<Output = ()> + Send + 'static,
    {
        let handle = tokio::spawn(task);
        let mut tasks = self.tasks.write().await;
        tasks.push(handle);
    }
}

/// ConnectorContext - Shared dependency container passed to all connectors
#[derive(Clone)]
pub struct ConnectorContext {
    pub http_client: Client,
    pub config_service: ConfigService,
    pub task_scheduler: TaskScheduler,
}

impl ConnectorContext {
    pub fn new() -> Result<Self> {
        let http_client = Client::builder()
            .timeout(Duration::from_secs(30))
            .user_agent("MegnixAI-Connector/1.0")
            .build()?;

        Ok(Self {
            http_client,
            config_service: ConfigService::new(),
            task_scheduler: TaskScheduler::new(),
        })
    }
}
