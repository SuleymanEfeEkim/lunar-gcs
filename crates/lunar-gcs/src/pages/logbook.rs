//! Flight logbook tab (`ucus-defteri`) on the Analysis page.
//!
//! Reads `<data_dir>/ucus-defteri.csv` in read-only mode, reloads automatically when the
//! file's modification metadata changes, computes summary statistics, supports filtering and
//! sorting, and exports filtered rows to CSV.

use std::cmp::Ordering;
use std::collections::BTreeSet;
use std::path::Path;
use std::sync::OnceLock;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use egui::{
    Align, Color32, CornerRadius, FontId, Frame, Layout, Margin, Pos2, RichText, Stroke, Ui, vec2,
};
use egui_extras::{Column, TableBuilder};
use lunar_app::plugins::PluginManager;
use lunar_app::settings::AppSettings;
use lunar_plugins_official::common::civil_from_days;
use lunar_plugins_official::logbook::{
    FlightRecord, format_total_duration, load_records_from_path, records_to_csv_string,
};

use crate::i18n::{self, Key, Lang};
use crate::icons;
use crate::theme::{self, ThemeColors};
use crate::widgets::shared::{self, BadgeTone, non_neg};

pub const LOGBOOK_PLUGIN_ID: &str = "ucus-defteri";
pub const LOGBOOK_CSV_FILENAME: &str = "ucus-defteri.csv";
const RELOAD_CHECK_INTERVAL: Duration = Duration::from_secs(2);
const DASH: &str = "—";

static LOCAL_UTC_OFFSET_SECS: OnceLock<Option<i32>> = OnceLock::new();

#[derive(Debug, Clone, PartialEq)]
pub struct LogbookRow {
    pub record: FlightRecord,
    pub start_unix_s: Option<i64>,
}

