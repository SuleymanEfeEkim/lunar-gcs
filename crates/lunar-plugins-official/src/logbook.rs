//! Official plugin `ucus-defteri` (flight logbook).

use std::fs::{File, OpenOptions};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};

use lunar_plugin_sdk::{
    HostHandle, InitContext, InitResult, METHOD_NOT_FOUND, Plugin, Telemetry, subscribe_telemetry,
};
use serde::Serialize;
use serde_json::{Value, json};

use crate::common::{
    clamp_notify_text, csv_row, format_utc_iso, haversine_m, parse_csv_line, t, telemetry_unix_ms,
    valid_coords,
};

pub const CSV_HEADER: &str = "no,baslangic_utc,sure_sn,maks_irtifa_m,maks_uzaklik_m,yol_m,maks_hiz_ms,batarya_bas_pct,batarya_son_pct,min_voltaj_v,harcanan_mah,sysid,modlar,not";
const CONNECTION_TIMEOUT_MS: u64 = 120_000;
const MIN_FLIGHT_DURATION_MS: u64 = 5_000;
const MIN_SHORT_FLIGHT_ALT_M: f32 = 1.0;
const MAX_GPS_STEP_M: f64 = 100.0;
const MAX_CURRENT_DT_S: f64 = 2.0;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FlightRecord {
    pub no: u64,
    pub baslangic_utc: String,
    pub sure_sn: u64,
    pub maks_irtifa_m: Option<f32>,
    pub maks_uzaklik_m: Option<f32>,
    pub yol_m: Option<f64>,
    pub maks_hiz_ms: Option<f32>,
    pub batarya_bas_pct: Option<i8>,
    pub batarya_son_pct: Option<i8>,
    pub min_voltaj_v: Option<f32>,
    pub harcanan_mah: Option<f64>,
    pub sysid: Option<u8>,
    pub modlar: String,
    pub not: String,
}

impl FlightRecord {
    pub fn to_csv_line(&self) -> String {
        let no = self.no.to_string();
        let sure = self.sure_sn.to_string();
        let alt = opt_f32(self.maks_irtifa_m, 1);
        let dist = opt_f32(self.maks_uzaklik_m, 1);
        let path = opt_f64(self.yol_m, 1);
        let speed = opt_f32(self.maks_hiz_ms, 1);
        let b_start = self
            .batarya_bas_pct
            .map(|v| v.to_string())
            .unwrap_or_default();
        let b_end = self
            .batarya_son_pct
            .map(|v| v.to_string())
            .unwrap_or_default();
        let volt = opt_f32(self.min_voltaj_v, 2);
        let mah = opt_f64(self.harcanan_mah, 1);
        let sysid = self.sysid.map(|v| v.to_string()).unwrap_or_default();
        csv_row(&[
            &no,
            &self.baslangic_utc,
            &sure,
            &alt,
            &dist,
            &path,
            &speed,
            &b_start,
            &b_end,
            &volt,
            &mah,
            &sysid,
            &self.modlar,
            &self.not,
        ])
    }

