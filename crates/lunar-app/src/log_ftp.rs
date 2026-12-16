//! MAVFTP-accelerated DataFlash `.BIN` log discovery, download verification, and path helpers.

use std::future::Future;
use std::path::Path;
use std::time::Duration;

use crate::ftp::{Entry, EntryKind};

/// Candidate directories on the vehicle where DataFlash `.BIN` logs may live
/// (Cube SD card `/APM/LOGS`, SITL working dir `logs`, or root `/logs`).
pub const LOG_DIR_CANDIDATES: &[&str] = &["/APM/LOGS", "logs", "/logs"];

/// Result of a completed and size-verified MAVFTP DataFlash log download.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogFtpOutcome {
    pub remote_path: String,
    pub bytes: u64,
    pub elapsed: Duration,
}

/// Errors returned by [`crate::session::Session::spawn_log_download_ftp`].
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LogFtpError {
    #[error(
        "{}",
        lunar_core::lang::pick("Araç MAVFTP desteklemiyor", "Vehicle does not support MAVFTP")
    )]
    NotSupported,
    #[error(
        "{}",
        lunar_core::lang::pick("Log dosyası FTP'de bulunamadı", "Log file not found over FTP")
    )]
    NotFound,
    #[error(
        "{}",
        lunar_core::lang::pick("İndirme iptal edildi", "Download cancelled")
    )]
    Cancelled,
    #[error("{0}")]
    Transfer(String),
    #[error("{}", size_mismatch_msg(*.got, *.want))]
    SizeMismatch { got: u64, want: u64 },
}

impl LogFtpError {
    /// Returns `true` when the UI should automatically fall back to classic `LOG_REQUEST_DATA`.
    pub fn should_fallback(&self) -> bool {
        matches!(
            self,
            Self::NotSupported | Self::NotFound | Self::Transfer(_)
        )
    }
}

fn size_mismatch_msg(got: u64, want: u64) -> String {
    if lunar_core::lang::is_english() {
        format!("Downloaded log size mismatch (got {got} B, expected {want} B)")
    } else {
        format!("İndirilen log boyutu uyuşmuyor (alınan {got} B, beklenen {want} B)")
    }
}

/// Extracts the DataFlash log ID from a filename such as `00000012.BIN` or `12.bin`.
///
/// Rejects directories, `.` / `..`, paths containing separators, non-digit stems,
/// and non-`.bin` extensions.
pub fn log_number_from_name(name: &str) -> Option<u16> {
    if name.is_empty() || name == "." || name == ".." || name.contains('/') || name.contains('\\') {
        return None;
    }
    let (stem, ext) = name.rsplit_once('.')?;
    if !ext.eq_ignore_ascii_case("bin") {
        return None;
    }
    if stem.is_empty() || !stem.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    stem.parse::<u16>().ok()
}

/// Joins a candidate log directory (preserving relative `"logs"` vs rooted `"/APM/LOGS"`)
/// and a filename without altering leading slashes.
pub fn join_log_path(dir: &str, name: &str) -> String {
    let base = dir.trim_end_matches('/');
    let child = name.trim_start_matches('/');
    if base.is_empty() {
        format!("/{child}")
    } else {
        format!("{base}/{child}")
    }
}

/// Searches [`LOG_DIR_CANDIDATES`] in order using `list`.
///
/// The first directory that lists without error and contains a file whose parsed
/// log number equals `id` wins, returning `(full_remote_path, listed_size)`.
pub async fn find_log_path<F, Fut, E>(mut list: F, id: u16) -> Option<(String, u64)>
where
    F: FnMut(&str) -> Fut,
    Fut: Future<Output = Result<Vec<Entry>, E>>,
{
    for &dir in LOG_DIR_CANDIDATES {
        let Ok(entries) = list(dir).await else {
            continue;
        };
        if let Some(entry) = entries
            .into_iter()
            .find(|e| e.kind == EntryKind::File && log_number_from_name(&e.name) == Some(id))
        {
            return Some((join_log_path(dir, &entry.name), entry.size));
        }
    }
    None
}

