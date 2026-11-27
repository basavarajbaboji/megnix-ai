use std::sync::Arc;
use std::time::Instant;
use tokio::sync::RwLock;
use tokio_util::sync::CancellationToken;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
pub enum TaskStatus {
    Running { step: String },
    Completed,
    Cancelled,
    Failed { error: String },
}

#[derive(Clone)]
pub struct TaskHandle {
    pub id: String,
    pub cancel_token: CancellationToken,
    pub status: Arc<RwLock<TaskStatus>>,
    pub created_at: Instant,
}

impl TaskHandle {
    pub fn new(id: String) -> Self {
        Self {
            id,
            cancel_token: CancellationToken::new(),
            status: Arc::new(RwLock::new(TaskStatus::Running {
                step: "Initializing".to_string(),
            })),
            created_at: Instant::now(),
        }
    }
}
