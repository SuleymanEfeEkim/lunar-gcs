//! Process-wide language for user-visible messages produced below the UI layer.
//!
//! The GUI owns the language setting and mirrors it here (`set_english`) whenever it changes, so
//! errors and status texts built in `lunar-core` / `lunar-app` / plugins come out in the language
//! the user picked. Messages are rendered at the moment they are created.

use std::sync::atomic::{AtomicBool, Ordering};

static ENGLISH: AtomicBool = AtomicBool::new(false);

/// Selects English (`true`) or Turkish (`false`) for backend messages.
pub fn set_english(english: bool) {
    ENGLISH.store(english, Ordering::Relaxed);
}

/// Returns true when backend messages should be English.
pub fn is_english() -> bool {
    ENGLISH.load(Ordering::Relaxed)
}

/// Picks the Turkish or English variant of a message for the current language.
pub fn pick<'a>(tr: &'a str, en: &'a str) -> &'a str {
    if is_english() { en } else { tr }
}

/// Describes an OS I/O error in the current language.
///
/// `std::io::Error`'s own text comes from the operating system in the *system* locale (for
/// example Turkish Windows messages inside an English UI), so common kinds are replaced by our own
/// wording; the OS error code is kept for support.
pub fn describe_io_error(err: &std::io::Error) -> String {
    use std::io::ErrorKind as K;
    let text = match err.kind() {
        K::ConnectionRefused => pick(
            "Bağlantı reddedildi; hedef adreste dinleyen bir program yok",
            "Connection refused; nothing is listening at the target address",
        ),
        K::ConnectionReset | K::ConnectionAborted => pick(
            "Bağlantı karşı taraf tarafından kapatıldı",
            "The connection was closed by the other side",
        ),
        K::TimedOut => pick("Bağlantı zaman aşımına uğradı", "The connection timed out"),
        K::AddrInUse => pick(
            "Bu port başka bir program tarafından kullanılıyor",
            "This port is already used by another program",
        ),
        K::AddrNotAvailable => pick(
            "Bu adres bu bilgisayarda kullanılamıyor",
            "This address is not available on this computer",
        ),
        K::NotFound => pick("Aygıt veya dosya bulunamadı", "Device or file not found"),
        K::PermissionDenied => pick(
            "Erişim reddedildi (port başka bir programda açık olabilir)",
            "Access denied (the port may be open in another program)",
        ),
        K::HostUnreachable | K::NetworkUnreachable => pick(
            "Hedefe ağ üzerinden ulaşılamıyor",
            "The target cannot be reached over the network",
        ),
        K::NetworkDown => pick("Ağ bağlantısı yok", "The network is down"),
        K::BrokenPipe | K::UnexpectedEof => pick("Bağlantı koptu", "The connection was lost"),
        K::InvalidInput => pick("Geçersiz adres veya ayar", "Invalid address or setting"),
        _ => return err.to_string(),
    };
    match err.raw_os_error() {
        Some(code) => format!("{text} (os error {code})"),
        None => text.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn io_errors_use_our_wording_in_both_languages() {
        let err = std::io::Error::from_raw_os_error(if cfg!(windows) { 10061 } else { 111 });
        assert_eq!(err.kind(), std::io::ErrorKind::ConnectionRefused);

        set_english(true);
        let en = describe_io_error(&err);
        set_english(false);
        let tr = describe_io_error(&err);

        assert!(en.starts_with("Connection refused"), "{en}");
        assert!(tr.starts_with("Bağlantı reddedildi"), "{tr}");
        assert!(en.contains("(os error"), "{en}");
    }
}
