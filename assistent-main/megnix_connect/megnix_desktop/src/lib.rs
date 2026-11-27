pub mod store;
pub mod license;
pub mod qr;
pub mod pairing;
pub mod inputs;
pub mod simulator;
pub mod clipboard;
pub mod audio;
pub mod audit;
pub mod relay_client;

use std::net::SocketAddr;
use anyhow::Result;
use tracing::info;
use crate::pairing::{create_router, PairingPortal};

/// Spins up the background pairing Axum web server starting at the specified port.
/// Falls back to next ports if occupied, returning the bound port and JoinHandle.
pub async fn start_pairing_portal(
    state: PairingPortal,
    start_port: u16,
) -> Result<(u16, tokio::task::JoinHandle<()>)> {
    let app = create_router(state);
    
    let mut port = start_port;
    let listener = loop {
        let addr = SocketAddr::from(([0, 0, 0, 0], port));
        match tokio::net::TcpListener::bind(&addr).await {
            Ok(l) => break l,
            Err(e) => {
                if port >= start_port + 100 {
                    return Err(anyhow::anyhow!("Failed to bind pairing portal to any port in range: {}", e));
                }
                port += 1;
            }
        }
    };

    info!("Starting megnix Connect Pairing Portal on port {}", port);
    let handle = tokio::spawn(async move {
        if let Err(e) = axum::serve(listener, app).await {
            tracing::error!("Pairing portal server error: {}", e);
        }
    });

    Ok((port, handle))
}
