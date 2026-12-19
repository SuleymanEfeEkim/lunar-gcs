//! Security alerts, health alerts, and event classification according to DESIGN.md §7.
//!
//! Separates security alerts (threats/abnormalities requiring pilot attention)
//! from the general event log (expected operations, user commands, and vehicle STATUSTEXT).

use std::collections::{BTreeMap, VecDeque};
use std::time::SystemTime;

use lunar_core::link::RejectReason;
use lunar_core::security::{GnssReason, GnssSuspicion, RadioReason, SecurityEvent};
use lunar_core::vehicle::copter_mode_name;

use crate::session::{EventItem, EventSeverity, EventSource};
use crate::telemetry::{Telemetry, TrafficTarget, valid_position};

/// ADS-B warning horizontal proximity threshold (meters).
pub const ADSB_WARN_DIST_M: f64 = 1000.0;
/// ADS-B warning vertical separation threshold (meters).
pub const ADSB_WARN_ALT_M: f32 = 150.0;
/// ADS-B danger horizontal proximity threshold (meters).
pub const ADSB_DANGER_DIST_M: f64 = 300.0;
/// ADS-B danger vertical separation threshold (meters).
pub const ADSB_DANGER_ALT_M: f32 = 60.0;

const ADSB_ALERT_PREFIX: &str = "adsb:";
const GNSS_ALERT_KEY: &str = "sec:gnss";

/// Formats a single [`GnssReason`] in the requested language.
pub fn format_gnss_reason(reason: &GnssReason, english: bool) -> String {
    match reason {
        GnssReason::PositionJump {
            distance_m,
            implied_speed_ms,
        } => {
            if english {
                format!("Position jump {distance_m:.0} m ({implied_speed_ms:.0} m/s)")
            } else {
                format!("Konum sıçraması {distance_m:.0} m ({implied_speed_ms:.0} m/s)")
            }
        }
        GnssReason::EkfGpsGlitch => "EKF GPS glitch".to_string(),
        GnssReason::TimeJump { seconds } => {
            if english {
                format!("GPS time jump {seconds:.1} s")
            } else {
                format!("GPS zaman sıçraması {seconds:.1} sn")
            }
        }
        GnssReason::EkfVariance { value } => {
            if english {
                format!("High EKF variance ({value:.2})")
            } else {
                format!("Yüksek EKF varyansı ({value:.2})")
            }
        }
        GnssReason::BaroGpsAltMismatch { diff_m } => {
            if english {
                format!("Baro/GPS alt mismatch {diff_m:.0} m")
            } else {
                format!("Baro/GPS irtifa farkı {diff_m:.0} m")
            }
        }
        GnssReason::SatelliteDrop { from, to } => {
            if english {
                format!("Satellite drop {from}→{to}")
            } else {
                format!("Uydu kaybı {from}→{to}")
            }
        }
        GnssReason::HdopJump { from, to } => {
            if english {
                format!("HDOP jump {from:.1}→{to:.1}")
            } else {
                format!("HDOP artışı {from:.1}→{to:.1}")
            }
        }
    }
}

/// Threat level for an ADS-B traffic target relative to our vehicle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TrafficThreat {
    Normal = 0,
    Warn = 1,
    Danger = 2,
}

/// Computed proximity of an ADS-B traffic target to our vehicle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrafficProximity {
    pub horizontal_dist_m: f64,
    /// Signed altitude difference `target.alt_m - our_alt_m` (meters).
    pub rel_alt_m: Option<f32>,
    pub threat: TrafficThreat,
}

/// Computes horizontal distance, signed relative altitude, and threat level for a traffic target.
/// Returns `None` when our vehicle position or the target position is invalid.
pub fn evaluate_traffic_proximity(
    telemetry: &Telemetry,
    target: &TrafficTarget,
) -> Option<TrafficProximity> {
    let (our_lat, our_lon) = match (telemetry.lat, telemetry.lon) {
        (Some(lat), Some(lon)) if valid_position(lat, lon) => (lat, lon),
        _ => return None,
    };
    if !valid_position(target.lat, target.lon) {
        return None;
    }
    let horizontal_dist_m =
        lunar_core::mission::haversine_distance(our_lat, our_lon, target.lat, target.lon);
    let rel_alt_m = telemetry
        .msl_alt_m()
        .zip(target.alt_m)
        .map(|(our_alt, tgt_alt)| tgt_alt - our_alt);

    let threat = match rel_alt_m {
        Some(rel) => {
            let abs_alt = rel.abs();
            if horizontal_dist_m <= ADSB_DANGER_DIST_M && abs_alt <= ADSB_DANGER_ALT_M {
                TrafficThreat::Danger
            } else if horizontal_dist_m <= ADSB_WARN_DIST_M && abs_alt <= ADSB_WARN_ALT_M {
                TrafficThreat::Warn
            } else {
                TrafficThreat::Normal
            }
        }
        None => TrafficThreat::Normal,
    };

    Some(TrafficProximity {
        horizontal_dist_m,
        rel_alt_m,
        threat,
    })
}

