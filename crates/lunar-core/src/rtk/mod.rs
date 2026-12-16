//! RTK GPS correction ingestion and MAVLink `GPS_RTCM_DATA` injection.
//!
//! Supports NTRIP v1/v2 casters (with optional `$GPGGA` position reporting for VRS)
//! and local serial base stations (e.g. u-blox F9P/M8P) streaming RTCM3 frames.

pub mod inject;
pub mod ntrip;
pub mod rtcm;
pub mod source;

pub use inject::rtcm_to_mavlink;
pub use ntrip::{MountpointEntry, NtripError, fetch_sourcetable, gga_sentence, parse_sourcetable};
pub use rtcm::{RtcmFrame, RtcmParser, crc24q};
pub use source::{RtkHandle, RtkInjector, RtkPosition, RtkSource, RtkState, RtkStatus};
