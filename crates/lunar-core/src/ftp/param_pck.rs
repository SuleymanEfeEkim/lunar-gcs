//! Parser for ArduPilot's packed parameter file (`@PARAM/param.pck`, ArduPilot 4.1+).
//!
//! Format:
//! - 6-byte little-endian header: `magic` (`0x671B` without defaults, `0x671C` with defaults),
//!   `num_params: u16`, `total_params: u16`.
//! - Entries:
//!   - byte 0: `(flags << 4) | ptype` (`ptype` 1=INT8, 2=INT16, 3=INT32, 4=FLOAT; `flags & 1` = has default)
//!   - byte 1: `((name_len - 1) << 4) | common_len`
//!   - `name_len` ASCII suffix bytes appended to `prev_name[..common_len]`
//!   - current value (1, 2, or 4 bytes LE depending on `ptype`)
//!   - optional default value (1, 2, or 4 bytes LE) when `magic == 0x671C` and `(flags & 0x01) != 0`

use crate::params::ParamValue;

/// Magic number for `@PARAM/param.pck` without default values.
pub const PARAM_PCK_MAGIC: u16 = 0x671B;

/// Magic number for `@PARAM/param.pck` with default values (ArduPilot 4.2+).
pub const PARAM_PCK_MAGIC_WITH_DEFAULTS: u16 = 0x671C;

const FLAG_HAS_DEFAULT: u8 = 0x01;
const MAX_PARAM_NAME_LEN: usize = 16;

/// Errors returned when parsing `@PARAM/param.pck`.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ParamPckError {
    #[error("param.pck buffer too short for header")]
    TruncatedHeader,
    #[error("invalid param.pck magic: {0:#06x}")]
    InvalidMagic(u16),
    #[error("unexpected end of param.pck at offset {0}")]
    UnexpectedEof(usize),
    #[error("invalid parameter type {0} at offset {1}")]
    InvalidType(u8, usize),
    #[error("invalid common prefix length {common} (previous name length {prev_len})")]
    InvalidCommonPrefix { common: usize, prev_len: usize },
    #[error("parameter name exceeds 16 bytes (common={common}, suffix={suffix})")]
    NameTooLong { common: usize, suffix: usize },
    #[error("invalid parameter name bytes at offset {0}")]
    InvalidName(usize),
}

/// A single decoded parameter entry from `param.pck`.
#[derive(Debug, Clone, PartialEq)]
pub struct ParamPckEntry {
    pub name: String,
    pub value: f64,
    pub default_value: Option<f64>,
    /// MAVLink `MavParamType` numeric value (`2`=INT8, `4`=INT16, `6`=INT32, `9`=REAL32).
    pub mav_param_type: u8,
    pub index: u16,
}

/// Complete parsed contents of `@PARAM/param.pck`.
#[derive(Debug, Clone, PartialEq)]
pub struct ParamPck {
    pub magic: u16,
    pub num_params: u16,
    pub total_params: u16,
    pub has_defaults: bool,
    pub entries: Vec<ParamPckEntry>,
}

impl ParamPck {
    /// Converts decoded entries into core [`ParamValue`] records.
    pub fn into_param_values(self) -> Vec<ParamValue> {
        self.entries
            .into_iter()
            .map(|e| ParamValue {
                name: e.name,
                value: e.value,
                raw_f32: e.value as f32,
                param_type: e.mav_param_type,
                index: e.index,
            })
            .collect()
    }
}

fn read_u16_le(bytes: &[u8], pos: &mut usize) -> Result<u16, ParamPckError> {
    let slice = bytes
        .get(*pos..*pos + 2)
        .ok_or(ParamPckError::UnexpectedEof(*pos))?;
    *pos += 2;
    Ok(u16::from_le_bytes([slice[0], slice[1]]))
}

fn decode_typed_value(
    ptype: u8,
    bytes: &[u8],
    pos: &mut usize,
) -> Result<(f64, u8), ParamPckError> {
    match ptype {
        // AP_PARAM_INT8 -> MAV_PARAM_TYPE_INT8 (2)
        1 => {
            let b = *bytes.get(*pos).ok_or(ParamPckError::UnexpectedEof(*pos))?;
            *pos += 1;
            Ok((f64::from(b as i8), 2))
        }
        // AP_PARAM_INT16 -> MAV_PARAM_TYPE_INT16 (4)
        2 => {
            let slice = bytes
                .get(*pos..*pos + 2)
                .ok_or(ParamPckError::UnexpectedEof(*pos))?;
            *pos += 2;
            Ok((f64::from(i16::from_le_bytes([slice[0], slice[1]])), 4))
        }
        // AP_PARAM_INT32 -> MAV_PARAM_TYPE_INT32 (6)
        3 => {
            let slice = bytes
                .get(*pos..*pos + 4)
                .ok_or(ParamPckError::UnexpectedEof(*pos))?;
            *pos += 4;
            Ok((
                f64::from(i32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]])),
                6,
            ))
        }
        // AP_PARAM_FLOAT -> MAV_PARAM_TYPE_REAL32 (9)
        4 => {
            let slice = bytes
                .get(*pos..*pos + 4)
                .ok_or(ParamPckError::UnexpectedEof(*pos))?;
            *pos += 4;
            Ok((
                f64::from(f32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]])),
                9,
            ))
        }
        other => Err(ParamPckError::InvalidType(other, *pos)),
    }
}