/// Severity level for security alerts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlertSeverity {
    Danger,
    Warn,
    Info,
}

/// Kinds of health alerts raised from real telemetry crossing thresholds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HealthAlertKind {
    BatteryCritical,
    LinkCritical,
    GpsCritical,
    EkfCritical,
}

/// A grouped security or health alert entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecurityAlertItem {
    pub id: u64,
    pub key: String,
    pub severity: AlertSeverity,
    pub title: String,
    pub hint: String,
    pub count: u64,
    pub created_at: SystemTime,
    pub last_at: SystemTime,
    pub dismissed: bool,
}

/// Manages and groups security alerts.
#[derive(Debug, Default, Clone)]
pub struct AlertManager {
    alerts: VecDeque<SecurityAlertItem>,
    next_id: u64,
}

impl AlertManager {
    /// Maximum number of active alerts to retain.
    pub const MAX_ALERTS: usize = 50;

    /// Creates an empty alert manager.
    pub fn new() -> Self {
        Self {
            alerts: VecDeque::new(),
            next_id: 1,
        }
    }

    /// Read-only slice of all active alerts.
    pub fn alerts(&self) -> &VecDeque<SecurityAlertItem> {
        &self.alerts
    }

    /// Number of active undismissed danger-level alerts.
    pub fn danger_count(&self) -> usize {
        self.alerts
            .iter()
            .filter(|a| a.severity == AlertSeverity::Danger && !a.dismissed)
            .count()
    }

    /// The newest undismissed danger-level alert, if any.
    pub fn newest_danger_alert(&self) -> Option<&SecurityAlertItem> {
        self.alerts
            .iter()
            .find(|a| a.severity == AlertSeverity::Danger && !a.dismissed)
    }

    /// Marks an alert as dismissed (e.g. from the Fly page critical strip).
    pub fn dismiss(&mut self, id: u64) {
        if let Some(a) = self.alerts.iter_mut().find(|a| a.id == id) {
            a.dismissed = true;
        }
    }

    /// Clears all alerts.
    pub fn clear(&mut self) {
        self.alerts.clear();
    }

    /// Inserts a new alert or updates an existing alert with the same key.
    fn push_or_update(
        &mut self,
        key: String,
        severity: AlertSeverity,
        title: String,
        hint: String,
        count_increment: u64,
    ) {
        if let Some(idx) = self.alerts.iter().position(|a| a.key == key) {
            if let Some(mut existing) = self.alerts.remove(idx) {
                existing.count += count_increment;
                existing.last_at = SystemTime::now();
                existing.title = title;
                existing.hint = hint;
                existing.severity = severity;
                existing.dismissed = false; // re-awaken if reoccurring
                self.alerts.push_front(existing);
            }
        } else {
            let id = self.next_id;
            self.next_id += 1;
            let now = SystemTime::now();
            if self.alerts.len() >= Self::MAX_ALERTS {
                self.alerts.pop_back();
            }
            self.alerts.push_front(SecurityAlertItem {
                id,
                key,
                severity,
                title,
                hint,
                count: count_increment,
                created_at: now,
                last_at: now,
                dismissed: false,
            });
        }
    }

