//! Built-in ArduPilot SITL simulation manager and optional LAN MAVLink forwarder.
//!
//! Downloads official ArduPilot SITL binaries on demand (resume-safe via `.part` files),
//! launches `ArduCopter` in a hidden window with per-instance EEPROM storage, captures
//! stdout/stderr logs in a bounded ring buffer, and optionally shares the MAVLink stream
//! over UDP on the local network.

use std::collections::{HashMap, HashSet, VecDeque};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpStream, UdpSocket};
use tokio::process::Command;
use tokio::sync::watch;

/// Maximum number of stdout/stderr lines kept in memory for the UI log tail.
pub const LOG_RING_CAPACITY: usize = 200;

/// Idle duration after which a UDP peer stops receiving forwarded MAVLink packets.
pub const UDP_CLIENT_IDLE_TIMEOUT: Duration = Duration::from_secs(30);

/// Default `copter.parm` URL passed to SITL via `--defaults`.
pub const COPTER_PARM_URL: &str = "https://raw.githubusercontent.com/ArduPilot/ardupilot/master/Tools/autotest/default_params/copter.parm";

/// Fallback list of Cygwin runtime DLLs required by Windows SITL binaries when `list.json` is unavailable.
pub const WINDOWS_FALLBACK_CYG_DLLS: &[&str] = &[
    "cygatomic-1.dll",
    "cyggcc_s-1.dll",
    "cyggcc_s-seh-1.dll",
    "cyggomp-1.dll",
    "cygiconv-2.dll",
    "cygintl-8.dll",
    "cygquadmath-0.dll",
    "cygssp-0.dll",
    "cygstdc++-6.dll",
    "cygwin1.dll",
];

const DEFAULT_TEKNOFEST_LAT: f64 = 40.9769;
const DEFAULT_TEKNOFEST_LON: f64 = 28.8146;
const DEFAULT_TEKNOFEST_ALT_M: f32 = 50.0;
const DEFAULT_TEKNOFEST_HEADING_DEG: f32 = 0.0;

/// Errors returned by simulation management operations.
#[derive(Debug)]
pub enum SimError {
    Download(String),
    Io(std::io::Error),
    Spawn(String),
    ForwarderBind { port: u16, reason: String },
    Exited(i32),
    InvalidConfig(String),
    AlreadyRunning,
    RuntimeUnavailable,
}

impl std::fmt::Display for SimError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Download(msg) => {
                if lunar_core::lang::is_english() {
                    write!(f, "Download error: {msg}")
                } else {
                    write!(f, "İndirme hatası: {msg}")
                }
            }
            Self::Io(e) => {
                let msg = lunar_core::lang::describe_io_error(e);
                if lunar_core::lang::is_english() {
                    write!(f, "File system error: {msg}")
                } else {
                    write!(f, "Dosya sistemi hatası: {msg}")
                }
            }
            Self::Spawn(msg) => {
                if lunar_core::lang::is_english() {
                    write!(f, "Could not start SITL: {msg}")
                } else {
                    write!(f, "SITL başlatılamadı: {msg}")
                }
            }
            Self::ForwarderBind { port, reason } => {
                if lunar_core::lang::is_english() {
                    write!(f, "Could not open LAN share socket ({port}): {reason}")
                } else {
                    write!(f, "Ağ paylaşım soketi açılamadı ({port}): {reason}")
                }
            }
            Self::Exited(code) => {
                if lunar_core::lang::is_english() {
                    write!(f, "SITL exited unexpectedly (code: {code})")
                } else {
                    write!(f, "SITL beklenmedik şekilde sonlandı (kod: {code})")
                }
            }
            Self::InvalidConfig(msg) => {
                if lunar_core::lang::is_english() {
                    write!(f, "Invalid configuration: {msg}")
                } else {
                    write!(f, "Geçersiz yapılandırma: {msg}")
                }
            }
            Self::AlreadyRunning => f.write_str(lunar_core::lang::pick(
                "Simülasyon zaten çalışıyor",
                "Simulation is already running",
            )),
            Self::RuntimeUnavailable => f.write_str(lunar_core::lang::pick(
                "Çalışma zamanı kullanılamıyor",
                "Runtime is not available",
            )),
        }
    }
}

impl std::error::Error for SimError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(e) => Some(e),
            _ => None,
        }
    }
}

impl From<std::io::Error> for SimError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

/// Target operating system for SITL binary selection and URL construction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetOs {
    Windows,
    Linux,
}

impl TargetOs {
    /// Detects the current host OS.
    pub const fn current() -> Self {
        if cfg!(windows) {
            Self::Windows
        } else {
            Self::Linux
        }
    }
}

/// Vehicle airframe category. Currently only Copter is implemented.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SimVehicleType {
    #[default]
    Copter,
    Plane,
    Rover,
}

impl SimVehicleType {
    /// Turkish display label.
    pub const fn label_tr(self) -> &'static str {
        match self {
            Self::Copter => "Copter",
            Self::Plane => "Plane",
            Self::Rover => "Rover",
        }
    }

    /// Whether this vehicle type is currently supported for launch.
    pub const fn is_supported(self) -> bool {
        matches!(self, Self::Copter)
    }
}

/// Copter frame topology passed to SITL (`-M<frame>`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SimFrame {
    QuadPlus,
    #[default]
    QuadX,
    Hexa,
    Octa,
    Heli,
}

impl SimFrame {
    /// All selectable Copter frame presets in UI order. `Heli` is not offered: it needs the
    /// separate `arducopter-heli` firmware, which the simulation does not download yet.
    pub const ALL: [SimFrame; 4] = [
        SimFrame::QuadPlus,
        SimFrame::QuadX,
        SimFrame::Hexa,
        SimFrame::Octa,
    ];

    /// Turkish display label.
    pub const fn label_tr(self) -> &'static str {
        match self {
            Self::QuadPlus => "Quad +",
            Self::QuadX => "Quad X",
            Self::Hexa => "Hexa X",
            Self::Octa => "Octa +",
            Self::Heli => "Heli",
        }
    }

    /// Whether this frame can be simulated with the downloaded ArduCopter SITL binary.
    pub const fn is_supported(self) -> bool {
        !matches!(self, Self::Heli)
    }

    /// ArduPilot SITL `-M<frame>` physics model (names from `libraries/SITL/SIM_Frame.cpp`;
    /// `quad` would be the plus frame, so Quad X must use `x`).
    pub const fn model_arg(self) -> &'static str {
        match self {
            Self::QuadPlus => "+",
            Self::QuadX => "x",
            Self::Hexa => "hexax",
            Self::Octa => "octa",
            Self::Heli => "heli",
        }
    }

    /// `(FRAME_CLASS, FRAME_TYPE)` the firmware must use so it matches the physics model
    /// (as `Tools/autotest/pysim/vehicleinfo.py` + `default_params/copter-*.parm` set them).
    pub const fn frame_params(self) -> Option<(u8, u8)> {
        match self {
            Self::QuadPlus => Some((1, 0)),
            Self::QuadX => Some((1, 1)),
            Self::Hexa => Some((2, 1)),
            Self::Octa => Some((3, 0)),
            Self::Heli => None,
        }
    }

    /// Per-frame working directory name, so each frame keeps its own EEPROM.
    pub const fn dir_name(self) -> &'static str {
        match self {
            Self::QuadPlus => "quad-plus",
            Self::QuadX => "quad-x",
            Self::Hexa => "hexa-x",
            Self::Octa => "octa-plus",
            Self::Heli => "heli",
        }
    }

    /// ArduPilot `(FRAME_CLASS, FRAME_TYPE)` pair for diagram rendering, if multicopter.
    pub const fn diagram_class_type(self) -> Option<(i32, i32)> {
        match self.frame_params() {
            Some((class, ftype)) => Some((class as i32, ftype as i32)),
            None => None,
        }
    }
}

