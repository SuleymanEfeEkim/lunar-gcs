//! MAVLink File Transfer Protocol (MAVFTP) wire format, opcodes, errors, and CRC32.
//!
//! Specification: <https://mavlink.io/en/services/ftp.html> (message 110 `FILE_TRANSFER_PROTOCOL`).

use std::fmt;

use crate::lang::{is_english, pick};

/// Maximum data bytes carried in a single MAVFTP `FILE_TRANSFER_PROTOCOL` payload.
pub const FTP_DATA_MAX: usize = 239;

/// Total payload size of `FILE_TRANSFER_PROTOCOL` (12-byte header + 239-byte data).
pub const FTP_PAYLOAD_SIZE: usize = 251;

/// MAVFTP opcodes (`payload[3]` and `payload[5]`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum FtpOpcode {
    None = 0,
    TerminateSession = 1,
    ResetSessions = 2,
    ListDirectory = 3,
    OpenFileRO = 4,
    ReadFile = 5,
    CreateFile = 6,
    WriteFile = 7,
    RemoveFile = 8,
    CreateDirectory = 9,
    RemoveDirectory = 10,
    OpenFileWO = 11,
    TruncateFile = 12,
    Rename = 13,
    CalcFileCRC32 = 14,
    BurstReadFile = 15,
    Ack = 128,
    Nak = 129,
}

impl FtpOpcode {
    /// Converts a raw byte into a known [`FtpOpcode`], if valid.
    pub fn from_u8(val: u8) -> Option<Self> {
        match val {
            0 => Some(Self::None),
            1 => Some(Self::TerminateSession),
            2 => Some(Self::ResetSessions),
            3 => Some(Self::ListDirectory),
            4 => Some(Self::OpenFileRO),
            5 => Some(Self::ReadFile),
            6 => Some(Self::CreateFile),
            7 => Some(Self::WriteFile),
            8 => Some(Self::RemoveFile),
            9 => Some(Self::CreateDirectory),
            10 => Some(Self::RemoveDirectory),
            11 => Some(Self::OpenFileWO),
            12 => Some(Self::TruncateFile),
            13 => Some(Self::Rename),
            14 => Some(Self::CalcFileCRC32),
            15 => Some(Self::BurstReadFile),
            128 => Some(Self::Ack),
            129 => Some(Self::Nak),
            _ => None,
        }
    }
}

/// MAVFTP NAK error codes (`data[0]` when `opcode == Nak`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FtpErrorCode {
    None,
    Fail,
    FailErrno,
    InvalidDataSize,
    InvalidSession,
    NoSessionsAvailable,
    Eof,
    UnknownCommand,
    FileExists,
    FileProtected,
    FileNotFound,
    Unknown(u8),
}

impl From<u8> for FtpErrorCode {
    fn from(val: u8) -> Self {
        match val {
            0 => Self::None,
            1 => Self::Fail,
            2 => Self::FailErrno,
            3 => Self::InvalidDataSize,
            4 => Self::InvalidSession,
            5 => Self::NoSessionsAvailable,
            6 => Self::Eof,
            7 => Self::UnknownCommand,
            8 => Self::FileExists,
            9 => Self::FileProtected,
            10 => Self::FileNotFound,
            other => Self::Unknown(other),
        }
    }
}

impl FtpErrorCode {
    /// Converts this error code to its wire `u8` representation.
    pub fn to_u8(self) -> u8 {
        match self {
            Self::None => 0,
            Self::Fail => 1,
            Self::FailErrno => 2,
            Self::InvalidDataSize => 3,
            Self::InvalidSession => 4,
            Self::NoSessionsAvailable => 5,
            Self::Eof => 6,
            Self::UnknownCommand => 7,
            Self::FileExists => 8,
            Self::FileProtected => 9,
            Self::FileNotFound => 10,
            Self::Unknown(v) => v,
        }
    }

