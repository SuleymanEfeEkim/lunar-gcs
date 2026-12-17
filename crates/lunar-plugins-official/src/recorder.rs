//! Official plugin `telemetri-kaydedici` (telemetry CSV recorder + optional UDP JSON stream).

use std::fs::{File, OpenOptions};
use std::io::{BufWriter, Write};
use std::net::{SocketAddr, UdpSocket};
use std::path::{Path, PathBuf};

use lunar_plugin_sdk::{
    HostHandle, InitContext, InitResult, Plugin, Telemetry, subscribe_telemetry,
};
use serde::Deserialize;
use serde_json::Value;

use crate::common::{
    clamp_notify_text, csv_row, format_utc_filesafe, format_utc_iso, t, telemetry_unix_ms,
};

const FLUSH_EVERY_ROWS: u64 = 10;
const UDP_LOG_COOLDOWN_MS: u64 = 60_000;

pub const RECORDER_CSV_HEADER: &str = "zaman_utc,connected,sysid,armed,mode,lat,lon,alt,alt_msl,heading,groundspeed,climb,roll,pitch,gps_fix,satellites,hdop,battery_voltage,battery_current,battery_percent,home_lat,home_lon,dist_home_m,ekf_variance_max,time_unix_ms";

#[derive(Debug, Clone, PartialEq)]
pub struct RecorderSettings {
    pub hz: f64,
    pub her_zaman: bool,
    pub en_fazla_dosya: usize,
    pub udp_hedef: String,
}

impl Default for RecorderSettings {
    fn default() -> Self {
        Self {
            hz: 2.0,
            her_zaman: false,
            en_fazla_dosya: 200,
            udp_hedef: String::new(),
        }
    }
}

#[derive(Debug, Deserialize)]
struct RawSettings {
    #[serde(default = "default_hz")]
    hz: f64,
    #[serde(default)]
    her_zaman: bool,
    #[serde(default = "default_max_files")]
    en_fazla_dosya: usize,
    #[serde(default)]
    udp_hedef: String,
}

fn default_hz() -> f64 {
    2.0
}

fn default_max_files() -> usize {
    200
}

pub fn default_settings_toml(en: bool) -> String {
    if en {
        r#"# LunarUAV Telemetry Recorder Settings
# Sampling rate in Hz (clamped to 0.2 - 10.0)
hz = 2.0

# false: record only while armed; true: record whenever connected
her_zaman = false

# Maximum number of CSV files to keep in kayitlar/ (oldest deleted automatically)
en_fazla_dosya = 200

# Optional UDP JSON-line target (e.g. "127.0.0.1:14600" for Node-RED / Python); empty = off
udp_hedef = ""
"#
        .to_string()
    } else {
        r#"# LunarUAV Telemetri Kaydedici Ayarları
# Örnekleme hızı Hz (0.2 - 10.0 aralığına sınırlandırılır)
hz = 2.0

# false: yalnızca araç arm'lıyken kaydet; true: bağlı olduğu sürece kaydet
her_zaman = false

# kayitlar/ klasöründe tutulacak en fazla CSV dosyası sayısı (eskiler silinir)
en_fazla_dosya = 200

# İsteğe bağlı UDP JSON satır hedefi (örn. Node-RED / Python için "127.0.0.1:14600"); boş = kapalı
udp_hedef = ""
"#
        .to_string()
    }
}

pub fn parse_settings_toml(content: &str, en: bool) -> Result<RecorderSettings, String> {
    let raw: RawSettings = toml::from_str(content).map_err(|e| {
        if en {
            format!("Failed to parse ayarlar.toml: {e}")
        } else {
            format!("ayarlar.toml ayrıştırılamadı: {e}")
        }
    })?;
    let hz = if raw.hz.is_finite() {
        raw.hz.clamp(0.2, 10.0)
    } else {
        2.0
    };
    Ok(RecorderSettings {
        hz,
        her_zaman: raw.her_zaman,
        en_fazla_dosya: raw.en_fazla_dosya,
        udp_hedef: raw.udp_hedef.trim().to_string(),
    })
}