    /// Processes a security event according to DESIGN.md §7:
    /// - If the event is expected (e.g. GCS-requested mode change, link recovered),
    ///   it returns `Some(EventItem)` to be added to the event log.
    /// - If the event is an unexpected threat, it records/updates a [`SecurityAlertItem`]
    ///   and returns `None`.
    pub fn handle_security_event(&mut self, ev: &SecurityEvent) -> Option<EventItem> {
        use lunar_core::lang::{is_english, pick};
        match ev {
            SecurityEvent::ModeChanged {
                from,
                to,
                expected: true,
            } => {
                let unknown = pick("Bilinmeyen", "Unknown");
                let from_name = copter_mode_name(*from).unwrap_or(unknown);
                let to_name = copter_mode_name(*to).unwrap_or(unknown);
                let text = if is_english() {
                    format!("Mode changed: {from_name} → {to_name} (GCS request)")
                } else {
                    format!("Mod değişti: {from_name} → {to_name} (GCS isteği)")
                };
                Some(EventItem {
                    time: SystemTime::now(),
                    severity: EventSeverity::Info,
                    text,
                    source: EventSource::Gcs,
                })
            }
            SecurityEvent::LinkRecovered => Some(EventItem {
                time: SystemTime::now(),
                severity: EventSeverity::Info,
                text: pick("Link normale döndü", "Link recovered").to_string(),
                source: EventSource::Gcs,
            }),
            SecurityEvent::ModeChanged {
                from,
                to,
                expected: false,
            } => {
                let unknown = pick("Bilinmeyen", "Unknown");
                let from_name = copter_mode_name(*from).unwrap_or(unknown);
                let to_name = copter_mode_name(*to).unwrap_or(unknown);
                let key = format!("sec:modeChanged:{from}:{to}");
                let title = if is_english() {
                    format!("Unexpected mode change: {from_name} → {to_name}")
                } else {
                    format!("Beklenmeyen mod değişimi: {from_name} → {to_name}")
                };
                let hint = pick(
                    "Araç veya harici bir kaynak tarafından izinsiz mod değiştirildi",
                    "Mode was changed without GCS authorization by the vehicle or an external source",
                )
                .to_string();
                self.push_or_update(key, AlertSeverity::Danger, title, hint, 1);
                None
            }
            SecurityEvent::ForeignGcs {
                system_id,
                component_id,
            } => {
                let key = format!("sec:foreignGcs:{system_id}:{component_id}");
                let title = pick("Yabancı GCS tespit edildi", "Foreign GCS detected").to_string();
                let hint = if is_english() {
                    format!("System ID: {system_id}, Component: {component_id}")
                } else {
                    format!("Sistem ID: {system_id}, Bileşen: {component_id}")
                };
                self.push_or_update(key, AlertSeverity::Danger, title, hint, 1);
                None
            }
            SecurityEvent::ForeignCommand {
                system_id,
                component_id,
                message_id,
                command,
                count,
            } => {
                let cmd_str = if let Some(cmd) = command {
                    match cmd {
                        176 => "DO_SET_MODE".to_string(),
                        21 => "COMPONENT_ARM_DISARM".to_string(),
                        22 => "NAV_TAKEOFF".to_string(),
                        20 => "NAV_RETURN_TO_LAUNCH".to_string(),
                        other => format!("CMD_{other}"),
                    }
                } else {
                    match message_id {
                        11 => "SET_MODE".to_string(),
                        23 => "PARAM_SET".to_string(),
                        44 => "MISSION_COUNT".to_string(),
                        45 => "MISSION_CLEAR_ALL".to_string(),
                        69 => "MANUAL_CONTROL".to_string(),
                        70 => "RC_CHANNELS_OVERRIDE".to_string(),
                        73 => "MISSION_ITEM_INT".to_string(),
                        75 => "COMMAND_INT".to_string(),
                        76 => "COMMAND_LONG".to_string(),
                        other => {
                            if is_english() {
                                format!("Message {other}")
                            } else {
                                format!("Mesaj {other}")
                            }
                        }
                    }
                };
                let key = format!(
                    "sec:foreignCommand:{system_id}:{component_id}:{message_id}:{command:?}"
                );
                let title = pick(
                    "Yetkisiz komut tespit edildi",
                    "Unauthorized command detected",
                )
                .to_string();
                let hint = if is_english() {
                    format!("System {system_id}, Component {component_id}, {cmd_str}")
                } else {
                    format!("Sistem {system_id}, Bileşen {component_id}, {cmd_str}")
                };
                self.push_or_update(key, AlertSeverity::Danger, title, hint, *count);
                None
            }
            SecurityEvent::LinkDegraded { loss_percent } => {
                let key = "sec:linkDegraded".to_string();
                let title = if is_english() {
                    format!("Link quality degraded ({:.1}% loss)", loss_percent)
                } else {
                    format!("Bağlantı kalitesi bozuldu (%{:.1} kayıp)", loss_percent)
                };
                let hint = pick(
                    "Telemetri linkinde yüksek paket kaybı tespit edildi",
                    "High packet loss detected on the telemetry link",
                )
                .to_string();
                self.push_or_update(key, AlertSeverity::Danger, title, hint, 1);
                None
            }
            SecurityEvent::RadioInterference {
                rssi,
                remrssi,
                noise,
                remnoise,
                reason,
            } => {
                let reason_str = match reason {
                    RadioReason::LowMargin => {
                        pick("Düşük sinyal/gürültü marjı", "Low signal-to-noise margin")
                    }
                    RadioReason::RssiDrop => {
                        pick("Ani sinyal (RSSI) düşüşü", "Sudden signal (RSSI) drop")
                    }
                };
                let key = format!("sec:radioInterference:{reason:?}");
                let title = if is_english() {
                    format!("Radio interference: {reason_str}")
                } else {
                    format!("Radyo paraziti: {reason_str}")
                };
                let hint = if is_english() {
                    format!("RSSI: {rssi}, Remote RSSI: {remrssi}, Noise: {noise}/{remnoise}")
                } else {
                    format!("RSSI: {rssi}, Karşı RSSI: {remrssi}, Gürültü: {noise}/{remnoise}")
                };
                self.push_or_update(key, AlertSeverity::Danger, title, hint, 1);
                None
            }
            SecurityEvent::GnssAnomaly { level, reasons } => {
                let english = is_english();
                let severity = match level {
                    GnssSuspicion::High => AlertSeverity::Danger,
                    GnssSuspicion::Suspicious => AlertSeverity::Warn,
                    GnssSuspicion::Normal => AlertSeverity::Info,
                };
                let title = pick(
                    "GNSS anomalisi — olası karıştırma veya sahtecilik",
                    "GNSS anomaly — possible jamming or spoofing",
                )
                .to_string();
                let hint = if reasons.is_empty() {
                    pick(
                        "Bilgi amaçlıdır; kesin tespit değildir.",
                        "Informational; not a definitive detection.",
                    )
                    .to_string()
                } else {
                    reasons
                        .iter()
                        .map(|r| format_gnss_reason(r, english))
                        .collect::<Vec<_>>()
                        .join(" · ")
                };
                self.push_or_update(GNSS_ALERT_KEY.to_string(), severity, title, hint, 1);
                None
            }
            SecurityEvent::GnssRecovered => {
                self.alerts.retain(|a| a.key != GNSS_ALERT_KEY);
                Some(EventItem {
                    time: SystemTime::now(),
                    severity: EventSeverity::Info,
                    text: pick(
                        "GNSS bütünlüğü normale döndü",
                        "GNSS integrity returned to normal",
                    )
                    .to_string(),
                    source: EventSource::Gcs,
                })
            }
        }
    }

