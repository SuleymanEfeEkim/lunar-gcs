//! NTRIP v1/v2 client, sourcetable parser, chunked transfer decoder, and `$GPGGA` builder.

use std::time::Duration;

use base64::Engine as _;
use tokio::io::{AsyncReadExt, AsyncWriteExt, ReadHalf, WriteHalf};
use tokio::net::TcpStream;

use crate::VERSION;
use crate::lang::{describe_io_error, pick};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const HEADER_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_HEADER_BYTES: usize = 16 * 1024;
const MAX_SOURCETABLE_BYTES: usize = 512 * 1024;

/// Configuration for an NTRIP caster connection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NtripConfig {
    pub host: String,
    pub port: u16,
    pub mountpoint: String,
    pub username: String,
    pub password: String,
    pub send_gga: bool,
}

/// One mountpoint entry parsed from an NTRIP caster sourcetable (`STR;...` line).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MountpointEntry {
    pub mountpoint: String,
    pub identifier: String,
    pub format: String,
    pub nav_system: String,
    pub country: String,
    /// True when the mountpoint expects client NMEA GGA position (VRS).
    pub nmea: bool,
    pub auth: String,
    pub bitrate: String,
}

/// Errors produced by the NTRIP client.
#[derive(Debug, thiserror::Error)]
pub enum NtripError {
    #[error("{0}")]
    InvalidConfig(String),
    #[error("{0}")]
    Unauthorized(String),
    #[error("{0}")]
    WrongMountpoint(String),
    #[error("{0}")]
    HttpStatus(String),
    #[error("{0}")]
    Protocol(String),
    #[error("{0}")]
    Timeout(String),
    #[error("{0}")]
    Io(String),
}

impl NtripError {
    /// Returns `true` for errors that should not auto-reconnect (credentials/mountpoint/config).
    pub fn is_fatal(&self) -> bool {
        matches!(
            self,
            Self::InvalidConfig(_) | Self::Unauthorized(_) | Self::WrongMountpoint(_)
        )
    }

    fn from_io(err: &std::io::Error) -> Self {
        Self::Io(describe_io_error(err))
    }
}

/// Formats a NMEA `$GPGGA` sentence with an XOR checksum and `\r\n` terminator.
///
/// `utc` is `(hour, minute, second)` in UTC.
pub fn gga_sentence(
    lat: f64,
    lon: f64,
    alt_msl: f32,
    fix: u8,
    sats: u8,
    utc: (u8, u8, u8),
) -> String {
    let (h, m, s) = (utc.0 % 24, utc.1 % 60, utc.2 % 60);
    let (lat_str, lat_hemi) = format_nmea_lat(lat);
    let (lon_str, lon_hemi) = format_nmea_lon(lon);
    let alt = if alt_msl.is_finite() { alt_msl } else { 0.0 };
    let body = format!(
        "GPGGA,{h:02}{m:02}{s:02}.00,{lat_str},{lat_hemi},{lon_str},{lon_hemi},{fix},{sats:02},1.0,{alt:.1},M,0.0,M,,"
    );
    let checksum: u8 = body.bytes().fold(0u8, |acc, b| acc ^ b);
    format!("${body}*{checksum:02X}\r\n")
}

fn format_nmea_lat(lat: f64) -> (String, char) {
    let hemi = if lat >= 0.0 { 'N' } else { 'S' };
    let abs = if lat.is_finite() {
        lat.abs().min(90.0)
    } else {
        0.0
    };
    let mut deg = abs.floor() as u32;
    let mut min = (abs - f64::from(deg)) * 60.0;
    if (min * 10_000.0).round() >= 600_000.0 {
        deg = deg.saturating_add(1);
        min = 0.0;
    }
    (format!("{deg:02}{min:07.4}"), hemi)
}

fn format_nmea_lon(lon: f64) -> (String, char) {
    let hemi = if lon >= 0.0 { 'E' } else { 'W' };
    let abs = if lon.is_finite() {
        lon.abs().min(180.0)
    } else {
        0.0
    };
    let mut deg = abs.floor() as u32;
    let mut min = (abs - f64::from(deg)) * 60.0;
    if (min * 10_000.0).round() >= 600_000.0 {
        deg = deg.saturating_add(1);
        min = 0.0;
    }
    (format!("{deg:03}{min:07.4}"), hemi)
}

