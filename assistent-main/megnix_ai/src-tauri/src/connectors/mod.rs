pub mod context;
pub mod lifecycle;
pub mod managed_toolchain;
pub mod manifest;
pub mod operation_registry;
pub mod registry;
pub mod tool_resolver;
pub mod traits;
pub mod universal_executor;

pub use context::{ConfigService, ConnectorContext, TaskScheduler};
pub use lifecycle::ConnectorLifecycle;
pub use manifest::{AuthType, ConnectorManifest};
pub use operation_registry::{OperationRegistry, OperationSpec};
pub use registry::ConnectorRegistry;
pub use tool_resolver::ToolResolver;
pub use traits::{Connector, ConnectorMetadata, SafetyLevel, ToolDefinition};
pub use universal_executor::UniversalExecutor;

use std::sync::Arc;

pub type SharedRegistry = Arc<ConnectorRegistry>;
