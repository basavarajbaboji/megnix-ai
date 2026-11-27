//! megnix Relay Server — WebSocket coordination hub.
//!
//! Entry point for the relay binary. Starts:
//! 1. An Axum HTTP server with a WebSocket upgrade endpoint.
//! 2. A background heartbeat checker task.
//!
//! # Usage
//! ```bash
//! cargo run -p megnix_relay
//! ```
//!
//! The relay listens on `0.0.0.0:9890` by default.

use megnix_relay::start_relay_server;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // Initialize tracing subscriber.
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "megnix_relay=info".into()),
        )
        .init();

    start_relay_server(9890).await
}
