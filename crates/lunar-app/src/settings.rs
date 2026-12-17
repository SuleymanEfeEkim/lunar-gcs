//! Application settings and persistence for Lunar GCS.
//!
//! Stores user preferences in `~/.lunaruav/settings.json`:
//! theme, measurement units, alert volume, connection profiles,
//! map layer defaults, and layout profile.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// Theme preference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ThemeSetting {
    #[default]
    Dark,
    Light,
}

/// UI language preference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    Tr,
    En,
}

/// Measurement unit for altitude values.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum AltUnit {
    #[default]
    Meters,
    Feet,
}

impl AltUnit {
    /// Short unit suffix string.
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::Meters => "m",
            Self::Feet => "ft",
        }
    }

    /// Formats an altitude given in meters according to the unit preference.
    pub fn format(&self, alt_m: f32) -> (String, &'static str) {
        match self {
            Self::Meters => (format!("{alt_m:.1}"), "m"),
            Self::Feet => (format!("{:.1}", alt_m * 3.28084), "ft"),
        }
    }

    /// Formats an optional altitude given in meters. Missing data produces ("—", unit).
    pub fn format_opt(&self, alt_m: Option<f32>) -> (String, &'static str) {
        match alt_m {
            Some(a) => self.format(a),
            None => ("—".to_string(), self.as_str()),
        }
    }
}

/// Measurement unit for speed values.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum SpeedUnit {
    #[default]
    MetersPerSecond,
    KilometersPerHour,
}

impl SpeedUnit {
    /// Short unit suffix string.
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::MetersPerSecond => "m/s",
            Self::KilometersPerHour => "km/h",
        }
    }

    /// Formats a speed given in m/s according to the unit preference.
    pub fn format(&self, speed_ms: f32) -> (String, &'static str) {
        match self {
            Self::MetersPerSecond => (format!("{speed_ms:.1}"), "m/s"),
            Self::KilometersPerHour => (format!("{:.1}", speed_ms * 3.6), "km/h"),
        }
    }

    /// Formats an optional speed given in m/s. Missing data produces ("—", unit).
    pub fn format_opt(&self, speed_ms: Option<f32>) -> (String, &'static str) {
        match speed_ms {
            Some(s) => self.format(s),
            None => ("—".to_string(), self.as_str()),
        }
    }
}

/// Measurement unit for wind speed values.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum WindUnit {
    #[default]
    Ms,
    Kmh,
    Kn,
}

impl WindUnit {
    /// Short unit suffix string.
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::Ms => "m/s",
            Self::Kmh => "km/h",
            Self::Kn => "kn",
        }
    }

    /// Converts a wind speed in m/s to the selected unit.
    pub fn convert(&self, speed_ms: f32) -> f32 {
        match self {
            Self::Ms => speed_ms,
            Self::Kmh => speed_ms * 3.6,
            Self::Kn => speed_ms * 1.943_844_5,
        }
    }

    /// Formats a wind speed given in m/s according to the unit preference.
    pub fn format(&self, speed_ms: f32) -> (String, &'static str) {
        (format!("{:.1}", self.convert(speed_ms)), self.as_str())
    }

    /// Formats an optional wind speed given in m/s. Missing data produces ("—", unit).
    pub fn format_opt(&self, speed_ms: Option<f32>) -> (String, &'static str) {
        match speed_ms {
            Some(s) => self.format(s),
            None => ("—".to_string(), self.as_str()),
        }
    }
}

/// Measurement unit for temperature values.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum TempUnit {
    #[default]
    C,
    F,
}

impl TempUnit {
    /// Short unit suffix string.
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::C => "°C",
            Self::F => "°F",
        }
    }

    /// Converts a temperature in Celsius to the selected unit.
    pub fn convert(&self, temp_c: f32) -> f32 {
        match self {
            Self::C => temp_c,
            Self::F => temp_c * 9.0 / 5.0 + 32.0,
        }
    }

    /// Formats a temperature given in Celsius according to the unit preference.
    pub fn format(&self, temp_c: f32) -> (String, &'static str) {
        (format!("{:.1}", self.convert(temp_c)), self.as_str())
    }

    /// Formats an optional temperature given in Celsius. Missing data produces ("—", unit).
    pub fn format_opt(&self, temp_c: Option<f32>) -> (String, &'static str) {
        match temp_c {
            Some(t) => self.format(t),
            None => ("—".to_string(), self.as_str()),
        }
    }
}