    pub fn format_notify(&self, en: bool) -> String {
        let dur = format_min_sec(en, self.sure_sn);
        let mut parts = Vec::new();
        parts.push(if en {
            format!("Flight #{}: {}", self.no, dur)
        } else {
            format!("Uçuş #{}: {}", self.no, dur)
        });

        if let Some(alt) = self.maks_irtifa_m {
            parts.push(if en {
                format!("max {alt:.0} m")
            } else {
                format!("maks {alt:.0} m")
            });
        }
        if let Some(dist) = self.maks_uzaklik_m {
            parts.push(if en {
                format!("{dist:.0} m away")
            } else {
                format!("{dist:.0} m uzak")
            });
        }
        if let (Some(bs), Some(be)) = (self.batarya_bas_pct, self.batarya_son_pct) {
            parts.push(if en {
                format!("{bs}%→{be}%")
            } else {
                format!("%{bs}→%{be}")
            });
        }
        if self.not == "baglanti_koptu" {
            parts.push(t(en, "bağlantı koptu", "connection lost").to_string());
        }
        clamp_notify_text(&parts.join(", "))
    }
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

fn format_min_sec(en: bool, total_secs: u64) -> String {
    let h = total_secs / 3600;
    let m = (total_secs % 3600) / 60;
    let s = total_secs % 60;
    if h > 0 {
        if en {
            format!("{h} h {m} min {s} s")
        } else {
            format!("{h} sa {m} dk {s} sn")
        }
    } else if m > 0 {
        if en {
            format!("{m} min {s} s")
        } else {
            format!("{m} dk {s} sn")
        }
    } else if en {
        format!("{s} s")
    } else {
        format!("{s} sn")
    }
}

pub fn format_total_duration(en: bool, total_secs: u64) -> String {
    let h = total_secs / 3600;
    let m = (total_secs % 3600) / 60;
    if h > 0 {
        if en {
            format!("{h} h {m} min")
        } else {
            format!("{h} sa {m} dk")
        }
    } else if m > 0 {
        if en {
            format!("{m} min")
        } else {
            format!("{m} dk")
        }
    } else if en {
        format!("{total_secs} s")
    } else {
        format!("{total_secs} sn")
    }
}

#[derive(Debug, Clone)]
struct ActiveFlight {
    start_ms: u64,
    last_event_ms: u64,
    max_alt_m: Option<f32>,
    max_dist_home_m: Option<f32>,
    last_pos: Option<(f64, f64)>,
    path_m: Option<f64>,
    max_groundspeed_ms: Option<f32>,
    battery_start_pct: Option<i8>,
    battery_end_pct: Option<i8>,
    min_battery_voltage_v: Option<f32>,
    last_current_ms: Option<u64>,
    consumed_mah: Option<f64>,
    sysid: Option<u8>,
    modes: Vec<String>,
}

impl ActiveFlight {
    fn new(start_ms: u64) -> Self {
        Self {
            start_ms,
            last_event_ms: start_ms,
            max_alt_m: None,
            max_dist_home_m: None,
            last_pos: None,
            path_m: None,
            max_groundspeed_ms: None,
            battery_start_pct: None,
            battery_end_pct: None,
            min_battery_voltage_v: None,
            last_current_ms: None,
            consumed_mah: None,
            sysid: None,
            modes: Vec::new(),
        }
    }

