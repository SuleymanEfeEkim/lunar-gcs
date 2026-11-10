//! Link layer: raw MAVLink transports (UDP, TCP; serial later), frame decoding and link statistics.
//!
//! A [`Link`] knows nothing about vehicles. It turns bytes into [`Frame`]s and
//! [`MavMessage`]s into bytes. Vehicle tracking lives in [`crate::connection`].

mod codec;
mod config;
mod stats;
mod transport;
pub mod usb_ids;

pub use codec::{GCS_COMPONENT_ID, GCS_SYSTEM_ID, decode_datagram, encode_v2};
pub use config::LinkConfig;
pub use stats::{LinkStats, StatsTracker};
pub use transport::{Link, LinkSender};

use std::time::Instant;

pub use mavlink::dialects::ardupilotmega::MavMessage;
pub use mavlink::{MavHeader, MavlinkVersion};

/// One decoded MAVLink packet as received from the link.
#[derive(Debug, Clone)]
pub struct Frame {
    pub header: MavHeader,
    pub message: MavMessage,
    pub version: MavlinkVersion,
    /// MAVLink 2 signature present (incompatibility flag). Verification comes with the security layer.
    pub signed: bool,
    pub received_at: Instant,
}

#[derive(Debug, thiserror::Error)]
pub enum LinkError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error(
        "invalid link address '{0}' (expected udp:IP:PORT, udpout:HOST:PORT, tcp:HOST:PORT or serial:PORT[:BAUD])"
    )]
    InvalidAddress(String),
    #[error("connection to {0} timed out")]
    ConnectTimeout(String),
    #[error("serial port error: {0}")]
    Serial(String),
    #[error("link is closed")]
    Closed,
    #[error("failed to encode message: {0}")]
    Encode(String),
}