    /// Returns a plain-words localized message for a NAK error code.
    pub fn localized_message(self, errno: Option<u8>) -> String {
        match self {
            Self::None => pick("Bilinmeyen FTP yanıtı", "Unknown FTP response").to_string(),
            Self::Fail => pick("İşlem başarısız", "Operation failed").to_string(),
            Self::FailErrno => match errno {
                Some(2) => pick(
                    "Dosya veya klasör bulunamadı",
                    "File or directory not found",
                )
                .to_string(),
                Some(13) => pick(
                    "Erişim reddedildi (korumalı)",
                    "Permission denied (protected)",
                )
                .to_string(),
                Some(17) => pick(
                    "Dosya veya klasör zaten var",
                    "File or directory already exists",
                )
                .to_string(),
                Some(28) => pick("Depolama alanı dolu", "No space left on device").to_string(),
                Some(e) => {
                    if is_english() {
                        format!("Filesystem error (errno {e})")
                    } else {
                        format!("Dosya sistemi hatası (errno {e})")
                    }
                }
                None => pick("Dosya sistemi hatası", "Filesystem error").to_string(),
            },
            Self::InvalidDataSize => pick("Geçersiz veri boyutu", "Invalid data size").to_string(),
            Self::InvalidSession => pick("Geçersiz FTP oturumu", "Invalid FTP session").to_string(),
            Self::NoSessionsAvailable => pick(
                "Kullanılabilir FTP oturumu yok",
                "No FTP sessions available",
            )
            .to_string(),
            Self::Eof => pick("Dosya sonuna ulaşıldı", "End of file reached").to_string(),
            Self::UnknownCommand => pick(
                "Araç bu FTP komutunu desteklemiyor",
                "Vehicle does not support this FTP command",
            )
            .to_string(),
            Self::FileExists => pick(
                "Dosya veya klasör zaten var",
                "File or directory already exists",
            )
            .to_string(),
            Self::FileProtected => {
                pick("Dosya yazmaya karşı korumalı", "File is write-protected").to_string()
            }
            Self::FileNotFound => pick(
                "Dosya veya klasör bulunamadı",
                "File or directory not found",
            )
            .to_string(),
            Self::Unknown(code) => {
                if is_english() {
                    format!("Unknown FTP error (code {code})")
                } else {
                    format!("Bilinmeyen FTP hatası (kod {code})")
                }
            }
        }
    }
}

impl fmt::Display for FtpErrorCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.localized_message(None))
    }
}

/// Decoded 251-byte MAVFTP `FILE_TRANSFER_PROTOCOL` payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FtpPacket {
    pub seq: u16,
    pub session: u8,
    pub opcode: u8,
    pub size: u8,
    pub req_opcode: u8,
    pub burst_complete: u8,
    pub padding: u8,
    pub offset: u32,
    pub data: [u8; FTP_DATA_MAX],
}

impl Default for FtpPacket {
    fn default() -> Self {
        Self {
            seq: 0,
            session: 0,
            opcode: 0,
            size: 0,
            req_opcode: 0,
            burst_complete: 0,
            padding: 0,
            offset: 0,
            data: [0u8; FTP_DATA_MAX],
        }
    }
}

impl FtpPacket {
    /// Builds a request packet with the given opcode, session, offset, and payload bytes.
    pub fn request(seq: u16, session: u8, opcode: FtpOpcode, offset: u32, payload: &[u8]) -> Self {
        let len = payload.len().min(FTP_DATA_MAX);
        let mut data = [0u8; FTP_DATA_MAX];
        data[..len].copy_from_slice(&payload[..len]);
        Self {
            seq,
            session,
            opcode: opcode as u8,
            size: len as u8,
            req_opcode: 0,
            burst_complete: 0,
            padding: 0,
            offset,
            data,
        }
    }

    /// Serializes this packet into the 251-byte wire payload.
    pub fn encode(&self) -> [u8; FTP_PAYLOAD_SIZE] {
        let mut out = [0u8; FTP_PAYLOAD_SIZE];
        out[0..2].copy_from_slice(&self.seq.to_le_bytes());
        out[2] = self.session;
        out[3] = self.opcode;
        out[4] = self.size;
        out[5] = self.req_opcode;
        out[6] = self.burst_complete;
        out[7] = self.padding;
        out[8..12].copy_from_slice(&self.offset.to_le_bytes());
        out[12..FTP_PAYLOAD_SIZE].copy_from_slice(&self.data);
        out
    }