    /// Handles a rejected packet due to signing policy.
    pub fn handle_signing_reject(
        &mut self,
        system_id: u32,
        component_id: u8,
        reason: RejectReason,
        count: u64,
        message_id: u32,
    ) {
        use lunar_core::lang::{is_english, pick};
        let reason_str = match reason {
            RejectReason::Unsigned => pick("İmzasız paket reddedildi", "Unsigned packet rejected"),
            RejectReason::BadSignature => {
                pick("Geçersiz imza reddedildi", "Invalid signature rejected")
            }
            RejectReason::MavlinkV1 => {
                pick("MAVLink 1 paketi reddedildi", "MAVLink 1 packet rejected")
            }
        };
        let key = format!("reject:{system_id}:{component_id}:{reason:?}:{message_id}");
        let title = reason_str.to_string();
        let hint = if is_english() {
            format!("System {system_id}, Component {component_id}, Message ID {message_id}")
        } else {
            format!("Sistem {system_id}, Bileşen {component_id}, Mesaj ID {message_id}")
        };
        self.push_or_update(key, AlertSeverity::Danger, title, hint, count);
    }

    /// Handles a health critical status (battery, link, GPS, EKF).
    pub fn handle_health_critical(&mut self, kind: HealthAlertKind) {
        use lunar_core::lang::pick;
        let (key, title, hint) = match kind {
            HealthAlertKind::BatteryCritical => (
                "health:batteryCritical",
                pick("Batarya kritik", "Battery critical"),
                pick(
                    "Batarya gerilimi veya kalan kapasite kritik seviyenin altında!",
                    "Battery voltage or remaining capacity is below critical level!",
                ),
            ),
            HealthAlertKind::LinkCritical => (
                "health:linkCritical",
                pick("Telemetri bağlantısı kritik", "Telemetry link critical"),
                pick(
                    "Bağlantı paket kaybı %20 üzerinde veya araçtan yanıt alınamıyor!",
                    "Link packet loss is above 20% or vehicle is not responding!",
                ),
            ),
            HealthAlertKind::GpsCritical => (
                "health:gpsCritical",
                pick("GPS güvenilmez", "GPS unreliable"),
                pick(
                    "GPS fix kayboldu veya HDOP kritik seviyede!",
                    "GPS fix lost or HDOP is at critical level!",
                ),
            ),
            HealthAlertKind::EkfCritical => (
                "health:ekfCritical",
                pick("EKF güvenilmez", "EKF unreliable"),
                pick(
                    "EKF varyansı kritik seviyenin üzerinde veya durum bayrakları hatalı!",
                    "EKF variance is above critical level or status flags are unhealthy!",
                ),
            ),
        };
        self.push_or_update(
            key.to_string(),
            AlertSeverity::Danger,
            title.to_string(),
            hint.to_string(),
            1,
        );
    }

