// src-tauri/src/connectors/registry.rs
use super::traits::Connector;
use anyhow::{anyhow, Result};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::RwLock;

pub type SharedConnector = Arc<dyn Connector>;

pub struct ConnectorRegistry {
    connectors: RwLock<HashMap<String, SharedConnector>>,
}

impl ConnectorRegistry {
    pub fn new() -> Self {
        Self {
            connectors: RwLock::new(HashMap::new()),
        }
    }

    /// Register a new connector instance (e.g., after OAuth success)
    pub async fn register(&self, connector: SharedConnector) {
        let mut map = self.connectors.write().await;
        map.insert(connector.id(), connector);
    }

    /// Remove a connector (disconnect)
    pub async fn unregister(&self, id: &str) {
        let mut map = self.connectors.write().await;
        map.remove(id);
    }

    /// Get a specific connector by ID (supports aliases like 'google', 'microsoft', 'telegram')
    pub async fn get(&self, id: &str) -> Option<SharedConnector> {
        let map = self.connectors.read().await;
        if let Some(connector) = map.get(id) {
            return Some(connector.clone());
        }

        let clean = id.to_lowercase();
        map.values()
            .find(|c| {
                let cid = c.id().to_lowercase();
                let provider = c.provider().to_lowercase();
                cid == clean
                    || provider == clean
                    || cid.starts_with(&clean)
                    || clean.starts_with(&provider)
            })
            .cloned()
    }

    /// List all registered connectors
    pub async fn list(&self) -> Vec<SharedConnector> {
        let map = self.connectors.read().await;
        map.values().cloned().collect()
    }

    /// Find connectors by capability
    pub async fn find_by_capability(&self, capability: &str) -> Vec<SharedConnector> {
        let map = self.connectors.read().await;
        map.values()
            .filter(|c| c.capabilities().contains(&capability.to_string()))
            .cloned()
            .collect()
    }

    /// Execute an action on a specific connector
    pub async fn execute(
        &self,
        connector_id: &str,
        action: &str,
        params: serde_json::Value,
    ) -> Result<serde_json::Value> {
        let connector = self
            .get(connector_id)
            .await
            .ok_or_else(|| anyhow!("Connector '{}' not found", connector_id))?;

        connector.execute(action, params).await
    }

    pub async fn connect(&self, connector_id: &str, app: tauri::AppHandle) -> Result<()> {
        let connector = self
            .get(connector_id)
            .await
            .ok_or_else(|| anyhow!("Connector '{}' not found", connector_id))?;

        tokio::spawn(async move {
            if let Err(e) = connector.connect(app).await {
                eprintln!("Connector '{}' connection failed: {}", connector.id(), e);
            }
        });

        Ok(())
    }

    /// List metadata for all registered connectors
    pub async fn list_metadata(&self) -> Vec<super::traits::ConnectorMetadata> {
        let map = self.connectors.read().await;
        map.values().map(|c| c.metadata()).collect()
    }
}
