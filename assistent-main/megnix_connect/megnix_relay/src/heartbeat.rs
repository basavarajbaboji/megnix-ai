//! Heartbeat monitor for detecting stale/dead connections.
//!
//! Runs as a background task that periodically checks all connected nodes'
//! last heartbeat timestamps and evicts nodes that exceed the timeout.

use std::time::Duration;

use tracing::{info, warn};

use crate::presence::PresenceStatus;
use crate::state::RelayState;

/// Default heartbeat interval (how often nodes should send heartbeats).
pub const HEARTBEAT_INTERVAL_SECS: u64 = 15;

/// Grace period: a node is marked stale after missing this many seconds.
pub const STALE_THRESHOLD_SECS: u64 = 30;

/// Eviction: a node is disconnected after missing heartbeats for this long.
pub const EVICT_THRESHOLD_SECS: u64 = 60;

/// Starts the background heartbeat checker loop.
///
/// This task runs indefinitely, scanning all presence records every
/// `check_interval` seconds and evicting nodes that exceed the timeout.
pub async fn run_heartbeat_checker(state: RelayState, check_interval: Duration) {
    info!(
        interval_secs = check_interval.as_secs(),
        stale_secs = STALE_THRESHOLD_SECS,
        evict_secs = EVICT_THRESHOLD_SECS,
        "Starting heartbeat checker"
    );

    loop {
        tokio::time::sleep(check_interval).await;

        let mut stale_nodes = Vec::new();
        let mut evict_nodes = Vec::new();

        // Scan all presence records.
        for mut entry in state.presence.iter_mut() {
            let since = entry.seconds_since_heartbeat();

            if since >= EVICT_THRESHOLD_SECS {
                evict_nodes.push(entry.node_id.clone());
            } else if since >= STALE_THRESHOLD_SECS
                && entry.status == PresenceStatus::Online
            {
                entry.mark_stale();
                stale_nodes.push(entry.node_id.clone());
            }
        }

        // Log stale nodes.
        for node_id in &stale_nodes {
            warn!(node_id = node_id.as_str(), "Node marked stale (missed heartbeats)");
        }

        // Evict dead nodes.
        for node_id in &evict_nodes {
            warn!(node_id = node_id.as_str(), "Evicting node (heartbeat timeout)");
            state.unregister_node(node_id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_threshold_ordering() {
        assert!(HEARTBEAT_INTERVAL_SECS < STALE_THRESHOLD_SECS);
        assert!(STALE_THRESHOLD_SECS < EVICT_THRESHOLD_SECS);
    }
}
