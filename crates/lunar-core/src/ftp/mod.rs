//! MAVLink File Transfer Protocol (MAVFTP) client and ArduPilot `@PARAM/param.pck` parser.

pub mod client;
pub mod param_pck;
pub mod protocol;

#[cfg(test)]
mod tests;

pub use client::{FTP_MAX_RETRIES, FTP_REQUEST_TIMEOUT, FtpCancelToken, FtpClient};
pub use param_pck::{
    PARAM_PCK_MAGIC, PARAM_PCK_MAGIC_WITH_DEFAULTS, ParamPck, ParamPckEntry, ParamPckError,
    parse_param_pck,
};
pub use protocol::{
    Entry, EntryKind, FTP_DATA_MAX, FTP_PAYLOAD_SIZE, FtpError, FtpErrorCode, FtpOpcode, FtpPacket,
    FtpProgress, crc32, parse_list_entries,
};
