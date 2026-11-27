// src-tauri/src/connectors/lifecycle.rs
use crate::connectors::context::ConnectorContext;
use crate::connectors::manifest::ConnectorManifest;
use anyhow::Result;
use async_trait::async_trait;

#[async_trait]
pub trait ConnectorLifecycle: Send + Sync {
    /// Manifest metadata for this connector
    fn manifest(&self) -> ConnectorManifest;

    /// Initialize connector with context
    async fn initialize(&self, ctx: &ConnectorContext) -> Result<()>;

    /// Connect / authenticate flow
    async fn connect(&self, ctx: &ConnectorContext, app: tauri::AppHandle) -> Result<()>;

    /// Disconnect and purge credentials
    async fn disconnect(&self, ctx: &ConnectorContext) -> Result<()>;

    /// Reconnect flow
    async fn reconnect(&self, ctx: &ConnectorContext, app: tauri::AppHandle) -> Result<()> {
        self.disconnect(ctx).await?;
        self.connect(ctx, app).await
    }

    /// Health check status
    async fn health_check(&self, ctx: &ConnectorContext) -> Result<bool>;

    /// Graceful shutdown
    async fn shutdown(&self, ctx: &ConnectorContext) -> Result<()> {
        let _ = ctx;
        Ok(())
    }
}
