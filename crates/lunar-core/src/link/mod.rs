//! Link layer: raw MAVLink transports (UDP, TCP, serial), signing policy, frame decoding
//! and link statistics.
//!
//! A [`Link`] knows nothing about vehicles. It turns bytes into [`Frame`]s and
//! [`MavMessage`]s into bytes. Vehicle tracking lives in [`crate::connection`].

mod codec;
mod config;
pub mod external_serial;
mod stats;
mod transport;
pub mod usb_ids;

pub use crate::identity::SourceIdentity;
pub use codec::{
    DecodedPacket, GCS_COMPONENT_ID, GCS_SYSTEM_ID, decode_datagram, decode_datagram_raw,
    encode_v2, encode_v2_signed,
};
pub use config::LinkConfig;
pub use external_serial::{
    ExternalPortInfo, ExternalSerialPort, ExternalSerialProvider, ExternalSerialStream,
    external_serial_provider, set_external_serial_provider,
};
pub use stats::{LinkStats, StatsTracker};
pub use transport::{Link, LinkOptions, LinkSender, ZeroReadRetry};

use std::time::Instant;

pub use mavlink::dialects::ardupilotmega::MavMessage;
pub use mavlink::{MavHeader, MavlinkVersion};

pub use crate::security::{RejectReason, Signature};

/// One accepted MAVLink packet.
#[derive(Debug, Clone)]
pub struct Frame {
    pub header: MavHeader,
    pub message: MavMessage,
    pub version: MavlinkVersion,
    pub signature: Signature,
    pub received_at: Instant,
}

/// A packet refused by the signing policy. Its payload is never acted on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RejectedFrame {
    pub header: MavHeader,
    pub message_id: u32,
    pub version: MavlinkVersion,
    pub reason: RejectReason,
}

/// What a link delivers.
#[derive(Debug, Clone)]
pub enum Incoming {
    Frame(Box<Frame>),
    Rejected(RejectedFrame),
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

#[cfg(test)]
pub(crate) fn codec_raw_packets_for_tests(buf: &[u8]) -> Vec<mavlink::MAVLinkMessageRaw> {
    codec::raw_packets(buf)
}
