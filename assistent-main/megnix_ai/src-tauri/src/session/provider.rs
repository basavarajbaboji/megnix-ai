// src-tauri/src/session/provider.rs
use anyhow::Result;
use async_trait::async_trait;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionState {
    Disconnected,
    Connecting,
    AwaitingCode,
    AwaitingPassword,
    Connected { account_name: String },
    Error(String),
}

#[async_trait]
pub trait SessionProvider: Send + Sync {
    fn session_id(&self) -> &'static str;
    async fn state(&self) -> SessionState;
    async fn disconnect(&self) -> Result<()>;
    async fn health_check(&self) -> Result<bool>;
}