/// Builds an NTRIP v1/v2 stream request (`GET /<mount> HTTP/1.1`).
pub fn build_ntrip_request(
    host: &str,
    port: u16,
    mountpoint: &str,
    username: &str,
    password: &str,
) -> String {
    let mount = mountpoint.trim().trim_start_matches('/');
    let mut req = format!(
        "GET /{mount} HTTP/1.1\r\n\
         Host: {host}:{port}\r\n\
         Ntrip-Version: Ntrip/2.0\r\n\
         User-Agent: NTRIP LunarGCS/{VERSION}\r\n\
         Accept: */*\r\n\
         Connection: close\r\n"
    );
    if !username.is_empty() || !password.is_empty() {
        let raw = format!("{username}:{password}");
        let encoded = base64::engine::general_purpose::STANDARD.encode(raw.as_bytes());
        req.push_str(&format!("Authorization: Basic {encoded}\r\n"));
    }
    req.push_str("\r\n");
    req
}

/// Builds an NTRIP sourcetable request (`GET / HTTP/1.1`).
pub fn build_sourcetable_request(host: &str, port: u16) -> String {
    format!(
        "GET / HTTP/1.1\r\n\
         Host: {host}:{port}\r\n\
         Ntrip-Version: Ntrip/2.0\r\n\
         User-Agent: NTRIP LunarGCS/{VERSION}\r\n\
         Accept: */*\r\n\
         Connection: close\r\n\r\n"
    )
}

/// Parses an NTRIP caster sourcetable text into mountpoint entries (`STR;...`).
pub fn parse_sourcetable(raw: &str) -> Vec<MountpointEntry> {
    let mut entries = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed == "ENDSOURCETABLE" {
            break;
        }
        if !trimmed.starts_with("STR;") {
            continue;
        }
        let cols: Vec<&str> = trimmed.split(';').collect();
        let mountpoint = cols.get(1).map(|s| s.trim()).unwrap_or("");
        if mountpoint.is_empty() {
            continue;
        }
        entries.push(MountpointEntry {
            mountpoint: mountpoint.to_string(),
            identifier: cols.get(2).map(|s| s.trim()).unwrap_or("").to_string(),
            format: cols.get(3).map(|s| s.trim()).unwrap_or("").to_string(),
            nav_system: cols.get(6).map(|s| s.trim()).unwrap_or("").to_string(),
            country: cols.get(8).map(|s| s.trim()).unwrap_or("").to_string(),
            nmea: cols.get(11).is_some_and(|s| s.trim() == "1"),
            auth: cols.get(15).map(|s| s.trim()).unwrap_or("").to_string(),
            bitrate: cols.get(17).map(|s| s.trim()).unwrap_or("").to_string(),
        });
    }
    entries
}

/// Streaming HTTP/1.1 `Transfer-Encoding: chunked` decoder.
#[derive(Debug, Default)]
pub struct ChunkedDecoder {
    buf: Vec<u8>,
    state: ChunkState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum ChunkState {
    #[default]
    SizeLine,
    Data(usize),
    TrailCrlf,
    Done,
}

impl ChunkedDecoder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_done(&self) -> bool {
        self.state == ChunkState::Done
    }

