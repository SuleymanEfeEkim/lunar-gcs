//! Cross-platform file dialog wrapper.
//!
//! Desktop uses native OS file dialogs via `rfd`. Android currently has no
//! interactive SAF picker, so exports write to `<lunaruav_home>/exports/` and
//! file-pick actions surface a one-shot toast notice guiding the user there.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

static ANDROID_NOTICE: Mutex<Option<String>> = Mutex::new(None);

/// Returns `<lunaruav_home>/exports`, the Android fallback directory for imports and exports.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub fn exports_dir() -> PathBuf {
    lunar_core::paths::lunaruav_home().join("exports")
}

/// Takes any pending one-shot notice produced when a file picker was requested on Android.
pub fn take_android_notice() -> Option<String> {
    ANDROID_NOTICE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .take()
}

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
fn push_android_notice(msg: String) {
    *ANDROID_NOTICE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(msg);
}

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
fn android_pick_notice(base_exports_dir: &Path) -> String {
    let dir_display = base_exports_dir.display();
    if lunar_core::lang::is_english() {
        format!("File picker is not yet available on Android; place files in {dir_display}")
    } else {
        format!("Android'de dosya seçici henüz yok; dosyaları {dir_display} klasörüne koyun")
    }
}

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
fn android_save_target(base_exports_dir: &Path, default_name: &str) -> Option<PathBuf> {
    if let Err(err) = std::fs::create_dir_all(base_exports_dir) {
        tracing::warn!(%err, dir = %base_exports_dir.display(), "Failed to create Android exports directory");
        return None;
    }
    let clean_name = Path::new(default_name)
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("export.dat");
    Some(base_exports_dir.join(clean_name))
}

#[cfg(not(target_os = "android"))]
fn build_dialog(
    title: &str,
    filters: &[(&str, &[&str])],
    initial_dir: Option<&Path>,
) -> rfd::FileDialog {
    let mut dialog = rfd::FileDialog::new();
    if !title.is_empty() {
        dialog = dialog.set_title(title);
    }
    for &(label, exts) in filters {
        if !exts.is_empty() {
            dialog = dialog.add_filter(label, exts);
        }
    }
    if let Some(dir) = initial_dir
        && dir.is_dir()
    {
        dialog = dialog.set_directory(dir);
    }
    dialog
}

/// Opens a single-file picker dialog on desktop; on Android records a toast notice and returns `None`.
pub fn pick_file(title: &str, filters: &[(&str, &[&str])]) -> Option<PathBuf> {
    pick_file_in(title, filters, None)
}

/// Opens a single-file picker dialog starting in `initial_dir` if it exists.
pub fn pick_file_in(
    title: &str,
    filters: &[(&str, &[&str])],
    initial_dir: Option<&Path>,
) -> Option<PathBuf> {
    #[cfg(not(target_os = "android"))]
    {
        build_dialog(title, filters, initial_dir).pick_file()
    }
    #[cfg(target_os = "android")]
    {
        let _ = (title, filters, initial_dir);
        let dir = exports_dir();
        let _ = std::fs::create_dir_all(&dir);
        push_android_notice(android_pick_notice(&dir));
        None
    }
}

/// Opens a multi-file picker dialog on desktop; on Android records a toast notice and returns empty.
#[allow(dead_code)]
pub fn pick_files(title: &str, filters: &[(&str, &[&str])]) -> Vec<PathBuf> {
    #[cfg(not(target_os = "android"))]
    {
        build_dialog(title, filters, None)
            .pick_files()
            .unwrap_or_default()
    }
    #[cfg(target_os = "android")]
    {
        let _ = (title, filters);
        let dir = exports_dir();
        let _ = std::fs::create_dir_all(&dir);
        push_android_notice(android_pick_notice(&dir));
        Vec::new()
    }
}

/// Opens a folder picker dialog on desktop; on Android records a toast notice and returns `None`.
#[allow(dead_code)]
pub fn pick_folder(title: &str) -> Option<PathBuf> {
    pick_folder_in(title, None)
}

/// Opens a folder picker dialog starting in `initial_dir` if it exists.
pub fn pick_folder_in(title: &str, initial_dir: Option<&Path>) -> Option<PathBuf> {
    #[cfg(not(target_os = "android"))]
    {
        build_dialog(title, &[], initial_dir).pick_folder()
    }
    #[cfg(target_os = "android")]
    {
        let _ = (title, initial_dir);
        let dir = exports_dir();
        let _ = std::fs::create_dir_all(&dir);
        push_android_notice(android_pick_notice(&dir));
        None
    }
}

/// Opens a save-file dialog on desktop; on Android returns `<lunaruav_home>/exports/<default_name>`.
pub fn save_file(title: &str, default_name: &str, filters: &[(&str, &[&str])]) -> Option<PathBuf> {
    #[cfg(not(target_os = "android"))]
    {
        let mut dialog = build_dialog(title, filters, None);
        if !default_name.is_empty() {
            dialog = dialog.set_file_name(default_name);
        }
        dialog.save_file()
    }
    #[cfg(target_os = "android")]
    {
        let _ = (title, filters);
        android_save_target(&exports_dir(), default_name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn android_save_target_creates_exports_dir_and_sanitizes_name() {
        let root = std::env::temp_dir().join(format!(
            "lunaruav_file_dialog_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let exports = root.join("exports");

        let target = android_save_target(&exports, "../nested/mission.plan")
            .expect("should resolve save target");
        assert!(exports.is_dir());
        assert_eq!(target, exports.join("mission.plan"));

        let fallback = android_save_target(&exports, "").expect("empty name falls back");
        assert_eq!(fallback, exports.join("export.dat"));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn android_notice_mentions_exports_path_and_drains_once() {
        let msg = android_pick_notice(Path::new("/data/lunaruav/exports"));
        assert!(msg.contains("/data/lunaruav/exports"));

        push_android_notice(msg.clone());
        assert_eq!(take_android_notice().as_deref(), Some(msg.as_str()));
        assert_eq!(take_android_notice(), None);
    }
}