/// Verifies that the downloaded `.part` file size matches both `listed_size` and
/// (when `expected_size > 0`) `expected_size`, then renames `.part` to `dest_path`.
///
/// On any size mismatch or rename failure, the `.part` file is deleted before
/// returning `Err`.
pub async fn verify_and_finalize_part(
    part_path: &Path,
    dest_path: &Path,
    downloaded_bytes: u64,
    listed_size: u64,
    expected_size: u32,
) -> Result<u64, LogFtpError> {
    let meta = match tokio::fs::metadata(part_path).await {
        Ok(m) => m,
        Err(err) => {
            let _ = tokio::fs::remove_file(part_path).await;
            return Err(LogFtpError::Transfer(io_err_msg(&err)));
        }
    };
    let disk_size = meta.len();

    if disk_size != downloaded_bytes {
        let _ = tokio::fs::remove_file(part_path).await;
        return Err(LogFtpError::SizeMismatch {
            got: disk_size,
            want: downloaded_bytes,
        });
    }

    if disk_size != listed_size {
        let _ = tokio::fs::remove_file(part_path).await;
        return Err(LogFtpError::SizeMismatch {
            got: disk_size,
            want: listed_size,
        });
    }

    if expected_size > 0 && disk_size != u64::from(expected_size) {
        let _ = tokio::fs::remove_file(part_path).await;
        return Err(LogFtpError::SizeMismatch {
            got: disk_size,
            want: u64::from(expected_size),
        });
    }

    if let Err(err) = tokio::fs::rename(part_path, dest_path).await {
        let _ = tokio::fs::remove_file(part_path).await;
        return Err(LogFtpError::Transfer(io_err_msg(&err)));
    }

    Ok(disk_size)
}

