//! Node identity, trust, workspace topology, and licensing types.
//!
//! These types define the "who" and "what" of every node in the
//! megnix mesh — separating human identity (`user_id`) from
//! node identity (`device_id`), and treating IP/DNS as routes
//! rather than identities.

use serde::{Deserialize, Serialize};

// ── Workspace ───────────────────────────────────────────────────────

/// A workspace is the top-level organizational boundary.
/// All nodes, users, and trust records belong to exactly one workspace.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Workspace {
    /// Unique workspace identifier (UUID v4).
    pub workspace_id: String,

    /// The license owner who created this workspace.
    pub owner_id: String,

    /// Corporate or organizational grouping ID.
    pub organization_id: String,

    /// Unix timestamp of workspace creation.
    pub created_at: u64,

    /// License tier governing feature flags and slot limits.
    pub license_tier: LicenseTier,
}

// ── License Tier ────────────────────────────────────────────────────

/// License tiers controlling feature flags and concurrent session limits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LicenseTier {
    /// Free tier: basic chat sync, single slot.
    Free,
    /// Pro tier: remote desktop, file transfer, single slot.
    Pro,
    /// Enterprise tier: multi-slot, RBAC, audit, model hosting.
    Enterprise,
}

// ── Node Type ───────────────────────────────────────────────────────

/// The physical/logical type of a node in the workspace mesh.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NodeType {
    Desktop,
    Mobile,
    Server,
    Browser,
    Embedded,
}

// ── Node State Machine ──────────────────────────────────────────────

/// Lifecycle states for a node in the workspace.
///
/// State transitions are enforced by the session FSM:
/// ```text
/// Unpaired → Pairing → Verifying → Connected ⇄ Relaying
///                                       ↓           ↓
///                                   Suspended    Offline
///                                       ↓
///                                    Revoked
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NodeState {
    /// Node has never been paired with this workspace.
    Unpaired,
    /// Pairing handshake is in progress.
    Pairing,
    /// Cryptographic verification of identity is underway.
    Verifying,
    /// Fully authenticated and actively communicating.
    Connected,
    /// Connected through the relay (no direct link).
    Relaying,
    /// Temporarily blocked by an admin or policy.
    Suspended,
    /// Permanently blacklisted — cannot reconnect.
    Revoked,
    /// Not currently reachable.
    Offline,
}

impl NodeState {
    /// Returns `true` if this state allows active communication.
    pub fn is_active(&self) -> bool {
        matches!(self, NodeState::Connected | NodeState::Relaying)
    }

    /// Returns `true` if this node can attempt to reconnect.
    pub fn can_reconnect(&self) -> bool {
        matches!(
            self,
            NodeState::Connected | NodeState::Relaying | NodeState::Offline | NodeState::Verifying
        )
    }
}

// ── Workspace Role (RBAC) ───────────────────────────────────────────

/// Role-based access control for workspace membership.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkspaceRole {
    /// Read-only observer.
    Viewer,
    /// Standard participant.
    Member,
    /// Can manage members and limited settings.
    Manager,
    /// Full administrative control.
    Admin,
    /// Workspace creator with ultimate authority.
    Owner,
}

// ── Trust Level ─────────────────────────────────────────────────────

/// Trust classification determining what operations a node may perform.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrustLevel {
    /// Newly paired and awaiting explicit approval.
    Pending,
    /// Full access based on granted permissions.
    Trusted,
    /// Limited operations allowed.
    Restricted,
    /// Permanent blacklist.
    Revoked,
}

// ── Trust Record ────────────────────────────────────────────────────

/// A trust record binds a node's cryptographic identity to its
/// workspace membership, role, and permission set.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrustRecord {
    /// Node public key digest (identity = public key).
    pub device_id: String,

    /// Ed25519 public key bytes.
    pub public_key: Vec<u8>,

    /// The workspace this node belongs to.
    pub workspace_id: String,

    /// The human user who owns this node.
    pub user_id: String,

    /// License owner ID.
    pub owner_id: String,

    /// Organization ID.
    pub organization_id: String,

    /// Physical/logical node type.
    pub node_type: NodeType,

    /// RBAC role within the workspace.
    pub role: WorkspaceRole,

    /// Current trust classification.
    pub trust_level: TrustLevel,

    /// Granted operational permissions.
    pub permissions: PermissionSet,

    /// Unix timestamp of last verified communication.
    pub last_seen: u64,

    /// Monotonically increasing version counter for conflict resolution.
    pub trust_version: u32,
}