pub fn telemetry_to_csv_line(tel: &Telemetry, now_ms: u64) -> String {
    let zaman_utc = format_utc_iso(now_ms);
    let connected = if tel.connected { "true" } else { "false" };
    let sysid = tel.sysid.map(|v| v.to_string()).unwrap_or_default();
    let armed = tel
        .armed
        .map(|b| if b { "true" } else { "false" })
        .unwrap_or_default();
    let mode = tel.mode.as_deref().unwrap_or("");
    let lat = opt_f64(tel.lat, 7);
    let lon = opt_f64(tel.lon, 7);
    let alt = opt_f32(tel.alt, 2);
    let alt_msl = opt_f32(tel.alt_msl, 2);
    let heading = opt_f32(tel.heading, 1);
    let groundspeed = opt_f32(tel.groundspeed, 2);
    let climb = opt_f32(tel.climb, 2);
    let roll = opt_f32(tel.roll, 2);
    let pitch = opt_f32(tel.pitch, 2);
    let gps_fix = tel.gps_fix.as_deref().unwrap_or("");
    let satellites = tel.satellites.map(|v| v.to_string()).unwrap_or_default();
    let hdop = opt_f32(tel.hdop, 2);
    let batt_v = opt_f32(tel.battery_voltage, 2);
    let batt_c = opt_f32(tel.battery_current, 2);
    let batt_pct = tel
        .battery_percent
        .map(|v| v.to_string())
        .unwrap_or_default();
    let home_lat = opt_f64(tel.home_lat, 7);
    let home_lon = opt_f64(tel.home_lon, 7);
    let dist_home = opt_f32(tel.dist_home_m, 1);
    let ekf = opt_f32(tel.ekf_variance_max, 3);
    let unix_ms = tel.time_unix_ms.map(|v| v.to_string()).unwrap_or_default();

    csv_row(&[
        &zaman_utc,
        connected,
        &sysid,
        armed,
        mode,
        &lat,
        &lon,
        &alt,
        &alt_msl,
        &heading,
        &groundspeed,
        &climb,
        &roll,
        &pitch,
        gps_fix,
        &satellites,
        &hdop,
        &batt_v,
        &batt_c,
        &batt_pct,
        &home_lat,
        &home_lon,
        &dist_home,
        &ekf,
        &unix_ms,
    ])
}

fn opt_f32(v: Option<f32>, prec: usize) -> String {
    match v {
        Some(x) if x.is_finite() => format!("{x:.prec$}"),
        _ => String::new(),
    }
}

