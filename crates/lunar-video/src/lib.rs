//! `lunar-video`: UAV camera video processing and streaming.
//!
//! Handles:
//! - UDP RTP H.264 stream reception and RFC 6184 depacketisation
//! - RTSP H.264 client via the `retina` crate
//! - Access unit assembly (Annex-B) and framed transport for Tauri UI consumption

pub mod error;
pub mod manager;
pub mod rfc6184;
pub mod rtsp;
pub mod udp;

pub use error::VideoError;
pub use manager::VideoManager;
pub use rfc6184::{AccessUnit, H264Depacketizer, RtpError, RtpHeader, RtpPacket, pack_frame};