/// Default map layer preference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum MapLayerSetting {
    #[default]
    Satellite,
    Street,
    Terrain,
}

/// Layout profile on the Fly page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum FlyLayoutProfile {
    #[default]
    Default,
    Teknofest,
    #[serde(alias = "test")]
    TestFlight,
}

/// Saved connection profile.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ConnectionProfile {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub address: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub baud: Option<u32>,
}

/// Last used connection parameters remembered for seamless reconnect.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LastConnectionSetting {
    pub port_key: String,
    pub baud: String,
    pub network_address: String,
    pub signing_enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signing_key_name: Option<String>,
}

impl Default for LastConnectionSetting {
    fn default() -> Self {
        Self {
            port_key: "auto".to_string(),
            baud: "115200".to_string(),
            network_address: "0.0.0.0:14550".to_string(),
            signing_enabled: false,
            signing_key_name: None,
        }
    }
}

/// Default opacity for panels floating over the map on the Fly page.
pub const DEFAULT_PANEL_OPACITY: f32 = 0.78;
/// Minimum allowed panel opacity.
pub const PANEL_OPACITY_MIN: f32 = 0.40;
/// Maximum allowed panel opacity.
pub const PANEL_OPACITY_MAX: f32 = 1.00;

/// Clamps `val` into [`PANEL_OPACITY_MIN`, `PANEL_OPACITY_MAX`], returning [`DEFAULT_PANEL_OPACITY`]
/// if `val` is non-finite.
pub fn clamp_panel_opacity(val: f32) -> f32 {
    if val.is_finite() {
        val.clamp(PANEL_OPACITY_MIN, PANEL_OPACITY_MAX)
    } else {
        DEFAULT_PANEL_OPACITY
    }
}

fn default_panel_opacity() -> f32 {
    DEFAULT_PANEL_OPACITY
}

fn default_video_url() -> String {
    "udp://0.0.0.0:5600".to_string()
}

fn default_true() -> bool {
    true
}

fn default_wx_limits_preset() -> String {
    "teknofest".to_string()
}

/// Default flight altitude used to choose the closest weather wind band (meters).
pub const DEFAULT_WX_FLIGHT_ALT_M: f32 = 60.0;

fn default_wx_flight_alt_m() -> f32 {
    DEFAULT_WX_FLIGHT_ALT_M
}

fn default_ntrip_port() -> u16 {
    2101
}

fn default_rtk_serial_baud() -> u32 {
    115_200
}

/// Default UDP port for MAVLink network sharing.
pub const DEFAULT_SHARE_PORT: u16 = 14551;

fn default_share_port() -> u16 {
    DEFAULT_SHARE_PORT
}

/// Access control mode for network MAVLink sharing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ShareMode {
    #[default]
    ReadOnly,
    FullControl,
}

/// Persisted MAVLink network sharing configuration.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ShareConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_share_port")]
    pub port: u16,
    #[serde(default)]
    pub targets: Vec<String>,
    #[serde(default)]
    pub mode: ShareMode,
    /// MAVLink system id this station uses (255 = main GCS). A second station that
    /// connects through another PC's share port must use a different id, e.g. 254.
    #[serde(default = "default_gcs_system_id")]
    pub gcs_system_id: u8,
}

fn default_gcs_system_id() -> u8 {
    lunar_core::link::GCS_SYSTEM_ID
}

impl Default for ShareConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            port: DEFAULT_SHARE_PORT,
            targets: Vec::new(),
            mode: ShareMode::ReadOnly,
            gcs_system_id: default_gcs_system_id(),
        }
    }
}

/// RTK correction source kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum RtkSourceKind {
    #[default]
    Ntrip,
    Serial,
}

/// Persisted RTK correction settings.
///
/// Password is saved on disk only when `remember_password` is enabled.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RtkSettings {
    #[serde(default)]
    pub source_kind: RtkSourceKind,
    #[serde(default)]
    pub ntrip_host: String,
    #[serde(default = "default_ntrip_port")]
    pub ntrip_port: u16,
    #[serde(default)]
    pub ntrip_mountpoint: String,
    #[serde(default)]
    pub ntrip_username: String,
    #[serde(default)]
    pub remember_password: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub ntrip_password: String,
    #[serde(default)]
    pub send_gga: bool,
    #[serde(default)]
    pub serial_port: String,
    #[serde(default = "default_rtk_serial_baud")]
    pub serial_baud: u32,
}