    /// Decodes a 251-byte wire payload into an [`FtpPacket`].
    pub fn decode(payload: &[u8; FTP_PAYLOAD_SIZE]) -> Self {
        let seq = u16::from_le_bytes([payload[0], payload[1]]);
        let offset = u32::from_le_bytes([payload[8], payload[9], payload[10], payload[11]]);
        let mut data = [0u8; FTP_DATA_MAX];
        data.copy_from_slice(&payload[12..FTP_PAYLOAD_SIZE]);
        Self {
            seq,
            session: payload[2],
            opcode: payload[3],
            size: payload[4],
            req_opcode: payload[5],
            burst_complete: payload[6],
            padding: payload[7],
            offset,
            data,
        }
    }

    /// Valid data slice clamped to [`FTP_DATA_MAX`].
    pub fn payload_data(&self) -> &[u8] {
        let len = (self.size as usize).min(FTP_DATA_MAX);
        &self.data[..len]
    }

    /// Extracts `(FtpErrorCode, Option<u8>)` when this packet is a NAK.
    pub fn nak_error(&self) -> (FtpErrorCode, Option<u8>) {
        let d = self.payload_data();
        let code = d
            .first()
            .copied()
            .map(FtpErrorCode::from)
            .unwrap_or(FtpErrorCode::None);
        let errno = if code == FtpErrorCode::FailErrno {
            d.get(1).copied()
        } else {
            None
        };
        (code, errno)
    }
}

/// Directory entry type reported by MAVFTP `ListDirectory`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    File,
    Dir,
    Skip,
}

/// A single entry in a vehicle directory listing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub kind: EntryKind,
    pub size: u64,
}

/// Progress snapshot reported during MAVFTP read/write transfers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FtpProgress {
    pub done_bytes: u64,
    pub total_bytes: Option<u64>,
}

/// Errors returned by [`super::FtpClient`].
#[derive(Debug, thiserror::Error)]
pub enum FtpError {
    #[error("{}", pick("Bağlı araç yok", "No vehicle connected"))]
    NoVehicle,
    #[error("{}", pick("Bağlantı kapandı", "Connection closed"))]
    LinkClosed,
    #[error(
        "{}",
        pick(
            "Araç arm durumundayken dosya yazılamaz veya silinemez",
            "Cannot write or delete files while armed"
        )
    )]
    Armed,
    #[error("{}", pick("FTP isteği zaman aşımına uğradı", "FTP request timed out"))]
    Timeout,
    #[error("{}", pick("İşlem iptal edildi", "Operation cancelled"))]
    Cancelled,
    #[error("{}", .0.localized_message(*.1))]
    Nak(FtpErrorCode, Option<u8>),
    #[error("{}", invalid_path_msg(.0))]
    InvalidPath(String),
    #[error("{}", crc_mismatch_msg(*.expected, *.actual))]
    CrcMismatch { expected: u32, actual: u32 },
    #[error("{}", protocol_err_msg(.0))]
    Protocol(String),
    #[error("{}", pick("Bağlantı hatası", "Link error"))]
    Link(#[from] crate::link::LinkError),
}

fn invalid_path_msg(path: &str) -> String {
    if is_english() {
        format!("Invalid FTP path: {path}")
    } else {
        format!("Geçersiz FTP yolu: {path}")
    }
}

fn crc_mismatch_msg(expected: u32, actual: u32) -> String {
    if is_english() {
        format!("CRC32 mismatch (expected {expected:#010x}, got {actual:#010x})")
    } else {
        format!("CRC32 uyuşmadı (beklenen {expected:#010x}, okunan {actual:#010x})")
    }
}

fn protocol_err_msg(detail: &str) -> String {
    if is_english() {
        format!("Invalid FTP response: {detail}")
    } else {
        format!("Geçersiz FTP yanıtı: {detail}")
    }
}