/// SITL release channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SimChannel {
    #[default]
    Stable,
    Dev,
}

impl SimChannel {
    /// Localized display label.
    pub fn label_tr(self) -> &'static str {
        match self {
            Self::Stable => lunar_core::lang::pick("Kararlı", "Stable"),
            Self::Dev => lunar_core::lang::pick("Geliştirici", "Dev"),
        }
    }

    /// Subfolder name under `~/.lunaruav/sitl/`.
    pub const fn dir_name(self) -> &'static str {
        match self {
            Self::Stable => "stable",
            Self::Dev => "dev",
        }
    }
}

/// Initial spawn location passed via `-O<lat>,<lon>,<alt>,<heading>`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SimHome {
    pub lat: f64,
    pub lon: f64,
    pub alt_m: f32,
    pub heading_deg: f32,
}

impl SimHome {
    /// Teknofest flight field preset coordinates.
    pub const TEKNOFEST: Self = Self {
        lat: DEFAULT_TEKNOFEST_LAT,
        lon: DEFAULT_TEKNOFEST_LON,
        alt_m: DEFAULT_TEKNOFEST_ALT_M,
        heading_deg: DEFAULT_TEKNOFEST_HEADING_DEG,
    };
}

impl Default for SimHome {
    fn default() -> Self {
        Self::TEKNOFEST
    }
}

/// Complete launch configuration for a SITL session.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SimConfig {
    pub vehicle_type: SimVehicleType,
    pub frame: SimFrame,
    pub channel: SimChannel,
    pub home: SimHome,
    pub speedup: u8,
    pub instance: u16,
    pub lan_share: bool,
    pub udp_port: u16,
}

impl Default for SimConfig {
    fn default() -> Self {
        Self {
            vehicle_type: SimVehicleType::Copter,
            frame: SimFrame::QuadX,
            channel: SimChannel::Stable,
            home: SimHome::default(),
            speedup: 1,
            instance: 0,
            lan_share: false,
            udp_port: 14550,
        }
    }
}

/// Validates a simulation configuration before launching.
pub fn validate_config(cfg: &SimConfig) -> Result<(), SimError> {
    if !cfg.vehicle_type.is_supported() {
        return Err(SimError::InvalidConfig(
            lunar_core::lang::pick(
                "Şimdilik yalnızca Copter simülasyonu destekleniyor",
                "Only Copter simulation is supported for now",
            )
            .to_string(),
        ));
    }
    if !cfg.frame.is_supported() {
        return Err(SimError::InvalidConfig(
            lunar_core::lang::pick(
                "Heli simülasyonu ayrı bir firmware gerektiriyor; şimdilik desteklenmiyor",
                "Heli simulation requires a separate firmware; not supported for now",
            )
            .to_string(),
        ));
    }
    if !cfg.home.lat.is_finite() || !(-90.0..=90.0).contains(&cfg.home.lat) {
        return Err(SimError::InvalidConfig(
            lunar_core::lang::pick(
                "Enlem -90 ile 90 arasında olmalı",
                "Latitude must be between -90 and 90",
            )
            .to_string(),
        ));
    }
    if !cfg.home.lon.is_finite() || !(-180.0..=180.0).contains(&cfg.home.lon) {
        return Err(SimError::InvalidConfig(
            lunar_core::lang::pick(
                "Boylam -180 ile 180 arasında olmalı",
                "Longitude must be between -180 and 180",
            )
            .to_string(),
        ));
    }
    if !cfg.home.alt_m.is_finite() || !(-500.0..=10_000.0).contains(&cfg.home.alt_m) {
        return Err(SimError::InvalidConfig(
            lunar_core::lang::pick(
                "İrtifa -500 ile 10000 m arasında olmalı",
                "Altitude must be between -500 and 10000 m",
            )
            .to_string(),
        ));
    }
    if !cfg.home.heading_deg.is_finite() {
        return Err(SimError::InvalidConfig(
            lunar_core::lang::pick(
                "Yön açısı geçerli bir sayı olmalı",
                "Heading must be a valid number",
            )
            .to_string(),
        ));
    }
    if cfg.speedup == 0 {
        return Err(SimError::InvalidConfig(
            lunar_core::lang::pick("Hız çarpanı en az 1 olmalı", "Speedup must be at least 1")
                .to_string(),
        ));
    }
    if cfg.lan_share && cfg.udp_port == 0 {
        return Err(SimError::InvalidConfig(
            lunar_core::lang::pick(
                "UDP paylaşım portu 1 ile 65535 arasında olmalı",
                "UDP share port must be between 1 and 65535",
            )
            .to_string(),
        ));
    }
    Ok(())
}

/// Returns the base TCP port for SITL `--instance <n>` (`5760 + 10 * n`).
pub const fn sitl_tcp_port(instance: u16) -> u16 {
    5760_u16.saturating_add(instance.saturating_mul(10))
}

/// Returns the link string our GCS uses to connect to this simulation configuration.
pub fn gcs_connect_link(config: &SimConfig) -> String {
    if config.lan_share {
        format!("udpout:127.0.0.1:{}", config.udp_port)
    } else {
        format!("tcp:127.0.0.1:{}", sitl_tcp_port(config.instance))
    }
}

/// Returns the base folder URL for SITL binaries for a channel and OS.
pub const fn sitl_base_url(channel: SimChannel, os: TargetOs) -> &'static str {
    match (channel, os) {
        (SimChannel::Stable, TargetOs::Windows) => {
            "https://firmware.ardupilot.org/Tools/MissionPlanner/sitl/CopterStable/"
        }
        (SimChannel::Dev, TargetOs::Windows) => {
            "https://firmware.ardupilot.org/Tools/MissionPlanner/sitl/"
        }
        (SimChannel::Stable, TargetOs::Linux) => {
            "https://firmware.ardupilot.org/Copter/stable/SITL_x86_64_linux_gnu/"
        }
        (SimChannel::Dev, TargetOs::Linux) => {
            "https://firmware.ardupilot.org/Copter/latest/SITL_x86_64_linux_gnu/"
        }
    }
}

/// Remote executable name on the ArduPilot firmware server.
pub const fn binary_remote_name(os: TargetOs) -> &'static str {
    match os {
        TargetOs::Windows => "ArduCopter.elf",
        TargetOs::Linux => "arducopter",
    }
}

/// Local executable filename saved inside `~/.lunaruav/sitl/<channel>/`.
pub const fn binary_local_name(os: TargetOs) -> &'static str {
    match os {
        TargetOs::Windows => "ArduCopter.exe",
        TargetOs::Linux => "arducopter",
    }
}

/// Builds the full download URL for the main SITL binary.
pub fn sitl_binary_url(channel: SimChannel, os: TargetOs) -> String {
    format!("{}{}", sitl_base_url(channel, os), binary_remote_name(os))
}

/// Builds the `list.json` URL for Windows SITL DLL discovery.
pub fn sitl_list_json_url(channel: SimChannel) -> String {
    format!("{}list.json", sitl_base_url(channel, TargetOs::Windows))
}

/// Builds the download URL for any file inside the channel directory.
pub fn sitl_file_url(channel: SimChannel, os: TargetOs, filename: &str) -> String {
    format!("{}{}", sitl_base_url(channel, os), filename)
}

