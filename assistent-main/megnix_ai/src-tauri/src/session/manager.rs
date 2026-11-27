// src-tauri/src/session/manager.rs
use crate::session::provider::{SessionProvider, SessionState};
use anyhow::Result;
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::RwLock;

pub struct SessionManager {
    providers: RwLock<HashMap<String, Arc<dyn SessionProvider>>>,
}

impl SessionManager {
    pub fn new() -> Self {
        Self {
            providers: RwLock::new(HashMap::new()),
        }
    }

    pub async fn register(&self, provider: Arc<dyn SessionProvider>) {
        let mut map = self.providers.write().await;
        map.insert(provider.session_id().to_string(), provider);
    }

    pub async fn get_state(&self, session_id: &str) -> Option<SessionState> {
        let map = self.providers.read().await;
        if let Some(p) = map.get(session_id) {
            Some(p.state().await)
        } else {
            None
        }
    }

    pub async fn disconnect(&self, session_id: &str) -> Result<()> {
        let map = self.providers.read().await;
        if let Some(p) = map.get(session_id) {
            p.disconnect().await?;
        }
        Ok(())
    }
}