/// Computes IEEE 802.3 CRC-32 (polynomial `0xEDB88320`, matching ArduPilot `crc_crc32`).
pub fn crc32(data: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            if (crc & 1) != 0 {
                crc = (crc >> 1) ^ 0xEDB8_8320;
            } else {
                crc >>= 1;
            }
        }
    }
    crc ^ 0xFFFF_FFFF
}

/// Parses NUL-delimited MAVFTP `ListDirectory` payload bytes into [`Entry`] items.
/// Returns `(entries, entry_count)` where `entry_count` includes `Skip` entries for offset paging.
pub fn parse_list_entries(payload: &[u8]) -> (Vec<Entry>, usize) {
    let mut entries = Vec::new();
    let mut count = 0usize;

    for raw in payload.split(|&b| b == 0) {
        if raw.is_empty() {
            continue;
        }
        count += 1;
        let kind_byte = raw[0];
        let body = String::from_utf8_lossy(&raw[1..]);
        match kind_byte {
            // "." and ".." still count for the paging offset but are not real entries.
            b'D' if body == "." || body == ".." => {}
            b'D' => {
                entries.push(Entry {
                    name: body.to_string(),
                    kind: EntryKind::Dir,
                    size: 0,
                });
            }
            b'F' => {
                let (name, size) = match body.split_once('\t') {
                    Some((n, sz)) => (n.to_string(), sz.trim().parse::<u64>().unwrap_or(0)),
                    None => (body.to_string(), 0),
                };
                entries.push(Entry {
                    name,
                    kind: EntryKind::File,
                    size,
                });
            }
            b'S' => {
                entries.push(Entry {
                    name: body.to_string(),
                    kind: EntryKind::Skip,
                    size: 0,
                });
            }
            _ => {}
        }
    }

    (entries, count)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packet_encode_decode_roundtrip() {
        let pkt = FtpPacket::request(0x1234, 7, FtpOpcode::ReadFile, 0xABCD_1234, b"/APM/test");
        let wire = pkt.encode();
        let decoded = FtpPacket::decode(&wire);
        assert_eq!(decoded.seq, 0x1234);
        assert_eq!(decoded.session, 7);
        assert_eq!(decoded.opcode, FtpOpcode::ReadFile as u8);
        assert_eq!(decoded.size, 9);
        assert_eq!(decoded.offset, 0xABCD_1234);
        assert_eq!(decoded.payload_data(), b"/APM/test");
    }

    #[test]
    fn crc32_matches_standard_vector() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(crc32(b""), 0x0000_0000);
    }

    #[test]
    fn parse_list_entries_decodes_dirs_files_and_skips() {
        let raw = b"Dlogs\0Fparam.pck\t4096\0S.\0S..\0";
        let (entries, count) = parse_list_entries(raw);
        assert_eq!(count, 4);
        assert_eq!(entries.len(), 4);
        assert_eq!(
            entries[0],
            Entry {
                name: "logs".to_string(),
                kind: EntryKind::Dir,
                size: 0,
            }
        );
        assert_eq!(
            entries[1],
            Entry {
                name: "param.pck".to_string(),
                kind: EntryKind::File,
                size: 4096,
            }
        );
        assert_eq!(entries[2].kind, EntryKind::Skip);
        assert_eq!(entries[3].kind, EntryKind::Skip);
    }

    #[test]
    fn nak_error_messages_are_non_empty_in_both_languages() {
        let codes = [
            FtpErrorCode::Fail,
            FtpErrorCode::FailErrno,
            FtpErrorCode::InvalidDataSize,
            FtpErrorCode::InvalidSession,
            FtpErrorCode::NoSessionsAvailable,
            FtpErrorCode::Eof,
            FtpErrorCode::UnknownCommand,
            FtpErrorCode::FileExists,
            FtpErrorCode::FileProtected,
            FtpErrorCode::FileNotFound,
            FtpErrorCode::Unknown(99),
        ];
        for code in codes {
            let tr = crate::lang::with_language(false, || code.localized_message(Some(13)));
            let en = crate::lang::with_language(true, || code.localized_message(Some(13)));
            assert!(!tr.trim().is_empty());
            assert!(!en.trim().is_empty());
        }
    }
}
