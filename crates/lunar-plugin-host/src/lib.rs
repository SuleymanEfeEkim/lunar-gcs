//! LunarUAV Plugin Host (SPEC 4 / Stage 8).
//!
//! Provides manifest parsing, dependency resolution with cycle detection and topological
//! ordering, plugin discovery, and lifecycle tracking.

pub mod host;
pub mod manifest;
pub mod resolver;
pub mod state;

pub use host::{PluginDetail, PluginHost};
pub use manifest::{DiscoveredPlugin, ManifestError, PluginManifest};
pub use resolver::{ResolutionResult, resolve_plugins};
pub use state::PluginState;