/// Parses an ArduPilot `@PARAM/param.pck` binary buffer.
pub fn parse_param_pck(bytes: &[u8]) -> Result<ParamPck, ParamPckError> {
    if bytes.len() < 6 {
        return Err(ParamPckError::TruncatedHeader);
    }

    let mut pos = 0usize;
    let magic = read_u16_le(bytes, &mut pos)?;
    let has_defaults = match magic {
        PARAM_PCK_MAGIC => false,
        PARAM_PCK_MAGIC_WITH_DEFAULTS => true,
        other => return Err(ParamPckError::InvalidMagic(other)),
    };

    let num_params = read_u16_le(bytes, &mut pos)?;
    let total_params = read_u16_le(bytes, &mut pos)?;

    let mut entries = Vec::with_capacity(usize::from(num_params));
    let mut prev_name: Vec<u8> = Vec::with_capacity(MAX_PARAM_NAME_LEN);

    while pos < bytes.len() && entries.len() < usize::from(num_params) {
        let entry_offset = pos;
        let type_flags = *bytes.get(pos).ok_or(ParamPckError::UnexpectedEof(pos))?;
        pos += 1;
        // ArduPilot pads with zero bytes so that no entry spans a transfer block;
        // a zero type byte is padding, not an entry.
        if type_flags == 0 {
            continue;
        }

        let ptype = type_flags & 0x0F;
        let flags = (type_flags >> 4) & 0x0F;
        if !(1..=4).contains(&ptype) {
            return Err(ParamPckError::InvalidType(ptype, entry_offset));
        }

        let plen = *bytes.get(pos).ok_or(ParamPckError::UnexpectedEof(pos))?;
        pos += 1;

        let common_len = usize::from(plen & 0x0F);
        let suffix_len = usize::from((plen >> 4) & 0x0F) + 1;

        if common_len > prev_name.len() {
            return Err(ParamPckError::InvalidCommonPrefix {
                common: common_len,
                prev_len: prev_name.len(),
            });
        }
        if common_len + suffix_len > MAX_PARAM_NAME_LEN {
            return Err(ParamPckError::NameTooLong {
                common: common_len,
                suffix: suffix_len,
            });
        }

        let suffix = bytes
            .get(pos..pos + suffix_len)
            .ok_or(ParamPckError::UnexpectedEof(pos))?;
        pos += suffix_len;

        let mut full_name = Vec::with_capacity(common_len + suffix_len);
        full_name.extend_from_slice(&prev_name[..common_len]);
        full_name.extend_from_slice(suffix);

        let name = String::from_utf8(full_name.clone())
            .map_err(|_| ParamPckError::InvalidName(entry_offset))?
            .to_ascii_uppercase();
        if name.is_empty() {
            return Err(ParamPckError::InvalidName(entry_offset));
        }
        prev_name = full_name;

        let (value, mav_param_type) = decode_typed_value(ptype, bytes, &mut pos)?;
        let default_value = if has_defaults && (flags & FLAG_HAS_DEFAULT) != 0 {
            let (def_val, _) = decode_typed_value(ptype, bytes, &mut pos)?;
            Some(def_val)
        } else {
            None
        };

        let index = entries.len() as u16;
        entries.push(ParamPckEntry {
            name,
            value,
            default_value,
            mav_param_type,
            index,
        });
    }

    if entries.len() < usize::from(num_params) {
        return Err(ParamPckError::UnexpectedEof(pos));
    }

    Ok(ParamPck {
        magic,
        num_params,
        total_params,
        has_defaults,
        entries,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn push_entry(
        buf: &mut Vec<u8>,
        ptype: u8,
        flags: u8,
        common_len: u8,
        suffix: &[u8],
        val_bytes: &[u8],
        default_bytes: Option<&[u8]>,
    ) {
        assert!(!suffix.is_empty() && suffix.len() <= 16);
        buf.push((flags << 4) | (ptype & 0x0F));
        buf.push(((suffix.len() as u8 - 1) << 4) | (common_len & 0x0F));
        buf.extend_from_slice(suffix);
        buf.extend_from_slice(val_bytes);
        if let Some(def) = default_bytes {
            buf.extend_from_slice(def);
        }
    }

    #[test]
    fn parse_param_pck_without_defaults_and_all_types() {
        let mut buf = Vec::new();
        buf.extend_from_slice(&PARAM_PCK_MAGIC.to_le_bytes());
        buf.extend_from_slice(&4u16.to_le_bytes());
        buf.extend_from_slice(&4u16.to_le_bytes());

        // 1. ARMING_CHECK (INT32 = 3), value = 1
        push_entry(
            &mut buf,
            3,
            0,
            0,
            b"ARMING_CHECK",
            &1i32.to_le_bytes(),
            None,
        );
        // 2. ARMING_OPTIONS (INT16 = 2), common="ARMING_" (7), suffix="OPTIONS", value = -5
        push_entry(&mut buf, 2, 0, 7, b"OPTIONS", &(-5i16).to_le_bytes(), None);
        // 3. BATT_LOW_VOLT (FLOAT = 4), common=0, value = 10.5
        push_entry(
            &mut buf,
            4,
            0,
            0,
            b"BATT_LOW_VOLT",
            &10.5f32.to_le_bytes(),
            None,
        );
        // 4. BATT_MONITOR (INT8 = 1), common="BATT_" (5), suffix="MONITOR", value = 4
        push_entry(&mut buf, 1, 0, 5, b"MONITOR", &4i8.to_le_bytes(), None);

        let parsed = parse_param_pck(&buf).expect("should parse 0x671B param.pck");
        assert!(!parsed.has_defaults);
        assert_eq!(parsed.num_params, 4);
        assert_eq!(parsed.total_params, 4);
        assert_eq!(parsed.entries.len(), 4);

        assert_eq!(parsed.entries[0].name, "ARMING_CHECK");
        assert_eq!(parsed.entries[0].value, 1.0);
        assert_eq!(parsed.entries[0].mav_param_type, 6);
        assert_eq!(parsed.entries[0].default_value, None);

        assert_eq!(parsed.entries[1].name, "ARMING_OPTIONS");
        assert_eq!(parsed.entries[1].value, -5.0);
        assert_eq!(parsed.entries[1].mav_param_type, 4);

        assert_eq!(parsed.entries[2].name, "BATT_LOW_VOLT");
        assert_eq!(parsed.entries[2].value, 10.5);
        assert_eq!(parsed.entries[2].mav_param_type, 9);

        assert_eq!(parsed.entries[3].name, "BATT_MONITOR");
        assert_eq!(parsed.entries[3].value, 4.0);
        assert_eq!(parsed.entries[3].mav_param_type, 2);
    }

    #[test]
    fn parse_param_pck_skips_zero_padding() {
        let mut buf = Vec::new();
        buf.extend_from_slice(&PARAM_PCK_MAGIC.to_le_bytes());
        buf.extend_from_slice(&2u16.to_le_bytes());
        buf.extend_from_slice(&2u16.to_le_bytes());
        push_entry(
            &mut buf,
            3,
            0,
            0,
            b"ARMING_CHECK",
            &1i32.to_le_bytes(),
            None,
        );
        buf.extend_from_slice(&[0, 0, 0]);
        push_entry(&mut buf, 1, 0, 0, b"BATT_MONITOR", &4i8.to_le_bytes(), None);
        let parsed = parse_param_pck(&buf).expect("padding must be skipped");
        assert_eq!(parsed.entries.len(), 2);
        assert_eq!(parsed.entries[1].value, 4.0);
    }

    #[test]
    fn parse_param_pck_with_defaults_0x671c() {
        let mut buf = Vec::new();
        buf.extend_from_slice(&PARAM_PCK_MAGIC_WITH_DEFAULTS.to_le_bytes());
        buf.extend_from_slice(&2u16.to_le_bytes());
        buf.extend_from_slice(&10u16.to_le_bytes());

        // Entry 0: has default (flags = 1), value = 1200, default = 1500
        push_entry(
            &mut buf,
            4,
            1,
            0,
            b"RTL_ALT",
            &1200.0f32.to_le_bytes(),
            Some(&1500.0f32.to_le_bytes()),
        );
        // Entry 1: no separate default (flags = 0), common="RTL_" (4), suffix="SPEED", value = 500
        push_entry(&mut buf, 2, 0, 4, b"SPEED", &500i16.to_le_bytes(), None);

        let parsed = parse_param_pck(&buf).expect("should parse 0x671C param.pck");
        assert!(parsed.has_defaults);
        assert_eq!(parsed.num_params, 2);
        assert_eq!(parsed.total_params, 10);

        assert_eq!(parsed.entries[0].name, "RTL_ALT");
        assert_eq!(parsed.entries[0].value, 1200.0);
        assert_eq!(parsed.entries[0].default_value, Some(1500.0));

        assert_eq!(parsed.entries[1].name, "RTL_SPEED");
        assert_eq!(parsed.entries[1].value, 500.0);
        assert_eq!(parsed.entries[1].default_value, None);
    }

    #[test]
    fn parse_param_pck_rejects_bad_magic_and_truncated_data() {
        assert_eq!(
            parse_param_pck(&[0x00, 0x01]).unwrap_err(),
            ParamPckError::TruncatedHeader
        );
        assert_eq!(
            parse_param_pck(&[0x12, 0x34, 0, 0, 0, 0]).unwrap_err(),
            ParamPckError::InvalidMagic(0x3412)
        );

        // Claims 1 param, but ends immediately
        let mut buf = Vec::new();
        buf.extend_from_slice(&PARAM_PCK_MAGIC.to_le_bytes());
        buf.extend_from_slice(&1u16.to_le_bytes());
        buf.extend_from_slice(&1u16.to_le_bytes());
        assert!(matches!(
            parse_param_pck(&buf).unwrap_err(),
            ParamPckError::UnexpectedEof(6)
        ));
    }
}