fn io_err_msg(err: &std::io::Error) -> String {
    if lunar_core::lang::is_english() {
        format!("Could not save log file: {err}")
    } else {
        format!("Log dosyası kaydedilemedi: {err}")
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn file_entry(name: &str, size: u64) -> Entry {
        Entry {
            name: name.to_string(),
            kind: EntryKind::File,
            size,
        }
    }

    fn dir_entry(name: &str) -> Entry {
        Entry {
            name: name.to_string(),
            kind: EntryKind::Dir,
            size: 0,
        }
    }

    #[test]
    fn test_log_number_from_name() {
        assert_eq!(log_number_from_name("00000012.BIN"), Some(12));
        assert_eq!(log_number_from_name("12.BIN"), Some(12));
        assert_eq!(log_number_from_name("12.bin"), Some(12));
        assert_eq!(log_number_from_name("00000001.Bin"), Some(1));
        assert_eq!(log_number_from_name("65535.BIN"), Some(65535));

        assert_eq!(log_number_from_name("LASTLOG.TXT"), None);
        assert_eq!(log_number_from_name("."), None);
        assert_eq!(log_number_from_name(".."), None);
        assert_eq!(log_number_from_name(""), None);
        assert_eq!(log_number_from_name(".BIN"), None);
        assert_eq!(log_number_from_name("12"), None);
        assert_eq!(log_number_from_name("12.TXT"), None);
        assert_eq!(log_number_from_name("00000012.BIN/"), None);
        assert_eq!(log_number_from_name("/APM/LOGS/00000012.BIN"), None);
        assert_eq!(log_number_from_name("logs\\00000012.BIN"), None);
        assert_eq!(log_number_from_name("+12.BIN"), None);
        assert_eq!(log_number_from_name("-1.BIN"), None);
        assert_eq!(log_number_from_name("12.34.BIN"), None);
        assert_eq!(log_number_from_name("70000.BIN"), None);
    }

    #[tokio::test]
    async fn test_find_log_path_cube_layout() {
        let mut tree: HashMap<&str, Result<Vec<Entry>, &'static str>> = HashMap::new();
        tree.insert(
            "/APM/LOGS",
            Ok(vec![
                file_entry("LASTLOG.TXT", 12),
                dir_entry("00000012.BIN"),
                file_entry("00000011.BIN", 1024),
                file_entry("00000012.BIN", 4096),
            ]),
        );
        // Should stop at /APM/LOGS and not even need logs
        tree.insert("logs", Ok(vec![file_entry("12.BIN", 999)]));

        let found = find_log_path(
            |dir| {
                let res = tree.get(dir).cloned().unwrap_or(Err("not found"));
                async move { res }
            },
            12,
        )
        .await;
        assert_eq!(found, Some(("/APM/LOGS/00000012.BIN".to_string(), 4096)));
    }

    #[tokio::test]
    async fn test_find_log_path_sitl_layout_and_fallback_dir() {
        let mut tree: HashMap<&str, Result<Vec<Entry>, &'static str>> = HashMap::new();
        tree.insert("/APM/LOGS", Err("no entry"));
        tree.insert(
            "logs",
            Ok(vec![
                file_entry("LASTLOG.TXT", 4),
                file_entry("00000003.BIN", 2048),
            ]),
        );

        let found = find_log_path(
            |dir| {
                let res = tree.get(dir).cloned().unwrap_or(Err("not found"));
                async move { res }
            },
            3,
        )
        .await;
        assert_eq!(found, Some(("logs/00000003.BIN".to_string(), 2048)));

        // If `logs` also errors, `/logs` is checked next.
        let mut tree2: HashMap<&str, Result<Vec<Entry>, &'static str>> = HashMap::new();
        tree2.insert("/APM/LOGS", Err("no entry"));
        tree2.insert("logs", Err("no entry"));
        tree2.insert("/logs", Ok(vec![file_entry("00000007.bin", 8192)]));

        let found2 = find_log_path(
            |dir| {
                let res = tree2.get(dir).cloned().unwrap_or(Err("not found"));
                async move { res }
            },
            7,
        )
        .await;
        assert_eq!(found2, Some(("/logs/00000007.bin".to_string(), 8192)));
    }

    #[tokio::test]
    async fn test_find_log_path_missing_and_all_errors() {
        let mut tree: HashMap<&str, Result<Vec<Entry>, &'static str>> = HashMap::new();
        tree.insert("/APM/LOGS", Ok(vec![file_entry("00000001.BIN", 512)]));
        tree.insert("logs", Ok(vec![file_entry("LASTLOG.TXT", 4)]));
        tree.insert("/logs", Err("no entry"));

        let missing = find_log_path(
            |dir| {
                let res = tree.get(dir).cloned().unwrap_or(Err("not found"));
                async move { res }
            },
            99,
        )
        .await;
        assert_eq!(missing, None);

        let all_err = find_log_path(|_| async { Err::<Vec<Entry>, _>("err") }, 1).await;
        assert_eq!(all_err, None);
    }

    fn temp_dir_for(name: &str) -> std::path::PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("lunar_log_ftp_{name}_{nanos}"));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[tokio::test]
    async fn test_verify_and_finalize_part_success_and_mismatch_deletes_part() {
        let dir = temp_dir_for("verify");
        let dest = dir.join("log_12.bin");
        let part = dest.with_extension("part");

        // 1. Listed size mismatch deletes `.part` and leaves no `dest`.
        tokio::fs::write(&part, b"12345").await.unwrap();
        let err = verify_and_finalize_part(&part, &dest, 5, 10, 10)
            .await
            .unwrap_err();
        assert_eq!(err, LogFtpError::SizeMismatch { got: 5, want: 10 });
        assert!(
            !part.exists(),
            ".part must be deleted on listed_size mismatch"
        );
        assert!(!dest.exists(), "dest must not be created on mismatch");

        // 2. LOG_ENTRY expected_size mismatch (> 0) deletes `.part` and leaves no `dest`.
        tokio::fs::write(&part, b"123456").await.unwrap();
        let err = verify_and_finalize_part(&part, &dest, 6, 6, 12)
            .await
            .unwrap_err();
        assert_eq!(err, LogFtpError::SizeMismatch { got: 6, want: 12 });
        assert!(
            !part.exists(),
            ".part must be deleted on expected_size mismatch"
        );
        assert!(!dest.exists());

        // 3. Exact match renames `.part` to `dest`.
        let payload = vec![0xA3, 0x95, 0x80, 0x01, 0x02, 0x03];
        tokio::fs::write(&part, &payload).await.unwrap();
        let final_len = verify_and_finalize_part(&part, &dest, 6, 6, 6)
            .await
            .unwrap();
        assert_eq!(final_len, 6);
        assert!(!part.exists());
        assert_eq!(tokio::fs::read(&dest).await.unwrap(), payload);

        // 4. expected_size == 0 accepts matching listed_size.
        let dest2 = dir.join("log_13.bin");
        let part2 = dest2.with_extension("part");
        tokio::fs::write(&part2, b"abcd").await.unwrap();
        let final_len2 = verify_and_finalize_part(&part2, &dest2, 4, 4, 0)
            .await
            .unwrap();
        assert_eq!(final_len2, 4);
        assert!(!part2.exists());
        assert_eq!(tokio::fs::read(&dest2).await.unwrap(), b"abcd");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