    /// Synchronizes ADS-B proximity alerts with the current traffic snapshot:
    /// one alert per ICAO, updated in place, and cleared when the target moves away or expires.
    pub fn sync_adsb_alerts(&mut self, telemetry: &Telemetry) {
        use lunar_core::lang::is_english;

        let mut active: BTreeMap<u32, (AlertSeverity, String, String)> = BTreeMap::new();
        for (&icao, target) in &telemetry.traffic {
            let Some(prox) = evaluate_traffic_proximity(telemetry, target) else {
                continue;
            };
            let severity = match prox.threat {
                TrafficThreat::Danger => AlertSeverity::Danger,
                TrafficThreat::Warn => AlertSeverity::Warn,
                TrafficThreat::Normal => continue,
            };
            let label = target
                .callsign
                .as_deref()
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| format!("{icao:06X}"));
            let title = match severity {
                AlertSeverity::Danger => {
                    if is_english() {
                        format!("Air traffic danger: {label}")
                    } else {
                        format!("Yakın hava trafiği tehlikesi: {label}")
                    }
                }
                _ => {
                    if is_english() {
                        format!("Air traffic proximity: {label}")
                    } else {
                        format!("Yakın hava trafiği uyarısı: {label}")
                    }
                }
            };
            let rel_str = prox
                .rel_alt_m
                .map(|r| {
                    let rounded = r.round();
                    if rounded == 0.0 {
                        "+0 m".to_string()
                    } else {
                        format!("{rounded:+.0} m")
                    }
                })
                .unwrap_or_else(|| "—".to_string());
            let hint = if is_english() {
                format!(
                    "ICAO {icao:06X} · Distance {:.0} m · Alt diff {rel_str}",
                    prox.horizontal_dist_m
                )
            } else {
                format!(
                    "ICAO {icao:06X} · Mesafe {:.0} m · İrtifa farkı {rel_str}",
                    prox.horizontal_dist_m
                )
            };
            active.insert(icao, (severity, title, hint));
        }

        self.alerts.retain(|a| {
            let Some(hex) = a.key.strip_prefix(ADSB_ALERT_PREFIX) else {
                return true;
            };
            u32::from_str_radix(hex, 16)
                .ok()
                .is_some_and(|icao| active.contains_key(&icao))
        });

