//! Official read-only plugins for LunarUAV:
//! - `ucus-defteri` (flight logbook)
//! - `uyari-kurallari` (custom alert rules)
//! - `telemetri-kaydedici` (telemetry CSV recorder + UDP stream)

pub mod alert_rules;
pub mod common;
pub mod logbook;
pub mod recorder;
