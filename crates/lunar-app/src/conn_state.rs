//! Connection and signing state contract.

use crate::session::SessionStatus;

/// Visual tone for connection status badges.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Ok,
    Warn,
    Danger,
    Critical,
}

/// Description of the current connection and signing status.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectionState {
    pub tone: Tone,
    pub text: String,
    pub hint: String,
}

/// Computes the connection badge text and tone.
pub fn connection_state(
    status: SessionStatus,
    signing: bool,
    lost_silent_for_s: Option<f32>,
) -> ConnectionState {
    use lunar_core::lang::{is_english, pick};
    match status {
        SessionStatus::Connected => {
            if signing {
                ConnectionState {
                    tone: Tone::Ok,
                    text: pick("Bağlı · imzalı", "Connected · signed").to_string(),
                    hint: pick("MAVLink2 imzalı bağlantı", "MAVLink2 signed connection")
                        .to_string(),
                }
            } else {
                ConnectionState {
                    tone: Tone::Warn,
                    text: pick("Bağlı · korumasız", "Connected · unprotected").to_string(),
                    hint: pick(
                        "İmzasız bağlantı: başka bir GCS araca komut gönderebilir. Ayarlar sayfası, İmza anahtarları bölümü.",
                        "Unsigned connection: another GCS could send commands to the vehicle. Settings page, Signing keys section.",
                    )
                    .to_string(),
                }
            }
        }
        SessionStatus::Lost => ConnectionState {
            tone: Tone::Critical,
            text: match lost_silent_for_s {
                Some(s) => {
                    if is_english() {
                        format!("Connection lost ({:.0} s)", s)
                    } else {
                        format!("Bağlantı koptu ({:.0} s)", s)
                    }
                }
                None => pick("Bağlantı koptu", "Connection lost").to_string(),
            },
            hint: pick(
                "Araçtan heartbeat gelmiyor",
                "No heartbeat received from vehicle",
            )
            .to_string(),
        },
        SessionStatus::Connecting => ConnectionState {
            tone: Tone::Danger,
            text: pick("Bağlanıyor…", "Connecting…").to_string(),
            hint: pick("Bağlantı açılıyor", "Opening connection").to_string(),
        },
        SessionStatus::Waiting => ConnectionState {
            tone: Tone::Danger,
            text: pick("Araç bekleniyor…", "Waiting for vehicle…").to_string(),
            hint: pick(
                "Bağlantı açık, araçtan heartbeat yok",
                "Connection open, no heartbeat from vehicle",
            )
            .to_string(),
        },
        SessionStatus::Idle => ConnectionState {
            tone: Tone::Danger,
            text: pick("Bağlı değil", "Disconnected").to_string(),
            hint: pick("Araç bağlı değil", "No vehicle connected").to_string(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_connected_signed() {
        let cs = connection_state(SessionStatus::Connected, true, None);
        assert_eq!(cs.tone, Tone::Ok);
        assert_eq!(cs.text, "Bağlı · imzalı");
    }

    #[test]
    fn test_connected_unsigned() {
        let cs = connection_state(SessionStatus::Connected, false, None);
        assert_eq!(cs.tone, Tone::Warn);
        assert_eq!(cs.text, "Bağlı · korumasız");
        assert_eq!(
            cs.hint,
            "İmzasız bağlantı: başka bir GCS araca komut gönderebilir. Ayarlar sayfası, İmza anahtarları bölümü."
        );
        assert!(!cs.hint.contains('›'));
    }

    #[test]
    fn test_lost() {
        let cs = connection_state(SessionStatus::Lost, false, Some(5.0));
        assert_eq!(cs.tone, Tone::Critical);
        assert_eq!(cs.text, "Bağlantı koptu (5 s)");

        let cs_no_time = connection_state(SessionStatus::Lost, false, None);
        assert_eq!(cs_no_time.tone, Tone::Critical);
        assert_eq!(cs_no_time.text, "Bağlantı koptu");
    }

    #[test]
    fn test_connecting() {
        let cs = connection_state(SessionStatus::Connecting, false, None);
        assert_eq!(cs.tone, Tone::Danger);
        assert_eq!(cs.text, "Bağlanıyor…");
    }

    #[test]
    fn test_waiting() {
        let cs = connection_state(SessionStatus::Waiting, false, None);
        assert_eq!(cs.tone, Tone::Danger);
        assert_eq!(cs.text, "Araç bekleniyor…");
    }

    #[test]
    fn test_idle() {
        let cs = connection_state(SessionStatus::Idle, false, None);
        assert_eq!(cs.tone, Tone::Danger);
        assert_eq!(cs.text, "Bağlı değil");
    }
}