impl Default for RtkSettings {
    fn default() -> Self {
        Self {
            source_kind: RtkSourceKind::Ntrip,
            ntrip_host: String::new(),
            ntrip_port: default_ntrip_port(),
            ntrip_mountpoint: String::new(),
            ntrip_username: String::new(),
            remember_password: false,
            ntrip_password: String::new(),
            send_gga: false,
            serial_port: String::new(),
            serial_baud: default_rtk_serial_baud(),
        }
    }
}

/// Default joystick deadband around stick centre.
pub const DEFAULT_JOYSTICK_DEADBAND: f32 = 0.05;
/// Minimum allowed joystick deadband.
pub const JOYSTICK_DEADBAND_MIN: f32 = 0.0;
/// Maximum allowed joystick deadband.
pub const JOYSTICK_DEADBAND_MAX: f32 = 0.50;

/// Clamps joystick deadband to `[JOYSTICK_DEADBAND_MIN, JOYSTICK_DEADBAND_MAX]`,
/// returning [`DEFAULT_JOYSTICK_DEADBAND`] if `val` is non-finite.
pub fn clamp_joystick_deadband(val: f32) -> f32 {
    if val.is_finite() {
        val.clamp(JOYSTICK_DEADBAND_MIN, JOYSTICK_DEADBAND_MAX)
    } else {
        DEFAULT_JOYSTICK_DEADBAND
    }
}

fn default_joystick_deadband() -> f32 {
    DEFAULT_JOYSTICK_DEADBAND
}

/// Mapping configuration for a single flight axis (Roll, Pitch, Throttle, or Yaw).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct JoystickAxisConfig {
    #[serde(default)]
    pub axis: Option<String>,
    #[serde(default)]
    pub invert: bool,
    #[serde(default = "default_joystick_deadband")]
    pub deadband: f32,
}

impl Default for JoystickAxisConfig {
    fn default() -> Self {
        Self {
            axis: None,
            invert: false,
            deadband: DEFAULT_JOYSTICK_DEADBAND,
        }
    }
}

/// Per-device joystick axis mapping persisted by device name.
/// Joystick enabled state is intentionally never persisted (always off at startup).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct JoystickDeviceMapping {
    #[serde(default)]
    pub roll: JoystickAxisConfig,
    #[serde(default)]
    pub pitch: JoystickAxisConfig,
    #[serde(default)]
    pub throttle: JoystickAxisConfig,
    #[serde(default)]
    pub yaw: JoystickAxisConfig,
}

impl JoystickDeviceMapping {
    /// Clamps all deadband values to valid bounds.
    pub fn sanitize(&mut self) {
        self.roll.deadband = clamp_joystick_deadband(self.roll.deadband);
        self.pitch.deadband = clamp_joystick_deadband(self.pitch.deadband);
        self.throttle.deadband = clamp_joystick_deadband(self.throttle.deadband);
        self.yaw.deadband = clamp_joystick_deadband(self.yaw.deadband);
    }

    /// Returns `true` when at least the throttle axis is mapped.
    pub fn is_mapped(&self) -> bool {
        self.throttle.axis.is_some()
    }
}