// ── Permission Set ──────────────────────────────────────────────────

/// Fine-grained permission flags for node operations.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PermissionSet {
    pub view_screen: bool,
    pub control_keyboard: bool,
    pub control_mouse: bool,
    pub access_files: bool,
    pub access_agents: bool,
    pub access_models: bool,
    pub manage_devices: bool,
    pub manage_permissions: bool,
    pub manage_workspace: bool,
    pub view_audit_log: bool,
}

impl PermissionSet {
    /// Full permissions (Owner-level).
    pub fn full() -> Self {
        Self {
            view_screen: true,
            control_keyboard: true,
            control_mouse: true,
            access_files: true,
            access_agents: true,
            access_models: true,
            manage_devices: true,
            manage_permissions: true,
            manage_workspace: true,
            view_audit_log: true,
        }
    }

    /// View-only permissions (Viewer-level).
    pub fn view_only() -> Self {
        Self {
            view_screen: true,
            control_keyboard: false,
            control_mouse: false,
            access_files: false,
            access_agents: false,
            access_models: false,
            manage_devices: false,
            manage_permissions: false,
            manage_workspace: false,
            view_audit_log: false,
        }
    }

    /// No permissions (default for unpaired nodes).
    pub fn none() -> Self {
        Self {
            view_screen: false,
            control_keyboard: false,
            control_mouse: false,
            access_files: false,
            access_agents: false,
            access_models: false,
            manage_devices: false,
            manage_permissions: false,
            manage_workspace: false,
            view_audit_log: false,
        }
    }
}

impl Default for PermissionSet {
    fn default() -> Self {
        Self::none()
    }
}

// ── Feature Flags ───────────────────────────────────────────────────

/// License-gated feature flags controlling what capabilities are available.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FeatureFlags {
    pub remote_control: bool,
    pub screen_stream: bool,
    pub model_hosting: bool,
    pub file_transfer: bool,
    pub agent_execution: bool,
}

impl FeatureFlags {
    /// Feature flags for a given license tier.
    pub fn for_tier(tier: LicenseTier) -> Self {
        match tier {
            LicenseTier::Free => Self {
                remote_control: false,
                screen_stream: false,
                model_hosting: false,
                file_transfer: false,
                agent_execution: false,
            },
            LicenseTier::Pro => Self {
                remote_control: true,
                screen_stream: true,
                model_hosting: false,
                file_transfer: true,
                agent_execution: true,
            },
            LicenseTier::Enterprise => Self {
                remote_control: true,
                screen_stream: true,
                model_hosting: true,
                file_transfer: true,
                agent_execution: true,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_node_state_active() {
        assert!(NodeState::Connected.is_active());
        assert!(NodeState::Relaying.is_active());
        assert!(!NodeState::Offline.is_active());
        assert!(!NodeState::Revoked.is_active());
    }

    #[test]
    fn test_node_state_reconnect() {
        assert!(NodeState::Offline.can_reconnect());
        assert!(NodeState::Connected.can_reconnect());
        assert!(!NodeState::Revoked.can_reconnect());
        assert!(!NodeState::Suspended.can_reconnect());
    }

    #[test]
    fn test_workspace_role_ordering() {
        assert!(WorkspaceRole::Owner > WorkspaceRole::Admin);
        assert!(WorkspaceRole::Admin > WorkspaceRole::Manager);
        assert!(WorkspaceRole::Manager > WorkspaceRole::Member);
        assert!(WorkspaceRole::Member > WorkspaceRole::Viewer);
    }

    #[test]
    fn test_permission_set_full() {
        let perms = PermissionSet::full();
        assert!(perms.view_screen);
        assert!(perms.manage_workspace);
    }

    #[test]
    fn test_permission_set_none() {
        let perms = PermissionSet::none();
        assert!(!perms.view_screen);
        assert!(!perms.manage_workspace);
    }

    #[test]
    fn test_feature_flags_by_tier() {
        let free = FeatureFlags::for_tier(LicenseTier::Free);
        assert!(!free.remote_control);
        assert!(!free.file_transfer);

        let pro = FeatureFlags::for_tier(LicenseTier::Pro);
        assert!(pro.remote_control);
        assert!(pro.file_transfer);
        assert!(!pro.model_hosting);

        let enterprise = FeatureFlags::for_tier(LicenseTier::Enterprise);
        assert!(enterprise.model_hosting);
    }
}
