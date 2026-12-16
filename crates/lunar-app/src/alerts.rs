//! Security alerts, health alerts, and event classification according to DESIGN.md §7.
//!
//! Separates security alerts (threats/abnormalities requiring pilot attention)
//! from the general event log (expected operations, user commands, and vehicle STATUSTEXT).

use std::collections::VecDeque;
use std::time::SystemTime;

use lunar_core::link::RejectReason;
use lunar_core::security::{RadioReason, SecurityEvent};
use lunar_core::vehicle::copter_mode_name;

use crate::session::{EventItem, EventSeverity, EventSource};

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
}