/// Builds the CLI arguments passed to the SITL binary.
/// `defaults` are passed comma-separated to `--defaults` (later files override earlier ones).
pub fn build_sitl_args(config: &SimConfig, defaults: &[PathBuf]) -> Vec<String> {
    let defaults = defaults
        .iter()
        .map(|p| p.to_string_lossy().to_string())
        .collect::<Vec<_>>()
        .join(",");
    vec![
        format!("-M{}", config.frame.model_arg()),
        format!(
            "-O{:.6},{:.6},{:.1},{:.0}",
            config.home.lat, config.home.lon, config.home.alt_m, config.home.heading_deg
        ),
        format!("-s{}", config.speedup.max(1)),
        "--serial0".to_string(),
        "tcp:0".to_string(),
        "--defaults".to_string(),
        defaults,
        "--instance".to_string(),
        config.instance.to_string(),
    ]
}

/// Extracts `cyg*.dll` filenames from ArduPilot's `list.json` payload.
///
/// Accepts JSON arrays of strings, arrays of objects with `name`/`file`/`filename`,
/// or objects containing a `files` array.
pub fn parse_cyg_dlls_from_list_json(json_str: &str) -> Vec<String> {
    let Ok(val) = serde_json::from_str::<serde_json::Value>(json_str) else {
        return Vec::new();
    };

    let items: &[serde_json::Value] = if let Some(arr) = val.as_array() {
        arr.as_slice()
    } else if let Some(arr) = val.get("files").and_then(|v| v.as_array()) {
        arr.as_slice()
    } else {
        return Vec::new();
    };

    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for item in items {
        let raw_name = item
            .as_str()
            .or_else(|| item.get("name").and_then(|v| v.as_str()))
            .or_else(|| item.get("filename").and_then(|v| v.as_str()))
            .or_else(|| item.get("file").and_then(|v| v.as_str()));
        let Some(raw) = raw_name else { continue };
        let base = raw.rsplit(['/', '\\']).next().unwrap_or(raw).trim();
        let lower = base.to_ascii_lowercase();
        if lower.starts_with("cyg")
            && lower.ends_with(".dll")
            && !base.contains("..")
            && seen.insert(lower)
        {
            out.push(base.to_string());
        }
    }
    out
}

/// Resolves the user's home directory consistently with `AppSettings`.
pub fn lunaruav_home_dir() -> PathBuf {
    let home = directories::BaseDirs::new()
        .map(|b| b.home_dir().to_path_buf())
        .or_else(|| std::env::var_os("USERPROFILE").map(PathBuf::from))
        .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("."));
    home.join(".lunaruav")
}

/// Root SITL storage directory (`~/.lunaruav/sitl`).
pub fn sitl_root_dir() -> PathBuf {
    lunaruav_home_dir().join("sitl")
}

/// Channel binary cache directory (`~/.lunaruav/sitl/<channel>`).
pub fn sitl_channel_dir(channel: SimChannel) -> PathBuf {
    sitl_root_dir().join(channel.dir_name())
}

/// Per-instance working directory (`~/.lunaruav/sitl/instances/instance-<n>`).
pub fn sitl_instance_dir(instance: u16) -> PathBuf {
    sitl_root_dir()
        .join("instances")
        .join(format!("instance-{instance}"))
}

/// Path to the shared default Copter parameter file (`~/.lunaruav/sitl/copter.parm`).
pub fn default_params_path() -> PathBuf {
    sitl_root_dir().join("copter.parm")
}

/// Reads cached version metadata from `build.txt` / `git.txt` in `channel_dir`.
pub fn read_cached_version(channel_dir: &Path) -> Option<String> {
    let build = std::fs::read_to_string(channel_dir.join("build.txt"))
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let git = std::fs::read_to_string(channel_dir.join("git.txt"))
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    match (build, git) {
        (Some(b), Some(g)) if b != g => {
            let short_g: String = g.chars().take(8).collect();
            Some(format!("{b} ({short_g})"))
        }
        (Some(b), _) => Some(b),
        (None, Some(g)) => Some(g.chars().take(12).collect()),
        (None, None) => None,
    }
}

/// Checks whether the binary (and required Windows DLLs) plus `copter.parm` are cached locally.
pub fn is_sitl_cached(channel: SimChannel, os: TargetOs) -> bool {
    let dir = sitl_channel_dir(channel);
    let bin = dir.join(binary_local_name(os));
    let bin_ok = std::fs::metadata(&bin)
        .map(|m| m.len() > 0)
        .unwrap_or(false);
    let parm_ok = std::fs::metadata(default_params_path())
        .map(|m| m.len() > 0)
        .unwrap_or(false);
    if !bin_ok || !parm_ok {
        return false;
    }
    if os == TargetOs::Windows {
        let cygwin_ok = std::fs::metadata(dir.join("cygwin1.dll"))
            .map(|m| m.len() > 0)
            .unwrap_or(false);
        return cygwin_ok;
    }
    true
}

/// Per-frame SITL working directory inside an instance (holds that frame's `eeprom.bin`).
pub fn sitl_frame_dir(instance: u16, frame: SimFrame) -> PathBuf {
    sitl_instance_dir(instance).join(frame.dir_name())
}

/// Returns true if an `eeprom.bin` exists for the given instance and frame.
pub fn has_instance_eeprom(instance: u16, frame: SimFrame) -> bool {
    sitl_frame_dir(instance, frame).join("eeprom.bin").exists()
}

/// Collects non-loopback, non-link-local IPv4 addresses on this machine for LAN sharing chips.
pub fn collect_lan_ipv4_addrs() -> Vec<Ipv4Addr> {
    let mut hotspot = Vec::new();
    let mut local = Vec::new();
    if let Ok(ifaces) = if_addrs::get_if_addrs() {
        for iface in ifaces {
            if let IpAddr::V4(v4) = iface.addr.ip()
                && !v4.is_loopback()
                && !v4.is_link_local()
            {
                let octets = v4.octets();
                if octets[0] == 192 && octets[1] == 168 && octets[2] == 137 {
                    if !hotspot.contains(&v4) {
                        hotspot.push(v4);
                    }
                } else if !local.contains(&v4) {
                    local.push(v4);
                }
            }
        }
    }
    hotspot.extend(local);
    hotspot
}

/// Formats a shareable UDP endpoint string for teammates (`udp:192.168.1.23:14550`).
pub fn format_lan_share_uri(ip: Ipv4Addr, port: u16) -> String {
    format!("udp:{ip}:{port}")
}

/// Tracks active UDP forwarder peers and expires idle ones after `ttl` (30 s default).
#[derive(Debug, Clone)]
pub struct UdpClientRegistry {
    clients: HashMap<SocketAddr, Instant>,
    ttl: Duration,
}

impl Default for UdpClientRegistry {
    fn default() -> Self {
        Self::new(UDP_CLIENT_IDLE_TIMEOUT)
    }
}

impl UdpClientRegistry {
    /// Creates an empty registry with the given idle timeout.
    pub fn new(ttl: Duration) -> Self {
        Self {
            clients: HashMap::new(),
            ttl,
        }
    }

    /// Registers or refreshes a client address at timestamp `now`.
    /// Returns `true` if this address was newly added.
    pub fn touch(&mut self, addr: SocketAddr, now: Instant) -> bool {
        self.clients.insert(addr, now).is_none()
    }

    /// Removes clients that have not sent a packet for at least `ttl`.
    /// Returns the number of expired clients removed.
    pub fn prune_expired(&mut self, now: Instant) -> usize {
        let ttl = self.ttl;
        let before = self.clients.len();
        self.clients
            .retain(|_, last_seen| now.saturating_duration_since(*last_seen) < ttl);
        before.saturating_sub(self.clients.len())
    }