    fn update_stats(&mut self, tel: &Telemetry, now_ms: u64, accumulate_motion: bool) {
        self.last_event_ms = self.last_event_ms.max(now_ms);

        if let Some(sysid) = tel.sysid {
            self.sysid = Some(sysid);
        }
        if let Some(pct) = tel.battery_percent {
            if self.battery_start_pct.is_none() {
                self.battery_start_pct = Some(pct);
            }
            self.battery_end_pct = Some(pct);
        }
        if let Some(v) = tel.battery_voltage
            && v.is_finite()
        {
            self.min_battery_voltage_v = Some(match self.min_battery_voltage_v {
                Some(prev) => prev.min(v),
                None => v,
            });
        }
        if let Some(cur_a) = tel.battery_current
            && cur_a.is_finite()
        {
            let mah = self.consumed_mah.get_or_insert(0.0);
            if let Some(prev_ms) = self.last_current_ms {
                let dt_s = (now_ms.saturating_sub(prev_ms) as f64 / 1000.0).min(MAX_CURRENT_DT_S);
                if dt_s > 0.0 && cur_a > 0.0 {
                    *mah += f64::from(cur_a) * dt_s / 3.6;
                }
            }
            self.last_current_ms = Some(now_ms);
        }

        if !accumulate_motion {
            return;
        }

        if let Some(alt) = tel.alt
            && alt.is_finite()
        {
            self.max_alt_m = Some(match self.max_alt_m {
                Some(prev) => prev.max(alt),
                None => alt,
            });
        }

        let dist_home = tel.dist_home_m.filter(|d| d.is_finite()).or_else(|| {
            if let (Some(lat), Some(lon), Some(hlat), Some(hlon)) =
                (tel.lat, tel.lon, tel.home_lat, tel.home_lon)
                && valid_coords(lat, lon)
                && valid_coords(hlat, hlon)
            {
                Some(haversine_m(lat, lon, hlat, hlon) as f32)
            } else {
                None
            }
        });
        if let Some(d) = dist_home {
            self.max_dist_home_m = Some(match self.max_dist_home_m {
                Some(prev) => prev.max(d),
                None => d,
            });
        }

        if let (Some(lat), Some(lon)) = (tel.lat, tel.lon)
            && valid_coords(lat, lon)
        {
            if let Some((plat, plon)) = self.last_pos {
                let step = haversine_m(plat, plon, lat, lon);
                if step.is_finite() && step < MAX_GPS_STEP_M {
                    let total = self.path_m.get_or_insert(0.0);
                    *total += step;
                }
            } else {
                self.path_m.get_or_insert(0.0);
            }
            self.last_pos = Some((lat, lon));
        }

        if let Some(gs) = tel.groundspeed
            && gs.is_finite()
        {
            self.max_groundspeed_ms = Some(match self.max_groundspeed_ms {
                Some(prev) => prev.max(gs),
                None => gs,
            });
        }

        if let Some(mode) = tel.mode.as_deref()
            && !mode.is_empty()
            && !self.modes.iter().any(|m| m == mode)
        {
            self.modes.push(mode.to_string());
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ParsedLogbookCsv {
    pub records: Vec<FlightRecord>,
    pub bad_rows: usize,
}

fn parse_csv_record(trimmed: &str) -> Option<FlightRecord> {
    let cols = parse_csv_line(trimmed);
    if cols.len() < 14 {
        return None;
    }
    let no = cols[0].trim().parse::<u64>().ok()?;
    let sure_sn = cols[2].trim().parse::<u64>().ok()?;
    Some(FlightRecord {
        no,
        baslangic_utc: cols[1].clone(),
        sure_sn,
        maks_irtifa_m: parse_opt_f32(&cols[3]),
        maks_uzaklik_m: parse_opt_f32(&cols[4]),
        yol_m: parse_opt_f64(&cols[5]),
        maks_hiz_ms: parse_opt_f32(&cols[6]),
        batarya_bas_pct: parse_opt_i8(&cols[7]),
        batarya_son_pct: parse_opt_i8(&cols[8]),
        min_voltaj_v: parse_opt_f32(&cols[9]),
        harcanan_mah: parse_opt_f64(&cols[10]),
        sysid: parse_opt_u8(&cols[11]),
        modlar: cols[12].clone(),
        not: cols[13].clone(),
    })
}

/// Parses every row in a logbook CSV string, skipping and counting malformed rows.
pub fn parse_logbook_csv_str(content: &str) -> ParsedLogbookCsv {
    let mut records = Vec::new();
    let mut bad_rows = 0usize;

    for (idx, line) in content.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if idx == 0 && trimmed.starts_with("no,") {
            continue;
        }
        match parse_csv_record(trimmed) {
            Some(rec) => records.push(rec),
            None => bad_rows = bad_rows.saturating_add(1),
        }
    }

    ParsedLogbookCsv { records, bad_rows }
}

/// Reads and parses all flight records from `path` (missing file returns empty).
pub fn load_records_from_path(path: &Path) -> Result<ParsedLogbookCsv, std::io::Error> {
    match std::fs::read_to_string(path) {
        Ok(content) => Ok(parse_logbook_csv_str(&content)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(ParsedLogbookCsv::default()),
        Err(e) => Err(e),
    }
}

/// Formats flight records into a CSV string with the canonical logbook header.
pub fn records_to_csv_string(records: &[&FlightRecord]) -> String {
    let mut out = String::from(CSV_HEADER);
    out.push('\n');
    for rec in records {
        out.push_str(&rec.to_csv_line());
        out.push('\n');
    }
    out
}

#[derive(Debug, Clone, Default)]
pub struct LogbookHistory {
    pub next_no: u64,
    pub flight_count: u64,
    pub total_duration_s: u64,
    pub last_flight: Option<FlightRecord>,
}

impl LogbookHistory {
    pub fn empty() -> Self {
        Self {
            next_no: 1,
            flight_count: 0,
            total_duration_s: 0,
            last_flight: None,
        }
    }

    pub fn from_csv_str(content: &str) -> Self {
        let parsed = parse_logbook_csv_str(content);
        let mut max_no = 0u64;
        let mut total_s = 0u64;

        for rec in &parsed.records {
            max_no = max_no.max(rec.no);
            total_s = total_s.saturating_add(rec.sure_sn);
        }

        let flight_count = parsed.records.len() as u64;
        let last_flight = parsed.records.into_iter().last();

        Self {
            next_no: max_no.saturating_add(1).max(1),
            flight_count,
            total_duration_s: total_s,
            last_flight,
        }
    }
}

fn parse_opt_f32(s: &str) -> Option<f32> {
    let t = s.trim();
    if t.is_empty() {
        None
    } else {
        t.parse::<f32>().ok().filter(|v| v.is_finite())
    }
}

fn parse_opt_f64(s: &str) -> Option<f64> {
    let t = s.trim();
    if t.is_empty() {
        None
    } else {
        t.parse::<f64>().ok().filter(|v| v.is_finite())
    }
}

fn parse_opt_i8(s: &str) -> Option<i8> {
    let t = s.trim();
    if t.is_empty() { None } else { t.parse().ok() }
}

fn parse_opt_u8(s: &str) -> Option<u8> {
    let t = s.trim();
    if t.is_empty() { None } else { t.parse().ok() }
}

/// Pure flight-detection and statistics state machine (host-independent for unit tests).
#[derive(Debug, Clone)]
pub struct LogbookEngine {
    history: LogbookHistory,
    active: Option<ActiveFlight>,
}

impl LogbookEngine {
    pub fn new(mut history: LogbookHistory) -> Self {
        if history.next_no == 0 {
            history.next_no = 1;
        }
        Self {
            history,
            active: None,
        }
    }

    pub fn history(&self) -> &LogbookHistory {
        &self.history
    }

    pub fn is_flight_open(&self) -> bool {
        self.active.is_some()
    }

    pub fn summary_json(&self) -> Value {
        json!({
            "ucus_sayisi": self.history.flight_count,
            "toplam_sure_sn": self.history.total_duration_s,
            "son_ucus": self.history.last_flight,
        })
    }

    /// Processes a single telemetry sample and returns any completed (non-discarded) flights.
    pub fn on_telemetry(&mut self, tel: &Telemetry, now_ms: u64) -> Vec<FlightRecord> {
        let mut finished = Vec::new();

        if let Some(active) = self.active.as_ref()
            && now_ms.saturating_sub(active.last_event_ms) >= CONNECTION_TIMEOUT_MS
            && let Some(active) = self.active.take()
        {
            let end_ms = active.last_event_ms;
            if let Some(rec) = self.finalize(active, end_ms, "baglanti_koptu") {
                finished.push(rec);
            }
        }

        if let Some(active) = self.active.as_mut() {
            if !tel.connected {
                if let Some(active) = self.active.take()
                    && let Some(rec) = self.finalize(active, now_ms, "baglanti_koptu")
                {
                    finished.push(rec);
                }
                return finished;
            }
            if tel.armed == Some(false) {
                active.update_stats(tel, now_ms, false);
                if let Some(active) = self.active.take()
                    && let Some(rec) = self.finalize(active, now_ms, "")
                {
                    finished.push(rec);
                }
                return finished;
            }
            active.update_stats(tel, now_ms, true);
            return finished;
        }

        if tel.connected && tel.armed == Some(true) {
            let mut active = ActiveFlight::new(now_ms);
            active.update_stats(tel, now_ms, true);
            self.active = Some(active);
        }

        finished
    }

    /// Finalizes any open flight on shutdown.
    pub fn on_shutdown(&mut self, now_ms: u64) -> Option<FlightRecord> {
        let active = self.active.take()?;
        let end_ms = now_ms.max(active.last_event_ms);
        self.finalize(active, end_ms, "")
    }

    fn finalize(&mut self, active: ActiveFlight, end_ms: u64, note: &str) -> Option<FlightRecord> {
        let duration_ms = end_ms.saturating_sub(active.start_ms);
        if duration_ms < MIN_FLIGHT_DURATION_MS
            && active.max_alt_m.unwrap_or(0.0) < MIN_SHORT_FLIGHT_ALT_M
        {
            return None;
        }

        let no = self.history.next_no;
        self.history.next_no = no.saturating_add(1);
        let sure_sn = (duration_ms + 500) / 1000;

        let record = FlightRecord {
            no,
            baslangic_utc: format_utc_iso(active.start_ms),
            sure_sn,
            maks_irtifa_m: active.max_alt_m,
            maks_uzaklik_m: active.max_dist_home_m,
            yol_m: active.path_m,
            maks_hiz_ms: active.max_groundspeed_ms,
            batarya_bas_pct: active.battery_start_pct,
            batarya_son_pct: active.battery_end_pct,
            min_voltaj_v: active.min_battery_voltage_v,
            harcanan_mah: active.consumed_mah,
            sysid: active.sysid,
            modlar: active.modes.join("|"),
            not: note.to_string(),
        };

        self.history.flight_count = self.history.flight_count.saturating_add(1);
        self.history.total_duration_s = self.history.total_duration_s.saturating_add(sure_sn);
        self.history.last_flight = Some(record.clone());

        Some(record)
    }
}

pub fn load_history_from_path(path: &Path) -> Result<LogbookHistory, std::io::Error> {
    match std::fs::read_to_string(path) {
        Ok(content) => Ok(LogbookHistory::from_csv_str(&content)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(LogbookHistory::empty()),
        Err(e) => Err(e),
    }
}

pub fn append_flight_csv(path: &Path, record: &FlightRecord) -> Result<(), std::io::Error> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let needs_header = match std::fs::metadata(path) {
        Ok(meta) => meta.len() == 0,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => true,
        Err(e) => return Err(e),
    };
    let file: File = OpenOptions::new().create(true).append(true).open(path)?;
    let mut writer = BufWriter::new(file);
    if needs_header {
        writeln!(writer, "{CSV_HEADER}")?;
    }
    writeln!(writer, "{}", record.to_csv_line())?;
    writer.flush()?;
    Ok(())
}

/// Plugin runtime wrapper for `ucus-defteri`.
pub struct LogbookPlugin {
    en: bool,
    csv_path: Option<PathBuf>,
    engine: LogbookEngine,
    io_error_notified: bool,
    pending_init_error: Option<String>,
}

impl Default for LogbookPlugin {
    fn default() -> Self {
        Self::new()
    }
}

impl LogbookPlugin {
    pub fn new() -> Self {
        Self {
            en: false,
            csv_path: None,
            engine: LogbookEngine::new(LogbookHistory::empty()),
            io_error_notified: false,
            pending_init_error: None,
        }
    }

    fn report_io_error_once(&mut self, host: &HostHandle, msg: &str) {
        host.log(msg);
        if !self.io_error_notified {
            self.io_error_notified = true;
            host.notify_ui("error", clamp_notify_text(msg));
        }
    }

    fn persist_record(&mut self, record: &FlightRecord, host: Option<&HostHandle>) {
        let Some(path) = self.csv_path.as_ref() else {
            return;
        };
        if let Err(e) = append_flight_csv(path, record) {
            let msg = if self.en {
                format!(
                    "Could not write flight logbook CSV ({}): {e}",
                    path.display()
                )
            } else {
                format!(
                    "Uçuş defteri CSV dosyasına yazılamadı ({}): {e}",
                    path.display()
                )
            };
            if let Some(h) = host {
                self.report_io_error_once(h, &msg);
            } else {
                eprintln!("{msg}");
            }
        }
    }
}

impl Plugin for LogbookPlugin {
    fn initialize(&mut self, ctx: &InitContext) -> Result<InitResult, String> {
        self.en = ctx.is_english();
        self.csv_path = ctx.data_dir.as_ref().map(|d| d.join("ucus-defteri.csv"));

        if let Some(ref path) = self.csv_path {
            match load_history_from_path(path) {
                Ok(hist) => {
                    self.engine = LogbookEngine::new(hist);
                }
                Err(e) => {
                    self.engine = LogbookEngine::new(LogbookHistory::empty());
                    self.pending_init_error = Some(if self.en {
                        format!("Could not read flight logbook ({}): {e}", path.display())
                    } else {
                        format!("Uçuş defteri okunamadı ({}): {e}", path.display())
                    });
                }
            }
        } else {
            self.pending_init_error = Some(
                t(
                    self.en,
                    "Veri klasörü yok; uçuşlar diske kaydedilemeyecek",
                    "Data folder missing; flights cannot be saved to disk",
                )
                .to_string(),
            );
        }

        Ok(InitResult::new().provides(vec!["flight-logbook".to_string()]))
    }

    fn start(&mut self, host: &HostHandle) {
        if let Some(err) = self.pending_init_error.take() {
            self.report_io_error_once(host, &err);
        }

        let hist = self.engine.history();
        if hist.flight_count > 0 {
            let dur = format_total_duration(self.en, hist.total_duration_s);
            let msg = if self.en {
                let word = if hist.flight_count == 1 {
                    "flight"
                } else {
                    "flights"
                };
                format!("Flight logbook: {} {word}, total {dur}", hist.flight_count)
            } else {
                format!("Uçuş defteri: {} uçuş, toplam {dur}", hist.flight_count)
            };
            host.notify_ui("info", clamp_notify_text(&msg));
        }

        if let Err((code, msg)) = subscribe_telemetry(host, 2.0) {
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
        let closed = self.engine.on_telemetry(&tel, now_ms);
        for rec in closed {
            self.persist_record(&rec, Some(host));
            host.notify_ui("info", rec.format_notify(self.en));
        }
    }

    fn on_request(
        &mut self,
        method: &str,
        _params: &Value,
        _host: &HostHandle,
    ) -> Result<Value, (i64, String)> {
        match method {
            "defter.ozet" => Ok(self.engine.summary_json()),
            _ => Err((METHOD_NOT_FOUND, format!("method not found: {method}"))),
        }
    }

    fn shutdown(&mut self) {
        let now_ms = crate::common::now_unix_ms();
        if let Some(rec) = self.engine.on_shutdown(now_ms) {
            self.persist_record(&rec, None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_tel(
        connected: bool,
        armed: bool,
        lat: f64,
        lon: f64,
        alt: f32,
        current: Option<f32>,
    ) -> Telemetry {
        Telemetry {
            connected,
            sysid: Some(1),
            armed: Some(armed),
            mode: Some("GUIDED".to_string()),
            lat: Some(lat),
            lon: Some(lon),
            alt: Some(alt),
            groundspeed: Some(5.0),
            battery_voltage: Some(22.5),
            battery_current: current,
            battery_percent: Some(80),
            dist_home_m: Some(100.0),
            ..Default::default()
        }
    }

    #[test]
    fn test_bench_arm_disarm_discarded() {
        let mut engine = LogbookEngine::new(LogbookHistory::empty());
        let t0 = 1_700_000_000_000_u64;

        assert!(
            engine
                .on_telemetry(&sample_tel(true, true, 41.0, 29.0, 0.2, None), t0)
                .is_empty()
        );
        assert!(engine.is_flight_open());

        // 3 seconds later with < 1 m alt -> discarded
        let closed =
            engine.on_telemetry(&sample_tel(true, false, 41.0, 29.0, 0.4, None), t0 + 3000);
        assert!(closed.is_empty());
        assert!(!engine.is_flight_open());
        assert_eq!(engine.history().flight_count, 0);
        assert_eq!(engine.history().next_no, 1);
    }

    #[test]
    fn test_flight_stats_path_gps_jump_and_mah() {
        let mut engine = LogbookEngine::new(LogbookHistory::empty());
        let t0 = 1_797_519_845_000_u64; // 2026-12-17T15:04:05Z

        // Start flight at 41.0, 29.0, current = 10 A, battery = 82%
        let mut s0 = sample_tel(true, true, 41.0, 29.0, 10.0, Some(10.0));
        s0.battery_percent = Some(82);
        s0.battery_voltage = Some(22.8);
        s0.mode = Some("STABILIZE".to_string());
        s0.groundspeed = Some(4.0);
        s0.dist_home_m = Some(10.0);
        assert!(engine.on_telemetry(&s0, t0).is_empty());

        // +1 s: move ~55.6 m north (0.0005 deg lat), 10 A -> +10/3.6 mAh
        let mut s1 = sample_tel(true, true, 41.0005, 29.0, 48.0, Some(10.0));
        s1.battery_percent = Some(70);
        s1.battery_voltage = Some(21.9);
        s1.mode = Some("GUIDED".to_string());
        s1.groundspeed = Some(12.5);
        s1.dist_home_m = Some(320.0);
        assert!(engine.on_telemetry(&s1, t0 + 1000).is_empty());

        // +5 s (dt = 4 s -> capped at 2 s): GPS jump of +0.01 deg (~1111 m >= 100 m, must be skipped!)
        // current = 18 A -> +18 * 2.0 / 3.6 = 10.0 mAh
        let mut s2 = sample_tel(true, true, 41.0105, 29.0, 30.0, Some(18.0));
        s2.battery_percent = Some(55);
        s2.battery_voltage = Some(21.5);
        s2.mode = Some("GUIDED".to_string());
        s2.groundspeed = Some(9.0);
        assert!(engine.on_telemetry(&s2, t0 + 5000).is_empty());

        // +6 s: disarm (battery 41%)
        let mut s3 = sample_tel(true, false, 41.0105, 29.0, 1.0, Some(0.0));
        s3.battery_percent = Some(41);
        let closed = engine.on_telemetry(&s3, t0 + 6000);
        assert_eq!(closed.len(), 1);
        let rec = &closed[0];

        assert_eq!(rec.no, 1);
        assert_eq!(rec.baslangic_utc, "2026-12-17T15:04:05Z");
        assert_eq!(rec.sure_sn, 6);
        assert_eq!(rec.maks_irtifa_m, Some(48.0));
        assert_eq!(rec.maks_uzaklik_m, Some(320.0));
        assert_eq!(rec.maks_hiz_ms, Some(12.5));
        assert_eq!(rec.batarya_bas_pct, Some(82));
        assert_eq!(rec.batarya_son_pct, Some(41));
        assert_eq!(rec.min_voltaj_v, Some(21.5));
        assert_eq!(rec.sysid, Some(1));
        assert_eq!(rec.modlar, "STABILIZE|GUIDED");
        assert_eq!(rec.not, "");

        let path = rec.yol_m.expect("path");
        assert!((path - 55.6).abs() < 1.0, "path={path}");

        // Expected mAh: 10*1/3.6 + 18*2/3.6 = 2.7778 + 10.0 = 12.7778
        let mah = rec.harcanan_mah.expect("mah");
        assert!((mah - 12.7778).abs() < 0.05, "mah={mah}");

        let tr_msg = rec.format_notify(false);
        assert!(tr_msg.contains("Uçuş #1: 6 sn"), "{tr_msg}");
        assert!(tr_msg.contains("maks 48 m"), "{tr_msg}");
        assert!(tr_msg.contains("320 m uzak"), "{tr_msg}");
        assert!(tr_msg.contains("%82→%41"), "{tr_msg}");

        let en_msg = rec.format_notify(true);
        assert!(en_msg.contains("Flight #1: 6 s"), "{en_msg}");
        assert!(en_msg.contains("max 48 m"), "{en_msg}");
        assert!(en_msg.contains("320 m away"), "{en_msg}");
        assert!(en_msg.contains("82%→41%"), "{en_msg}");
    }

    #[test]
    fn test_disconnect_and_timeout_close_flight_with_note() {
        let mut engine = LogbookEngine::new(LogbookHistory::empty());
        let t0 = 1_700_000_000_000_u64;

        engine.on_telemetry(&sample_tel(true, true, 41.0, 29.0, 20.0, None), t0);
        // 120s gap
        let closed = engine.on_telemetry(
            &sample_tel(true, false, 41.0, 29.0, 0.0, None),
            t0 + 125_000,
        );
        assert_eq!(closed.len(), 1);
        assert_eq!(closed[0].not, "baglanti_koptu");
        assert_eq!(closed[0].harcanan_mah, None);
        assert!(closed[0].to_csv_line().ends_with(",baglanti_koptu"));
        // Verify empty mAh cell in CSV when current was never known
        let cols = parse_csv_line(&closed[0].to_csv_line());
        assert_eq!(cols[10], "");

        // Now test immediate disconnect while connected=false
        engine.on_telemetry(
            &sample_tel(true, true, 41.0, 29.0, 15.0, None),
            t0 + 200_000,
        );
        let closed2 = engine.on_telemetry(
            &sample_tel(false, true, 41.0, 29.0, 15.0, None),
            t0 + 206_000,
        );
        assert_eq!(closed2.len(), 1);
        assert_eq!(closed2[0].no, 2);
        assert_eq!(closed2[0].not, "baglanti_koptu");
        // Subsequent disconnected event with armed=true must NOT start a new flight
        assert!(
            engine
                .on_telemetry(
                    &sample_tel(false, true, 41.0, 29.0, 15.0, None),
                    t0 + 207_000
                )
                .is_empty()
        );
        assert!(!engine.is_flight_open());
    }

    #[test]
    fn test_history_parsing_robust_to_corrupt_lines_and_numbering() {
        let csv = format!(
            "{CSV_HEADER}\n\
             corrupt,line\n\
             5,2026-12-17T10:00:00Z,120,40.0,150.0,200.0,8.0,90,60,21.5,,1,GUIDED,\n\
             12,2026-12-17T11:00:00Z,372,48.0,320.0,500.0,10.0,82,41,20.8,1250.0,1,STABILIZE|GUIDED,\n\
             bad,row,with,many,commas,a,b,c,d,e,f,g,h,i\n"
        );
        let hist = LogbookHistory::from_csv_str(&csv);
        assert_eq!(hist.next_no, 13);
        assert_eq!(hist.flight_count, 2);
        assert_eq!(hist.total_duration_s, 492);
        assert_eq!(hist.last_flight.as_ref().map(|f| f.no), Some(12));
    }

    #[test]
    fn test_csv_append_and_reload() {
        let dir = std::env::temp_dir().join(format!("lunar_logbook_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let csv_path = dir.join("ucus-defteri.csv");

        let rec = FlightRecord {
            no: 1,
            baslangic_utc: "2026-12-17T15:04:05Z".to_string(),
            sure_sn: 372,
            maks_irtifa_m: Some(48.0),
            maks_uzaklik_m: Some(320.0),
            yol_m: Some(450.5),
            maks_hiz_ms: Some(11.2),
            batarya_bas_pct: Some(82),
            batarya_son_pct: Some(41),
            min_voltaj_v: Some(21.4),
            harcanan_mah: None,
            sysid: Some(1),
            modlar: "GUIDED".to_string(),
            not: String::new(),
        };

        append_flight_csv(&csv_path, &rec).expect("append csv");
        let hist = load_history_from_path(&csv_path).expect("reload csv");
        assert_eq!(hist.next_no, 2);
        assert_eq!(hist.flight_count, 1);
        assert_eq!(hist.total_duration_s, 372);
        assert_eq!(hist.last_flight, Some(rec));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_parse_logbook_csv_str_full_rows_missing_cells_and_bad_rows() {
        let csv = format!(
            "{CSV_HEADER}\n\
             \n\
             corrupt,short\n\
             1,2026-12-17T10:00:00Z,95,,,,,,,,,1,GUIDED,\n\
             2,2026-12-17T11:30:00Z,245,42.5,180.0,620.4,11.2,82,41,21.4,950.5,2,\"STABILIZE|GUIDED\",baglanti_koptu\n\
             not_a_num,2026-12-17T12:00:00Z,60,10.0,20.0,30.0,5.0,80,75,22.0,100.0,1,LOITER,\n\
             3,2026-12-17T13:00:00Z,bad_dur,10.0,20.0,30.0,5.0,80,75,22.0,100.0,1,LOITER,\n"
        );
        let parsed = parse_logbook_csv_str(&csv);
        assert_eq!(parsed.bad_rows, 3);
        assert_eq!(parsed.records.len(), 2);

        let r1 = &parsed.records[0];
        assert_eq!(r1.no, 1);
        assert_eq!(r1.sure_sn, 95);
        assert_eq!(r1.maks_irtifa_m, None);
        assert_eq!(r1.maks_uzaklik_m, None);
        assert_eq!(r1.yol_m, None);
        assert_eq!(r1.maks_hiz_ms, None);
        assert_eq!(r1.batarya_bas_pct, None);
        assert_eq!(r1.batarya_son_pct, None);
        assert_eq!(r1.min_voltaj_v, None);
        assert_eq!(r1.harcanan_mah, None);
        assert_eq!(r1.sysid, Some(1));
        assert_eq!(r1.modlar, "GUIDED");
        assert_eq!(r1.not, "");

        let r2 = &parsed.records[1];
        assert_eq!(r2.no, 2);
        assert_eq!(r2.maks_irtifa_m, Some(42.5));
        assert_eq!(r2.batarya_bas_pct, Some(82));
        assert_eq!(r2.batarya_son_pct, Some(41));
        assert_eq!(r2.harcanan_mah, Some(950.5));
        assert_eq!(r2.sysid, Some(2));
        assert_eq!(r2.not, "baglanti_koptu");

        let exported = records_to_csv_string(&[r2]);
        let re_parsed = parse_logbook_csv_str(&exported);
        assert_eq!(re_parsed.bad_rows, 0);
        assert_eq!(re_parsed.records, vec![r2.clone()]);
    }

    #[test]
    fn test_load_records_from_missing_path_returns_empty() {
        let missing = std::env::temp_dir().join("lunar_logbook_nonexistent_123456.csv");
        let parsed = load_records_from_path(&missing).expect("missing file ok");
        assert!(parsed.records.is_empty());
        assert_eq!(parsed.bad_rows, 0);
    }
}
