//! Official plugin `uyari-kurallari` (custom TOML alert rules).

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use lunar_plugin_sdk::{
    HostHandle, InitContext, InitResult, METHOD_NOT_FOUND, Plugin, Telemetry, subscribe_telemetry,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::common::{clamp_notify_text, now_unix_ms, t, telemetry_unix_ms};

const RELOAD_CHECK_INTERVAL_MS: u64 = 5_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RuleField {
    Alt,
    AltMsl,
    DistHomeM,
    Groundspeed,
    Climb,
    Satellites,
    Hdop,
    BatteryPercent,
    BatteryVoltage,
    BatteryCurrent,
    EkfVarianceMax,
}

impl RuleField {
    pub const ALL: [Self; 11] = [
        Self::Alt,
        Self::AltMsl,
        Self::DistHomeM,
        Self::Groundspeed,
        Self::Climb,
        Self::Satellites,
        Self::Hdop,
        Self::BatteryPercent,
        Self::BatteryVoltage,
        Self::BatteryCurrent,
        Self::EkfVarianceMax,
    ];

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim() {
            "alt" => Some(Self::Alt),
            "alt_msl" => Some(Self::AltMsl),
            "dist_home_m" => Some(Self::DistHomeM),
            "groundspeed" => Some(Self::Groundspeed),
            "climb" => Some(Self::Climb),
            "satellites" => Some(Self::Satellites),
            "hdop" => Some(Self::Hdop),
            "battery_percent" => Some(Self::BatteryPercent),
            "battery_voltage" => Some(Self::BatteryVoltage),
            "battery_current" => Some(Self::BatteryCurrent),
            "ekf_variance_max" => Some(Self::EkfVarianceMax),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Alt => "alt",
            Self::AltMsl => "alt_msl",
            Self::DistHomeM => "dist_home_m",
            Self::Groundspeed => "groundspeed",
            Self::Climb => "climb",
            Self::Satellites => "satellites",
            Self::Hdop => "hdop",
            Self::BatteryPercent => "battery_percent",
            Self::BatteryVoltage => "battery_voltage",
            Self::BatteryCurrent => "battery_current",
            Self::EkfVarianceMax => "ekf_variance_max",
        }
    }

    pub fn extract(self, tel: &Telemetry) -> Option<f64> {
        let v = match self {
            Self::Alt => tel.alt.map(f64::from),
            Self::AltMsl => tel.alt_msl.map(f64::from),
            Self::DistHomeM => tel.dist_home_m.map(f64::from),
            Self::Groundspeed => tel.groundspeed.map(f64::from),
            Self::Climb => tel.climb.map(f64::from),
            Self::Satellites => tel.satellites.map(f64::from),
            Self::Hdop => tel.hdop.map(f64::from),
            Self::BatteryPercent => tel.battery_percent.map(f64::from),
            Self::BatteryVoltage => tel.battery_voltage.map(f64::from),
            Self::BatteryCurrent => tel.battery_current.map(f64::from),
            Self::EkfVarianceMax => tel.ekf_variance_max.map(f64::from),
        };
        v.filter(|x| x.is_finite())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum RuleOp {
    #[serde(rename = ">")]
    Gt,
    #[serde(rename = ">=")]
    Ge,
    #[serde(rename = "<")]
    Lt,
    #[serde(rename = "<=")]
    Le,
}

impl RuleOp {
    pub const ALL: [Self; 4] = [Self::Gt, Self::Ge, Self::Lt, Self::Le];

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim() {
            ">" => Some(Self::Gt),
            ">=" => Some(Self::Ge),
            "<" => Some(Self::Lt),
            "<=" => Some(Self::Le),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Gt => ">",
            Self::Ge => ">=",
            Self::Lt => "<",
            Self::Le => "<=",
        }
    }

    pub fn eval(self, lhs: f64, rhs: f64) -> bool {
        match self {
            Self::Gt => lhs > rhs,
            Self::Ge => lhs >= rhs,
            Self::Lt => lhs < rhs,
            Self::Le => lhs <= rhs,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum RuleLevel {
    Info,
    Warning,
    Error,
}

impl RuleLevel {
    pub const ALL: [Self; 3] = [Self::Info, Self::Warning, Self::Error];

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim() {
            "info" => Some(Self::Info),
            "warning" => Some(Self::Warning),
            "error" => Some(Self::Error),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Info => "info",
            Self::Warning => "warning",
            Self::Error => "error",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AlertRule {
    pub alan: RuleField,
    pub kosul: RuleOp,
    pub deger: f64,
    pub seviye: RuleLevel,
    pub mesaj: String,
    pub sadece_havada: bool,
    pub tekrar_sn: u64,
}

#[derive(Debug, Clone, Deserialize)]
struct RawRule {
    alan: String,
    kosul: String,
    deger: f64,
    seviye: String,
    mesaj: String,
    #[serde(default)]
    sadece_havada: bool,
    #[serde(default)]
    tekrar_sn: u64,
}

#[derive(Debug, Default, Deserialize)]
struct RulesTomlFile {
    #[serde(default)]
    kural: Vec<RawRule>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ParsedRules {
    pub rules: Vec<AlertRule>,
    pub rule_errors: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlertNotification {
    pub level: &'static str,
    pub text: String,
}

pub fn default_rules_toml(en: bool) -> String {
    if en {
        r#"# LunarUAV Custom Alert Rules
# Each [[kural]] block defines one threshold rule:
#   alan          : telemetry field (alt, alt_msl, dist_home_m, groundspeed, climb,
#                   satellites, hdop, battery_percent, battery_voltage, battery_current,
#                   ekf_variance_max)
#   kosul         : comparison operator (">", ">=", "<", "<=")
#   deger         : numeric threshold value
#   seviye        : notification level ("info", "warning", "error")
#   mesaj         : text shown when triggered (current value is appended in parentheses)
#   sadece_havada : true = evaluate only while armed; false = always evaluate
#   tekrar_sn     : repeat interval in seconds while still true (0 = only once per crossing)

[[kural]]
alan = "alt"
kosul = ">"
deger = 120.0
seviye = "warning"
mesaj = "Legal altitude limit (120 m) exceeded"
sadece_havada = false
tekrar_sn = 60

[[kural]]
alan = "satellites"
kosul = "<"
deger = 8.0
seviye = "warning"
mesaj = "Low satellite count"
sadece_havada = true
tekrar_sn = 60

[[kural]]
alan = "battery_percent"
kosul = "<"
deger = 25.0
seviye = "warning"
mesaj = "Low battery percentage"
sadece_havada = true
tekrar_sn = 60

[[kural]]
alan = "hdop"
kosul = ">"
deger = 2.0
seviye = "info"
mesaj = "High GPS HDOP"
sadece_havada = true
tekrar_sn = 60

[[kural]]
alan = "dist_home_m"
kosul = ">"
deger = 500.0
seviye = "info"
mesaj = "Far from home point"
sadece_havada = true
tekrar_sn = 60
"#
        .to_string()
    } else {
        r#"# LunarUAV Özel Uyarı Kuralları
# Her [[kural]] bloğu bir eşik kuralı tanımlar:
#   alan          : telemetri alanı (alt, alt_msl, dist_home_m, groundspeed, climb,
#                   satellites, hdop, battery_percent, battery_voltage, battery_current,
#                   ekf_variance_max)
#   kosul         : karşılaştırma operatörü (">", ">=", "<", "<=")
#   deger         : sayısal eşik değeri
#   seviye        : bildirim seviyesi ("info", "warning", "error")
#   mesaj         : tetiklendiğinde gösterilecek metin (sonuna güncel değer eklenir)
#   sadece_havada : true = yalnızca araç arm'lıyken kontrol et; false = her zaman
#   tekrar_sn     : koşul sürdükçe tekrar süresi (sn); 0 = yalnızca geçişte bir kez

[[kural]]
alan = "alt"
kosul = ">"
deger = 120.0
seviye = "warning"
mesaj = "Yasal irtifa sınırı (120 m) aşıldı"
sadece_havada = false
tekrar_sn = 60

[[kural]]
alan = "satellites"
kosul = "<"
deger = 8.0
seviye = "warning"
mesaj = "Uydu sayısı düşük"
sadece_havada = true
tekrar_sn = 60

[[kural]]
alan = "battery_percent"
kosul = "<"
deger = 25.0
seviye = "warning"
mesaj = "Batarya yüzdesi düşük"
sadece_havada = true
tekrar_sn = 60

[[kural]]
alan = "hdop"
kosul = ">"
deger = 2.0
seviye = "info"
mesaj = "GPS HDOP yüksek"
sadece_havada = true
tekrar_sn = 60

[[kural]]
alan = "dist_home_m"
kosul = ">"
deger = 500.0
seviye = "info"
mesaj = "Ev noktasından uzaklaşıldı"
sadece_havada = true
tekrar_sn = 60
"#
        .to_string()
    }
}

pub fn parse_rules_toml(content: &str, en: bool) -> Result<ParsedRules, String> {
    let parsed: RulesTomlFile = toml::from_str(content).map_err(|e| {
        if en {
            format!("Failed to parse kurallar.toml: {e}")
        } else {
            format!("kurallar.toml ayrıştırılamadı: {e}")
        }
    })?;

    let mut rules = Vec::new();
    let mut rule_errors = Vec::new();

    for (idx, raw) in parsed.kural.into_iter().enumerate() {
        let Some(alan) = RuleField::parse(&raw.alan) else {
            rule_errors.push(if en {
                format!("Rule #{idx}: unknown alan '{}'", raw.alan)
            } else {
                format!("Kural #{idx}: geçersiz alan '{}'", raw.alan)
            });
            continue;
        };
        let Some(kosul) = RuleOp::parse(&raw.kosul) else {
            rule_errors.push(if en {
                format!("Rule #{idx}: unknown kosul '{}'", raw.kosul)
            } else {
                format!("Kural #{idx}: geçersiz koşul '{}'", raw.kosul)
            });
            continue;
        };
        let Some(seviye) = RuleLevel::parse(&raw.seviye) else {
            rule_errors.push(if en {
                format!("Rule #{idx}: unknown seviye '{}'", raw.seviye)
            } else {
                format!("Kural #{idx}: geçersiz seviye '{}'", raw.seviye)
            });
            continue;
        };
        if !raw.deger.is_finite() {
            rule_errors.push(if en {
                format!("Rule #{idx}: invalid threshold value")
            } else {
                format!("Kural #{idx}: geçersiz eşik değeri")
            });
            continue;
        }
        rules.push(AlertRule {
            alan,
            kosul,
            deger: raw.deger,
            seviye,
            mesaj: raw.mesaj,
            sadece_havada: raw.sadece_havada,
            tekrar_sn: raw.tekrar_sn,
        });
    }

    Ok(ParsedRules { rules, rule_errors })
}

/// Serializes `rules` into a valid `kurallar.toml` document with a short header comment
/// and one `[[kural]]` block per rule using the exact keys parsed by [`parse_rules_toml`].
pub fn rules_to_toml(rules: &[AlertRule], en: bool) -> String {
    let mut out = if en {
        String::from(
            "# LunarUAV Custom Alert Rules\n\
             # Edited in GCS (changes reload automatically)\n",
        )
    } else {
        String::from(
            "# LunarUAV Özel Uyarı Kuralları\n\
             # GCS üzerinden düzenlendi (değişiklikler otomatik yüklenir)\n",
        )
    };

    for rule in rules {
        let val = if rule.deger.is_finite() {
            rule.deger
        } else {
            0.0
        };
        let deger_str = toml::Value::Float(val).to_string();
        let mesaj_str = toml::Value::String(rule.mesaj.clone()).to_string();
        out.push('\n');
        out.push_str("[[kural]]\n");
        out.push_str(&format!("alan = \"{}\"\n", rule.alan.as_str()));
        out.push_str(&format!("kosul = \"{}\"\n", rule.kosul.as_str()));
        out.push_str(&format!("deger = {deger_str}\n"));
        out.push_str(&format!("seviye = \"{}\"\n", rule.seviye.as_str()));
        out.push_str(&format!("mesaj = {mesaj_str}\n"));
        out.push_str(&format!("sadece_havada = {}\n", rule.sadece_havada));
        out.push_str(&format!("tekrar_sn = {}\n", rule.tekrar_sn));
    }

    out
}

#[derive(Debug, Clone, Default)]
struct RuleRuntimeState {
    active: bool,
    false_streak: u8,
    last_fired_ms: Option<u64>,
}

/// Pure alert-rule evaluator with rising-edge trigger, repeat interval, and 2-sample debounce.
#[derive(Debug, Clone, Default)]
pub struct AlertEngine {
    rules: Vec<AlertRule>,
    states: Vec<RuleRuntimeState>,
}

impl AlertEngine {
    pub fn new(rules: Vec<AlertRule>) -> Self {
        let len = rules.len();
        Self {
            rules,
            states: vec![RuleRuntimeState::default(); len],
        }
    }

    pub fn rules(&self) -> &[AlertRule] {
        &self.rules
    }

    pub fn set_rules(&mut self, rules: Vec<AlertRule>) {
        let len = rules.len();
        self.rules = rules;
        self.states = vec![RuleRuntimeState::default(); len];
    }

    pub fn evaluate(&mut self, tel: &Telemetry, now_ms: u64) -> Vec<AlertNotification> {
        let mut out = Vec::new();
        for (rule, state) in self.rules.iter().zip(self.states.iter_mut()) {
            let outcome: Option<(bool, Option<f64>)> = if rule.sadece_havada {
                match tel.armed {
                    Some(false) => Some((false, None)),
                    None => None,
                    Some(true) => rule
                        .alan
                        .extract(tel)
                        .map(|v| (rule.kosul.eval(v, rule.deger), Some(v))),
                }
            } else {
                rule.alan
                    .extract(tel)
                    .map(|v| (rule.kosul.eval(v, rule.deger), Some(v)))
            };

            let Some((matched, val_opt)) = outcome else {
                // Unknown value (null): neither true nor false; does not re-arm.
                continue;
            };

            if !matched {
                state.false_streak = state.false_streak.saturating_add(1);
                if state.active && state.false_streak >= 2 {
                    state.active = false;
                    state.last_fired_ms = None;
                }
                continue;
            }

            state.false_streak = 0;
            let val = val_opt.unwrap_or(0.0);

            if !state.active {
                state.active = true;
                state.last_fired_ms = Some(now_ms);
                out.push(AlertNotification {
                    level: rule.seviye.as_str(),
                    text: clamp_notify_text(&format!("{} ({val:.1})", rule.mesaj)),
                });
            } else if rule.tekrar_sn > 0 {
                let interval_ms = rule.tekrar_sn.saturating_mul(1000);
                let due = state
                    .last_fired_ms
                    .is_none_or(|prev| now_ms.saturating_sub(prev) >= interval_ms);
                if due {
                    state.last_fired_ms = Some(now_ms);
                    out.push(AlertNotification {
                        level: rule.seviye.as_str(),
                        text: clamp_notify_text(&format!("{} ({val:.1})", rule.mesaj)),
                    });
                }
            }
        }
        out
    }
}

/// Plugin runtime wrapper for `uyari-kurallari`.
pub struct AlertRulesPlugin {
    en: bool,
    rules_path: Option<PathBuf>,
    engine: AlertEngine,
    last_modified: Option<SystemTime>,
    last_check_ms: u64,
    pending_errors: Vec<String>,
}

impl Default for AlertRulesPlugin {
    fn default() -> Self {
        Self::new()
    }
}

impl AlertRulesPlugin {
    pub fn new() -> Self {
        Self {
            en: false,
            rules_path: None,
            engine: AlertEngine::default(),
            last_modified: None,
            last_check_ms: 0,
            pending_errors: Vec::new(),
        }
    }

    fn load_or_create_rules(&mut self, path: &Path) -> Vec<String> {
        let mut errors = Vec::new();
        match std::fs::read_to_string(path) {
            Ok(content) => {
                self.last_modified = std::fs::metadata(path).and_then(|m| m.modified()).ok();
                match parse_rules_toml(&content, self.en) {
                    Ok(parsed) => {
                        self.engine.set_rules(parsed.rules);
                        errors.extend(parsed.rule_errors);
                    }
                    Err(e) => {
                        self.engine.set_rules(Vec::new());
                        errors.push(e);
                    }
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let default_toml = default_rules_toml(self.en);
                let write_res = (|| -> std::io::Result<()> {
                    if let Some(parent) = path.parent() {
                        std::fs::create_dir_all(parent)?;
                    }
                    std::fs::write(path, default_toml.as_bytes())
                })();
                if let Err(we) = write_res {
                    errors.push(if self.en {
                        format!(
                            "Could not write default kurallar.toml ({}): {we}",
                            path.display()
                        )
                    } else {
                        format!(
                            "Varsayılan kurallar.toml yazılamadı ({}): {we}",
                            path.display()
                        )
                    });
                } else {
                    self.last_modified = std::fs::metadata(path).and_then(|m| m.modified()).ok();
                }
                if let Ok(parsed) = parse_rules_toml(&default_toml, self.en) {
                    self.engine.set_rules(parsed.rules);
                }
            }
            Err(e) => {
                self.engine.set_rules(Vec::new());
                errors.push(if self.en {
                    format!("Could not read kurallar.toml ({}): {e}", path.display())
                } else {
                    format!("kurallar.toml okunamadı ({}): {e}", path.display())
                });
            }
        }
        errors
    }

    fn maybe_reload(&mut self, now_ms: u64, host: &HostHandle) {
        if now_ms.saturating_sub(self.last_check_ms) < RELOAD_CHECK_INTERVAL_MS {
            return;
        }
        self.last_check_ms = now_ms;
        let Some(path) = self.rules_path.clone() else {
            return;
        };
        let Ok(meta) = std::fs::metadata(&path) else {
            return;
        };
        let Ok(mtime) = meta.modified() else {
            return;
        };
        if self.last_modified == Some(mtime) {
            return;
        }
        let errors = self.load_or_create_rules(&path);
        for err in errors {
            host.log(&err);
            host.notify_ui("error", clamp_notify_text(&err));
        }
    }
}

impl Plugin for AlertRulesPlugin {
    fn initialize(&mut self, ctx: &InitContext) -> Result<InitResult, String> {
        self.en = ctx.is_english();
        self.rules_path = ctx.data_dir.as_ref().map(|d| d.join("kurallar.toml"));
        self.last_check_ms = now_unix_ms();

        if let Some(path) = self.rules_path.clone() {
            let errs = self.load_or_create_rules(&path);
            self.pending_errors.extend(errs);
        } else {
            if let Ok(parsed) = parse_rules_toml(&default_rules_toml(self.en), self.en) {
                self.engine.set_rules(parsed.rules);
            }
            self.pending_errors.push(
                t(
                    self.en,
                    "Veri klasörü yok; kurallar.toml okunamadı, varsayılan kurallar kullanılıyor",
                    "Data folder missing; could not access kurallar.toml, using default rules",
                )
                .to_string(),
            );
        }

        Ok(InitResult::new().provides(vec!["alert-rules".to_string()]))
    }

    fn start(&mut self, host: &HostHandle) {
        for err in self.pending_errors.drain(..) {
            host.log(&err);
            host.notify_ui("error", clamp_notify_text(&err));
        }
        if let Err((code, msg)) = subscribe_telemetry(host, 2.0) {
            let err = if self.en {
                format!("Telemetry subscription failed ({code}): {msg}")
            } else {
                format!("Telemetri aboneliği başarısız ({code}): {msg}")
            };
            host.log(&err);
            host.notify_ui("error", clamp_notify_text(&err));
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
        self.maybe_reload(now_ms, host);
        for notif in self.engine.evaluate(&tel, now_ms) {
            host.notify_ui(notif.level, notif.text);
        }
    }

    fn on_request(
        &mut self,
        method: &str,
        _params: &Value,
        _host: &HostHandle,
    ) -> Result<Value, (i64, String)> {
        match method {
            "kurallar.listele" => serde_json::to_value(self.engine.rules())
                .map_err(|e| (lunar_plugin_sdk::INTERNAL_ERROR, e.to_string())),
            _ => Err((METHOD_NOT_FOUND, format!("method not found: {method}"))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_rules_parse_in_both_languages() {
        for en in [false, true] {
            let parsed = parse_rules_toml(&default_rules_toml(en), en).expect("valid defaults");
            assert_eq!(parsed.rules.len(), 5);
            assert!(parsed.rule_errors.is_empty());
        }
    }

    #[test]
    fn test_bad_toml_and_bad_rule_index_reporting() {
        let err = parse_rules_toml("[[kural]\nbroken", false).expect_err("must fail");
        assert!(err.contains("kurallar.toml"), "{err}");

        let mixed = r#"
[[kural]]
alan = "alt"
kosul = ">"
deger = 120.0
seviye = "warning"
mesaj = "OK"

[[kural]]
alan = "bilinmeyen_alan"
kosul = ">"
deger = 10.0
seviye = "warning"
mesaj = "Bad"

[[kural]]
alan = "hdop"
kosul = "=="
deger = 2.0
seviye = "info"
mesaj = "Bad op"

[[kural]]
alan = "hdop"
kosul = ">"
deger = 2.0
seviye = "critical"
mesaj = "Bad level"
"#;
        let parsed = parse_rules_toml(mixed, false).expect("outer toml valid");
        assert_eq!(parsed.rules.len(), 1);
        assert_eq!(parsed.rule_errors.len(), 3);
        assert!(parsed.rule_errors[0].contains("#1"));
        assert!(parsed.rule_errors[1].contains("#2"));
        assert!(parsed.rule_errors[2].contains("#3"));
    }

    #[test]
    fn test_rising_edge_repeat_debounce_and_null_handling() {
        let rule = AlertRule {
            alan: RuleField::Alt,
            kosul: RuleOp::Gt,
            deger: 120.0,
            seviye: RuleLevel::Warning,
            mesaj: "Yasal irtifa sınırı (120 m) aşıldı".to_string(),
            sadece_havada: false,
            tekrar_sn: 60,
        };
        let mut engine = AlertEngine::new(vec![rule]);

        let tel_alt = |alt: Option<f32>| Telemetry {
            alt,
            ..Default::default()
        };

        // False -> nothing
        assert!(engine.evaluate(&tel_alt(Some(100.0)), 0).is_empty());

        // Rising edge -> fires
        let n1 = engine.evaluate(&tel_alt(Some(125.4)), 1_000);
        assert_eq!(n1.len(), 1);
        assert_eq!(n1[0].level, "warning");
        assert_eq!(n1[0].text, "Yasal irtifa sınırı (120 m) aşıldı (125.4)");

        // Still true at +30 s -> no repeat yet
        assert!(engine.evaluate(&tel_alt(Some(130.0)), 31_000).is_empty());

        // Still true at +60 s -> repeats
        let n2 = engine.evaluate(&tel_alt(Some(131.2)), 61_000);
        assert_eq!(n2.len(), 1);
        assert_eq!(n2[0].text, "Yasal irtifa sınırı (120 m) aşıldı (131.2)");

        // 1 false sample -> NOT re-armed yet (debounce needs 2 consecutive false)
        assert!(engine.evaluate(&tel_alt(Some(110.0)), 62_000).is_empty());

        // Null sample -> must NOT re-arm!
        assert!(engine.evaluate(&tel_alt(None), 63_000).is_empty());

        // True again at +64 s (only 3 s after last repeat, not re-armed) -> must NOT fire!
        assert!(engine.evaluate(&tel_alt(Some(122.0)), 64_000).is_empty());

        // Now 2 consecutive false samples -> re-arms!
        assert!(engine.evaluate(&tel_alt(Some(115.0)), 65_000).is_empty());
        assert!(engine.evaluate(&tel_alt(Some(115.0)), 66_000).is_empty());

        // Next true -> rising edge fires immediately even though < 60 s!
        let n3 = engine.evaluate(&tel_alt(Some(121.0)), 67_000);
        assert_eq!(n3.len(), 1);
        assert_eq!(n3[0].text, "Yasal irtifa sınırı (120 m) aşıldı (121.0)");
    }

    #[test]
    fn test_sadece_havada_and_zero_repeat() {
        let rule = AlertRule {
            alan: RuleField::Satellites,
            kosul: RuleOp::Lt,
            deger: 8.0,
            seviye: RuleLevel::Warning,
            mesaj: "Low sats".to_string(),
            sadece_havada: true,
            tekrar_sn: 0,
        };
        let mut engine = AlertEngine::new(vec![rule]);

        // Disarmed -> does not fire even if satellites < 8
        let disarmed = Telemetry {
            armed: Some(false),
            satellites: Some(4),
            ..Default::default()
        };
        assert!(engine.evaluate(&disarmed, 0).is_empty());

        // Armed -> fires once
        let armed = Telemetry {
            armed: Some(true),
            satellites: Some(5),
            ..Default::default()
        };
        let n1 = engine.evaluate(&armed, 1_000);
        assert_eq!(n1.len(), 1);
        assert_eq!(n1[0].text, "Low sats (5.0)");

        // tekrar_sn == 0 -> never repeats while true
        assert!(engine.evaluate(&armed, 500_000).is_empty());

        // Disarmed for 2 samples -> re-arms
        assert!(engine.evaluate(&disarmed, 501_000).is_empty());
        assert!(engine.evaluate(&disarmed, 502_000).is_empty());

        // Armed again -> fires again
        let n2 = engine.evaluate(&armed, 503_000);
        assert_eq!(n2.len(), 1);
    }

    #[test]
    fn test_rules_to_toml_round_trip_defaults_and_edge_cases() {
        for en in [false, true] {
            let defaults = parse_rules_toml(&default_rules_toml(en), en).expect("parse defaults");
            let serialized = rules_to_toml(&defaults.rules, en);
            let reparsed = parse_rules_toml(&serialized, en).expect("reparse serialized defaults");
            assert!(reparsed.rule_errors.is_empty());
            assert_eq!(reparsed.rules, defaults.rules);
        }

        let edge_rules = vec![
            AlertRule {
                alan: RuleField::DistHomeM,
                kosul: RuleOp::Ge,
                deger: 0.0,
                seviye: RuleLevel::Error,
                mesaj: "Türkçe karakterler: ğüşıöç ĞÜŞİÖÇ \"tırnak\" \\ ters bölü\nikinci satır"
                    .to_string(),
                sadece_havada: true,
                tekrar_sn: 0,
            },
            AlertRule {
                alan: RuleField::Climb,
                kosul: RuleOp::Le,
                deger: -4.25,
                seviye: RuleLevel::Info,
                mesaj: "Satır 1\r\nSekme\tve 'tek tırnak'".to_string(),
                sadece_havada: false,
                tekrar_sn: 120,
            },
        ];

        for en in [false, true] {
            let serialized = rules_to_toml(&edge_rules, en);
            let reparsed = parse_rules_toml(&serialized, en).expect("reparse edge rules");
            assert!(reparsed.rule_errors.is_empty());
            assert_eq!(reparsed.rules, edge_rules);
        }

        let empty_toml = rules_to_toml(&[], false);
        let empty_parsed = parse_rules_toml(&empty_toml, false).expect("empty rules parse");
        assert!(empty_parsed.rules.is_empty());
        assert!(empty_parsed.rule_errors.is_empty());
    }
}