    /// Prunes expired peers and returns all currently active peer addresses.
    pub fn active_addrs(&mut self, now: Instant) -> Vec<SocketAddr> {
        self.prune_expired(now);
        self.clients.keys().copied().collect()
    }

    /// Returns the number of tracked clients (without pruning).
    pub fn len(&self) -> usize {
        self.clients.len()
    }

    /// Returns true when no clients are tracked.
    pub fn is_empty(&self) -> bool {
        self.clients.is_empty()
    }
}

/// Accumulates TCP stream bytes and yields datagrams aligned to whole MAVLink v1/v2 packets.
#[derive(Debug, Default)]
pub struct MavlinkStreamFramer {
    buf: Vec<u8>,
}

impl MavlinkStreamFramer {
    /// Feeds raw bytes from the TCP stream and returns datagrams (<= 1400 bytes each)
    /// containing complete MAVLink v1/v2 frames.
    pub fn push_and_drain(&mut self, data: &[u8]) -> Vec<Vec<u8>> {
        if self.buf.len() + data.len() > 65_536 {
            self.buf.clear();
        }
        self.buf.extend_from_slice(data);

        let mut datagrams = Vec::new();
        let mut current = Vec::new();
        let mut idx = 0_usize;

        while idx < self.buf.len() {
            let magic = self.buf[idx];
            if magic != 0xFD && magic != 0xFE {
                idx += 1;
                continue;
            }

            let frame_len = if magic == 0xFE {
                if idx + 1 >= self.buf.len() {
                    break;
                }
                let payload_len = self.buf[idx + 1] as usize;
                8 + payload_len
            } else {
                if idx + 2 >= self.buf.len() {
                    break;
                }
                let payload_len = self.buf[idx + 1] as usize;
                let incompat_flags = self.buf[idx + 2];
                let sig_len = if (incompat_flags & 0x01) != 0 { 13 } else { 0 };
                12 + payload_len + sig_len
            };

            if idx + frame_len > self.buf.len() {
                break;
            }

            let frame = &self.buf[idx..idx + frame_len];
            if !current.is_empty() && current.len() + frame.len() > 1400 {
                datagrams.push(std::mem::take(&mut current));
            }
            current.extend_from_slice(frame);
            idx += frame_len;
        }

        if !current.is_empty() {
            datagrams.push(current);
        }

        if idx > 0 {
            self.buf.drain(..idx);
        }

        datagrams
    }
}

/// Live simulation status exposed to the UI.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum SimStatus {
    #[default]
    Idle,
    Downloading {
        file_name: String,
        file_index: usize,
        total_files: usize,
        bytes_done: u64,
        bytes_total: Option<u64>,
    },
    Starting,
    Running {
        started_at: Instant,
        version: Option<String>,
        tcp_port: u16,
        udp_port: Option<u16>,
        lan_clients: usize,
    },
    Stopping,
}

/// Immutable snapshot of simulation state for UI rendering.
#[derive(Debug, Clone, Default)]
pub struct SimSnapshot {
    pub status: SimStatus,
    pub logs: Vec<String>,
    pub last_error: Option<String>,
    pub active_config: Option<SimConfig>,
}

struct SimInnerState {
    status: SimStatus,
    logs: VecDeque<String>,
    last_error: Option<String>,
    active_config: Option<SimConfig>,
    pending_connect: Option<String>,
}

impl Default for SimInnerState {
    fn default() -> Self {
        Self {
            status: SimStatus::Idle,
            logs: VecDeque::with_capacity(LOG_RING_CAPACITY),
            last_error: None,
            active_config: None,
            pending_connect: None,
        }
    }
}

impl SimInnerState {
    fn push_log(&mut self, line: String) {
        if self.logs.len() >= LOG_RING_CAPACITY {
            self.logs.pop_front();
        }
        self.logs.push_back(line);
    }
}

/// Manages downloading, launching, logging, LAN forwarding, and stopping ArduPilot SITL.
pub struct SimManager {
    inner: Arc<RwLock<SimInnerState>>,
    stop_tx: Arc<std::sync::Mutex<Option<watch::Sender<bool>>>>,
    task_handle: Arc<std::sync::Mutex<Option<tokio::task::JoinHandle<()>>>>,
    rt_handle: Option<tokio::runtime::Handle>,
    repaint: Arc<dyn Fn() + Send + Sync>,
}

impl SimManager {
    /// Creates a new `SimManager` backed by the given tokio runtime handle.
    pub fn new(
        rt_handle: Option<tokio::runtime::Handle>,
        repaint: impl Fn() + Send + Sync + 'static,
    ) -> Self {
        Self {
            inner: Arc::new(RwLock::new(SimInnerState::default())),
            stop_tx: Arc::new(std::sync::Mutex::new(None)),
            task_handle: Arc::new(std::sync::Mutex::new(None)),
            rt_handle,
            repaint: Arc::new(repaint),
        }
    }

    /// Returns a UI-friendly snapshot of current simulation status, logs, and errors.
    pub fn snapshot(&self) -> SimSnapshot {
        let guard = self
            .inner
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        SimSnapshot {
            status: guard.status.clone(),
            logs: guard.logs.iter().cloned().collect(),
            last_error: guard.last_error.clone(),
            active_config: guard.active_config.clone(),
        }
    }

    /// Takes the pending GCS connection link emitted when SITL becomes ready, if any.
    pub fn take_pending_connect(&self) -> Option<String> {
        let mut guard = self
            .inner
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.pending_connect.take()
    }

    /// Starts downloading (if missing) and running ArduPilot SITL in the background.
    pub fn start(&self, config: SimConfig) -> Result<(), SimError> {
        validate_config(&config)?;

        {
            let guard = self
                .inner
                .read()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if !matches!(guard.status, SimStatus::Idle) {
                return Err(SimError::AlreadyRunning);
            }
        }

        let Some(rt) = &self.rt_handle else {
            return Err(SimError::RuntimeUnavailable);
        };

        let (tx, rx) = watch::channel(false);
        {
            let mut stx = self
                .stop_tx
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            *stx = Some(tx);
        }

        {
            let mut guard = self
                .inner
                .write()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            guard.status = SimStatus::Starting;
            guard.last_error = None;
            guard.active_config = Some(config.clone());
            guard.pending_connect = None;
            guard.logs.clear();
        }
        (self.repaint)();

        let inner = Arc::clone(&self.inner);
        let repaint = Arc::clone(&self.repaint);
        let stop_tx_ref = Arc::clone(&self.stop_tx);
        let task_handle_ref = Arc::clone(&self.task_handle);

        let handle = rt.spawn(async move {
            if let Err(err) = run_sim_lifecycle(config, inner.clone(), repaint.clone(), rx).await {
                tracing::error!(%err, "SITL simulation failed");
                let mut guard = inner
                    .write()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                guard.last_error = Some(err.to_string());
                guard.status = SimStatus::Idle;
                guard.active_config = None;
                guard.pending_connect = None;
                drop(guard);
                repaint();
            } else {
                let mut guard = inner
                    .write()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                guard.status = SimStatus::Idle;
                guard.active_config = None;
                guard.pending_connect = None;
                drop(guard);
                repaint();
            }

            if let Ok(mut stx) = stop_tx_ref.lock() {
                *stx = None;
            }
            if let Ok(mut th) = task_handle_ref.lock() {
                *th = None;
            }
        });

        if let Ok(mut th) = self.task_handle.lock() {
            *th = Some(handle);
        }

        Ok(())
    }

    /// Signals any active download, SITL child process, and LAN forwarder to stop.
    pub fn stop(&self) {
        if let Ok(guard) = self.stop_tx.lock()
            && let Some(tx) = guard.as_ref()
        {
            let _ = tx.send(true);
        }
        {
            let mut guard = self
                .inner
                .write()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if !matches!(guard.status, SimStatus::Idle) {
                guard.status = SimStatus::Stopping;
            }
            guard.pending_connect = None;
        }
        (self.repaint)();
    }

