// src-tauri/src/runtime/services/mod.rs
// Services Module Root.

pub mod browser;
pub mod diagnostics;
pub mod filesystem;
pub mod git;
pub mod search;
pub mod terminal;

pub use browser::BrowserService;
pub use diagnostics::DiagnosticsService;
pub use filesystem::FileSystemService;
pub use git::GitService;
pub use search::SearchService;
pub use terminal::TerminalService;

use crate::runtime::service_registry::ServiceRegistry;
use std::sync::Arc;

/// Helper function to create a ServiceRegistry pre-populated with all default
/// agent tool service integrations.
pub fn create_default_registry() -> ServiceRegistry {
    let mut registry = ServiceRegistry::new();

    registry.register(Arc::new(TerminalService));
    registry.register(Arc::new(FileSystemService));
    registry.register(Arc::new(BrowserService));
    registry.register(Arc::new(SearchService));
    registry.register(Arc::new(GitService));
    registry.register(Arc::new(DiagnosticsService));

    registry
}