/// Complete persisted application settings model.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AppSettings {
    pub theme: ThemeSetting,
    pub alt_unit: AltUnit,
    pub speed_unit: SpeedUnit,
    pub alert_volume: f32,
    #[serde(alias = "profiles")]
    pub connection_profiles: Vec<ConnectionProfile>,
    pub last_connection: Option<LastConnectionSetting>,
    #[serde(alias = "default_layer")]
    pub map_default_layer: MapLayerSetting,
    #[serde(alias = "follow_vehicle")]
    pub map_follow_vehicle: bool,
    #[serde(default = "default_true")]
    pub map_show_traffic: bool,
    #[serde(alias = "layout_profile")]
    pub fly_layout: FlyLayoutProfile,
    #[serde(default)]
    pub auth_required: bool,
    #[serde(default)]
    pub video_enabled: bool,
    #[serde(default = "default_video_url")]
    pub video_url: String,
    #[serde(default)]
    pub language: Language,
    #[serde(default = "default_panel_opacity")]
    pub panel_opacity: f32,
    #[serde(default)]
    pub reduce_motion: bool,
    #[serde(default = "default_true")]
    pub tlog_enabled: bool,
    #[serde(default)]
    pub joystick_mappings: BTreeMap<String, JoystickDeviceMapping>,
    #[serde(default)]
    pub joystick_selected_device: Option<String>,
    #[serde(default)]
    pub agent_address: String,
    #[serde(default)]
    pub rtk: RtkSettings,
    #[serde(default = "default_true")]
    pub check_updates: bool,
    #[serde(default = "default_true")]
    pub include_prereleases: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_update_check: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skipped_update_version: Option<String>,
    #[serde(default)]
    pub share: ShareConfig,
    #[serde(default)]
    pub wx_enabled: bool,
    #[serde(default = "default_wx_limits_preset")]
    pub wx_limits_preset: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wx_limits: Option<crate::wx::WxLimits>,
    #[serde(default = "default_wx_flight_alt_m")]
    pub wx_flight_alt_m: f32,
    #[serde(default)]
    pub wind_unit: WindUnit,
    #[serde(default)]
    pub temp_unit: TempUnit,
    #[serde(default)]
    pub airspace_enabled: bool,
    #[serde(default = "default_true")]
    pub airspace_auto_download: bool,
    #[serde(default = "default_true")]
    pub plugin_alert_toasts: bool,
    #[serde(default = "default_true")]
    pub plugin_alert_voice: bool,
    /// When true (used in `--record` / `--demo` runs), `save()` is a no-op so
    /// `~/.lunaruav/settings.json` is never modified.
    #[serde(skip)]
    pub no_save: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme: ThemeSetting::Dark,
            alt_unit: AltUnit::Meters,
            speed_unit: SpeedUnit::MetersPerSecond,
            alert_volume: 1.0,
            connection_profiles: vec![
                ConnectionProfile {
                    id: "sitl-udp".to_string(),
                    name: "SITL (UDP)".to_string(),
                    kind: "udp".to_string(),
                    address: "0.0.0.0:14550".to_string(),
                    baud: None,
                },
                ConnectionProfile {
                    id: "sitl-tcp".to_string(),
                    name: "SITL (TCP)".to_string(),
                    kind: "tcp".to_string(),
                    address: "127.0.0.1:5762".to_string(),
                    baud: None,
                },
            ],
            last_connection: Some(LastConnectionSetting::default()),
            map_default_layer: MapLayerSetting::Satellite,
            map_follow_vehicle: true,
            map_show_traffic: true,
            fly_layout: FlyLayoutProfile::Default,
            auth_required: false,
            video_enabled: false,
            video_url: default_video_url(),
            language: Language::Tr,
            panel_opacity: default_panel_opacity(),
            reduce_motion: false,
            tlog_enabled: true,
            joystick_mappings: BTreeMap::new(),
            joystick_selected_device: None,
            agent_address: String::new(),
            rtk: RtkSettings::default(),
            check_updates: true,
            include_prereleases: true,
            last_update_check: None,
            skipped_update_version: None,
            share: ShareConfig::default(),
            wx_enabled: false,
            wx_limits_preset: default_wx_limits_preset(),
            wx_limits: None,
            wx_flight_alt_m: DEFAULT_WX_FLIGHT_ALT_M,
            wind_unit: WindUnit::Ms,
            temp_unit: TempUnit::C,
            airspace_enabled: false,
            airspace_auto_download: true,
            plugin_alert_toasts: true,
            plugin_alert_voice: true,
            no_save: false,
        }
    }
}

impl AppSettings {
    /// Canonical path to `~/.lunaruav/settings.json`.
    pub fn settings_path() -> PathBuf {
        lunar_core::paths::lunaruav_home().join("settings.json")
    }

    /// Loads settings from disk, returning defaults on any failure.
    pub fn load() -> Self {
        let path = Self::settings_path();
        Self::load_from_path(&path)
    }

    /// Loads settings from a specific path, clamping values and falling back to defaults on error.
    pub fn load_from_path(path: &std::path::Path) -> Self {
        if let Ok(content) = std::fs::read_to_string(path)
            && let Ok(mut settings) = serde_json::from_str::<AppSettings>(&content)
        {
            settings.panel_opacity = clamp_panel_opacity(settings.panel_opacity);
            for mapping in settings.joystick_mappings.values_mut() {
                mapping.sanitize();
            }
            if !settings.rtk.remember_password {
                settings.rtk.ntrip_password.clear();
            }
            if settings.rtk.ntrip_port == 0 {
                settings.rtk.ntrip_port = default_ntrip_port();
            }
            if settings.rtk.serial_baud == 0 {
                settings.rtk.serial_baud = default_rtk_serial_baud();
            }
            if settings.share.port == 0 {
                settings.share.port = DEFAULT_SHARE_PORT;
            }
            if !settings.wx_flight_alt_m.is_finite() || settings.wx_flight_alt_m < 0.0 {
                settings.wx_flight_alt_m = DEFAULT_WX_FLIGHT_ALT_M;
            }
            return settings;
        }
        Self::default()
    }