    /// Signals stop and waits briefly for the background runner to clean up child processes.
    pub fn stop_blocking(&self, timeout: Duration) {
        self.stop();
        let start = Instant::now();
        while start.elapsed() < timeout {
            let is_idle = self
                .inner
                .read()
                .map(|g| matches!(g.status, SimStatus::Idle))
                .unwrap_or(true);
            if is_idle {
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
        }

        if let Ok(mut th) = self.task_handle.lock()
            && let Some(handle) = th.take()
        {
            handle.abort();
        }
    }

    /// Deletes the persisted EEPROM (`eeprom.bin` and working state) of `frame` in `instance`.
    pub fn reset_eeprom(&self, instance: u16, frame: SimFrame) -> Result<(), SimError> {
        {
            let guard = self
                .inner
                .read()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if !matches!(guard.status, SimStatus::Idle) {
                return Err(SimError::InvalidConfig(
                    lunar_core::lang::pick(
                        "Sıfırlamak için önce simülasyonu durdurun",
                        "Stop the simulation first to reset",
                    )
                    .to_string(),
                ));
            }
        }

        let dir = sitl_frame_dir(instance, frame);
        if dir.exists() {
            std::fs::remove_dir_all(&dir)?;
            tracing::info!(path = %dir.display(), instance, ?frame, "SITL EEPROM reset");
        }
        Ok(())
    }
}

impl Drop for SimManager {
    fn drop(&mut self) {
        self.stop_blocking(Duration::from_millis(400));
    }
}

fn should_stop(rx: &watch::Receiver<bool>) -> bool {
    *rx.borrow()
}

fn push_sim_log(
    inner: &Arc<RwLock<SimInnerState>>,
    repaint: &Arc<dyn Fn() + Send + Sync>,
    line: String,
) {
    {
        let mut guard = inner
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.push_log(line);
    }
    repaint();
}

async fn run_sim_lifecycle(
    config: SimConfig,
    inner: Arc<RwLock<SimInnerState>>,
    repaint: Arc<dyn Fn() + Send + Sync>,
    mut stop_rx: watch::Receiver<bool>,
) -> Result<(), SimError> {
    let os = TargetOs::current();
    let channel_dir = sitl_channel_dir(config.channel);
    // Each frame runs in its own directory so its eeprom.bin never carries another frame's
    // FRAME_CLASS/FRAME_TYPE or tuning.
    let instance_dir = sitl_frame_dir(config.instance, config.frame);
    let defaults_path = default_params_path();

    tokio::fs::create_dir_all(&channel_dir).await?;
    tokio::fs::create_dir_all(&instance_dir).await?;

    // 1. Download missing SITL files and copter.parm (resume-safe).
    ensure_sitl_assets(
        config.channel,
        os,
        &channel_dir,
        &defaults_path,
        &inner,
        &repaint,
        &mut stop_rx,
    )
    .await?;

    if should_stop(&stop_rx) {
        return Ok(());
    }

    // 2. If LAN share is enabled, bind UDP socket first so port conflicts fail fast.
    let udp_socket = if config.lan_share {
        let bind_addr = SocketAddr::from(([0, 0, 0, 0], config.udp_port));
        let sock = UdpSocket::bind(bind_addr)
            .await
            .map_err(|e| SimError::ForwarderBind {
                port: config.udp_port,
                reason: if e.kind() == std::io::ErrorKind::AddrInUse {
                    lunar_core::lang::pick(
                        "Port başka bir program tarafından kullanılıyor",
                        "Port is in use by another program",
                    )
                    .to_string()
                } else {
                    lunar_core::lang::describe_io_error(&e)
                },
            })?;
        Some(Arc::new(sock))
    } else {
        None
    };

    // 3. Spawn SITL process with hidden window on Windows and kill_on_drop.
    let bin_path = channel_dir.join(binary_local_name(os));
    // Frame defaults are layered on top of copter.parm so the firmware matches the model.
    let mut defaults = vec![defaults_path.clone()];
    if let Some((class, ftype)) = config.frame.frame_params() {
        let frame_parm = instance_dir.join("frame.parm");
        tokio::fs::write(
            &frame_parm,
            format!("FRAME_CLASS {class}\nFRAME_TYPE {ftype}\n"),
        )
        .await?;
        defaults.push(frame_parm);
    }
    let args = build_sitl_args(&config, &defaults);
    tracing::info!(bin = %bin_path.display(), ?args, cwd = %instance_dir.display(), "Launching ArduPilot SITL");

    {
        let mut guard = inner
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.status = SimStatus::Starting;
    }
    repaint();

    let mut cmd = Command::new(&bin_path);
    cmd.args(&args)
        .current_dir(&instance_dir)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true);

    #[cfg(windows)]
    {
        // CREATE_NO_WINDOW prevents flashing a console window on Windows.
        cmd.creation_flags(0x0800_0000);
    }

    let mut child = cmd
        .spawn()
        .map_err(|e| SimError::Spawn(lunar_core::lang::describe_io_error(&e)))?;

    let stdout_task = child.stdout.take().map(|stdout| {
        let inner_c = Arc::clone(&inner);
        let repaint_c = Arc::clone(&repaint);
        tokio::spawn(async move {
            read_log_stream(stdout, "", &inner_c, &repaint_c).await;
        })
    });

    let stderr_task = child.stderr.take().map(|stderr| {
        let inner_c = Arc::clone(&inner);
        let repaint_c = Arc::clone(&repaint);
        tokio::spawn(async move {
            read_log_stream(stderr, "[stderr] ", &inner_c, &repaint_c).await;
        })
    });

    let tcp_port = sitl_tcp_port(config.instance);
    let tcp_addr = SocketAddr::from(([127, 0, 0, 1], tcp_port));

    // 4. Wait until SITL opens its TCP listener (or exits / stops).
    let connected_tcp =
        wait_for_sitl_tcp(tcp_addr, &mut child, &mut stop_rx, udp_socket.is_some()).await?;

    if should_stop(&stop_rx) {
        let _ = child.kill().await;
        let _ = child.wait().await;
        if let Some(t) = stdout_task {
            t.abort();
        }
        if let Some(t) = stderr_task {
            t.abort();
        }
        return Ok(());
    }

    let version = read_cached_version(&channel_dir);
    let connect_link = gcs_connect_link(&config);
    {
        let mut guard = inner
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.status = SimStatus::Running {
            started_at: Instant::now(),
            version,
            tcp_port,
            udp_port: if config.lan_share {
                Some(config.udp_port)
            } else {
                None
            },
            lan_clients: 0,
        };
        guard.pending_connect = Some(connect_link);
    }
    repaint();

    // 5. Run forwarder (if LAN share) + monitor child exit and stop signal.
    let forwarder_handle = if let (Some(sock), Some(tcp)) = (udp_socket, connected_tcp) {
        let inner_f = Arc::clone(&inner);
        let repaint_f = Arc::clone(&repaint);
        let stop_f = stop_rx.clone();
        Some(tokio::spawn(async move {
            run_udp_forwarder(tcp, sock, inner_f, repaint_f, stop_f).await;
        }))
    } else {
        None
    };

