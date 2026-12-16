//! Application-layer MAVFTP helpers, sorting, path utilities, and localized error mapping.

pub use lunar_core::ftp::{
    Entry, EntryKind, FtpCancelToken, FtpError, FtpErrorCode, FtpProgress, crc32,
};

/// Direction of an active MAVFTP file transfer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FtpTransferKind {
    Download,
    Upload,
}

/// Live progress snapshot for an active MAVFTP download or upload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FtpTransferProgress {
    pub kind: FtpTransferKind,
    pub remote_path: String,
    pub done_bytes: u64,
    pub total_bytes: Option<u64>,
}

impl FtpTransferProgress {
    /// Completion percentage in `0.0..=100.0`, if total size is known.
    pub fn pct(&self) -> Option<f32> {
        self.total_bytes.map(|total| {
            if total == 0 {
                100.0
            } else {
                ((self.done_bytes as f64 / total as f64) * 100.0).clamp(0.0, 100.0) as f32
            }
        })
    }
}

/// Result of a MAVFTP upload including post-write CRC32 verification status.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FtpUploadResult {
    pub remote_path: String,
    pub bytes_written: usize,
    pub local_crc32: u32,
    pub remote_crc32: Option<u32>,
    pub crc_verified: bool,
}

/// Filters out `Skip` entries (`.` / `..`) and sorts directories first, then files,
/// both alphabetically (case-insensitive).
pub fn sort_ftp_entries(entries: Vec<Entry>) -> Vec<Entry> {
    let mut out: Vec<Entry> = entries
        .into_iter()
        .filter(|e| e.kind != EntryKind::Skip)
        .collect();
    out.sort_by(|a, b| {
        let rank = |k: EntryKind| match k {
            EntryKind::Dir => 0u8,
            EntryKind::File => 1u8,
            EntryKind::Skip => 2u8,
        };
        rank(a.kind)
            .cmp(&rank(b.kind))
            .then_with(|| {
                a.name
                    .to_ascii_lowercase()
                    .cmp(&b.name.to_ascii_lowercase())
            })
            .then_with(|| a.name.cmp(&b.name))
    });
    out
}

/// Normalizes a MAVFTP path (collapses duplicate `/`, trims trailing `/` except for root `/`).
pub fn normalize_ftp_path(path: &str) -> String {
    let trimmed = path.trim();
    if trimmed.is_empty() || trimmed == "/" {
        return "/".to_string();
    }
    if trimmed.starts_with('@') {
        let mut s = trimmed.trim_end_matches('/').to_string();
        if s.is_empty() {
            s.push('/');
        }
        return s;
    }
    let parts: Vec<&str> = trimmed.split('/').filter(|s| !s.is_empty()).collect();
    if parts.is_empty() {
        "/".to_string()
    } else {
        format!("/{}", parts.join("/"))
    }
}

/// Joins a directory path and child name into a normalized MAVFTP path.
pub fn join_ftp_path(dir: &str, name: &str) -> String {
    let clean_name = name.trim().trim_matches('/');
    if clean_name.is_empty() {
        return normalize_ftp_path(dir);
    }
    let base = normalize_ftp_path(dir);
    if base == "/" {
        format!("/{clean_name}")
    } else {
        format!("{base}/{clean_name}")
    }
}

/// Returns the parent directory of a MAVFTP path (returns `/` at root).
pub fn parent_ftp_path(path: &str) -> String {
    let norm = normalize_ftp_path(path);
    if norm == "/" || norm.starts_with('@') && !norm.contains('/') {
        return "/".to_string();
    }
    match norm.rsplit_once('/') {
        Some(("", _)) | None => "/".to_string(),
        Some((parent, _)) => parent.to_string(),
    }
}

/// Maps an [`FtpError`] into a plain-words message in the active UI language.
pub fn map_ftp_error(err: &FtpError) -> String {
    err.to_string()
}

/// Checks preconditions for read-only FTP operations (`list`, `download`).
pub fn check_ftp_read_allowed(is_connected: bool, has_perm: bool) -> Result<(), String> {
    if !has_perm {
        return Err(lunar_core::lang::pick(
            "Bu işlem için yetkiniz yok",
            "You do not have permission for this action",
        )
        .to_string());
    }
    if !is_connected {
        return Err(lunar_core::lang::pick("Bağlı araç yok", "No vehicle connected").to_string());
    }
    Ok(())
}

/// Checks preconditions for mutating FTP operations (`upload`, `delete`, `mkdir`).
pub fn check_ftp_write_allowed(
    is_connected: bool,
    is_armed: bool,
    has_perm: bool,
) -> Result<(), String> {
    if !has_perm {
        return Err(lunar_core::lang::pick(
            "Bu işlem için yetkiniz yok",
            "You do not have permission for this action",
        )
        .to_string());
    }
    if !is_connected {
        return Err(lunar_core::lang::pick("Bağlı araç yok", "No vehicle connected").to_string());
    }
    if is_armed {
        return Err(lunar_core::lang::pick(
            "Araç arm durumundayken dosya yazılamaz veya silinemez. Önce disarm edin.",
            "Cannot write or delete files while the vehicle is armed. Disarm first.",
        )
        .to_string());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sort_ftp_entries_puts_dirs_first_and_drops_skips() {
        let entries = vec![
            Entry {
                name: ".".to_string(),
                kind: EntryKind::Skip,
                size: 0,
            },
            Entry {
                name: "zeta.lua".to_string(),
                kind: EntryKind::File,
                size: 100,
            },
            Entry {
                name: "scripts".to_string(),
                kind: EntryKind::Dir,
                size: 0,
            },
            Entry {
                name: "Alpha.txt".to_string(),
                kind: EntryKind::File,
                size: 20,
            },
            Entry {
                name: "APM".to_string(),
                kind: EntryKind::Dir,
                size: 0,
            },
        ];

        let sorted = sort_ftp_entries(entries);
        let names: Vec<&str> = sorted.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, vec!["APM", "scripts", "Alpha.txt", "zeta.lua"]);
    }

    #[test]
    fn path_helpers_handle_root_subdirs_and_special_dirs() {
        assert_eq!(normalize_ftp_path(""), "/");
        assert_eq!(normalize_ftp_path("///APM//scripts/"), "/APM/scripts");
        assert_eq!(normalize_ftp_path("@PARAM/"), "@PARAM");
        assert_eq!(join_ftp_path("/", "APM"), "/APM");
        assert_eq!(join_ftp_path("/APM", "scripts"), "/APM/scripts");
        assert_eq!(parent_ftp_path("/APM/scripts"), "/APM");
        assert_eq!(parent_ftp_path("/APM"), "/");
        assert_eq!(parent_ftp_path("/"), "/");
    }

    #[test]
    fn write_guard_refuses_when_armed_or_unauthorized_or_disconnected() {
        assert!(check_ftp_write_allowed(true, false, true).is_ok());
        assert!(check_ftp_write_allowed(false, false, true).is_err());
        assert!(check_ftp_write_allowed(true, true, true).is_err());
        assert!(check_ftp_write_allowed(true, false, false).is_err());
    }
}
