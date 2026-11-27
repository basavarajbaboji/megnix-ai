//! # megnix Protocol
//!
//! Core protocol types, envelope structures, and serialization schemas
//! for the megnix Connect mesh infrastructure.
//!
//! All cross-node communication flows through [`EventEnvelope`] to guarantee
//! consistent serialization, correlation tracing, and channel routing.

pub mod capabilities;
pub mod channel;
pub mod envelope;
pub mod error;
pub mod events;
pub mod identity;
pub mod pairing;
pub mod version;

pub use capabilities::{DeviceCapabilities, ResourceAdvertisement, ServiceType};
pub use channel::Channel;
pub use envelope::EventEnvelope;
pub use error::ProtocolError;
pub use events::{EventType, FileTransferEvent, MediaSource, StreamType, WebRtcSignal};
pub use identity::{LicenseTier, NodeState, NodeType, TrustLevel, WorkspaceRole};
pub use pairing::{PairingPackage, CURRENT_PAIRING_PACKAGE_VERSION};
pub use version::ProtocolInfo;