impl LogbookRow {
    pub fn from_record(record: FlightRecord) -> Self {
        let start_unix_s = parse_utc_iso_unix_secs(&record.baslangic_utc);
        Self {
            record,
            start_unix_s,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DateRangeFilter {
    #[default]
    All,
    Last7Days,
    Last30Days,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LogbookSortCol {
    #[default]
    No,
    Date,
    Duration,
    MaxAlt,
    MaxDist,
    Path,
    MaxSpeed,
    Battery,
    MinVolt,
    Mah,
    Modes,
    Note,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct LogbookTotals {
    pub flight_count: usize,
    pub total_duration_s: u64,
    pub longest_duration_s: Option<u64>,
    pub max_alt_m: Option<f32>,
    pub max_dist_m: Option<f32>,
    pub total_path_m: Option<f64>,
    pub total_mah: Option<f64>,
    pub mah_flight_count: usize,
}

pub struct LogbookPageState {
    pub records: Vec<LogbookRow>,
    pub bad_rows: usize,
    pub io_error: Option<String>,
    pub plugin_installed: bool,
    pub checked_once: bool,
    pub last_check_at: Option<Instant>,
    pub loaded_file_sig: Option<(Option<SystemTime>, u64)>,

    pub date_filter: DateRangeFilter,
    pub sysid_filter: Option<u8>,
    pub sort_col: LogbookSortCol,
    pub sort_asc: bool,
    pub export_status: Option<(bool, String, Instant)>,
}

impl Default for LogbookPageState {
    fn default() -> Self {
        Self {
            records: Vec::new(),
            bad_rows: 0,
            io_error: None,
            plugin_installed: false,
            checked_once: false,
            last_check_at: None,
            loaded_file_sig: None,
            date_filter: DateRangeFilter::All,
            sysid_filter: None,
            sort_col: LogbookSortCol::No,
            sort_asc: false,
            export_status: None,
        }
    }
}

impl LogbookPageState {
    fn reload_from_disk(&mut self, path: &Path, sig: Option<(Option<SystemTime>, u64)>) {
        match load_records_from_path(path) {
            Ok(parsed) => {
                self.records = parsed
                    .records
                    .into_iter()
                    .map(LogbookRow::from_record)
                    .collect();
                self.bad_rows = parsed.bad_rows;
                self.io_error = None;
                self.loaded_file_sig = sig;
            }
            Err(err) => {
                self.io_error = Some(i18n::logbook_read_error(&err.to_string()));
            }
        }
    }

    fn clear_missing_file(&mut self) {
        self.records.clear();
        self.bad_rows = 0;
        self.io_error = None;
        self.loaded_file_sig = None;
    }
}

fn poll_logbook_file(state: &mut LogbookPageState, plugin_manager: &PluginManager, force: bool) {
    let due = force
        || !state.checked_once
        || state
            .last_check_at
            .is_none_or(|t| t.elapsed() >= RELOAD_CHECK_INTERVAL);
    if !due {
        return;
    }

    state.last_check_at = Some(Instant::now());
    if force || !state.checked_once {
        state.plugin_installed = plugin_manager
            .list()
            .iter()
            .any(|p| p.id == LOGBOOK_PLUGIN_ID);
    } else {
        state.plugin_installed = plugin_manager.states().contains_key(LOGBOOK_PLUGIN_ID);
    }
    state.checked_once = true;

    let csv_path = plugin_manager
        .data_dir(LOGBOOK_PLUGIN_ID)
        .join(LOGBOOK_CSV_FILENAME);

    match std::fs::metadata(&csv_path) {
        Ok(meta) => {
            let sig = (meta.modified().ok(), meta.len());
            if force || state.loaded_file_sig != Some(sig) {
                state.reload_from_disk(&csv_path, Some(sig));
            }
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            if state.loaded_file_sig.is_some()
                || !state.records.is_empty()
                || state.bad_rows > 0
                || state.io_error.is_some()
            {
                state.clear_missing_file();
            }
        }
        Err(err) => {
            state.io_error = Some(i18n::logbook_read_error(&err.to_string()));
        }
    }
}

fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = y - i64::from(m <= 2);
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let m_adj = i64::from(m) + if m > 2 { -3 } else { 9 };
    let doy = (153 * m_adj + 2) / 5 + i64::from(d) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn days_in_month(year: i64, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
            if leap { 29 } else { 28 }
        }
        _ => 0,
    }
}

/// Parses an ISO-8601 UTC timestamp (`YYYY-MM-DDTHH:MM:SSZ`) into Unix epoch seconds.
pub fn parse_utc_iso_unix_secs(raw: &str) -> Option<i64> {
    let s = raw.trim();
    if s.len() < 19 {
        return None;
    }
    let b = s.as_bytes();
    if b.get(4) != Some(&b'-') || b.get(7) != Some(&b'-') {
        return None;
    }
    let sep = *b.get(10)?;
    if sep != b'T' && sep != b't' && sep != b' ' {
        return None;
    }
    if b.get(13) != Some(&b':') || b.get(16) != Some(&b':') {
        return None;
    }

    let year: i64 = s.get(0..4)?.parse().ok()?;
    let month: u32 = s.get(5..7)?.parse().ok()?;
    let day: u32 = s.get(8..10)?.parse().ok()?;
    if !(1..=12).contains(&month) || !(1..=days_in_month(year, month)).contains(&day) {
        return None;
    }

    let hour: i64 = s.get(11..13)?.parse().ok()?;
    let minute: i64 = s.get(14..16)?.parse().ok()?;
    let second: i64 = s.get(17..19)?.parse().ok()?;
    if !(0..=23).contains(&hour) || !(0..=59).contains(&minute) || !(0..=59).contains(&second) {
        return None;
    }

    let mut rest = s.get(19..)?;
    if let Some(after_dot) = rest.strip_prefix('.') {
        let digits = after_dot.bytes().take_while(u8::is_ascii_digit).count();
        rest = after_dot.get(digits..)?;
    }

    let tz = rest.trim();
    let offset_secs: i64 = if tz.is_empty() || tz.eq_ignore_ascii_case("z") {
        0
    } else if tz.starts_with('+') || tz.starts_with('-') {
        let sign = if tz.starts_with('-') { -1_i64 } else { 1_i64 };
        let digits = &tz[1..];
        let (oh, om) = if let Some((h, m)) = digits.split_once(':') {
            (h.parse::<i64>().ok()?, m.parse::<i64>().ok()?)
        } else if digits.len() == 4 {
            (
                digits[0..2].parse::<i64>().ok()?,
                digits[2..4].parse::<i64>().ok()?,
            )
        } else if digits.len() == 2 {
            (digits.parse::<i64>().ok()?, 0)
        } else {
            return None;
        };
        if !(0..=23).contains(&oh) || !(0..=59).contains(&om) {
            return None;
        }
        sign * (oh * 3600 + om * 60)
    } else {
        return None;
    };

    let days = days_from_civil(year, month, day);
    Some(days * 86_400 + hour * 3600 + minute * 60 + second - offset_secs)
}

#[cfg(windows)]
fn detect_local_utc_offset_secs() -> Option<i32> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let out = std::process::Command::new("reg")
        .args([
            "query",
            r"HKLM\SYSTEM\CurrentControlSet\Control\TimeZoneInformation",
            "/v",
            "ActiveTimeBias",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    for token in text.split_whitespace() {
        if let Some(hex) = token
            .strip_prefix("0x")
            .or_else(|| token.strip_prefix("0X"))
            && let Ok(raw) = u32::from_str_radix(hex, 16)
        {
            let bias_mins = raw as i32;
            let offset = bias_mins.checked_neg()?.checked_mul(60)?;
            if (-14 * 3600..=14 * 3600).contains(&offset) {
                return Some(offset);
            }
        }
    }
    None
}

#[cfg(unix)]
fn detect_local_utc_offset_secs() -> Option<i32> {
    let out = std::process::Command::new("date")
        .arg("+%z")
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let trimmed = text.trim();
    if trimmed.len() != 5 {
        return None;
    }
    let sign = match trimmed.as_bytes()[0] {
        b'+' => 1_i32,
        b'-' => -1_i32,
        _ => return None,
    };
    let hh: i32 = trimmed[1..3].parse().ok()?;
    let mm: i32 = trimmed[3..5].parse().ok()?;
    if !(0..=23).contains(&hh) || !(0..=59).contains(&mm) {
        return None;
    }
    let offset = sign * (hh * 3600 + mm * 60);
    if (-14 * 3600..=14 * 3600).contains(&offset) {
        Some(offset)
    } else {
        None
    }
}

#[cfg(not(any(windows, unix)))]
fn detect_local_utc_offset_secs() -> Option<i32> {
    None
}

/// Returns the cached OS local UTC offset in seconds if detected, or `None`.
pub fn local_utc_offset_secs() -> Option<i32> {
    *LOCAL_UTC_OFFSET_SECS.get_or_init(detect_local_utc_offset_secs)
}

/// Formats Unix seconds as local date-time (`YYYY-MM-DD HH:MM`), falling back to `... UTC`
/// if no local timezone offset is available.
pub fn format_local_datetime(unix_secs: i64, offset_secs: Option<i32>) -> String {
    let (shifted, suffix) = match offset_secs {
        Some(off) => (unix_secs.saturating_add(i64::from(off)), ""),
        None => (unix_secs, " UTC"),
    };
    let days = shifted.div_euclid(86_400);
    let sod = shifted.rem_euclid(86_400) as u32;
    let (year, month, day) = civil_from_days(days);
    let hour = sod / 3600;
    let min = (sod % 3600) / 60;
    format!("{year:04}-{month:02}-{day:02} {hour:02}:{min:02}{suffix}")
}

/// Formats a duration in seconds compactly (`1 sa 5 dk`, `6 dk 12 sn`, `45 sn`).
pub fn format_duration_compact(en: bool, total_secs: u64) -> String {
    let h = total_secs / 3600;
    let m = (total_secs % 3600) / 60;
    let s = total_secs % 60;
    if h > 0 {
        if en {
            format!("{h} h {m:02} min")
        } else {
            format!("{h} sa {m:02} dk")
        }
    } else if m > 0 {
        if en {
            format!("{m} min {s:02} s")
        } else {
            format!("{m} dk {s:02} sn")
        }
    } else if en {
        format!("{s} s")
    } else {
        format!("{s} sn")
    }
}

/// Formats a horizontal distance in meters (`320 m` or `1.25 km`).
pub fn format_distance_m(meters: f64) -> String {
    if !meters.is_finite() {
        return DASH.to_string();
    }
    if meters >= 1000.0 {
        format!("{:.2} km", meters / 1000.0)
    } else {
        format!("{meters:.0} m")
    }
}

/// Collects sorted distinct `sysid` values across all loaded rows.
pub fn collect_unique_sysids(rows: &[LogbookRow]) -> Vec<u8> {
    let set: BTreeSet<u8> = rows.iter().filter_map(|r| r.record.sysid).collect();
    set.into_iter().collect()
}

/// Filters logbook rows by date range (relative to `now_unix_s`) and optional `sysid`.
pub fn filter_rows(
    rows: &[LogbookRow],
    date_filter: DateRangeFilter,
    sysid_filter: Option<u8>,
    now_unix_s: i64,
) -> Vec<&LogbookRow> {
    let min_unix_s = match date_filter {
        DateRangeFilter::All => None,
        DateRangeFilter::Last7Days => Some(now_unix_s.saturating_sub(7 * 86_400)),
        DateRangeFilter::Last30Days => Some(now_unix_s.saturating_sub(30 * 86_400)),
    };

    rows.iter()
        .filter(|row| {
            if let Some(cutoff) = min_unix_s
                && !row.start_unix_s.is_some_and(|t| t >= cutoff)
            {
                return false;
            }
            if let Some(target_sysid) = sysid_filter
                && row.record.sysid != Some(target_sysid)
            {
                return false;
            }
            true
        })
        .collect()
}

fn cmp_opt_ord<T>(
    a: Option<T>,
    b: Option<T>,
    asc: bool,
    cmp_vals: impl FnOnce(&T, &T) -> Ordering,
) -> Ordering {
    match (a, b) {
        (Some(av), Some(bv)) => {
            let ord = cmp_vals(&av, &bv);
            if asc { ord } else { ord.reverse() }
        }
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    }
}

fn cmp_opt_f32(a: Option<f32>, b: Option<f32>, asc: bool) -> Ordering {
    cmp_opt_ord(
        a.filter(|v| v.is_finite()),
        b.filter(|v| v.is_finite()),
        asc,
        f32::total_cmp,
    )
}

fn cmp_opt_f64(a: Option<f64>, b: Option<f64>, asc: bool) -> Ordering {
    cmp_opt_ord(
        a.filter(|v| v.is_finite()),
        b.filter(|v| v.is_finite()),
        asc,
        f64::total_cmp,
    )
}

/// Sorts filtered logbook rows in place by the selected column and direction.
/// Missing values (`None`) always sort to the bottom so real values remain visible first.
pub fn sort_rows(rows: &mut [&LogbookRow], col: LogbookSortCol, asc: bool) {
    rows.sort_by(|a, b| {
        let ra = &a.record;
        let rb = &b.record;

        let primary = match col {
            LogbookSortCol::No => {
                let ord = ra.no.cmp(&rb.no);
                if asc { ord } else { ord.reverse() }
            }
            LogbookSortCol::Date => cmp_opt_ord(a.start_unix_s, b.start_unix_s, asc, i64::cmp)
                .then_with(|| {
                    let ord = ra.baslangic_utc.cmp(&rb.baslangic_utc);
                    if asc { ord } else { ord.reverse() }
                }),
            LogbookSortCol::Duration => {
                let ord = ra.sure_sn.cmp(&rb.sure_sn);
                if asc { ord } else { ord.reverse() }
            }
            LogbookSortCol::MaxAlt => cmp_opt_f32(ra.maks_irtifa_m, rb.maks_irtifa_m, asc),
            LogbookSortCol::MaxDist => cmp_opt_f32(ra.maks_uzaklik_m, rb.maks_uzaklik_m, asc),
            LogbookSortCol::Path => cmp_opt_f64(ra.yol_m, rb.yol_m, asc),
            LogbookSortCol::MaxSpeed => cmp_opt_f32(ra.maks_hiz_ms, rb.maks_hiz_ms, asc),
            LogbookSortCol::Battery => {
                let ba = ra.batarya_son_pct.or(ra.batarya_bas_pct);
                let bb = rb.batarya_son_pct.or(rb.batarya_bas_pct);
                cmp_opt_ord(ba, bb, asc, i8::cmp)
                    .then_with(|| cmp_opt_ord(ra.batarya_bas_pct, rb.batarya_bas_pct, asc, i8::cmp))
            }
            LogbookSortCol::MinVolt => cmp_opt_f32(ra.min_voltaj_v, rb.min_voltaj_v, asc),
            LogbookSortCol::Mah => cmp_opt_f64(ra.harcanan_mah, rb.harcanan_mah, asc),
            LogbookSortCol::Modes => {
                let ma = (!ra.modlar.trim().is_empty()).then(|| ra.modlar.to_ascii_lowercase());
                let mb = (!rb.modlar.trim().is_empty()).then(|| rb.modlar.to_ascii_lowercase());
                cmp_opt_ord(ma, mb, asc, String::cmp)
            }
            LogbookSortCol::Note => {
                let na = (!ra.not.trim().is_empty()).then(|| ra.not.to_ascii_lowercase());
                let nb = (!rb.not.trim().is_empty()).then(|| rb.not.to_ascii_lowercase());
                cmp_opt_ord(na, nb, asc, String::cmp)
            }
        };

        primary.then_with(|| ra.no.cmp(&rb.no))
    });
}

/// Computes aggregate statistics across the provided (typically filtered) flight rows.
pub fn compute_totals(rows: &[&LogbookRow]) -> LogbookTotals {
    let mut totals = LogbookTotals {
        flight_count: rows.len(),
        ..LogbookTotals::default()
    };

    for row in rows {
        let r = &row.record;
        totals.total_duration_s = totals.total_duration_s.saturating_add(r.sure_sn);
        totals.longest_duration_s = Some(
            totals
                .longest_duration_s
                .map_or(r.sure_sn, |prev| prev.max(r.sure_sn)),
        );

        if let Some(alt) = r.maks_irtifa_m.filter(|v| v.is_finite()) {
            totals.max_alt_m = Some(totals.max_alt_m.map_or(alt, |prev| prev.max(alt)));
        }
        if let Some(dist) = r.maks_uzaklik_m.filter(|v| v.is_finite()) {
            totals.max_dist_m = Some(totals.max_dist_m.map_or(dist, |prev| prev.max(dist)));
        }
        if let Some(path) = r.yol_m.filter(|v| v.is_finite()) {
            let sum = totals.total_path_m.get_or_insert(0.0);
            *sum += path;
        }
        if let Some(mah) = r.harcanan_mah.filter(|v| v.is_finite()) {
            let sum = totals.total_mah.get_or_insert(0.0);
            *sum += mah;
            totals.mah_flight_count = totals.mah_flight_count.saturating_add(1);
        }
    }

    totals
}

fn current_unix_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn format_battery_cell(rec: &FlightRecord) -> String {
    match (rec.batarya_bas_pct, rec.batarya_son_pct) {
        (Some(bs), Some(be)) => format!("{bs}→{be} %"),
        (Some(bs), None) => format!("{bs}→{DASH} %"),
        (None, Some(be)) => format!("{DASH}→{be} %"),
        (None, None) => DASH.to_string(),
    }
}

fn render_stat_tile(
    ui: &mut Ui,
    colors: &ThemeColors,
    width: f32,
    label: &str,
    value: &str,
    sub: Option<&str>,
) {
    Frame::NONE
        .fill(colors.surface2)
        .stroke(Stroke::new(1.0_f32, colors.border))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(8, 6))
        .show(ui, |ui| {
            let inner_w = non_neg(width - 18.0);
            ui.set_width(inner_w);
            ui.set_min_height(46.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
                ui.add(
                    egui::Label::new(
                        RichText::new(label)
                            .font(theme::font_meta())
                            .color(colors.fg_muted),
                    )
                    .truncate(),
                );
                ui.add(
                    egui::Label::new(
                        RichText::new(value)
                            .font(FontId::new(14.0, theme::mono()))
                            .color(if value == DASH {
                                colors.fg_muted
                            } else {
                                colors.fg
                            }),
                    )
                    .truncate(),
                );
                if let Some(sub_txt) = sub {
                    ui.add(
                        egui::Label::new(
                            RichText::new(sub_txt)
                                .font(FontId::new(10.5, theme::mono()))
                                .color(colors.fg_muted),
                        )
                        .truncate(),
                    );
                }
            });
        });
}

fn render_totals_row(
    ui: &mut Ui,
    totals: &LogbookTotals,
    settings: &AppSettings,
    en: bool,
    colors: &ThemeColors,
) {
    let avail = non_neg(ui.available_width());
    let gap = 6.0_f32;
    let cols = if avail >= 920.0 { 7 } else { 4 };
    let tile_w = ((avail - gap * (cols as f32 - 1.0)) / cols as f32).max(120.0);

    let flights_val = totals.flight_count.to_string();
    let total_dur_val = format_total_duration(en, totals.total_duration_s);
    let longest_val = totals
        .longest_duration_s
        .map(|s| format_duration_compact(en, s))
        .unwrap_or_else(|| DASH.to_string());
    let max_alt_val = {
        let (v, u) = settings.alt_unit.format_opt(totals.max_alt_m);
        if v == DASH {
            DASH.to_string()
        } else {
            format!("{v} {u}")
        }
    };
    let max_dist_val = totals
        .max_dist_m
        .map(|d| format_distance_m(f64::from(d)))
        .unwrap_or_else(|| DASH.to_string());
    let total_path_val = totals
        .total_path_m
        .map(|m| format!("{:.2} km", m / 1000.0))
        .unwrap_or_else(|| DASH.to_string());
    let (mah_val, mah_sub) = match totals.total_mah {
        Some(mah) => (
            format!("{mah:.0} mAh"),
            Some(i18n::logbook_mah_flight_count(
                totals.mah_flight_count,
                totals.flight_count,
            )),
        ),
        None => (DASH.to_string(), None),
    };

    let tiles: [(&str, &str, Option<&str>); 7] = [
        (i18n::t(Key::LogbookStatFlights), &flights_val, None),
        (i18n::t(Key::LogbookStatTotalTime), &total_dur_val, None),
        (i18n::t(Key::LogbookStatLongest), &longest_val, None),
        (i18n::t(Key::LogbookStatMaxAlt), &max_alt_val, None),
        (i18n::t(Key::LogbookStatMaxDist), &max_dist_val, None),
        (i18n::t(Key::LogbookStatTotalPath), &total_path_val, None),
        (
            i18n::t(Key::LogbookStatTotalMah),
            &mah_val,
            mah_sub.as_deref(),
        ),
    ];

    ui.spacing_mut().item_spacing = vec2(gap, gap);
    for row in tiles.chunks(cols) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = vec2(gap, 0.0);
            for (label, value, sub) in row {
                render_stat_tile(ui, colors, tile_w, label, value, *sub);
            }
        });
    }
}

