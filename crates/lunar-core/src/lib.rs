//! LunarUAV core library: MAVLink links, event bus, vehicle state, parameters,
//! missions, calibration and firmware flows.
//!
//! Tauri-independent and unit-testable. Modules are added stage by stage
//! (see `docs/ROADMAP.md`).

pub mod calibration;
pub mod command;
pub mod connection;
pub mod ftp;
pub mod identity;
pub mod lang;
pub mod link;
pub mod logs;
pub mod mission;
pub mod params;
pub mod paths;
pub mod rtk;
pub mod security;
pub mod vehicle;

/// Version of the core crate, reported to the UI and to plugins (`core_api`).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_is_semver() {
        let parts: Vec<&str> = VERSION.split('.').collect();
        assert_eq!(parts.len(), 3);
        assert!(parts.iter().all(|p| p.parse::<u32>().is_ok()));
    }
}
