use std::fmt;
use std::net::{SocketAddr, ToSocketAddrs};
use std::str::FromStr;

use super::LinkError;

/// How to reach the vehicle. String form (CLI, settings): `udp:0.0.0.0:14550`,
/// `udpout:192.168.4.1:14550`, `tcp:127.0.0.1:5762`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkConfig {
    /// Listen for a vehicle (or router) sending to us. Replies go to the last sender.
    Udp { bind: SocketAddr },
    /// Send to a fixed address and receive its replies.
    UdpClient { remote: SocketAddr },
    /// TCP client, e.g. SITL `127.0.0.1:5760/5762`.
    Tcp { remote: SocketAddr },
}

impl LinkConfig {
    /// Default GCS listening port.
    pub fn default_udp() -> Self {
        Self::Udp {
            bind: SocketAddr::from(([0, 0, 0, 0], 14550)),
        }
    }
}

impl FromStr for LinkConfig {
    type Err = LinkError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let (scheme, addr) = s
            .split_once(':')
            .ok_or_else(|| LinkError::InvalidAddress(s.to_owned()))?;
        let resolve = |a: &str| -> Result<SocketAddr, LinkError> {
            a.to_socket_addrs()
                .ok()
                .and_then(|mut it| it.find(SocketAddr::is_ipv4).or_else(|| a.parse().ok()))
                .ok_or_else(|| LinkError::InvalidAddress(s.to_owned()))
        };
        match scheme.to_ascii_lowercase().as_str() {
            "udp" | "udpin" => Ok(Self::Udp {
                bind: resolve(addr)?,
            }),
            "udpout" | "udpclient" => Ok(Self::UdpClient {
                remote: resolve(addr)?,
            }),
            "tcp" => Ok(Self::Tcp {
                remote: resolve(addr)?,
            }),
            _ => Err(LinkError::InvalidAddress(s.to_owned())),
        }
    }
}

impl fmt::Display for LinkConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Udp { bind } => write!(f, "udp:{bind}"),
            Self::UdpClient { remote } => write!(f, "udpout:{remote}"),
            Self::Tcp { remote } => write!(f, "tcp:{remote}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_known_schemes() {
        assert_eq!(
            "udp:0.0.0.0:14550".parse::<LinkConfig>().unwrap(),
            LinkConfig::default_udp()
        );
        assert_eq!(
            "tcp:127.0.0.1:5762".parse::<LinkConfig>().unwrap(),
            LinkConfig::Tcp {
                remote: "127.0.0.1:5762".parse().unwrap()
            }
        );
        assert_eq!(
            "udpout:10.0.0.2:14550".parse::<LinkConfig>().unwrap(),
            LinkConfig::UdpClient {
                remote: "10.0.0.2:14550".parse().unwrap()
            }
        );
    }

    #[test]
    fn display_round_trips() {
        let cfg: LinkConfig = "tcp:127.0.0.1:5760".parse().unwrap();
        assert_eq!(cfg.to_string().parse::<LinkConfig>().unwrap(), cfg);
    }

    #[test]
    fn rejects_garbage() {
        assert!("serial".parse::<LinkConfig>().is_err());
        assert!("ftp:1.2.3.4:5".parse::<LinkConfig>().is_err());
        assert!("udp:not-an-address".parse::<LinkConfig>().is_err());
    }
}
