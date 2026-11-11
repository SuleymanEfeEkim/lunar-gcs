//! UDP RTP video receiver.
//!
//! Listens on a UDP port (e.g. `udp://0.0.0.0:5600`), receives H.264 RTP datagrams,
//! depacketises them according to RFC 6184, and produces Annex-B access units.

use std::net::SocketAddr;
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::net::UdpSocket;
use tokio::sync::mpsc;
use tracing::{debug, error, info, warn};
use url::Url;

use crate::error::VideoError;
use crate::rfc6184::{H264Depacketizer, pack_frame};

/// Parses a UDP URL into a local bind [`SocketAddr`].
///
/// Supports:
/// - `udp://0.0.0.0:5600`
/// - `udp://127.0.0.1:5600`
/// - `udp://:5600`
/// - `0.0.0.0:5600`
pub fn parse_udp_addr(input: &str) -> Result<SocketAddr, VideoError> {
    let raw = input.trim();
    let without_scheme = raw.strip_prefix("udp://").unwrap_or(raw);

    // Handle ":5600" or empty host
    let addr_str = if let Some(stripped) = without_scheme.strip_prefix(':') {
        format!("0.0.0.0:{stripped}")
    } else if let Ok(parsed_url) = Url::parse(raw) {
        if parsed_url.scheme() == "udp" {
            let host = parsed_url.host_str().unwrap_or("0.0.0.0");
            let port = parsed_url
                .port()
                .ok_or_else(|| VideoError::InvalidUrl("missing UDP port".into()))?;
            format!("{host}:{port}")
        } else {
            without_scheme.to_string()
        }
    } else {
        without_scheme.to_string()
    };

    addr_str
        .parse::<SocketAddr>()
        .map_err(|e| VideoError::InvalidUrl(format!("invalid UDP address '{input}': {e}")))
}

/// Runs the UDP RTP reception loop until the sender channel is closed or an unrecoverable error occurs.
///
/// Drops frames when the destination channel is full to prevent unbounded queueing.
pub async fn run_udp_receiver(
    addr: SocketAddr,
    frame_tx: mpsc::Sender<Vec<u8>>,
) -> Result<(), VideoError> {
    let socket = UdpSocket::bind(addr)
        .await
        .map_err(|e| VideoError::BindFailed(format!("failed to bind UDP {addr}: {e}")))?;

    info!(%addr, "UDP RTP video receiver listening");

    let mut buf = vec![0u8; 65535];
    let mut depacketizer = H264Depacketizer::new();

    loop {
        if frame_tx.is_closed() {
            debug!("video frame receiver closed, exiting UDP loop");
            break;
        }

        let n = match socket.recv(&mut buf).await {
            Ok(bytes) => bytes,
            Err(err) => {
                warn!(%err, "error receiving UDP packet");
                continue;
            }
        };

        if n == 0 {
            continue;
        }

        match depacketizer.process_packet(&buf[..n]) {
            Ok(Some(au)) => {
                let now_us = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_micros() as u64)
                    .unwrap_or(0);

                let packed = pack_frame(au.is_keyframe, now_us, &au.data);

                // Non-blocking send: drop frame if consumer is lagging behind
                match frame_tx.try_send(packed) {
                    Ok(()) => {}
                    Err(mpsc::error::TrySendError::Full(_)) => {
                        debug!("dropping video frame: IPC consumer lagging");
                    }
                    Err(mpsc::error::TrySendError::Closed(_)) => {
                        debug!("IPC channel closed, terminating UDP receiver");
                        break;
                    }
                }
            }
            Ok(None) => {}
            Err(err) => {
                debug!(%err, "ignoring invalid RTP packet");
            }
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_udp_addresses() {
        let a1 = parse_udp_addr("udp://0.0.0.0:5600").expect("valid");
        assert_eq!(a1, "0.0.0.0:5600".parse().unwrap());

        let a2 = parse_udp_addr("udp://127.0.0.1:5600").expect("valid");
        assert_eq!(a2, "127.0.0.1:5600".parse().unwrap());

        let a3 = parse_udp_addr("udp://:5600").expect("valid");
        assert_eq!(a3, "0.0.0.0:5600".parse().unwrap());

        let a4 = parse_udp_addr("0.0.0.0:5600").expect("valid");
        assert_eq!(a4, "0.0.0.0:5600".parse().unwrap());
    }

    #[test]
    fn test_parse_udp_invalid() {
        assert!(parse_udp_addr("udp://invalid").is_err());
        assert!(parse_udp_addr("udp://0.0.0.0:not_a_port").is_err());
    }
}
