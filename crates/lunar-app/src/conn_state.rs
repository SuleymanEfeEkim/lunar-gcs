//! Connection and signing state contract — ported from `ui/src/lib/connectionState.ts`.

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
    match status {
        SessionStatus::Connected => {
            if signing {
                ConnectionState {
                    tone: Tone::Ok,
                    text: "Bağlı · imzalı".to_string(),
                    hint: "MAVLink2 imzalı bağlantı".to_string(),
                }
            } else {
                ConnectionState {
                    tone: Tone::Warn,
                    text: "Bağlı · korumasız".to_string(),
                    hint: "İmzasız bağlantı: başka bir GCS araca komut gönderebilir. Ayarlar sayfası, İmza anahtarları bölümü.".to_string(),
                }
            }
        }
        SessionStatus::Lost => ConnectionState {
            tone: Tone::Critical,
            text: match lost_silent_for_s {
                Some(s) => format!("Bağlantı koptu ({:.0} s)", s),
                None => "Bağlantı koptu".to_string(),
            },
            hint: "Araçtan heartbeat gelmiyor".to_string(),
        },
        SessionStatus::Connecting => ConnectionState {
            tone: Tone::Danger,
            text: "Bağlanıyor…".to_string(),
            hint: "Bağlantı açılıyor".to_string(),
        },
        SessionStatus::Waiting => ConnectionState {
            tone: Tone::Danger,
            text: "Araç bekleniyor…".to_string(),
            hint: "Bağlantı açık, araçtan heartbeat yok".to_string(),
        },
        SessionStatus::Idle => ConnectionState {
            tone: Tone::Danger,
            text: "Bağlı değil".to_string(),
            hint: "Araç bağlı değil".to_string(),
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