    /// Feeds incoming bytes into the decoder and returns decoded payload bytes.
    pub fn push(&mut self, input: &[u8]) -> Result<Vec<u8>, NtripError> {
        if !input.is_empty() {
            self.buf.extend_from_slice(input);
        }
        let mut out = Vec::new();
        loop {
            match self.state {
                ChunkState::SizeLine => {
                    let Some(nl_pos) = self.buf.iter().position(|&b| b == b'\n') else {
                        break;
                    };
                    let line_bytes: Vec<u8> = self.buf.drain(..=nl_pos).collect();
                    let line = String::from_utf8_lossy(&line_bytes);
                    let size_hex = line
                        .trim_end_matches(['\r', '\n'])
                        .split(';')
                        .next()
                        .unwrap_or("")
                        .trim();
                    if size_hex.is_empty() {
                        continue;
                    }
                    let size = usize::from_str_radix(size_hex, 16).map_err(|_| {
                        NtripError::Protocol(
                            pick(
                                "Geçersiz NTRIP v2 chunked başlığı",
                                "Invalid NTRIP v2 chunked header",
                            )
                            .to_string(),
                        )
                    })?;
                    if size == 0 {
                        self.state = ChunkState::Done;
                        break;
                    }
                    self.state = ChunkState::Data(size);
                }
                ChunkState::Data(remaining) => {
                    if self.buf.is_empty() {
                        break;
                    }
                    let take = remaining.min(self.buf.len());
                    out.extend(self.buf.drain(..take));
                    if take == remaining {
                        self.state = ChunkState::TrailCrlf;
                    } else {
                        self.state = ChunkState::Data(remaining - take);
                        break;
                    }
                }
                ChunkState::TrailCrlf => {
                    if self.buf.is_empty() {
                        break;
                    }
                    if self.buf[0] == b'\r' {
                        if self.buf.len() < 2 {
                            break;
                        }
                        if self.buf[1] == b'\n' {
                            self.buf.drain(..2);
                        } else {
                            self.buf.drain(..1);
                        }
                    } else if self.buf[0] == b'\n' {
                        self.buf.drain(..1);
                    }
                    self.state = ChunkState::SizeLine;
                }
                ChunkState::Done => break,
            }
        }
        Ok(out)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ResponseHead {
    pub body_offset: usize,
    pub chunked: bool,
    pub is_sourcetable: bool,
}

fn find_header_end(buf: &[u8]) -> Option<usize> {
    if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
        return Some(pos + 4);
    }
    if let Some(pos) = buf.windows(2).position(|w| w == b"\n\n") {
        return Some(pos + 2);
    }
    None
}

/// Inspects a buffered NTRIP response header. Returns `None` if more bytes are needed.
pub(crate) fn parse_response_head(
    buf: &[u8],
    expect_sourcetable: bool,
) -> Option<Result<ResponseHead, NtripError>> {
    let first_nl = buf.iter().position(|&b| b == b'\n')?;
    let status_line = String::from_utf8_lossy(&buf[..first_nl])
        .trim_end_matches('\r')
        .trim()
        .to_string();
    let upper = status_line.to_ascii_uppercase();

    // NTRIP v1 stream responses may send only `ICY 200 OK\r\n` immediately followed by RTCM bytes.
    if upper.starts_with("ICY 200") {
        if expect_sourcetable {
            return Some(Err(NtripError::Protocol(
                pick(
                    "Caster kaynak tablosu yerine veri akışı döndürdü",
                    "Caster returned stream instead of sourcetable",
                )
                .to_string(),
            )));
        }
        return Some(Ok(ResponseHead {
            body_offset: first_nl + 1,
            chunked: false,
            is_sourcetable: false,
        }));
    }

    if upper.starts_with("SOURCETABLE 200") {
        let header_end = find_header_end(buf).unwrap_or(first_nl + 1);
        if expect_sourcetable {
            return Some(Ok(ResponseHead {
                body_offset: header_end,
                chunked: false,
                is_sourcetable: true,
            }));
        }
        return Some(Err(NtripError::WrongMountpoint(
            pick(
                "Mountpoint bulunamadı (caster kaynak tablosu döndürdü)",
                "Mountpoint not found (caster returned sourcetable)",
            )
            .to_string(),
        )));
    }

    if upper.contains("401") || upper.contains("UNAUTHORIZED") || upper.contains("BAD PASSWORD") {
        return Some(Err(NtripError::Unauthorized(
            pick(
                "NTRIP kimlik doğrulaması başarısız (401 — kullanıcı adı veya şifre hatalı)",
                "NTRIP authentication failed (401 — invalid username or password)",
            )
            .to_string(),
        )));
    }

    if upper.starts_with("HTTP/") {
        let header_end = find_header_end(buf)?;
        let header_str = String::from_utf8_lossy(&buf[..header_end]);
        let status_code = status_line
            .split_whitespace()
            .nth(1)
            .and_then(|s| s.parse::<u16>().ok());

        match status_code {
            Some(200) => {
                let mut chunked = false;
                let mut content_is_sourcetable = false;
                for line in header_str.lines().skip(1) {
                    if let Some((k, v)) = line.split_once(':') {
                        let key = k.trim().to_ascii_lowercase();
                        let val = v.trim().to_ascii_lowercase();
                        if key == "transfer-encoding" && val.contains("chunked") {
                            chunked = true;
                        } else if key == "content-type" && val.contains("sourcetable") {
                            content_is_sourcetable = true;
                        }
                    }
                }
                if !expect_sourcetable && content_is_sourcetable {
                    return Some(Err(NtripError::WrongMountpoint(
                        pick(
                            "Mountpoint bulunamadı (caster kaynak tablosu döndürdü)",
                            "Mountpoint not found (caster returned sourcetable)",
                        )
                        .to_string(),
                    )));
                }
                return Some(Ok(ResponseHead {
                    body_offset: header_end,
                    chunked,
                    is_sourcetable: content_is_sourcetable,
                }));
            }
            Some(401) => {
                return Some(Err(NtripError::Unauthorized(
                    pick(
                        "NTRIP kimlik doğrulaması başarısız (401 — kullanıcı adı veya şifre hatalı)",
                        "NTRIP authentication failed (401 — invalid username or password)",
                    )
                    .to_string(),
                )));
            }
            Some(404) => {
                return Some(Err(NtripError::WrongMountpoint(
                    pick("Mountpoint bulunamadı (404)", "Mountpoint not found (404)").to_string(),
                )));
            }
            _ => {
                return Some(Err(NtripError::HttpStatus(if status_line.is_empty() {
                    pick("Beklenmeyen sunucu yanıtı", "Unexpected server response").to_string()
                } else {
                    status_line
                })));
            }
        }
    }

    // Any other non-ICY-200 single line error (e.g. `ERROR - Bad Password`)
    Some(Err(NtripError::HttpStatus(status_line)))
}

/// Active NTRIP stream split into read/write halves with initial leftover payload and chunked state.
pub struct NtripStream {
    pub reader: ReadHalf<TcpStream>,
    pub writer: WriteHalf<TcpStream>,
    pub chunked: bool,
    pub leftover: Vec<u8>,
}

/// Connects to an NTRIP caster and completes the HTTP/ICY handshake for a mountpoint.
pub async fn connect_ntrip_stream(cfg: &NtripConfig) -> Result<NtripStream, NtripError> {
    let host = cfg.host.trim();
    if host.is_empty() {
        return Err(NtripError::InvalidConfig(
            pick(
                "NTRIP sunucu adresi boş olamaz",
                "NTRIP host cannot be empty",
            )
            .to_string(),
        ));
    }
    if cfg.port == 0 {
        return Err(NtripError::InvalidConfig(
            pick("NTRIP portu 0 olamaz", "NTRIP port cannot be 0").to_string(),
        ));
    }
    let mount = cfg.mountpoint.trim().trim_start_matches('/');
    if mount.is_empty() {
        return Err(NtripError::InvalidConfig(
            pick("Mountpoint boş olamaz", "Mountpoint cannot be empty").to_string(),
        ));
    }

    let addr = format!("{host}:{port}", port = cfg.port);
    let mut stream = tokio::time::timeout(CONNECT_TIMEOUT, TcpStream::connect(&addr))
        .await
        .map_err(|_| {
            NtripError::Timeout(
                pick(
                    "NTRIP sunucusuna bağlantı zaman aşımına uğradı",
                    "Connection to NTRIP caster timed out",
                )
                .to_string(),
            )
        })?
        .map_err(|e| NtripError::from_io(&e))?;

    let _ = stream.set_nodelay(true);

    let req = build_ntrip_request(host, cfg.port, mount, &cfg.username, &cfg.password);
    stream
        .write_all(req.as_bytes())
        .await
        .map_err(|e| NtripError::from_io(&e))?;

    let mut buf = Vec::with_capacity(1024);
    let mut tmp = [0u8; 1024];

    let head = tokio::time::timeout(HEADER_TIMEOUT, async {
        loop {
            if let Some(parsed) = parse_response_head(&buf, false) {
                return parsed;
            }
            if buf.len() >= MAX_HEADER_BYTES {
                return Err(NtripError::Protocol(
                    pick(
                        "NTRIP yanıt başlığı çok uzun",
                        "NTRIP response header too large",
                    )
                    .to_string(),
                ));
            }
            let n = stream
                .read(&mut tmp)
                .await
                .map_err(|e| NtripError::from_io(&e))?;
            if n == 0 {
                return Err(NtripError::Protocol(
                    pick(
                        "Sunucu yanıt vermeden bağlantıyı kapattı",
                        "Caster closed connection before sending response",
                    )
                    .to_string(),
                ));
            }
            buf.extend_from_slice(&tmp[..n]);
        }
    })
    .await
    .map_err(|_| {
        NtripError::Timeout(
            pick(
                "NTRIP sunucusu yanıt vermedi (zaman aşımı)",
                "NTRIP caster response timed out",
            )
            .to_string(),
        )
    })??;

    let leftover = buf[head.body_offset..].to_vec();
    let (reader, writer) = tokio::io::split(stream);
    Ok(NtripStream {
        reader,
        writer,
        chunked: head.chunked,
        leftover,
    })
}

/// Fetches and parses the mountpoint sourcetable from an NTRIP caster (`GET / HTTP/1.1`).
pub async fn fetch_sourcetable(host: &str, port: u16) -> Result<Vec<MountpointEntry>, NtripError> {
    let host = host.trim();
    if host.is_empty() {
        return Err(NtripError::InvalidConfig(
            pick(
                "NTRIP sunucu adresi boş olamaz",
                "NTRIP host cannot be empty",
            )
            .to_string(),
        ));
    }
    if port == 0 {
        return Err(NtripError::InvalidConfig(
            pick("NTRIP portu 0 olamaz", "NTRIP port cannot be 0").to_string(),
        ));
    }

    let addr = format!("{host}:{port}");
    let mut stream = tokio::time::timeout(CONNECT_TIMEOUT, TcpStream::connect(&addr))
        .await
        .map_err(|_| {
            NtripError::Timeout(
                pick(
                    "NTRIP sunucusuna bağlantı zaman aşımına uğradı",
                    "Connection to NTRIP caster timed out",
                )
                .to_string(),
            )
        })?
        .map_err(|e| NtripError::from_io(&e))?;

    let req = build_sourcetable_request(host, port);
    stream
        .write_all(req.as_bytes())
        .await
        .map_err(|e| NtripError::from_io(&e))?;

    let mut raw_buf = Vec::with_capacity(4096);
    let mut tmp = [0u8; 4096];

    let head = tokio::time::timeout(HEADER_TIMEOUT, async {
        loop {
            if let Some(parsed) = parse_response_head(&raw_buf, true) {
                return parsed;
            }
            if raw_buf.len() >= MAX_HEADER_BYTES {
                return Err(NtripError::Protocol(
                    pick(
                        "NTRIP yanıt başlığı çok uzun",
                        "NTRIP response header too large",
                    )
                    .to_string(),
                ));
            }
            let n = stream
                .read(&mut tmp)
                .await
                .map_err(|e| NtripError::from_io(&e))?;
            if n == 0 {
                return Err(NtripError::Protocol(
                    pick(
                        "Sunucu yanıt vermeden bağlantıyı kapattı",
                        "Caster closed connection before sending response",
                    )
                    .to_string(),
                ));
            }
            raw_buf.extend_from_slice(&tmp[..n]);
        }
    })
    .await
    .map_err(|_| {
        NtripError::Timeout(
            pick(
                "Mountpoint listesi alınırken zaman aşımı",
                "Timed out fetching mountpoint list",
            )
            .to_string(),
        )
    })??;

    let mut body_bytes = Vec::new();
    let mut chunked_decoder = ChunkedDecoder::new();
    let initial = &raw_buf[head.body_offset..];
    if head.chunked {
        body_bytes.extend(chunked_decoder.push(initial)?);
    } else {
        body_bytes.extend_from_slice(initial);
    }

    let _ = tokio::time::timeout(Duration::from_secs(6), async {
        while body_bytes.len() < MAX_SOURCETABLE_BYTES {
            if head.chunked && chunked_decoder.is_done() {
                break;
            }
            match stream.read(&mut tmp).await {
                Ok(0) => break,
                Ok(n) => {
                    if head.chunked {
                        if let Ok(decoded) = chunked_decoder.push(&tmp[..n]) {
                            body_bytes.extend(decoded);
                        } else {
                            break;
                        }
                    } else {
                        body_bytes.extend_from_slice(&tmp[..n]);
                    }
                    if body_bytes
                        .windows(b"ENDSOURCETABLE".len())
                        .any(|w| w == b"ENDSOURCETABLE")
                    {
                        break;
                    }
                }
                Err(_) => break,
            }
        }
    })
    .await;

    let text = String::from_utf8_lossy(&body_bytes);
    Ok(parse_sourcetable(&text))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gga_sentence_checksum_and_hemispheres() {
        let gga = gga_sentence(39.92077, 32.85411, 890.5, 1, 12, (14, 25, 36));
        assert!(gga.starts_with("$GPGGA,142536.00,"));
        assert!(gga.ends_with("\r\n"));

        // Verify NMEA XOR checksum
        let without_crlf = gga.trim_end_matches("\r\n");
        let star = without_crlf.rfind('*').unwrap();
        let body = &without_crlf[1..star];
        let expected_cs: u8 = body.bytes().fold(0, |acc, b| acc ^ b);
        assert_eq!(&without_crlf[star + 1..], format!("{expected_cs:02X}"));

        assert!(gga.contains(",N,"));
        assert!(gga.contains(",E,"));
        assert!(gga.contains(",890.5,M,"));

        // Southern & Western hemispheres
        let sw = gga_sentence(-33.8688, -151.2093, 12.3, 4, 15, (0, 5, 9));
        assert!(sw.contains(",S,"));
        assert!(sw.contains(",W,"));
        assert!(sw.starts_with("$GPGGA,000509.00,3352."));
    }

    #[test]
    fn request_headers_include_ntrip_v2_and_basic_auth() {
        let req = build_ntrip_request("rtk2go.com", 2101, "/TURKEY1", "alice", "secret");
        assert!(req.starts_with("GET /TURKEY1 HTTP/1.1\r\n"));
        assert!(req.contains("Host: rtk2go.com:2101\r\n"));
        assert!(req.contains("Ntrip-Version: Ntrip/2.0\r\n"));
        assert!(req.contains("User-Agent: NTRIP LunarGCS/"));
        let expected_b64 = base64::engine::general_purpose::STANDARD.encode(b"alice:secret");
        assert!(req.contains(&format!("Authorization: Basic {expected_b64}\r\n")));
        assert!(req.ends_with("\r\n\r\n"));

        let anon = build_ntrip_request("rtk2go.com", 2101, "MOUNT", "", "");
        assert!(!anon.contains("Authorization:"));
    }

    #[test]
    fn response_head_handles_icy_v1_http_v2_401_and_sourcetable() {
        let icy = b"ICY 200 OK\r\n\xD3\x00\x02";
        let h_icy = parse_response_head(icy, false).unwrap().unwrap();
        assert!(!h_icy.chunked);
        assert_eq!(&icy[h_icy.body_offset..], b"\xD3\x00\x02");

        let http_chunked =
            b"HTTP/1.1 200 OK\r\nNtrip-Version: Ntrip/2.0\r\nTransfer-Encoding: chunked\r\n\r\n4\r\nABCD\r\n";
        let h_v2 = parse_response_head(http_chunked, false).unwrap().unwrap();
        assert!(h_v2.chunked);
        assert_eq!(&http_chunked[h_v2.body_offset..], b"4\r\nABCD\r\n");

        let unauth = b"HTTP/1.1 401 Unauthorized\r\n\r\n";
        assert!(matches!(
            parse_response_head(unauth, false).unwrap(),
            Err(NtripError::Unauthorized(_))
        ));

        let st = b"SOURCETABLE 200 OK\r\nContent-Type: text/plain\r\n\r\nSTR;M1;...";
        assert!(matches!(
            parse_response_head(st, false).unwrap(),
            Err(NtripError::WrongMountpoint(_))
        ));
        let st_ok = parse_response_head(st, true).unwrap().unwrap();
        assert!(st_ok.is_sourcetable);
    }

    #[test]
    fn chunked_decoder_handles_split_chunks() {
        let mut dec = ChunkedDecoder::new();
        let data = b"5\r\nHello\r\n6;ext=1\r\n World\r\n0\r\n\r\n";
        let mut out = Vec::new();
        for piece in data.chunks(2) {
            out.extend(dec.push(piece).unwrap());
        }
        assert_eq!(out, b"Hello World");
        assert!(dec.is_done());
    }

    #[test]
    fn sourcetable_parser_extracts_mountpoints() {
        let raw = "\
CAS;1.2.3.4;2101;TUSAGA;TR;0;TR;39.9;32.8;;\r\n\
STR;VRSRTCM3;Ankara;RTCM 3.3;1005(10),1077(1);2;GPS+GLO+GAL+BDS;TUSAGA;TUR;39.9;32.8;1;1;TRIMBLE;none;B;N;9600;\r\n\
STR;ANK1;AnkaraSabit;RTCM 3.2;1005(5);2;GPS+GLO;TUSAGA;TUR;39.9;32.8;0;0;LEICA;none;N;N;4800;\r\n\
ENDSOURCETABLE\r\n";
        let list = parse_sourcetable(raw);
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].mountpoint, "VRSRTCM3");
        assert_eq!(list[0].format, "RTCM 3.3");
        assert_eq!(list[0].nav_system, "GPS+GLO+GAL+BDS");
        assert!(list[0].nmea);
        assert_eq!(list[0].auth, "B");
        assert_eq!(list[1].mountpoint, "ANK1");
        assert!(!list[1].nmea);
        assert_eq!(list[1].auth, "N");
    }
}
