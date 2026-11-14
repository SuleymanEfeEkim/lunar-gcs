//! LunarUAV Plugin Host (SPEC 4 / Stage 8).
//!
//! Provides manifest parsing, dependency resolution with cycle detection and topological
//! ordering, plugin discovery, and lifecycle tracking.

pub mod api;
pub mod host;
pub mod manifest;
pub mod process;
pub mod resolver;
pub mod rpc;
pub mod runtime;
pub mod state;

pub use api::{HostCall, check_permission};
pub use host::{PluginDetail, PluginHost};
pub use manifest::{DiscoveredPlugin, ManifestError, PluginManifest};
pub use process::{PluginProcess, ProcessError, resolve_command};
pub use resolver::{ResolutionResult, resolve_plugins};
pub use runtime::{PluginRuntime, RuntimeConfig};
pub use state::PluginState;