    let mut exit_err: Option<SimError> = None;
    tokio::select! {
        wait_res = child.wait() => {
            match wait_res {
                Ok(status) => {
                    if !should_stop(&stop_rx) {
                        let code = status.code().unwrap_or(-1);
                        tracing::warn!(code, "SITL process exited unexpectedly");
                        exit_err = Some(SimError::Exited(code));
                    }
                }
                Err(e) => {
                    if !should_stop(&stop_rx) {
                        exit_err = Some(SimError::Io(e));
                    }
                }
            }
        }
        _ = wait_for_stop_signal(&mut stop_rx) => {
            tracing::info!("Stopping ArduPilot SITL process");
            let _ = child.kill().await;
            let _ = child.wait().await;
        }
    }

    if let Some(fh) = forwarder_handle {
        fh.abort();
    }
    if let Some(t) = stdout_task {
        t.abort();
    }
    if let Some(t) = stderr_task {
        t.abort();
    }

    match exit_err {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

async fn wait_for_stop_signal(stop_rx: &mut watch::Receiver<bool>) {
    while !*stop_rx.borrow() {
        if stop_rx.changed().await.is_err() {
            break;
        }
    }
}

async fn read_log_stream<R: tokio::io::AsyncRead + Unpin>(
    reader: R,
    prefix: &str,
    inner: &Arc<RwLock<SimInnerState>>,
    repaint: &Arc<dyn Fn() + Send + Sync>,
) {
    let mut buf_reader = BufReader::new(reader);
    let mut line_bytes = Vec::new();
    loop {
        line_bytes.clear();
        match buf_reader.read_until(b'\n', &mut line_bytes).await {
            Ok(0) | Err(_) => break,
            Ok(_) => {
                while matches!(line_bytes.last(), Some(b'\n' | b'\r')) {
                    line_bytes.pop();
                }
                let text = String::from_utf8_lossy(&line_bytes);
                let line = if prefix.is_empty() {
                    text.into_owned()
                } else {
                    format!("{prefix}{text}")
                };
                push_sim_log(inner, repaint, line);
            }
        }
    }
}

async fn wait_for_sitl_tcp(
    tcp_addr: SocketAddr,
    child: &mut tokio::process::Child,
    stop_rx: &mut watch::Receiver<bool>,
    keep_stream: bool,
) -> Result<Option<TcpStream>, SimError> {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        if should_stop(stop_rx) {
            return Ok(None);
        }

        if let Ok(Some(status)) = child.try_wait() {
            return Err(SimError::Exited(status.code().unwrap_or(-1)));
        }

        match TcpStream::connect(tcp_addr).await {
            Ok(stream) => {
                let _ = stream.set_nodelay(true);
                if keep_stream {
                    return Ok(Some(stream));
                }
                drop(stream);
                tokio::time::sleep(Duration::from_millis(60)).await;
                return Ok(None);
            }
            Err(_) => {
                if Instant::now() >= deadline {
                    let _ = child.kill().await;
                    let _ = child.wait().await;
                    return Err(SimError::Spawn(if lunar_core::lang::is_english() {
                        format!("SITL TCP port ({tcp_addr}) did not open in time")
                    } else {
                        format!("SITL TCP portu ({tcp_addr}) zamanında açılmadı")
                    }));
                }
                tokio::select! {
                    _ = tokio::time::sleep(Duration::from_millis(120)) => {}
                    _ = wait_for_stop_signal(stop_rx) => return Ok(None),
                }
            }
        }
    }
}

async fn run_udp_forwarder(
    tcp: TcpStream,
    udp: Arc<UdpSocket>,
    inner: Arc<RwLock<SimInnerState>>,
    repaint: Arc<dyn Fn() + Send + Sync>,
    mut stop_rx: watch::Receiver<bool>,
) {
    let (mut tcp_read, mut tcp_write) = tcp.into_split();
    let mut registry = UdpClientRegistry::default();
    let mut framer = MavlinkStreamFramer::default();
    let mut tcp_buf = vec![0u8; 4096];
    let mut udp_buf = vec![0u8; 65_536];
    let mut prune_tick = tokio::time::interval(Duration::from_secs(5));
    let mut last_reported_clients = 0_usize;

    loop {
        tokio::select! {
            _ = wait_for_stop_signal(&mut stop_rx) => {
                break;
            }
            res = tcp_read.read(&mut tcp_buf) => {
                match res {
                    Ok(0) => {
                        tracing::info!("SITL TCP stream closed in LAN forwarder");
                        break;
                    }
                    Ok(n) => {
                        let datagrams = framer.push_and_drain(&tcp_buf[..n]);
                        if !datagrams.is_empty() {
                            let peers = registry.active_addrs(Instant::now());
                            update_lan_clients(&inner, &repaint, peers.len(), &mut last_reported_clients);
                            for dgram in &datagrams {
                                for &peer in &peers {
                                    let _ = udp.send_to(dgram, peer).await;
                                }
                            }
                        }
                    }
                    Err(e) => {
                        tracing::warn!(%e, "SITL TCP read error in LAN forwarder");
                        break;
                    }
                }
            }
            res = udp.recv_from(&mut udp_buf) => {
                match res {
                    Ok((n, peer)) => {
                        let now = Instant::now();
                        let added = registry.touch(peer, now);
                        if added {
                            tracing::info!(%peer, "LAN UDP client connected to SITL forwarder");
                        }
                        update_lan_clients(&inner, &repaint, registry.len(), &mut last_reported_clients);
                        if n > 0 && let Err(e) = tcp_write.write_all(&udp_buf[..n]).await {
                            tracing::warn!(%e, "SITL TCP write error in LAN forwarder");
                            break;
                        }
                    }
                    Err(e) => {
                        tracing::debug!(%e, "UDP recv error in LAN forwarder");
                    }
                }
            }
            _ = prune_tick.tick() => {
                registry.prune_expired(Instant::now());
                update_lan_clients(&inner, &repaint, registry.len(), &mut last_reported_clients);
            }
        }
    }
}

fn update_lan_clients(
    inner: &Arc<RwLock<SimInnerState>>,
    repaint: &Arc<dyn Fn() + Send + Sync>,
    count: usize,
    last_reported: &mut usize,
) {
    if count == *last_reported {
        return;
    }
    *last_reported = count;
    let mut guard = inner
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let SimStatus::Running { lan_clients, .. } = &mut guard.status {
        *lan_clients = count;
    }
    drop(guard);
    repaint();
}

struct DownloadItem {
    url: String,
    dest: PathBuf,
    label: String,
    optional: bool,
    executable: bool,
}

async fn ensure_sitl_assets(
    channel: SimChannel,
    os: TargetOs,
    channel_dir: &Path,
    defaults_path: &Path,
    inner: &Arc<RwLock<SimInnerState>>,
    repaint: &Arc<dyn Fn() + Send + Sync>,
    stop_rx: &mut watch::Receiver<bool>,
) -> Result<(), SimError> {
    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(300))
        .build()
        .map_err(|e| SimError::Download(e.to_string()))?;

    let mut queue: Vec<DownloadItem> = Vec::new();

    // Main binary
    let bin_dest = channel_dir.join(binary_local_name(os));
    if !file_non_empty(&bin_dest) {
        queue.push(DownloadItem {
            url: sitl_binary_url(channel, os),
            dest: bin_dest.clone(),
            label: binary_local_name(os).to_string(),
            optional: false,
            executable: os == TargetOs::Linux,
        });
    }

    // Windows Cygwin DLLs via list.json or fallback list
    if os == TargetOs::Windows {
        let dlls = fetch_windows_dll_list(&client, channel).await;
        for dll in dlls {
            let dll_dest = channel_dir.join(&dll);
            if !file_non_empty(&dll_dest) {
                queue.push(DownloadItem {
                    url: sitl_file_url(channel, os, &dll),
                    dest: dll_dest,
                    label: dll,
                    optional: false,
                    executable: false,
                });
            }
        }
    }

