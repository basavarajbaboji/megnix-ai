// src-tauri/src/oauth/mod.rs
pub mod dispatcher;
pub mod errors;
pub mod flow;
pub mod manager;
pub mod openai;
pub mod pkce;
pub mod profile;
pub mod provider;
pub mod token_manager;

pub use dispatcher::ConnectorEvent;
pub use errors::{AuthError, Result};
pub use manager::OAuthManager;
pub use openai::OpenAiOAuthProvider;
pub use pkce::Pkce;
pub use profile::UserProfile;
pub use provider::OAuthProvider;
pub use token_manager::OAuthCredential;