    /// Returns a copy safe for persistence (strips NTRIP password unless `remember_password` is true).
    pub fn sanitized_for_save(&self) -> Self {
        let mut copy = self.clone();
        if !copy.rtk.remember_password {
            copy.rtk.ntrip_password.clear();
        }
        copy
    }

    /// Persists settings to disk (no-op when `no_save` is enabled).
    pub fn save(&self) -> Result<(), std::io::Error> {
        if self.no_save {
            return Ok(());
        }
        let path = Self::settings_path();
        self.save_to_path(&path)
    }

    /// Persists settings to an explicit path.
    pub fn save_to_path(&self, path: &std::path::Path) -> Result<(), std::io::Error> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let clean = self.sanitized_for_save();
        let content = serde_json::to_string_pretty(&clean).map_err(std::io::Error::other)?;
        std::fs::write(path, content)
    }

    /// Adds a new connection profile.
    pub fn add_connection_profile(&mut self, profile: ConnectionProfile) {
        self.connection_profiles.push(profile);
        let _ = self.save();
    }

    /// Updates an existing profile by ID.
    pub fn update_connection_profile(&mut self, profile: ConnectionProfile) {
        if let Some(p) = self
            .connection_profiles
            .iter_mut()
            .find(|p| p.id == profile.id)
        {
            *p = profile;
            let _ = self.save();
        }
    }

    /// Deletes a connection profile by ID.
    pub fn delete_connection_profile(&mut self, id: &str) {
        self.connection_profiles.retain(|p| p.id != id);
        let _ = self.save();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_unit_conversions() {
        let m = AltUnit::Meters;
        let ft = AltUnit::Feet;
        assert_eq!(m.format(10.0), ("10.0".to_string(), "m"));
        assert_eq!(ft.format(10.0), ("32.8".to_string(), "ft"));
        assert_eq!(m.format_opt(None), ("—".to_string(), "m"));
        assert_eq!(ft.format_opt(None), ("—".to_string(), "ft"));

        let ms = SpeedUnit::MetersPerSecond;
        let kmh = SpeedUnit::KilometersPerHour;
        assert_eq!(ms.format(10.0), ("10.0".to_string(), "m/s"));
        assert_eq!(kmh.format(10.0), ("36.0".to_string(), "km/h"));
        assert_eq!(ms.format_opt(None), ("—".to_string(), "m/s"));
        assert_eq!(kmh.format_opt(None), ("—".to_string(), "km/h"));
    }

    #[test]
    fn test_profiles_management() {
        let mut settings = AppSettings::default();
        let initial_count = settings.connection_profiles.len();
        let prof = ConnectionProfile {
            id: "prof-test".to_string(),
            name: "Test Profil".to_string(),
            kind: "udp".to_string(),
            address: "127.0.0.1:14555".to_string(),
            baud: None,
        };
        settings.add_connection_profile(prof);
        assert_eq!(settings.connection_profiles.len(), initial_count + 1);

        let updated_prof = ConnectionProfile {
            id: "prof-test".to_string(),
            name: "Güncellendi".to_string(),
            kind: "tcp".to_string(),
            address: "127.0.0.1:5760".to_string(),
            baud: None,
        };
        settings.update_connection_profile(updated_prof);
        let updated = settings
            .connection_profiles
            .iter()
            .find(|p| p.id == "prof-test")
            .unwrap();
        assert_eq!(updated.name, "Güncellendi");
        assert_eq!(updated.address, "127.0.0.1:5760");

        settings.delete_connection_profile("prof-test");
        assert_eq!(settings.connection_profiles.len(), initial_count);
    }

    #[test]
    fn test_json_roundtrip() {
        let original = AppSettings::default();
        let serialized = serde_json::to_string(&original).unwrap();
        let deserialized: AppSettings = serde_json::from_str(&serialized).unwrap();
        assert_eq!(original, deserialized);
    }

    #[test]
    fn test_old_settings_without_video_fields() {
        let json = r#"{
            "theme": "dark",
            "alt_unit": "meters",
            "speed_unit": "meterspersecond",
            "alert_volume": 1.0,
            "connection_profiles": [],
            "last_connection": null,
            "map_default_layer": "satellite",
            "map_follow_vehicle": true,
            "fly_layout": "default",
            "auth_required": false
        }"#;
        let settings: AppSettings = serde_json::from_str(json).expect("should parse old settings");
        assert!(!settings.video_enabled);
        assert_eq!(settings.video_url, "udp://0.0.0.0:5600");
        assert_eq!(settings.language, Language::Tr);
    }

    #[test]
    fn test_language_default_when_missing() {
        let json = r#"{
            "theme": "dark",
            "alt_unit": "meters",
            "speed_unit": "meterspersecond",
            "alert_volume": 1.0,
            "connection_profiles": [],
            "last_connection": null,
            "map_default_layer": "satellite",
            "map_follow_vehicle": true,
            "fly_layout": "default"
        }"#;
        let settings: AppSettings = serde_json::from_str(json).expect("should parse");
        assert_eq!(settings.language, Language::Tr);
    }

    #[test]
    fn test_language_roundtrip() {
        for lang in [Language::Tr, Language::En] {
            let settings = AppSettings {
                language: lang,
                ..AppSettings::default()
            };
            let json = serde_json::to_string(&settings).expect("serialize");
            let parsed: AppSettings = serde_json::from_str(&json).expect("deserialize");
            assert_eq!(parsed.language, lang);
        }
        let en_json = serde_json::to_string(&AppSettings {
            language: Language::En,
            ..AppSettings::default()
        })
        .expect("serialize en");
        assert!(en_json.contains(r#""language":"en""#));
    }

    #[test]
    fn test_settings_without_motion_and_opacity_load_defaults() {
        let json = r#"{
            "theme": "dark",
            "alt_unit": "meters",
            "speed_unit": "meterspersecond",
            "alert_volume": 1.0,
            "connection_profiles": [],
            "last_connection": null,
            "map_default_layer": "satellite",
            "map_follow_vehicle": true,
            "fly_layout": "default"
        }"#;
        let settings: AppSettings = serde_json::from_str(json).expect("should parse old settings");
        assert!((settings.panel_opacity - DEFAULT_PANEL_OPACITY).abs() < 1e-6);
        assert!(!settings.reduce_motion);
        assert!(settings.tlog_enabled);
        assert!(settings.map_show_traffic);
    }

    #[test]
    fn test_map_show_traffic_default_and_roundtrip() {
        let mut settings = AppSettings::default();
        assert!(settings.map_show_traffic);
        settings.map_show_traffic = false;
        let json = serde_json::to_string(&settings).unwrap();
        let parsed: AppSettings = serde_json::from_str(&json).unwrap();
        assert!(!parsed.map_show_traffic);
    }

    #[test]
    fn test_panel_opacity_clamped_on_load() {
        let dir =
            std::env::temp_dir().join(format!("lunaruav_settings_clamp_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join("settings.json");

        let json_low = r#"{
            "theme": "dark",
            "alt_unit": "meters",
            "speed_unit": "meterspersecond",
            "alert_volume": 1.0,
            "connection_profiles": [],
            "last_connection": null,
            "map_default_layer": "satellite",
            "map_follow_vehicle": true,
            "fly_layout": "default",
            "panel_opacity": 0.10,
            "reduce_motion": true
        }"#;
        std::fs::write(&file, json_low).unwrap();
        let low = AppSettings::load_from_path(&file);
        assert!((low.panel_opacity - PANEL_OPACITY_MIN).abs() < 1e-6);
        assert!(low.reduce_motion);

        let json_high = r#"{
            "theme": "light",
            "alt_unit": "meters",
            "speed_unit": "meterspersecond",
            "alert_volume": 1.0,
            "connection_profiles": [],
            "last_connection": null,
            "map_default_layer": "satellite",
            "map_follow_vehicle": true,
            "fly_layout": "default",
            "panel_opacity": 2.50
        }"#;
        std::fs::write(&file, json_high).unwrap();
        let high = AppSettings::load_from_path(&file);
        assert!((high.panel_opacity - PANEL_OPACITY_MAX).abs() < 1e-6);
        assert!(!high.reduce_motion);

        assert!((clamp_panel_opacity(f32::NAN) - DEFAULT_PANEL_OPACITY).abs() < 1e-6);

        let _ = std::fs::remove_file(&file);
        let _ = std::fs::remove_dir(&dir);
    }

    #[test]
    fn test_joystick_mapping_roundtrip_and_deadband_clamp() {
        let mut settings = AppSettings::default();
        assert!(settings.joystick_mappings.is_empty());
        assert!(settings.joystick_selected_device.is_none());

        let mut mapping = JoystickDeviceMapping::default();
        assert!(!mapping.is_mapped());
        assert!((mapping.roll.deadband - DEFAULT_JOYSTICK_DEADBAND).abs() < 1e-6);

        mapping.roll.axis = Some("RightStickX".to_string());
        mapping.pitch.axis = Some("RightStickY".to_string());
        mapping.pitch.invert = true;
        mapping.throttle.axis = Some("LeftStickY".to_string());
        mapping.yaw.axis = Some("LeftStickX".to_string());
        mapping.yaw.deadband = 0.12;
        assert!(mapping.is_mapped());

        settings
            .joystick_mappings
            .insert("Test Gamepad".to_string(), mapping);
        settings.joystick_selected_device = Some("Test Gamepad".to_string());

        let json = serde_json::to_string(&settings).unwrap();
        let parsed: AppSettings = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, settings);

        assert!((clamp_joystick_deadband(f32::NAN) - DEFAULT_JOYSTICK_DEADBAND).abs() < 1e-6);
        assert!((clamp_joystick_deadband(-0.5) - JOYSTICK_DEADBAND_MIN).abs() < 1e-6);
        assert!((clamp_joystick_deadband(2.0) - JOYSTICK_DEADBAND_MAX).abs() < 1e-6);
    }

    #[test]
    fn test_agent_address_default_and_roundtrip() {
        let mut settings = AppSettings::default();
        assert!(settings.agent_address.is_empty());

        settings.agent_address = "192.168.1.42:5800".to_string();
        let json = serde_json::to_string(&settings).unwrap();
        let parsed: AppSettings = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.agent_address, "192.168.1.42:5800");
    }

    #[test]
    fn test_rtk_settings_password_remember_gate() {
        let dir = std::env::temp_dir().join(format!(
            "lunaruav_rtk_settings_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join("settings.json");

        let mut settings = AppSettings::default();
        settings.rtk.source_kind = RtkSourceKind::Ntrip;
        settings.rtk.ntrip_host = "rtk2go.com".to_string();
        settings.rtk.ntrip_port = 2101;
        settings.rtk.ntrip_mountpoint = "ANKARA".to_string();
        settings.rtk.ntrip_username = "pilot".to_string();
        settings.rtk.ntrip_password = "super-secret-password".to_string();
        settings.rtk.remember_password = false;
        settings.rtk.send_gga = true;
        settings.rtk.serial_port = "COM9".to_string();
        settings.rtk.serial_baud = 38_400;

        // With remember_password == false, password must NOT be written to disk.
        settings.save_to_path(&file).unwrap();
        let disk_text = std::fs::read_to_string(&file).unwrap();
        assert!(!disk_text.contains("super-secret-password"));
        let loaded = AppSettings::load_from_path(&file);
        assert!(loaded.rtk.ntrip_password.is_empty());
        assert_eq!(loaded.rtk.ntrip_host, "rtk2go.com");
        assert!(loaded.rtk.send_gga);

        // With remember_password == true, password IS saved and reloaded.
        settings.rtk.remember_password = true;
        settings.save_to_path(&file).unwrap();
        let loaded2 = AppSettings::load_from_path(&file);
        assert_eq!(loaded2.rtk.ntrip_password, "super-secret-password");

        let _ = std::fs::remove_file(&file);
        let _ = std::fs::remove_dir(&dir);
    }

    #[test]
    fn test_update_settings_defaults_and_roundtrip() {
        let old_json = r#"{
            "theme": "dark",
            "alt_unit": "meters",
            "speed_unit": "meterspersecond",
            "alert_volume": 1.0,
            "connection_profiles": [],
            "last_connection": null,
            "map_default_layer": "satellite",
            "map_follow_vehicle": true,
            "fly_layout": "default"
        }"#;
        let loaded: AppSettings = serde_json::from_str(old_json).expect("should parse old json");
        assert!(loaded.check_updates);
        assert!(loaded.include_prereleases);
        assert_eq!(loaded.last_update_check, None);
        assert_eq!(loaded.skipped_update_version, None);
        assert!(!loaded.share.enabled);
        assert_eq!(loaded.share.port, DEFAULT_SHARE_PORT);
        assert_eq!(loaded.share.mode, ShareMode::ReadOnly);
        assert!(loaded.share.targets.is_empty());

        let custom = AppSettings {
            check_updates: false,
            include_prereleases: false,
            last_update_check: Some(1_700_000_000),
            skipped_update_version: Some("0.2.0".to_string()),
            ..AppSettings::default()
        };

        let json = serde_json::to_string(&custom).unwrap();
        let parsed: AppSettings = serde_json::from_str(&json).unwrap();
        assert!(!parsed.check_updates);
        assert!(!parsed.include_prereleases);
        assert_eq!(parsed.last_update_check, Some(1_700_000_000));
        assert_eq!(parsed.skipped_update_version.as_deref(), Some("0.2.0"));
    }

    #[test]
    fn test_share_config_roundtrip() {
        let mut settings = AppSettings::default();
        settings.share.enabled = true;
        settings.share.port = 14555;
        settings.share.targets = vec!["192.168.1.50:14550".to_string()];
        settings.share.mode = ShareMode::FullControl;

        let json = serde_json::to_string(&settings).unwrap();
        let parsed: AppSettings = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.share, settings.share);
    }

    #[test]
    fn test_no_save_skips_save_and_is_not_serialized() {
        let mut settings = AppSettings::default();
        assert!(!settings.no_save);
        settings.no_save = true;
        // Must succeed as a no-op without touching disk.
        assert!(settings.save().is_ok());

        let json = serde_json::to_string(&settings).unwrap();
        assert!(!json.contains("no_save"));
        let parsed: AppSettings = serde_json::from_str(&json).unwrap();
        assert!(!parsed.no_save);
    }

    #[test]
    fn test_wx_and_airspace_settings_defaults_and_roundtrip() {
        let old_json = r#"{
            "theme": "dark",
            "alt_unit": "meters",
            "speed_unit": "meterspersecond",
            "alert_volume": 1.0,
            "connection_profiles": [],
            "last_connection": null,
            "map_default_layer": "satellite",
            "map_follow_vehicle": true,
            "fly_layout": "default"
        }"#;
        let loaded: AppSettings = serde_json::from_str(old_json).expect("old json should load");
        assert!(!loaded.wx_enabled);
        assert_eq!(loaded.wx_limits_preset, "teknofest");
        assert_eq!(loaded.wx_limits, None);
        assert!((loaded.wx_flight_alt_m - 60.0).abs() < 1e-6);
        assert_eq!(loaded.wind_unit, WindUnit::Ms);
        assert_eq!(loaded.temp_unit, TempUnit::C);
        assert!(!loaded.airspace_enabled);
        assert!(loaded.airspace_auto_download);

        let custom = AppSettings {
            wx_enabled: true,
            wx_limits_preset: "small_quad".to_string(),
            wx_limits: Some(crate::wx::WxLimits::small_quad()),
            wx_flight_alt_m: 95.0,
            wind_unit: WindUnit::Kn,
            temp_unit: TempUnit::F,
            airspace_enabled: true,
            airspace_auto_download: false,
            ..AppSettings::default()
        };
        let json = serde_json::to_string(&custom).unwrap();
        let parsed: AppSettings = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, custom);
    }

    #[test]
    fn test_plugin_alert_settings_defaults_and_roundtrip() {
        let old_json = r#"{
            "theme": "dark",
            "alt_unit": "meters",
            "speed_unit": "meterspersecond",
            "alert_volume": 1.0,
            "connection_profiles": [],
            "last_connection": null,
            "map_default_layer": "satellite",
            "map_follow_vehicle": true,
            "fly_layout": "default"
        }"#;
        let loaded: AppSettings = serde_json::from_str(old_json).expect("old json should load");
        assert!(loaded.plugin_alert_toasts);
        assert!(loaded.plugin_alert_voice);

        let custom = AppSettings {
            plugin_alert_toasts: false,
            plugin_alert_voice: false,
            ..AppSettings::default()
        };
        let json = serde_json::to_string(&custom).unwrap();
        let parsed: AppSettings = serde_json::from_str(&json).unwrap();
        assert!(!parsed.plugin_alert_toasts);
        assert!(!parsed.plugin_alert_voice);
    }
}