    // Optional version metadata files (build.txt / git.txt)
    for meta_name in ["build.txt", "git.txt"] {
        let meta_dest = channel_dir.join(meta_name);
        if !meta_dest.exists() {
            queue.push(DownloadItem {
                url: sitl_file_url(channel, os, meta_name),
                dest: meta_dest,
                label: meta_name.to_string(),
                optional: true,
                executable: false,
            });
        }
    }

    // Default copter.parm
    if !file_non_empty(defaults_path) {
        queue.push(DownloadItem {
            url: COPTER_PARM_URL.to_string(),
            dest: defaults_path.to_path_buf(),
            label: "copter.parm".to_string(),
            optional: false,
            executable: false,
        });
    }

    let total_files = queue.len();
    for (idx, item) in queue.into_iter().enumerate() {
        if should_stop(stop_rx) {
            return Ok(());
        }

        let res = download_file_resumable(
            &client,
            &item.url,
            &item.dest,
            &item.label,
            idx + 1,
            total_files,
            inner,
            repaint,
            stop_rx,
        )
        .await;

        match res {
            Ok(()) => {
                if item.executable {
                    set_executable_bit(&item.dest)?;
                }
            }
            Err(e) if item.optional => {
                tracing::debug!(file = %item.label, %e, "Optional SITL metadata file unavailable");
            }
            Err(e) => return Err(e),
        }
    }

    // Ensure executable bit on Linux even when binary was already cached.
    if os == TargetOs::Linux && bin_dest.exists() {
        set_executable_bit(&bin_dest)?;
    }

    Ok(())
}

fn file_non_empty(path: &Path) -> bool {
    std::fs::metadata(path)
        .map(|m| m.len() > 0)
        .unwrap_or(false)
}

#[cfg(unix)]
fn set_executable_bit(path: &Path) -> Result<(), SimError> {
    use std::os::unix::fs::PermissionsExt;
    let mut perms = std::fs::metadata(path)?.permissions();
    perms.set_mode(0o755);
    std::fs::set_permissions(path, perms)?;
    Ok(())
}

#[cfg(not(unix))]
fn set_executable_bit(_path: &Path) -> Result<(), SimError> {
    Ok(())
}

async fn fetch_windows_dll_list(client: &reqwest::Client, channel: SimChannel) -> Vec<String> {
    let url = sitl_list_json_url(channel);
    if let Ok(resp) = client
        .get(&url)
        .timeout(Duration::from_secs(10))
        .send()
        .await
        && resp.status().is_success()
        && let Ok(text) = resp.text().await
    {
        let parsed = parse_cyg_dlls_from_list_json(&text);
        if !parsed.is_empty() {
            return parsed;
        }
    }
    WINDOWS_FALLBACK_CYG_DLLS
        .iter()
        .map(|s| (*s).to_string())
        .collect()
}

fn part_path_for(dest: &Path) -> PathBuf {
    let mut os = dest.as_os_str().to_os_string();
    os.push(".part");
    PathBuf::from(os)
}

fn parse_content_range_total(header_val: &str) -> Option<u64> {
    let (_, total_str) = header_val.rsplit_once('/')?;
    total_str.trim().parse::<u64>().ok()
}

#[allow(clippy::too_many_arguments)]
async fn download_file_resumable(
    client: &reqwest::Client,
    url: &str,
    dest: &Path,
    label: &str,
    file_index: usize,
    total_files: usize,
    inner: &Arc<RwLock<SimInnerState>>,
    repaint: &Arc<dyn Fn() + Send + Sync>,
    stop_rx: &mut watch::Receiver<bool>,
) -> Result<(), SimError> {
    if let Some(parent) = dest.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }

    let part_path = part_path_for(dest);
    let mut existing_len = tokio::fs::metadata(&part_path)
        .await
        .map(|m| m.len())
        .unwrap_or(0);

    let mut req = client.get(url);
    if existing_len > 0 {
        req = req.header(reqwest::header::RANGE, format!("bytes={existing_len}-"));
    }

    let mut resp = req
        .send()
        .await
        .map_err(|e| SimError::Download(format!("{label}: {e}")))?;

    // If range is unsatisfiable (e.g. stale `.part`), retry cleanly from byte 0.
    if resp.status() == reqwest::StatusCode::RANGE_NOT_SATISFIABLE && existing_len > 0 {
        let _ = tokio::fs::remove_file(&part_path).await;
        existing_len = 0;
        resp = client
            .get(url)
            .send()
            .await
            .map_err(|e| SimError::Download(format!("{label}: {e}")))?;
    }

    if !resp.status().is_success() {
        return Err(SimError::Download(format!(
            "{label}: HTTP {}",
            resp.status()
        )));
    }

    let is_partial = resp.status() == reqwest::StatusCode::PARTIAL_CONTENT;
    let bytes_total = if is_partial {
        resp.headers()
            .get(reqwest::header::CONTENT_RANGE)
            .and_then(|v| v.to_str().ok())
            .and_then(parse_content_range_total)
            .or_else(|| resp.content_length().map(|cl| existing_len + cl))
    } else {
        existing_len = 0;
        resp.content_length()
    };

    let mut file = if is_partial {
        tokio::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&part_path)
            .await?
    } else {
        tokio::fs::File::create(&part_path).await?
    };

    let mut bytes_done = existing_len;
    update_download_progress(
        inner,
        repaint,
        label,
        file_index,
        total_files,
        bytes_done,
        bytes_total,
    );

    let mut last_ui_update = Instant::now();
    loop {
        if should_stop(stop_rx) {
            let _ = file.flush().await;
            return Ok(());
        }

        let chunk = tokio::select! {
            c = resp.chunk() => c.map_err(|e| SimError::Download(format!("{label}: {e}")))?,
            _ = wait_for_stop_signal(stop_rx) => {
                let _ = file.flush().await;
                return Ok(());
            }
        };

        let Some(bytes) = chunk else { break };
        file.write_all(&bytes).await?;
        bytes_done = bytes_done.saturating_add(bytes.len() as u64);

        if last_ui_update.elapsed() >= Duration::from_millis(80) {
            last_ui_update = Instant::now();
            update_download_progress(
                inner,
                repaint,
                label,
                file_index,
                total_files,
                bytes_done,
                bytes_total,
            );
        }
    }

    file.flush().await?;
    drop(file);

    update_download_progress(
        inner,
        repaint,
        label,
        file_index,
        total_files,
        bytes_done,
        bytes_total,
    );

    if dest.exists() {
        let _ = tokio::fs::remove_file(dest).await;
    }
    tokio::fs::rename(&part_path, dest).await?;
    tracing::info!(file = %label, bytes = bytes_done, "SITL asset downloaded");
    Ok(())
}

