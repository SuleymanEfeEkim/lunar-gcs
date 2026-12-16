//! Canonical data directory resolution for Lunar GCS across desktop and Android.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

static HOME_OVERRIDE: OnceLock<PathBuf> = OnceLock::new();

/// Sets the base data directory override once at startup (for example on Android).
///
/// Subsequent calls are ignored and return `false`.
pub fn set_home_override(path: PathBuf) -> bool {
    set_override_in(&HOME_OVERRIDE, path)
}

/// Returns the root LunarUAV data directory (`<home>/.lunaruav` on desktop, or the
/// startup override when configured). Never panics.
pub fn lunaruav_home() -> PathBuf {
    let base = directories::BaseDirs::new()
        .map(|b| b.home_dir().to_path_buf())
        .or_else(|| std::env::var_os("USERPROFILE").map(PathBuf::from))
        .or_else(|| std::env::var_os("HOME").map(PathBuf::from));
    resolve_home(HOME_OVERRIDE.get().map(PathBuf::as_path), base.as_deref())
}

fn set_override_in(cell: &OnceLock<PathBuf>, path: PathBuf) -> bool {
    cell.set(path).is_ok()
}

fn resolve_home(override_path: Option<&Path>, base_home: Option<&Path>) -> PathBuf {
    if let Some(ov) = override_path {
        return ov.to_path_buf();
    }
    match base_home {
        Some(home) => home.join(".lunaruav"),
        None => PathBuf::from("./.lunaruav"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_home_prefers_override_then_base_then_fallback() {
        let ov = Path::new("/data/user/0/org.lunaruav.gcs/files/lunaruav");
        let base = Path::new("/home/pilot");

        assert_eq!(resolve_home(Some(ov), Some(base)), ov);
        assert_eq!(resolve_home(Some(ov), None), ov);
        assert_eq!(
            resolve_home(None, Some(base)),
            PathBuf::from("/home/pilot/.lunaruav")
        );
        assert_eq!(resolve_home(None, None), PathBuf::from("./.lunaruav"));
    }

    #[test]
    fn set_override_ignores_second_call() {
        let cell = OnceLock::new();
        let first = PathBuf::from("/first/lunaruav");
        let second = PathBuf::from("/second/lunaruav");

        assert!(set_override_in(&cell, first.clone()));
        assert!(!set_override_in(&cell, second));
        assert_eq!(cell.get().map(PathBuf::as_path), Some(first.as_path()));
        assert_eq!(
            resolve_home(cell.get().map(PathBuf::as_path), Some(Path::new("/home/u"))),
            first
        );
    }

    #[test]
    fn lunaruav_home_returns_lunaruav_leaf_when_unoverridden() {
        let path = lunaruav_home();
        assert_eq!(
            path.file_name().and_then(|s| s.to_str()),
            Some(".lunaruav"),
            "unexpected path: {}",
            path.display()
        );
    }
}