fn sortable_header_cell(
    ui: &mut Ui,
    colors: &ThemeColors,
    label: &str,
    col: LogbookSortCol,
    active_col: LogbookSortCol,
    asc: bool,
    align_right: bool,
) -> bool {
    let rect = ui.max_rect();
    ui.painter().line_segment(
        [
            Pos2::new(rect.min.x, rect.max.y),
            Pos2::new(rect.max.x, rect.max.y),
        ],
        Stroke::new(1.0_f32, colors.border),
    );

    let is_active = col == active_col;
    let arrow = if is_active {
        if asc {
            icons::CARET_UP
        } else {
            icons::CARET_DOWN
        }
    } else {
        ""
    };
    let text = if arrow.is_empty() {
        label.to_string()
    } else {
        format!("{label} {arrow}")
    };
    let fg = if is_active {
        colors.moon
    } else {
        colors.fg_muted
    };
    let font = FontId::new(11.5, theme::semibold());

    let btn = egui::Button::new(RichText::new(text).font(font).color(fg))
        .fill(Color32::TRANSPARENT)
        .stroke(Stroke::NONE)
        .min_size(vec2(0.0, 26.0));

    let resp = if align_right {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.add_space(6.0);
            ui.add(btn).on_hover_cursor(egui::CursorIcon::PointingHand)
        })
        .inner
    } else {
        ui.add(btn).on_hover_cursor(egui::CursorIcon::PointingHand)
    };
    resp.clicked()
}

