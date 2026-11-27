use crate::config::Config;
use crate::database::Database;
use parking_lot::RwLock;
use std::sync::Arc;

/// Domain-scoped Database State
pub type DatabasePool = Database;

/// Thread-safe in-memory Config Manager with non-blocking synchronous reads
#[derive(Clone)]
pub struct ConfigManager {
    inner: Arc<RwLock<Config>>,
}

impl ConfigManager {
    pub fn new(initial: Config) -> Self {
        Self {
            inner: Arc::new(RwLock::new(initial)),
        }
    }

    /// Read configuration without locking AppState or touching disk
    pub fn get(&self) -> Config {
        self.inner.read().clone()
    }

    /// Mutate configuration, saving to disk and updating in-memory cache
    pub fn update<F>(&self, f: F) -> Result<(), String>
    where
        F: FnOnce(&mut Config),
    {
        let mut guard = self.inner.write();
        f(&mut guard);
        crate::config::save_config(&guard).map_err(|e| e.to_string())
    }
}