fn update_download_progress(
    inner: &Arc<RwLock<SimInnerState>>,
    repaint: &Arc<dyn Fn() + Send + Sync>,
    file_name: &str,
    file_index: usize,
    total_files: usize,
    bytes_done: u64,
    bytes_total: Option<u64>,
) {
    {
        let mut guard = inner
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.status = SimStatus::Downloading {
            file_name: file_name.to_string(),
            file_index,
            total_files,
            bytes_done,
            bytes_total,
        };
    }
    repaint();
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn test_port_math() {
        assert_eq!(sitl_tcp_port(0), 5760);
        assert_eq!(sitl_tcp_port(1), 5770);
        assert_eq!(sitl_tcp_port(3), 5790);

        let mut cfg = SimConfig::default();
        assert_eq!(gcs_connect_link(&cfg), "tcp:127.0.0.1:5760");
        cfg.instance = 2;
        assert_eq!(gcs_connect_link(&cfg), "tcp:127.0.0.1:5780");
        cfg.lan_share = true;
        cfg.udp_port = 14555;
        assert_eq!(gcs_connect_link(&cfg), "udpout:127.0.0.1:14555");
    }

    #[test]
    fn test_frame_mapping() {
        // SITL "quad" is the plus frame; Quad X must use the "x" model.
        assert_eq!(SimFrame::QuadPlus.model_arg(), "+");
        assert_eq!(SimFrame::QuadX.model_arg(), "x");
        assert_eq!(SimFrame::Hexa.model_arg(), "hexax");
        assert_eq!(SimFrame::Octa.model_arg(), "octa");
        assert_eq!(SimFrame::Heli.model_arg(), "heli");

        assert_eq!(SimFrame::QuadPlus.diagram_class_type(), Some((1, 0)));
        assert_eq!(SimFrame::QuadX.diagram_class_type(), Some((1, 1)));
        assert_eq!(SimFrame::Hexa.diagram_class_type(), Some((2, 1)));
        assert_eq!(SimFrame::Octa.diagram_class_type(), Some((3, 0)));
        assert_eq!(SimFrame::Hexa.frame_params(), Some((2, 1)));
        assert!(!SimFrame::ALL.contains(&SimFrame::Heli));
        assert!(!SimFrame::Heli.is_supported());
        assert_eq!(SimFrame::Heli.diagram_class_type(), None);
    }

    #[test]
    fn test_command_line_builder() {
        let cfg = SimConfig {
            vehicle_type: SimVehicleType::Copter,
            frame: SimFrame::Hexa,
            channel: SimChannel::Stable,
            home: SimHome {
                lat: 40.9769,
                lon: 28.8146,
                alt_m: 50.0,
                heading_deg: 90.0,
            },
            speedup: 2,
            instance: 1,
            lan_share: false,
            udp_port: 14550,
        };
        let args = build_sitl_args(
            &cfg,
            &[PathBuf::from("copter.parm"), PathBuf::from("frame.parm")],
        );
        assert_eq!(
            args,
            vec![
                "-Mhexax",
                "-O40.976900,28.814600,50.0,90",
                "-s2",
                "--serial0",
                "tcp:0",
                "--defaults",
                "copter.parm,frame.parm",
                "--instance",
                "1",
            ]
        );
    }

    #[test]
    fn test_url_builder() {
        assert_eq!(
            sitl_binary_url(SimChannel::Stable, TargetOs::Windows),
            "https://firmware.ardupilot.org/Tools/MissionPlanner/sitl/CopterStable/ArduCopter.elf"
        );
        assert_eq!(
            sitl_binary_url(SimChannel::Dev, TargetOs::Windows),
            "https://firmware.ardupilot.org/Tools/MissionPlanner/sitl/ArduCopter.elf"
        );
        assert_eq!(
            sitl_binary_url(SimChannel::Stable, TargetOs::Linux),
            "https://firmware.ardupilot.org/Copter/stable/SITL_x86_64_linux_gnu/arducopter"
        );
        assert_eq!(
            sitl_binary_url(SimChannel::Dev, TargetOs::Linux),
            "https://firmware.ardupilot.org/Copter/latest/SITL_x86_64_linux_gnu/arducopter"
        );
        assert_eq!(
            sitl_list_json_url(SimChannel::Stable),
            "https://firmware.ardupilot.org/Tools/MissionPlanner/sitl/CopterStable/list.json"
        );
        assert_eq!(
            format_lan_share_uri(Ipv4Addr::new(192, 168, 1, 23), 14550),
            "udp:192.168.1.23:14550"
        );
    }

    #[test]
    fn test_parse_cyg_dlls_from_list_json() {
        let json_arr =
            r#"["ArduCopter.elf", "cygwin1.dll", "cygstdc++-6.dll", "README.txt", "../evil.dll"]"#;
        let parsed = parse_cyg_dlls_from_list_json(json_arr);
        assert_eq!(parsed, vec!["cygwin1.dll", "cygstdc++-6.dll"]);

        let json_obj = r#"{"files": [{"name": "cygatomic-1.dll"}, {"filename": "cyggomp-1.dll"}]}"#;
        let parsed2 = parse_cyg_dlls_from_list_json(json_obj);
        assert_eq!(parsed2, vec!["cygatomic-1.dll", "cyggomp-1.dll"]);
    }

    #[test]
    fn test_udp_client_registry_add_and_expire() {
        let mut reg = UdpClientRegistry::new(Duration::from_secs(30));
        let t0 = Instant::now();
        let peer1: SocketAddr = "192.168.1.10:14550".parse().unwrap();
        let peer2: SocketAddr = "192.168.1.11:14550".parse().unwrap();

        assert!(reg.touch(peer1, t0));
        assert!(!reg.touch(peer1, t0 + Duration::from_secs(5)));
        assert!(reg.touch(peer2, t0 + Duration::from_secs(10)));
        assert_eq!(reg.len(), 2);

        // At t0 + 34s: peer1 (last seen t0+5s -> 29s idle) stays; peer2 (24s idle) stays.
        let active_29 = reg.active_addrs(t0 + Duration::from_secs(34));
        assert_eq!(active_29.len(), 2);

        // At t0 + 35s: peer1 (last seen t0+5s -> 30s idle) expires; peer2 (25s idle) stays.
        let active_30 = reg.active_addrs(t0 + Duration::from_secs(35));
        assert_eq!(active_30, vec![peer2]);
        assert_eq!(reg.len(), 1);

        // At t0 + 40s: peer2 expires too.
        let active_40 = reg.active_addrs(t0 + Duration::from_secs(40));
        assert!(active_40.is_empty());
        assert!(reg.is_empty());
    }

    #[test]
    fn test_mavlink_stream_framer_reassembly() {
        let mut framer = MavlinkStreamFramer::default();
        // MAVLink v2 packet: 0xFD, len=2, incompat=0, compat=0, seq=1, sys=1, comp=1, msg=0,0,0, payload=AA,BB, crc=11,22 (total 14 bytes)
        let pkt = vec![
            0xFD, 0x02, 0x00, 0x00, 0x01, 0x01, 0x01, 0x00, 0x00, 0x00, 0xAA, 0xBB, 0x11, 0x22,
        ];
        // Feed garbage + first half
        let mut first_chunk = vec![0x00, 0x99];
        first_chunk.extend_from_slice(&pkt[..6]);
        assert!(framer.push_and_drain(&first_chunk).is_empty());

        // Feed second half + a complete v1 packet (0xFE, len=1, ..., total 9 bytes)
        let mut second_chunk = pkt[6..].to_vec();
        let v1_pkt = vec![0xFE, 0x01, 0x02, 0x01, 0x01, 0x00, 0x55, 0x33, 0x44];
        second_chunk.extend_from_slice(&v1_pkt);
        let drained = framer.push_and_drain(&second_chunk);
        assert_eq!(drained.len(), 1);
        let mut expected = pkt;
        expected.extend_from_slice(&v1_pkt);
        assert_eq!(drained[0], expected);
    }

    #[test]
    fn test_validate_config() {
        let mut cfg = SimConfig::default();
        assert!(validate_config(&cfg).is_ok());

        cfg.vehicle_type = SimVehicleType::Plane;
        assert!(validate_config(&cfg).is_err());
        cfg.vehicle_type = SimVehicleType::Copter;

        cfg.home.lat = 95.0;
        assert!(validate_config(&cfg).is_err());
        cfg.home.lat = 40.0;

        cfg.lan_share = true;
        cfg.udp_port = 0;
        assert!(validate_config(&cfg).is_err());
    }
}
