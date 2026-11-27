//! # megnix Relay
//!
//! Stateless WebSocket coordination server for the megnix Connect mesh.
//!
//! The relay is intentionally "stupid" — it does NOT:
//! - Store files or database tables
//! - Decrypt or inspect payload bytes
//! - Host AI models or execute agents
//!
//! It ONLY:
//! - Tracks node presence (online/offline/last_seen)
//! - Forwards opaque EventEnvelopes between workspace nodes
//! - Monitors heartbeats and evicts stale connections
//! - Caches workspace ↔ node registrations in memory

pub mod presence;
pub mod forwarder;
pub mod heartbeat;
pub mod state;
pub mod error;

use std::net::SocketAddr;
use std::time::Duration;

use axum::{
    Router,
    extract::State,
    extract::ws::{Message, WebSocket, WebSocketUpgrade},
    response::IntoResponse,
    routing::get,
};
use futures_util::{SinkExt, StreamExt};
use tokio::sync::mpsc;
use tracing::{error, info, warn};

use megnix_protocol::identity::NodeType;
use crate::presence::NodePresence;
use crate::state::{NodeConnection, RelayState};

/// Runs the background coordination relay server at the specified port.
pub async fn start_relay_server(port: u16) -> anyhow::Result<()> {
    let state = RelayState::new();

    // Start background heartbeat checker.
    let hb_state = state.clone();
    tokio::spawn(async move {
        heartbeat::run_heartbeat_checker(hb_state, Duration::from_secs(10)).await;
    });

    // Build Axum router.
    let app = Router::new()
        .route("/ws", get(ws_handler))
        .route("/health", get(health_handler))
        .with_state(state);

    let addr = SocketAddr::from(([0, 0, 0, 0], port));
    info!("megnix Relay listening on {}", addr);

    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;

    Ok(())
}

/// Health check endpoint for monitoring.
async fn health_handler(State(state): State<RelayState>) -> impl IntoResponse {
    let count = state.connection_count();
    format!("{{\"status\":\"ok\",\"connections\":{}}}", count)
}

/// WebSocket upgrade handler.
async fn ws_handler(
    ws: WebSocketUpgrade,
    State(state): State<RelayState>,
) -> impl IntoResponse {
    ws.on_upgrade(move |socket| handle_connection(socket, state))
}

/// Handle a single WebSocket connection lifecycle.
async fn handle_connection(socket: WebSocket, state: RelayState) {
    let (mut ws_sender, mut ws_receiver) = socket.split();

    // ── Step 1: Wait for registration message ──
    let registration = match ws_receiver.next().await {
        Some(Ok(Message::Text(text))) => {
            match serde_json::from_str::<RegistrationMessage>(text.as_str()) {
                Ok(reg) => reg,
                Err(e) => {
                    warn!("Invalid registration message: {}", e);
                    return;
                }
            }
        }
        _ => {
            warn!("Expected text registration message as first frame");
            return;
        }
    };

    let node_id = registration.node_id.clone();
    let workspace_id = registration.workspace_id.clone();

    info!(
        node_id = node_id.as_str(),
        workspace_id = workspace_id.as_str(),
        node_type = ?registration.node_type,
        "Node connected"
    );

    // ── Step 2: Set up outbound channel ──
    let (tx, mut rx) = mpsc::unbounded_channel::<Vec<u8>>();

    // Register the node.
    state.register_node(NodeConnection {
        node_id: node_id.clone(),
        workspace_id: workspace_id.clone(),
        sender: tx,
    });

    // Set initial presence.
    state.presence.insert(
        node_id.clone(),
        NodePresence::new(
            node_id.clone(),
            workspace_id.clone(),
            registration.node_type,
            None,
        ),
    );

    // ── Step 3: Spawn outbound writer task ──
    let writer_handle = tokio::spawn(async move {
        while let Some(msg_bytes) = rx.recv().await {
            if ws_sender
                .send(Message::Binary(msg_bytes.into()))
                .await
                .is_err()
            {
                break;
            }
        }
    });

    // ── Step 4: Read inbound messages ──
    while let Some(msg_result) = ws_receiver.next().await {
        match msg_result {
            Ok(Message::Close(_)) => {
                info!(node_id = node_id.as_str(), "Node disconnected (close frame)");
                break;
            }
            Ok(Message::Ping(_)) | Ok(Message::Pong(_)) => {
                // WebSocket-level ping/pong — handled by axum/tungstenite.
                continue;
            }
            Ok(Message::Text(text)) => {
                let text_str = text.as_str();

                if text_str.trim() == "ping" {
                    // Application-level heartbeat ping.
                    if let Some(mut presence) = state.presence.get_mut(&node_id) {
                        presence.heartbeat();
                    }
                    continue;
                }

                println!("[RELAY SERVER] Received text message from node {}: {}", node_id, text_str);

                // Forward text envelope to recipients.
                if let Err(e) =
                    forwarder::forward_envelope(&state, &node_id, text_str.as_bytes()).await
                {
                    println!("[RELAY SERVER] Text forward error: {}", e);
                    warn!(node_id = node_id.as_str(), "Forward error: {}", e);
                }
            }
            Ok(Message::Binary(data)) => {
                println!("[RELAY SERVER] Received binary message from node {} of length {}", node_id, data.len());
                // Forward binary envelope to recipients.
                if let Err(e) =
                    forwarder::forward_envelope(&state, &node_id, &data).await
                {
                    println!("[RELAY SERVER] Binary forward error: {}", e);
                    warn!(node_id = node_id.as_str(), "Forward error: {}", e);
                }
            }
            Err(e) => {
                error!(node_id = node_id.as_str(), "WebSocket error: {}", e);
                break;
            }
        }
    }

    // ── Step 5: Cleanup ──
    info!(node_id = node_id.as_str(), "Cleaning up connection");
    state.unregister_node(&node_id);
    writer_handle.abort();
}

/// Registration message sent by a node as its first WebSocket frame.
#[derive(Debug, serde::Deserialize)]
struct RegistrationMessage {
    node_id: String,
    workspace_id: String,
    node_type: NodeType,
}