fn opt_f64(v: Option<f64>, prec: usize) -> String {
    match v {
        Some(x) if x.is_finite() => format!("{x:.prec$}"),
        _ => String::new(),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecorderAction {
    Start { file_name: String },
    WriteRow { flush: bool },
    Stop { file_name: String, rows: u64 },
}

/// Pure recording state machine (testable without filesystem or host).
#[derive(Debug, Clone)]
pub struct RecorderStateMachine {
    her_zaman: bool,
    active_file: Option<String>,
    rows: u64,
}

impl RecorderStateMachine {
    pub fn new(her_zaman: bool) -> Self {
        Self {
            her_zaman,
            active_file: None,
            rows: 0,
        }
    }

    pub fn is_recording(&self) -> bool {
        self.active_file.is_some()
    }

    pub fn on_telemetry(&mut self, tel: &Telemetry, now_ms: u64) -> Vec<RecorderAction> {
        let should_record = if self.her_zaman {
            tel.connected
        } else {
            tel.connected && tel.armed == Some(true)
        };

        let mut actions = Vec::new();
        if should_record {
            if self.active_file.is_none() {
                let file_name = format!("{}.csv", format_utc_filesafe(now_ms));
                self.active_file = Some(file_name.clone());
                self.rows = 0;
                actions.push(RecorderAction::Start { file_name });
            }
            self.rows = self.rows.saturating_add(1);
            actions.push(RecorderAction::WriteRow {
                flush: self.rows.is_multiple_of(FLUSH_EVERY_ROWS),
            });
        } else if let Some(file_name) = self.active_file.take() {
            let rows = self.rows;
            self.rows = 0;
            actions.push(RecorderAction::Stop { file_name, rows });
        }
        actions
    }

    pub fn on_shutdown(&mut self) -> Option<RecorderAction> {
        let file_name = self.active_file.take()?;
        let rows = self.rows;
        self.rows = 0;
        Some(RecorderAction::Stop { file_name, rows })
    }
}

/// Removes oldest `.csv` files in `dir` if total `.csv` count exceeds `max_files`.
pub fn prune_old_recordings(dir: &Path, max_files: usize) -> Result<usize, std::io::Error> {
    let mut csv_files: Vec<String> = Vec::new();
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(0),
        Err(e) => return Err(e),
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_file()
            && path.extension().and_then(|s| s.to_str()) == Some("csv")
            && let Some(name) = path.file_name().and_then(|s| s.to_str())
        {
            csv_files.push(name.to_string());
        }
    }
    if csv_files.len() <= max_files {
        return Ok(0);
    }
    csv_files.sort();
    let to_remove = csv_files.len() - max_files;
    let mut removed = 0usize;
    for name in csv_files.into_iter().take(to_remove) {
        std::fs::remove_file(dir.join(name))?;
        removed += 1;
    }
    Ok(removed)
}

fn unique_csv_path(dir: &Path, base_file_name: &str) -> PathBuf {
    let candidate = dir.join(base_file_name);
    if !candidate.exists() {
        return candidate;
    }
    let stem = base_file_name
        .strip_suffix(".csv")
        .unwrap_or(base_file_name);
    for idx in 2..=9999 {
        let p = dir.join(format!("{stem}-{idx:02}.csv"));
        if !p.exists() {
            return p;
        }
    }
    candidate
}

struct ActiveCsvWriter {
    file_name: String,
    writer: BufWriter<File>,
}

struct UdpForwarder {
    socket: UdpSocket,
    target: SocketAddr,
    last_err_log_ms: Option<u64>,
}

/// Plugin runtime wrapper for `telemetri-kaydedici`.
pub struct RecorderPlugin {
    en: bool,
    data_dir: Option<PathBuf>,
    settings: RecorderSettings,
    state: RecorderStateMachine,
    writer: Option<ActiveCsvWriter>,
    udp: Option<UdpForwarder>,
    io_error_notified: bool,
    pending_errors: Vec<String>,
}

impl Default for RecorderPlugin {
    fn default() -> Self {
        Self::new()
    }
}

impl RecorderPlugin {
    pub fn new() -> Self {
        Self {
            en: false,
            data_dir: None,
            settings: RecorderSettings::default(),
            state: RecorderStateMachine::new(false),
            writer: None,
            udp: None,
            io_error_notified: false,
            pending_errors: Vec::new(),
        }
    }

    fn report_io_error_once(&mut self, host: &HostHandle, msg: &str) {
        host.log(msg);
        if !self.io_error_notified {
            self.io_error_notified = true;
            host.notify_ui("error", clamp_notify_text(msg));
        }
    }

    fn open_csv(&mut self, base_file_name: &str, host: &HostHandle) {
        let Some(dir) = self.data_dir.as_ref() else {
            return;
        };
        let recordings_dir = dir.join("kayitlar");
        if let Err(e) = std::fs::create_dir_all(&recordings_dir) {
            let msg = if self.en {
                format!(
                    "Could not create recordings folder ({}): {e}",
                    recordings_dir.display()
                )
            } else {
                format!(
                    "Kayıt klasörü oluşturulamadı ({}): {e}",
                    recordings_dir.display()
                )
            };
            self.report_io_error_once(host, &msg);
            return;
        }

        let path = unique_csv_path(&recordings_dir, base_file_name);
        let actual_name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(base_file_name)
            .to_string();

        let file = match OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(&path)
        {
            Ok(f) => f,
            Err(e) => {
                let msg = if self.en {
                    format!("Could not open recording CSV ({}): {e}", path.display())
                } else {
                    format!("Kayıt CSV dosyası açılamadı ({}): {e}", path.display())
                };
                self.report_io_error_once(host, &msg);
                return;
            }
        };

        let mut writer = BufWriter::new(file);
        if let Err(e) = writeln!(writer, "{RECORDER_CSV_HEADER}") {
            let msg = if self.en {
                format!("Could not write CSV header ({}): {e}", path.display())
            } else {
                format!("CSV başlığı yazılamadı ({}): {e}", path.display())
            };
            self.report_io_error_once(host, &msg);
            return;
        }

        if let Err(e) = prune_old_recordings(&recordings_dir, self.settings.en_fazla_dosya) {
            host.log(format!("prune_old_recordings failed: {e}"));
        }

        self.writer = Some(ActiveCsvWriter {
            file_name: actual_name,
            writer,
        });
    }

    fn write_csv_row(&mut self, row_line: &str, flush: bool, host: &HostHandle) {
        let Some(active) = self.writer.as_mut() else {
            return;
        };
        if let Err(e) = writeln!(active.writer, "{row_line}") {
            let msg = if self.en {
                format!("Could not write recording row: {e}")
            } else {
                format!("Kayıt satırı yazılamadı: {e}")
            };
            self.writer = None;
            self.report_io_error_once(host, &msg);
            return;
        }
        if flush && let Err(e) = active.writer.flush() {
            let msg = if self.en {
                format!("Could not flush recording CSV: {e}")
            } else {
                format!("Kayıt CSV diske yazılamadı: {e}")
            };
            self.report_io_error_once(host, &msg);
        }
    }

    fn close_csv(&mut self, host: Option<&HostHandle>) -> Option<String> {
        let mut active = self.writer.take()?;
        if let Err(e) = active.writer.flush() {
            let msg = if self.en {
                format!("Could not flush recording CSV on stop: {e}")
            } else {
                format!("Kayıt kapatılırken diske yazılamadı: {e}")
            };
            if let Some(h) = host {
                self.report_io_error_once(h, &msg);
            } else {
                eprintln!("{msg}");
            }
        }
        Some(active.file_name)
    }

    fn send_udp_line(&mut self, raw_data: &Value, now_ms: u64, host: &HostHandle) {
        let Some(udp) = self.udp.as_mut() else {
            return;
        };
        let Ok(mut line) = serde_json::to_string(raw_data) else {
            return;
        };
        line.push('\n');
        if let Err(e) = udp.socket.send_to(line.as_bytes(), udp.target) {
            let should_log = udp
                .last_err_log_ms
                .is_none_or(|prev| now_ms.saturating_sub(prev) >= UDP_LOG_COOLDOWN_MS);
            if should_log {
                udp.last_err_log_ms = Some(now_ms);
                host.log(format!("UDP send_to {} failed: {e}", udp.target));
            }
        }
    }
}

impl Plugin for RecorderPlugin {
    fn initialize(&mut self, ctx: &InitContext) -> Result<InitResult, String> {
        self.en = ctx.is_english();
        self.data_dir = ctx.data_dir.clone();

        if let Some(ref dir) = self.data_dir {
            let settings_path = dir.join("ayarlar.toml");
            match std::fs::read_to_string(&settings_path) {
                Ok(content) => match parse_settings_toml(&content, self.en) {
                    Ok(s) => self.settings = s,
                    Err(e) => self.pending_errors.push(e),
                },
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    let default_toml = default_settings_toml(self.en);
                    let write_res = (|| -> std::io::Result<()> {
                        std::fs::create_dir_all(dir)?;
                        std::fs::write(&settings_path, default_toml.as_bytes())
                    })();
                    if let Err(we) = write_res {
                        self.pending_errors.push(if self.en {
                            format!(
                                "Could not write default ayarlar.toml ({}): {we}",
                                settings_path.display()
                            )
                        } else {
                            format!(
                                "Varsayılan ayarlar.toml yazılamadı ({}): {we}",
                                settings_path.display()
                            )
                        });
                    }
                }
                Err(e) => {
                    self.pending_errors.push(if self.en {
                        format!(
                            "Could not read ayarlar.toml ({}): {e}",
                            settings_path.display()
                        )
                    } else {
                        format!("ayarlar.toml okunamadı ({}): {e}", settings_path.display())
                    });
                }
            }
        } else {
            self.pending_errors.push(
                t(
                    self.en,
                    "Veri klasörü yok; CSV kaydı yapılamayacak",
                    "Data folder missing; CSV recording is unavailable",
                )
                .to_string(),
            );
        }

        self.state = RecorderStateMachine::new(self.settings.her_zaman);

        if !self.settings.udp_hedef.is_empty() {
            match self.settings.udp_hedef.parse::<SocketAddr>() {
                Ok(target) => match UdpSocket::bind("0.0.0.0:0") {
                    Ok(socket) => {
                        self.udp = Some(UdpForwarder {
                            socket,
                            target,
                            last_err_log_ms: None,
                        });
                    }
                    Err(e) => {
                        self.pending_errors.push(if self.en {
                            format!(
                                "Could not bind UDP socket for {}: {e}",
                                self.settings.udp_hedef
                            )
                        } else {
                            format!("{} için UDP soketi açılamadı: {e}", self.settings.udp_hedef)
                        });
                    }
                },
                Err(_) => {
                    self.pending_errors.push(if self.en {
                        format!("Invalid udp_hedef address: '{}'", self.settings.udp_hedef)
                    } else {
                        format!("Geçersiz udp_hedef adresi: '{}'", self.settings.udp_hedef)
                    });
                }
            }
        }

        Ok(InitResult::new().provides(vec!["telemetry-recorder".to_string()]))
    }

    fn start(&mut self, host: &HostHandle) {
        for err in self.pending_errors.drain(..) {
            host.log(&err);
            host.notify_ui("error", clamp_notify_text(&err));
        }
        if let Err((code, msg)) = subscribe_telemetry(host, self.settings.hz) {
            let err = if self.en {
                format!("Telemetry subscription failed ({code}): {msg}")
            } else {
                format!("Telemetri aboneliği başarısız ({code}): {msg}")
            };
            self.report_io_error_once(host, &err);
        }
    }

    fn on_event(&mut self, topic: &str, data: &Value, host: &HostHandle) {
        if topic != "telemetry" {
            return;
        }
        let Some(tel) = Telemetry::from_value(data) else {
            return;
        };
        let now_ms = telemetry_unix_ms(&tel);
        let actions = self.state.on_telemetry(&tel, now_ms);

        for action in actions {
            match action {
                RecorderAction::Start { file_name } => {
                    self.open_csv(&file_name, host);
                }
                RecorderAction::WriteRow { flush } => {
                    let row = telemetry_to_csv_line(&tel, now_ms);
                    self.write_csv_row(&row, flush, host);
                    self.send_udp_line(data, now_ms, host);
                }
                RecorderAction::Stop { file_name, rows } => {
                    let saved_name = self.close_csv(Some(host)).unwrap_or(file_name);
                    if self.data_dir.is_some() {
                        let msg = if self.en {
                            format!("Recording saved: {saved_name} ({rows} rows)")
                        } else {
                            format!("Kayıt kaydedildi: {saved_name} ({rows} satır)")
                        };
                        host.notify_ui("info", clamp_notify_text(&msg));
                    }
                }
            }
        }
    }

    fn shutdown(&mut self) {
        if self.state.on_shutdown().is_some() {
            let _ = self.close_csv(None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::parse_csv_line;

    #[test]
    fn test_settings_defaults_and_hz_clamping() {
        for en in [false, true] {
            let s = parse_settings_toml(&default_settings_toml(en), en).expect("defaults");
            assert_eq!(s, RecorderSettings::default());
        }

        let high = parse_settings_toml("hz = 50.0\nher_zaman = true\nen_fazla_dosya = 5\n", false)
            .expect("parse");
        assert!((high.hz - 10.0).abs() < 1e-6);
        assert!(high.her_zaman);
        assert_eq!(high.en_fazla_dosya, 5);

        let low = parse_settings_toml("hz = 0.01\n", false).expect("parse");
        assert!((low.hz - 0.2).abs() < 1e-6);
    }

    #[test]
    fn test_recorder_state_machine_start_stop_and_csv_empty_cells() {
        let mut sm = RecorderStateMachine::new(false);
        let t0 = 1_797_519_845_000_u64;

        // Disarmed -> does not start
        let disarmed = Telemetry {
            connected: true,
            armed: Some(false),
            ..Default::default()
        };
        assert!(sm.on_telemetry(&disarmed, t0).is_empty());
        assert!(!sm.is_recording());

        // Armed -> starts + writes row 1
        let armed = Telemetry {
            connected: true,
            armed: Some(true),
            alt: Some(12.34),
            time_unix_ms: Some(t0),
            ..Default::default()
        };
        let a1 = sm.on_telemetry(&armed, t0);
        assert_eq!(
            a1,
            vec![
                RecorderAction::Start {
                    file_name: "2026-12-17T15-04-05Z.csv".to_string()
                },
                RecorderAction::WriteRow { flush: false }
            ]
        );
        assert!(sm.is_recording());

        // Rows 2..=10 -> row 10 triggers flush=true
        for i in 2..=10 {
            let acts = sm.on_telemetry(&armed, t0 + i * 500);
            assert_eq!(
                acts,
                vec![RecorderAction::WriteRow { flush: i == 10 }],
                "row {i}"
            );
        }

        // Disarmed -> stops
        let stop_acts = sm.on_telemetry(&disarmed, t0 + 6_000);
        assert_eq!(
            stop_acts,
            vec![RecorderAction::Stop {
                file_name: "2026-12-17T15-04-05Z.csv".to_string(),
                rows: 10
            }]
        );
        assert!(!sm.is_recording());

        // Verify CSV row has 25 columns and unknown fields are empty (never 0)
        let line = telemetry_to_csv_line(&armed, t0);
        let cols = parse_csv_line(&line);
        assert_eq!(cols.len(), 25);
        assert_eq!(cols[0], "2026-12-17T15:04:05Z");
        assert_eq!(cols[1], "true");
        assert_eq!(cols[2], ""); // sysid unknown
        assert_eq!(cols[3], "true"); // armed
        assert_eq!(cols[7], "12.34"); // alt
        assert_eq!(cols[8], ""); // alt_msl unknown
        assert_eq!(cols[24], t0.to_string());
    }

    #[test]
    fn test_prune_old_recordings() {
        let dir = std::env::temp_dir().join(format!("lunar_prune_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create dir");

        for name in [
            "2026-12-17T10-00-00Z.csv",
            "2026-12-17T11-00-00Z.csv",
            "2026-12-17T12-00-00Z.csv",
            "2026-12-17T13-00-00Z.csv",
            "notes.txt",
        ] {
            std::fs::write(dir.join(name), "test").expect("write");
        }

        let removed = prune_old_recordings(&dir, 2).expect("prune");
        assert_eq!(removed, 2);
        assert!(!dir.join("2026-12-17T10-00-00Z.csv").exists());
        assert!(!dir.join("2026-12-17T11-00-00Z.csv").exists());
        assert!(dir.join("2026-12-17T12-00-00Z.csv").exists());
        assert!(dir.join("2026-12-17T13-00-00Z.csv").exists());
        assert!(dir.join("notes.txt").exists());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_bad_udp_target_notifies_once_and_keeps_udp_off() {
        let dir = std::env::temp_dir().join(format!("lunar_bad_udp_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create dir");
        std::fs::write(dir.join("ayarlar.toml"), "udp_hedef = \"not-an-ip-port\"\n")
            .expect("write ayarlar");

        let mut plugin = RecorderPlugin::new();
        let ctx = InitContext {
            data_dir: Some(dir.clone()),
            lang: "tr".to_string(),
            ..Default::default()
        };
        plugin.initialize(&ctx).expect("init succeeds");
        assert!(plugin.udp.is_none());
        assert_eq!(plugin.pending_errors.len(), 1);
        assert!(plugin.pending_errors[0].contains("udp_hedef"));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