/// Renders the Flight Logbook tab inside the Analysis page.
pub fn render_logbook_tab(
    ui: &mut Ui,
    state: &mut LogbookPageState,
    plugin_manager: &PluginManager,
    settings: &AppSettings,
    colors: &ThemeColors,
) {
    ui.ctx().request_repaint_after(RELOAD_CHECK_INTERVAL);

    if let Some((_, _, at)) = &state.export_status
        && at.elapsed().as_secs_f32() >= 4.0
    {
        state.export_status = None;
    }

    poll_logbook_file(state, plugin_manager, false);

    let en = i18n::current_lang() == Lang::En;
    let unique_sysids = collect_unique_sysids(&state.records);
    if let Some(sel) = state.sysid_filter
        && !unique_sysids.contains(&sel)
    {
        state.sysid_filter = None;
    }

    let now_unix_s = current_unix_secs();
    let has_any_filtered = !filter_rows(
        &state.records,
        state.date_filter,
        state.sysid_filter,
        now_unix_s,
    )
    .is_empty();

    // 1. Filter & Action Toolbar
    let mut force_refresh = false;
    let mut export_clicked = false;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 4.0);

        shared::segmented_control(
            ui,
            colors,
            &mut state.date_filter,
            &[
                (DateRangeFilter::All, i18n::t(Key::LogbookFilterAll)),
                (DateRangeFilter::Last7Days, i18n::t(Key::LogbookFilter7d)),
                (DateRangeFilter::Last30Days, i18n::t(Key::LogbookFilter30d)),
            ],
        );

        if unique_sysids.len() > 1 {
            ui.label(
                RichText::new(i18n::t(Key::LogbookFilterSysidLabel))
                    .font(theme::font_meta())
                    .color(colors.fg_muted),
            );
            let sel_label = match state.sysid_filter {
                Some(id) => i18n::logbook_sysid_label(id),
                None => i18n::t(Key::LogbookFilterAllSysids).to_string(),
            };
            egui::ComboBox::from_id_salt("logbook_sysid_filter")
                .width(120.0)
                .selected_text(sel_label)
                .show_ui(ui, |ui| {
                    ui.selectable_value(
                        &mut state.sysid_filter,
                        None,
                        i18n::t(Key::LogbookFilterAllSysids),
                    );
                    for id in &unique_sysids {
                        ui.selectable_value(
                            &mut state.sysid_filter,
                            Some(*id),
                            i18n::logbook_sysid_label(*id),
                        );
                    }
                });
        }

        if state.bad_rows > 0 {
            shared::status_badge(
                ui,
                colors,
                BadgeTone::Warn,
                &i18n::logbook_bad_rows(state.bad_rows),
            );
        }

        if let Some((false, msg, _)) = &state.export_status {
            shared::status_badge(ui, colors, BadgeTone::Ok, msg);
        }

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 0.0);

            if ui
                .add_enabled_ui(has_any_filtered, |ui| {
                    shared::secondary_button(
                        ui,
                        colors,
                        format!("{} {}", icons::DOWNLOAD, i18n::t(Key::LogbookExportBtn)),
                    )
                })
                .inner
                .clicked()
                && has_any_filtered
            {
                export_clicked = true;
            }

            if shared::ghost_button(ui, colors, icons::REFRESH, i18n::t(Key::LogbookRefreshBtn))
                .clicked()
            {
                force_refresh = true;
            }
        });
    });

    if force_refresh {
        poll_logbook_file(state, plugin_manager, true);
    }

    let unique_sysids = collect_unique_sysids(&state.records);
    if let Some(sel) = state.sysid_filter
        && !unique_sysids.contains(&sel)
    {
        state.sysid_filter = None;
    }

    let mut filtered = filter_rows(
        &state.records,
        state.date_filter,
        state.sysid_filter,
        now_unix_s,
    );
    sort_rows(&mut filtered, state.sort_col, state.sort_asc);

    if export_clicked
        && !filtered.is_empty()
        && let Some(dest) = crate::widgets::file_dialog::save_file(
            i18n::t(Key::LogbookExportBtn),
            i18n::t(Key::LogbookDefaultExportFile),
            &[(i18n::t(Key::LogbookCsvFilter), &["csv"])],
        )
    {
        let refs: Vec<&FlightRecord> = filtered.iter().map(|r| &r.record).collect();
        let csv_text = records_to_csv_string(&refs);
        let export_res = match std::fs::write(&dest, csv_text.as_bytes()) {
            Ok(()) => (
                false,
                i18n::t(Key::LogbookExportedBadge).to_string(),
                Instant::now(),
            ),
            Err(err) => (
                true,
                i18n::logbook_export_error(&err.to_string()),
                Instant::now(),
            ),
        };
        drop(filtered);
        state.export_status = Some(export_res);
        filtered = filter_rows(
            &state.records,
            state.date_filter,
            state.sysid_filter,
            now_unix_s,
        );
        sort_rows(&mut filtered, state.sort_col, state.sort_asc);
    }

    let totals = compute_totals(&filtered);

    if let Some(err) = &state.io_error {
        ui.add_space(6.0);
        shared::callout(ui, colors, BadgeTone::Danger, icons::WARNING, err);
    }
    if let Some((true, err_msg, _)) = &state.export_status {
        ui.add_space(6.0);
        shared::callout(ui, colors, BadgeTone::Danger, icons::WARNING, err_msg);
    }

    ui.add_space(6.0);

    // 2. Empty States when no records exist on disk
    if state.records.is_empty() {
        shared::card_frame(colors).show(ui, |ui| {
            ui.set_width(non_neg(ui.available_width()));
            ui.set_height(non_neg(ui.available_height()));

            if !state.plugin_installed {
                ui.vertical_centered(|ui| {
                    ui.add_space(28.0);
                    ui.label(
                        RichText::new(icons::PLUGINS)
                            .color(colors.fg_muted)
                            .font(FontId::new(32.0, egui::FontFamily::Proportional)),
                    );
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(i18n::t(Key::LogbookEmptyNoPluginTitle))
                            .color(colors.fg)
                            .font(theme::font_body_semibold()),
                    );
                    ui.add_space(6.0);
                    ui.scope(|ui| {
                        ui.set_max_width(560.0);
                        ui.add(
                            egui::Label::new(
                                RichText::new(i18n::t(Key::LogbookEmptyNoPluginDesc))
                                    .color(colors.fg_muted)
                                    .font(theme::font_body()),
                            )
                            .wrap(),
                        );
                    });
                    ui.add_space(14.0);
                    if shared::secondary_button(
                        ui,
                        colors,
                        format!("{} {}", icons::REFRESH, i18n::t(Key::LogbookRefreshBtn)),
                    )
                    .clicked()
                    {
                        poll_logbook_file(state, plugin_manager, true);
                    }
                });
            } else {
                shared::empty_state(
                    ui,
                    colors,
                    Some(icons::FILE_TEXT),
                    i18n::t(Key::LogbookEmptyNoFlightsTitle),
                    None,
                    None,
                );
            }
        });
        return;
    }

    // 3. Totals Stat Tiles
    render_totals_row(ui, &totals, settings, en, colors);
    ui.add_space(6.0);

    // 4. Flight Table
    let mut clicked_sort: Option<LogbookSortCol> = None;
    shared::card_frame(colors).show(ui, |ui| {
        ui.set_width(non_neg(ui.available_width()));
        ui.set_height(non_neg(ui.available_height()));

        if filtered.is_empty() {
            if let Some(resp) = shared::empty_state(
                ui,
                colors,
                Some(icons::SEARCH),
                i18n::t(Key::LogbookEmptyNoMatchTitle),
                None,
                Some(i18n::t(Key::LogbookResetFiltersBtn)),
            ) && resp.clicked()
            {
                state.date_filter = DateRangeFilter::All;
                state.sysid_filter = None;
            }
            return;
        }

        let local_offset = local_utc_offset_secs();
        let table_rect = ui.available_rect_before_wrap();
        let pointer_pos = ui.ctx().input(|i| i.pointer.hover_pos());
        let row_count = filtered.len();

        TableBuilder::new(ui)
            .id_salt("analysis_logbook_table")
            .striped(false)
            .auto_shrink([false, false])
            .cell_layout(Layout::left_to_right(Align::Center))
            .column(Column::exact(46.0)) // No
            .column(Column::exact(122.0)) // Tarih
            .column(Column::exact(76.0)) // Süre
            .column(Column::exact(74.0)) // Maks irtifa
            .column(Column::exact(78.0)) // Maks uzaklık
            .column(Column::exact(74.0)) // Yol
            .column(Column::exact(74.0)) // Maks hız
            .column(Column::exact(80.0)) // Batarya
            .column(Column::exact(60.0)) // Min V
            .column(Column::exact(64.0)) // mAh
            .column(Column::remainder().at_least(90.0)) // Modlar
            .column(Column::exact(105.0)) // Not
            .header(28.0, |mut header| {
                let cols: [(LogbookSortCol, Key, bool); 12] = [
                    (LogbookSortCol::No, Key::LogbookColNo, false),
                    (LogbookSortCol::Date, Key::LogbookColDate, false),
                    (LogbookSortCol::Duration, Key::LogbookColDuration, true),
                    (LogbookSortCol::MaxAlt, Key::LogbookColMaxAlt, true),
                    (LogbookSortCol::MaxDist, Key::LogbookColMaxDist, true),
                    (LogbookSortCol::Path, Key::LogbookColPath, true),
                    (LogbookSortCol::MaxSpeed, Key::LogbookColMaxSpeed, true),
                    (LogbookSortCol::Battery, Key::LogbookColBattery, true),
                    (LogbookSortCol::MinVolt, Key::LogbookColMinVolt, true),
                    (LogbookSortCol::Mah, Key::LogbookColMah, true),
                    (LogbookSortCol::Modes, Key::LogbookColModes, false),
                    (LogbookSortCol::Note, Key::LogbookColNote, false),
                ];

                for (col_id, key, align_right) in cols {
                    header.col(|ui| {
                        if sortable_header_cell(
                            ui,
                            colors,
                            i18n::t(key),
                            col_id,
                            state.sort_col,
                            state.sort_asc,
                            align_right,
                        ) {
                            clicked_sort = Some(col_id);
                        }
                    });
                }
            })
            .body(|body| {
                body.rows(30.0, row_count, |mut row_ui| {
                    let Some(row) = filtered.get(row_ui.index()).copied() else {
                        return;
                    };
                    let rec = &row.record;

                    let paint_hover = |ui: &mut Ui| {
                        let cell_rect = ui.max_rect();
                        if pointer_pos.is_some_and(|p| {
                            p.x >= table_rect.min.x
                                && p.x <= table_rect.max.x
                                && p.y >= cell_rect.min.y
                                && p.y <= cell_rect.max.y
                        }) {
                            ui.painter().rect_filled(
                                cell_rect,
                                CornerRadius::ZERO,
                                colors.surface_hover,
                            );
                        }
                    };

                    let mono_font = FontId::new(11.5, theme::mono());

                    // 1. No
                    row_ui.col(|ui| {
                        paint_hover(ui);
                        let label = match rec.sysid {
                            Some(sid) if unique_sysids.len() > 1 => format!("#{} ·{sid}", rec.no),
                            _ => format!("#{}", rec.no),
                        };
                        ui.label(
                            RichText::new(label)
                                .font(mono_font.clone())
                                .color(colors.fg),
                        );
                    });

                    // 2. Date (local time from UTC)
                    row_ui.col(|ui| {
                        paint_hover(ui);
                        let date_text = row
                            .start_unix_s
                            .map(|ts| format_local_datetime(ts, local_offset))
                            .unwrap_or_else(|| {
                                let t = rec.baslangic_utc.trim();
                                if t.is_empty() {
                                    DASH.to_string()
                                } else {
                                    t.to_string()
                                }
                            });
                        let resp = ui.add(
                            egui::Label::new(
                                RichText::new(&date_text).font(mono_font.clone()).color(
                                    if date_text == DASH {
                                        colors.fg_muted
                                    } else {
                                        colors.fg
                                    },
                                ),
                            )
                            .truncate(),
                        );
                        if !rec.baslangic_utc.trim().is_empty() {
                            resp.on_hover_text(format!("UTC: {}", rec.baslangic_utc));
                        }
                    });

                    // 3. Duration
                    row_ui.col(|ui| {
                        paint_hover(ui);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new(format_duration_compact(en, rec.sure_sn))
                                    .font(mono_font.clone())
                                    .color(colors.fg),
                            );
                        });
                    });

                    // 4. Max alt
                    row_ui.col(|ui| {
                        paint_hover(ui);
                        let (val, unit) = settings.alt_unit.format_opt(rec.maks_irtifa_m);
                        let text = if val == DASH {
                            DASH.to_string()
                        } else {
                            format!("{val} {unit}")
                        };
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.add_space(6.0);
                            ui.label(RichText::new(&text).font(mono_font.clone()).color(
                                if text == DASH {
                                    colors.fg_muted
                                } else {
                                    colors.fg
                                },
                            ));
                        });
                    });

                    // 5. Max distance
                    row_ui.col(|ui| {
                        paint_hover(ui);
                        let text = rec
                            .maks_uzaklik_m
                            .filter(|v| v.is_finite())
                            .map(|d| format_distance_m(f64::from(d)))
                            .unwrap_or_else(|| DASH.to_string());
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.add_space(6.0);
                            ui.label(RichText::new(&text).font(mono_font.clone()).color(
                                if text == DASH {
                                    colors.fg_muted
                                } else {
                                    colors.fg
                                },
                            ));
                        });
                    });

                    // 6. Path
                    row_ui.col(|ui| {
                        paint_hover(ui);
                        let text = rec
                            .yol_m
                            .filter(|v| v.is_finite())
                            .map(format_distance_m)
                            .unwrap_or_else(|| DASH.to_string());
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.add_space(6.0);
                            ui.label(RichText::new(&text).font(mono_font.clone()).color(
                                if text == DASH {
                                    colors.fg_muted
                                } else {
                                    colors.fg
                                },
                            ));
                        });
                    });

                    // 7. Max speed
                    row_ui.col(|ui| {
                        paint_hover(ui);
                        let (val, unit) = settings.speed_unit.format_opt(rec.maks_hiz_ms);
                        let text = if val == DASH {
                            DASH.to_string()
                        } else {
                            format!("{val} {unit}")
                        };
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.add_space(6.0);
                            ui.label(RichText::new(&text).font(mono_font.clone()).color(
                                if text == DASH {
                                    colors.fg_muted
                                } else {
                                    colors.fg
                                },
                            ));
                        });
                    });

                    // 8. Battery
                    row_ui.col(|ui| {
                        paint_hover(ui);
                        let text = format_battery_cell(rec);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.add_space(6.0);
                            ui.label(RichText::new(&text).font(mono_font.clone()).color(
                                if text == DASH {
                                    colors.fg_muted
                                } else {
                                    colors.fg
                                },
                            ));
                        });
                    });

                    // 9. Min V
                    row_ui.col(|ui| {
                        paint_hover(ui);
                        let text = rec
                            .min_voltaj_v
                            .filter(|v| v.is_finite())
                            .map(|v| format!("{v:.2} V"))
                            .unwrap_or_else(|| DASH.to_string());
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.add_space(6.0);
                            ui.label(RichText::new(&text).font(mono_font.clone()).color(
                                if text == DASH {
                                    colors.fg_muted
                                } else {
                                    colors.fg
                                },
                            ));
                        });
                    });

                    // 10. mAh
                    row_ui.col(|ui| {
                        paint_hover(ui);
                        let text = rec
                            .harcanan_mah
                            .filter(|v| v.is_finite())
                            .map(|m| format!("{m:.0}"))
                            .unwrap_or_else(|| DASH.to_string());
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.add_space(6.0);
                            ui.label(RichText::new(&text).font(mono_font.clone()).color(
                                if text == DASH {
                                    colors.fg_muted
                                } else {
                                    colors.fg
                                },
                            ));
                        });
                    });

                    // 11. Modes
                    row_ui.col(|ui| {
                        paint_hover(ui);
                        let modes = rec.modlar.trim();
                        let display = if modes.is_empty() { DASH } else { modes };
                        let resp = ui.add(
                            egui::Label::new(
                                RichText::new(display).font(theme::font_meta()).color(
                                    if display == DASH {
                                        colors.fg_muted
                                    } else {
                                        colors.fg
                                    },
                                ),
                            )
                            .truncate(),
                        );
                        if !modes.is_empty() {
                            resp.on_hover_text(modes);
                        }
                    });

                    // 12. Note
                    row_ui.col(|ui| {
                        paint_hover(ui);
                        let raw_note = rec.not.trim();
                        let (display, color) = if raw_note.is_empty() {
                            (DASH, colors.fg_muted)
                        } else if raw_note == "baglanti_koptu" {
                            (i18n::t(Key::LogbookNoteConnLost), colors.warn)
                        } else {
                            (raw_note, colors.fg)
                        };
                        let resp = ui.add(
                            egui::Label::new(
                                RichText::new(display).font(theme::font_meta()).color(color),
                            )
                            .truncate(),
                        );
                        if !raw_note.is_empty() {
                            resp.on_hover_text(display);
                        }
                    });
                });
            });
    });

    if let Some(col) = clicked_sort {
        if state.sort_col == col {
            state.sort_asc = !state.sort_asc;
        } else {
            state.sort_col = col;
            state.sort_asc = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lunar_plugins_official::logbook::{CSV_HEADER, parse_logbook_csv_str};

    #[allow(clippy::too_many_arguments)]
    fn make_row(
        no: u64,
        utc: &str,
        sure_sn: u64,
        alt: Option<f32>,
        dist: Option<f32>,
        path: Option<f64>,
        mah: Option<f64>,
        sysid: Option<u8>,
    ) -> LogbookRow {
        LogbookRow::from_record(FlightRecord {
            no,
            baslangic_utc: utc.to_string(),
            sure_sn,
            maks_irtifa_m: alt,
            maks_uzaklik_m: dist,
            yol_m: path,
            maks_hiz_ms: Some(10.0),
            batarya_bas_pct: Some(90),
            batarya_son_pct: Some(50),
            min_voltaj_v: Some(21.4),
            harcanan_mah: mah,
            sysid,
            modlar: "GUIDED".to_string(),
            not: String::new(),
        })
    }

    #[test]
    fn test_parse_utc_iso_and_local_format() {
        let ts = parse_utc_iso_unix_secs("2026-12-17T15:04:05Z").expect("valid utc");
        assert_eq!(ts, 1_797_519_845);
        assert_eq!(
            format_local_datetime(ts, Some(3 * 3600)),
            "2026-12-17 18:04"
        );
        assert_eq!(
            format_local_datetime(ts, Some(-5 * 3600)),
            "2026-12-17 10:04"
        );
        assert_eq!(format_local_datetime(ts, None), "2026-12-17 15:04 UTC");

        assert_eq!(parse_utc_iso_unix_secs("2026-02-29T10:00:00Z"), None);
        assert_eq!(parse_utc_iso_unix_secs("bad"), None);
    }

    #[test]
    fn test_compute_totals_with_missing_mah_and_path() {
        let r1 = make_row(
            1,
            "2026-12-10T10:00:00Z",
            120,
            Some(35.0),
            Some(150.0),
            Some(400.0),
            Some(800.0),
            Some(1),
        );
        let r2 = make_row(
            2,
            "2026-12-15T10:00:00Z",
            300,
            Some(62.5),
            Some(420.0),
            Some(1600.0),
            None,
            Some(1),
        );
        let r3 = make_row(
            3,
            "2026-12-17T10:00:00Z",
            180,
            None,
            None,
            None,
            Some(450.5),
            Some(2),
        );

        let refs = [&r1, &r2, &r3];
        let totals = compute_totals(&refs);
        assert_eq!(totals.flight_count, 3);
        assert_eq!(totals.total_duration_s, 600);
        assert_eq!(totals.longest_duration_s, Some(300));
        assert_eq!(totals.max_alt_m, Some(62.5));
        assert_eq!(totals.max_dist_m, Some(420.0));
        assert!((totals.total_path_m.expect("path") - 2000.0).abs() < 1e-6);
        assert!((totals.total_mah.expect("mah") - 1250.5).abs() < 1e-6);
        assert_eq!(totals.mah_flight_count, 2);

        let empty_totals = compute_totals(&[]);
        assert_eq!(empty_totals.flight_count, 0);
        assert_eq!(empty_totals.total_duration_s, 0);
        assert_eq!(empty_totals.longest_duration_s, None);
        assert_eq!(empty_totals.total_mah, None);
        assert_eq!(empty_totals.mah_flight_count, 0);
    }

    #[test]
    fn test_filters_date_range_and_sysid() {
        let now = parse_utc_iso_unix_secs("2026-12-18T12:00:00Z").expect("now");
        let rows = vec![
            make_row(
                1,
                "2026-11-01T10:00:00Z", // 47 days ago
                100,
                Some(20.0),
                None,
                None,
                None,
                Some(1),
            ),
            make_row(
                2,
                "2026-12-01T10:00:00Z", // 17 days ago
                200,
                Some(30.0),
                None,
                None,
                None,
                Some(2),
            ),
            make_row(
                3,
                "2026-12-15T10:00:00Z", // 3 days ago
                300,
                Some(40.0),
                None,
                None,
                None,
                Some(1),
            ),
        ];

        assert_eq!(collect_unique_sysids(&rows), vec![1, 2]);

        let all = filter_rows(&rows, DateRangeFilter::All, None, now);
        assert_eq!(all.len(), 3);

        let d30 = filter_rows(&rows, DateRangeFilter::Last30Days, None, now);
        assert_eq!(
            d30.iter().map(|r| r.record.no).collect::<Vec<_>>(),
            vec![2, 3]
        );

        let d7 = filter_rows(&rows, DateRangeFilter::Last7Days, None, now);
        assert_eq!(d7.iter().map(|r| r.record.no).collect::<Vec<_>>(), vec![3]);

        let sys2 = filter_rows(&rows, DateRangeFilter::All, Some(2), now);
        assert_eq!(
            sys2.iter().map(|r| r.record.no).collect::<Vec<_>>(),
            vec![2]
        );
    }

    #[test]
    fn test_sort_rows_keeps_none_at_bottom() {
        let r1 = make_row(
            1,
            "2026-12-15T10:00:00Z",
            120,
            Some(20.0),
            None,
            None,
            None,
            Some(1),
        );
        let r2 = make_row(
            2,
            "2026-12-16T10:00:00Z",
            300,
            None,
            None,
            None,
            Some(900.0),
            Some(1),
        );
        let r3 = make_row(
            3,
            "2026-12-17T10:00:00Z",
            180,
            Some(55.0),
            None,
            None,
            Some(400.0),
            Some(1),
        );

        let mut list = vec![&r1, &r2, &r3];

        sort_rows(&mut list, LogbookSortCol::MaxAlt, false);
        assert_eq!(
            list.iter().map(|r| r.record.no).collect::<Vec<_>>(),
            vec![3, 1, 2]
        );

        sort_rows(&mut list, LogbookSortCol::MaxAlt, true);
        assert_eq!(
            list.iter().map(|r| r.record.no).collect::<Vec<_>>(),
            vec![1, 3, 2]
        );

        sort_rows(&mut list, LogbookSortCol::Duration, false);
        assert_eq!(
            list.iter().map(|r| r.record.no).collect::<Vec<_>>(),
            vec![2, 3, 1]
        );

        sort_rows(&mut list, LogbookSortCol::Mah, true);
        assert_eq!(
            list.iter().map(|r| r.record.no).collect::<Vec<_>>(),
            vec![3, 2, 1]
        );
    }

    #[test]
    fn test_csv_roundtrip_and_reload_from_temp_file() {
        let dir = std::env::temp_dir().join(format!(
            "lunar_gcs_logbook_test_{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("ucus-defteri.csv");

        let csv = format!(
            "{CSV_HEADER}\n\
             bad_line\n\
             1,2026-12-17T10:00:00Z,120,40.0,150.0,200.0,8.0,90,60,21.5,,1,GUIDED,\n\
             2,2026-12-17T11:00:00Z,372,48.0,320.0,500.0,10.0,82,41,20.8,1250.0,2,STABILIZE|GUIDED,baglanti_koptu\n"
        );
        std::fs::write(&path, &csv).expect("write csv");

        let parsed = load_records_from_path(&path).expect("load");
        assert_eq!(parsed.bad_rows, 1);
        assert_eq!(parsed.records.len(), 2);

        let rows: Vec<LogbookRow> = parsed
            .records
            .into_iter()
            .map(LogbookRow::from_record)
            .collect();
        let filtered = filter_rows(&rows, DateRangeFilter::All, Some(2), 0);
        let export_refs: Vec<&FlightRecord> = filtered.iter().map(|r| &r.record).collect();
        let exported = records_to_csv_string(&export_refs);
        let re = parse_logbook_csv_str(&exported);
        assert_eq!(re.bad_rows, 0);
        assert_eq!(re.records.len(), 1);
        assert_eq!(re.records[0].no, 2);
        assert_eq!(re.records[0].not, "baglanti_koptu");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