        let now = SystemTime::now();
        for (icao, (severity, title, hint)) in active {
            let key = format!("{ADSB_ALERT_PREFIX}{icao:06X}");
            if let Some(existing) = self.alerts.iter_mut().find(|a| a.key == key) {
                let escalated =
                    existing.severity != AlertSeverity::Danger && severity == AlertSeverity::Danger;
                existing.severity = severity;
                existing.title = title;
                existing.hint = hint;
                existing.last_at = now;
                if escalated {
                    existing.dismissed = false;
                    existing.count += 1;
                }
            } else {
                let id = self.next_id;
                self.next_id += 1;
                if self.alerts.len() >= Self::MAX_ALERTS {
                    self.alerts.pop_back();
                }
                self.alerts.push_front(SecurityAlertItem {
                    id,
                    key,
                    severity,
                    title,
                    hint,
                    count: 1,
                    created_at: now,
                    last_at: now,
                    dismissed: false,
                });
            }
        }
    }

    /// Removes all ADS-B proximity alerts (e.g. on disconnect).
    pub fn clear_adsb_alerts(&mut self) {
        self.alerts
            .retain(|a| !a.key.starts_with(ADSB_ALERT_PREFIX));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_expected_mode_change_goes_to_event_log() {
        let mut mgr = AlertManager::new();
        let ev = SecurityEvent::ModeChanged {
            from: 0,
            to: 4,
            expected: true,
        };
        let log_item = mgr.handle_security_event(&ev);
        assert!(log_item.is_some());
        let item = log_item.unwrap();
        assert_eq!(item.source, EventSource::Gcs);
        assert!(item.text.contains("GCS isteği"));
        assert_eq!(mgr.alerts().len(), 0);
    }

    #[test]
    fn test_unexpected_mode_change_goes_to_security_alerts() {
        let mut mgr = AlertManager::new();
        let ev = SecurityEvent::ModeChanged {
            from: 0,
            to: 4,
            expected: false,
        };
        let log_item = mgr.handle_security_event(&ev);
        assert!(log_item.is_none());
        assert_eq!(mgr.alerts().len(), 1);
        let alert = &mgr.alerts()[0];
        assert_eq!(alert.severity, AlertSeverity::Danger);
        assert!(alert.title.contains("Beklenmeyen mod değişimi"));
    }

    #[test]
    fn test_link_recovered_goes_to_event_log() {
        let mut mgr = AlertManager::new();
        let ev = SecurityEvent::LinkRecovered;
        let log_item = mgr.handle_security_event(&ev);
        assert!(log_item.is_some());
        let item = log_item.unwrap();
        assert_eq!(item.source, EventSource::Gcs);
        assert_eq!(item.text, "Link normale döndü");
        assert_eq!(mgr.alerts().len(), 0);
    }

    #[test]
    fn test_link_degraded_goes_to_security_alerts() {
        let mut mgr = AlertManager::new();
        let ev = SecurityEvent::LinkDegraded { loss_percent: 25.5 };
        let log_item = mgr.handle_security_event(&ev);
        assert!(log_item.is_none());
        assert_eq!(mgr.alerts().len(), 1);
        assert_eq!(mgr.alerts()[0].severity, AlertSeverity::Danger);
    }

    #[test]
    fn test_alert_grouping_increments_count() {
        let mut mgr = AlertManager::new();
        mgr.handle_signing_reject(1, 1, RejectReason::Unsigned, 1, 0);
        assert_eq!(mgr.alerts().len(), 1);
        assert_eq!(mgr.alerts()[0].count, 1);

        mgr.handle_signing_reject(1, 1, RejectReason::Unsigned, 5, 0);
        assert_eq!(mgr.alerts().len(), 1);
        assert_eq!(mgr.alerts()[0].count, 6);
    }

    #[test]
    fn test_health_critical_alerts() {
        let mut mgr = AlertManager::new();
        mgr.handle_health_critical(HealthAlertKind::BatteryCritical);
        mgr.handle_health_critical(HealthAlertKind::GpsCritical);
        assert_eq!(mgr.alerts().len(), 2);
        assert_eq!(mgr.danger_count(), 2);

        let newest = mgr.newest_danger_alert();
        assert!(newest.is_some());
        assert_eq!(newest.unwrap().title, "GPS güvenilmez");

        mgr.dismiss(newest.unwrap().id);
        assert_eq!(mgr.danger_count(), 1);
        assert_eq!(mgr.newest_danger_alert().unwrap().title, "Batarya kritik");
    }

    fn target_at(icao: u32, lat: f64, lon: f64, alt_m: Option<f32>) -> TrafficTarget {
        TrafficTarget {
            icao,
            callsign: Some("THY99".to_string()),
            lat,
            lon,
            alt_m,
            heading_deg: Some(90.0),
            hor_speed_m_s: Some(50.0),
            ver_speed_m_s: Some(0.0),
            emitter_type: 1,
            squawk: Some(1200),
            last_seen: std::time::Instant::now(),
        }
    }

    #[test]
    fn test_adsb_proximity_thresholds() {
        let own = Telemetry {
            lat: Some(41.0),
            lon: Some(29.0),
            alt_msl_m: Some(500.0),
            ..Default::default()
        };

        // ~111 m north = 0.001 deg lat; ~555 m = 0.005 deg; ~1111 m = 0.01 deg
        let danger_tgt = target_at(0xABCDEF, 41.002, 29.0, Some(550.0)); // ~222 m, +50 m
        let p_danger = evaluate_traffic_proximity(&own, &danger_tgt).unwrap();
        assert_eq!(p_danger.threat, TrafficThreat::Danger);
        assert!((p_danger.rel_alt_m.unwrap() - 50.0).abs() < 1e-3);

        // Within danger horizontal (222 m) but outside danger vertical (100 m > 60 m, <= 150 m) -> Warn
        let warn_vert = target_at(0xABCDEF, 41.002, 29.0, Some(600.0));
        assert_eq!(
            evaluate_traffic_proximity(&own, &warn_vert).unwrap().threat,
            TrafficThreat::Warn
        );

        // Warn horizontal (~556 m <= 1000 m) and warn vertical (-120 m) -> Warn
        let warn_tgt = target_at(0xABCDEF, 41.005, 29.0, Some(380.0));
        assert_eq!(
            evaluate_traffic_proximity(&own, &warn_tgt).unwrap().threat,
            TrafficThreat::Warn
        );

        // Outside horizontal threshold (~1112 m > 1000 m) -> Normal
        let far_tgt = target_at(0xABCDEF, 41.010, 29.0, Some(500.0));
        assert_eq!(
            evaluate_traffic_proximity(&own, &far_tgt).unwrap().threat,
            TrafficThreat::Normal
        );

        // Outside vertical threshold (200 m > 150 m) -> Normal
        let high_tgt = target_at(0xABCDEF, 41.001, 29.0, Some(700.0));
        assert_eq!(
            evaluate_traffic_proximity(&own, &high_tgt).unwrap().threat,
            TrafficThreat::Normal
        );

        // Invalid own position -> None
        let no_own = Telemetry::default();
        assert!(evaluate_traffic_proximity(&no_own, &danger_tgt).is_none());
    }

    #[test]
    fn test_adsb_alert_sync_updates_in_place_and_clears() {
        let mut mgr = AlertManager::new();
        let mut t = Telemetry {
            lat: Some(41.0),
            lon: Some(29.0),
            alt_msl_m: Some(500.0),
            ..Default::default()
        };

        // Warn target enters
        t.traffic
            .insert(0x4CA001, target_at(0x4CA001, 41.005, 29.0, Some(600.0)));
        mgr.sync_adsb_alerts(&t);
        assert_eq!(mgr.alerts().len(), 1);
        assert_eq!(mgr.alerts()[0].severity, AlertSeverity::Warn);
        let first_id = mgr.alerts()[0].id;

        // Moves closer -> escalates to Danger in place (same id & key)
        t.traffic
            .insert(0x4CA001, target_at(0x4CA001, 41.001, 29.0, Some(520.0)));
        mgr.sync_adsb_alerts(&t);
        assert_eq!(mgr.alerts().len(), 1);
        assert_eq!(mgr.alerts()[0].id, first_id);
        assert_eq!(mgr.alerts()[0].severity, AlertSeverity::Danger);

        // Moves away -> alert cleared
        t.traffic
            .insert(0x4CA001, target_at(0x4CA001, 41.020, 29.0, Some(520.0)));
        mgr.sync_adsb_alerts(&t);
        assert!(mgr.alerts().is_empty());
    }

    #[test]
    fn test_gnss_anomaly_and_recovered() {
        let mut mgr = AlertManager::new();
        let ev = SecurityEvent::GnssAnomaly {
            level: GnssSuspicion::Suspicious,
            reasons: vec![
                GnssReason::PositionJump {
                    distance_m: 85.0,
                    implied_speed_ms: 170.0,
                },
                GnssReason::EkfGpsGlitch,
            ],
        };
        assert!(mgr.handle_security_event(&ev).is_none());
        assert_eq!(mgr.alerts().len(), 1);
        assert_eq!(mgr.alerts()[0].key, GNSS_ALERT_KEY);
        assert_eq!(mgr.alerts()[0].severity, AlertSeverity::Warn);
        assert!(mgr.alerts()[0].hint.contains("85 m"));
        assert!(mgr.alerts()[0].hint.contains("EKF GPS glitch"));

        let rec = mgr.handle_security_event(&SecurityEvent::GnssRecovered);
        assert!(rec.is_some());
        assert!(mgr.alerts().is_empty());
    }
}
