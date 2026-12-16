//! ArduPilot DataFlash `.bin` log parser.
//!
//! Parses binary DataFlash logs (`0xA3 0x95 <type>`) into compact per-message columnar tables
//! suitable for interactive charting. Resilient to truncated tails and corrupted byte runs.

use std::collections::HashMap;

use crate::lang::pick;
use crate::vehicle::copter_mode_name;

const HEADER_B0: u8 = 0xA3;
const HEADER_B1: u8 = 0x95;
const MSG_TYPE_FMT: u8 = 128;
const FMT_TOTAL_LEN: usize = 89; // 3-byte header + Type(1) + Length(1) + Name(4) + Format(16) + Columns(64)

/// Errors returned while parsing an ArduPilot DataFlash `.bin` log.
#[derive(Debug, thiserror::Error)]
pub enum DfError {
    #[error("{}", pick("Log dosyası boş", "Log file is empty"))]
    Empty,
    #[error(
        "{}",
        pick(
            "Geçerli DataFlash kaydı bulunamadı (FMT başlığı eksik)",
            "No valid DataFlash records found (missing FMT header)"
        )
    )]
    NoMessages,
}

/// Time-series data extracted from a DataFlash message column.
#[derive(Debug, Clone, PartialEq)]
pub struct DfSeries {
    pub t_s: Vec<f64>,
    pub v: Vec<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FieldKind {
    I16Array32, // 'a' - 64 bytes
    I8,         // 'b' - 1 byte
    U8,         // 'B' - 1 byte
    I16,        // 'h' - 2 bytes
    U16,        // 'H' - 2 bytes
    I32,        // 'i' - 4 bytes
    U32,        // 'I' - 4 bytes
    F32,        // 'f' - 4 bytes
    F64,        // 'd' - 8 bytes
    Char4,      // 'n' - 4 bytes
    Char16,     // 'N' - 16 bytes
    Char64,     // 'Z' - 64 bytes
    CentiI16,   // 'c' - 2 bytes * 0.01
    CentiU16,   // 'C' - 2 bytes * 0.01
    CentiI32,   // 'e' - 4 bytes * 0.01
    CentiU32,   // 'E' - 4 bytes * 0.01
    LatLonI32,  // 'L' - 4 bytes * 1e-7
    FlightMode, // 'M' - 1 byte u8
    I64,        // 'q' - 8 bytes
    U64,        // 'Q' - 8 bytes
}

impl FieldKind {
    fn from_char(ch: char) -> Option<Self> {
        match ch {
            'a' => Some(Self::I16Array32),
            'b' => Some(Self::I8),
            'B' => Some(Self::U8),
            'h' => Some(Self::I16),
            'H' => Some(Self::U16),
            'i' => Some(Self::I32),
            'I' => Some(Self::U32),
            'f' => Some(Self::F32),
            'd' => Some(Self::F64),
            'n' => Some(Self::Char4),
            'N' => Some(Self::Char16),
            'Z' => Some(Self::Char64),
            'c' => Some(Self::CentiI16),
            'C' => Some(Self::CentiU16),
            'e' => Some(Self::CentiI32),
            'E' => Some(Self::CentiU32),
            'L' => Some(Self::LatLonI32),
            'M' => Some(Self::FlightMode),
            'q' => Some(Self::I64),
            'Q' => Some(Self::U64),
            _ => None,
        }
    }

    const fn byte_len(self) -> usize {
        match self {
            Self::I8 | Self::U8 | Self::FlightMode => 1,
            Self::I16 | Self::U16 | Self::CentiI16 | Self::CentiU16 => 2,
            Self::I32
            | Self::U32
            | Self::F32
            | Self::Char4
            | Self::CentiI32
            | Self::CentiU32
            | Self::LatLonI32 => 4,
            Self::F64 | Self::I64 | Self::U64 => 8,
            Self::Char16 => 16,
            Self::I16Array32 | Self::Char64 => 64,
        }
    }

    const fn is_scalar_numeric(self) -> bool {
        !matches!(
            self,
            Self::I16Array32 | Self::Char4 | Self::Char16 | Self::Char64
        )
    }

    const fn is_integer(self) -> bool {
        matches!(
            self,
            Self::I8
                | Self::U8
                | Self::I16
                | Self::U16
                | Self::I32
                | Self::U32
                | Self::FlightMode
                | Self::I64
                | Self::U64
        )
    }

    const fn is_string(self) -> bool {
        matches!(self, Self::Char4 | Self::Char16 | Self::Char64)
    }
}

#[derive(Debug, Clone)]
struct FieldPlan {
    offset: usize,
    kind: FieldKind,
    col_idx: Option<usize>,
    is_time_us: bool,
    is_instance: bool,
    is_text: bool,
    is_mode_num: bool,
    is_mode_name: bool,
}

#[derive(Debug, Clone)]
struct FormatDef {
    length: usize,
    name: String,
    col_names: Vec<String>,
    fields: Vec<FieldPlan>,
    has_time_us: bool,
    has_instance: bool,
    is_text_msg: bool,
    is_mode_msg: bool,
}

#[derive(Debug)]
struct MsgTable {
    name: String,
    row_count: usize,
    has_time_us: bool,
    time_us: Vec<u64>,
    has_instance: bool,
    instances: Vec<u8>,
    instance_mask: [u64; 4],
    col_names: Vec<String>,
    columns: Vec<Vec<f64>>,
}

impl MsgTable {
    fn from_format(fmt: &FormatDef) -> Self {
        let columns = fmt.col_names.iter().map(|_| Vec::new()).collect();
        Self {
            name: fmt.name.clone(),
            row_count: 0,
            has_time_us: fmt.has_time_us,
            time_us: Vec::new(),
            has_instance: fmt.has_instance,
            instances: Vec::new(),
            instance_mask: [0; 4],
            col_names: fmt.col_names.clone(),
            columns,
        }
    }

    fn record_instance(&mut self, inst: u8) {
        self.instances.push(inst);
        let word = (inst as usize) / 64;
        let bit = (inst as usize) % 64;
        if let Some(slot) = self.instance_mask.get_mut(word) {
            *slot |= 1u64 << bit;
        }
    }

    fn sorted_instances(&self) -> Vec<u8> {
        let mut out = Vec::new();
        for (word_idx, &word) in self.instance_mask.iter().enumerate() {
            if word == 0 {
                continue;
            }
            for bit in 0..64 {
                if (word & (1u64 << bit)) != 0 {
                    out.push((word_idx * 64 + bit) as u8);
                }
            }
        }
        out
    }
}

/// Parsed ArduPilot DataFlash `.bin` log.
#[derive(Debug)]
pub struct DfLog {
    tables: Vec<MsgTable>,
    by_name: HashMap<String, usize>,
    first_time_us: Option<u64>,
    max_time_us: Option<u64>,
    total_messages: usize,
    text_messages: Vec<(Option<u64>, String)>,
    mode_changes: Vec<(Option<u64>, u8, String)>,
}

impl DfLog {
    /// Parses a binary DataFlash `.bin` buffer.
    pub fn parse(bytes: &[u8]) -> Result<DfLog, DfError> {
        if bytes.is_empty() {
            return Err(DfError::Empty);
        }

        let mut formats: Vec<Option<FormatDef>> = vec![None; 256];
        let mut type_to_table: [Option<usize>; 256] = [None; 256];
        let mut tables: Vec<MsgTable> = Vec::new();
        let mut by_name: HashMap<String, usize> = HashMap::new();
        let mut first_time_us: Option<u64> = None;
        let mut max_time_us: Option<u64> = None;
        let mut total_messages: usize = 0;
        let mut fmt_count: usize = 0;
        let mut text_messages: Vec<(Option<u64>, String)> = Vec::new();
        let mut mode_changes: Vec<(Option<u64>, u8, String)> = Vec::new();

        let mut pos = 0usize;
        let len = bytes.len();

        while pos < len {
            let Some(rest) = bytes.get(pos..) else {
                break;
            };
            let Some(rel) = rest.iter().position(|&b| b == HEADER_B0) else {
                break;
            };
            pos += rel;

            if bytes.get(pos + 1) != Some(&HEADER_B1) {
                pos += 1;
                continue;
            }
            let Some(&msg_type) = bytes.get(pos + 2) else {
                break;
            };

            if msg_type == MSG_TYPE_FMT {
                let Some(payload) = bytes.get(pos + 3..pos + FMT_TOTAL_LEN) else {
                    break;
                };
                if let Some((def_type, def)) = parse_fmt_payload(payload) {
                    fmt_count += 1;
                    if def_type != MSG_TYPE_FMT {
                        if let Some(existing_idx) = by_name.get(&def.name).copied() {
                            if let Some(slot) = type_to_table.get_mut(def_type as usize) {
                                *slot = Some(existing_idx);
                            }
                        } else {
                            let idx = tables.len();
                            tables.push(MsgTable::from_format(&def));
                            by_name.insert(def.name.clone(), idx);
                            if let Some(slot) = type_to_table.get_mut(def_type as usize) {
                                *slot = Some(idx);
                            }
                        }
                    }
                    if let Some(slot) = formats.get_mut(def_type as usize) {
                        *slot = Some(def);
                    }
                    pos += FMT_TOTAL_LEN;
                } else {
                    pos += 1;
                }
                continue;
            }

            let Some(fmt) = formats.get(msg_type as usize).and_then(|o| o.as_ref()) else {
                pos += 1;
                continue;
            };

            let end = match pos.checked_add(fmt.length) {
                Some(e) if e <= len => e,
                _ => break,
            };
            let Some(payload) = bytes.get(pos + 3..end) else {
                break;
            };

            if let Some(table_idx) = type_to_table.get(msg_type as usize).and_then(|o| *o)
                && let Some(table) = tables.get_mut(table_idx)
            {
                decode_message(
                    fmt,
                    payload,
                    table,
                    &mut first_time_us,
                    &mut max_time_us,
                    &mut text_messages,
                    &mut mode_changes,
                );
                total_messages += 1;
            }

            pos = end;
        }

        if fmt_count == 0 && total_messages == 0 {
            return Err(DfError::NoMessages);
        }

        Ok(DfLog {
            tables,
            by_name,
            first_time_us,
            max_time_us,
            total_messages,
            text_messages,
            mode_changes,
        })
    }

    /// Returns sorted message type names that have at least one decoded message.
    pub fn message_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self
            .tables
            .iter()
            .filter(|t| t.row_count > 0)
            .map(|t| t.name.clone())
            .collect();
        names.sort();
        names
    }

    /// Returns numeric column names for `msg` (excluding `TimeUS` and string/array columns).
    pub fn fields(&self, msg: &str) -> Vec<String> {
        self.by_name
            .get(msg)
            .and_then(|&idx| self.tables.get(idx))
            .map(|t| t.col_names.clone())
            .unwrap_or_default()
    }

    /// Returns true if `msg` has a `TimeUS` column and can produce time-series data.
    pub fn has_time(&self, msg: &str) -> bool {
        self.by_name
            .get(msg)
            .and_then(|&idx| self.tables.get(idx))
            .is_some_and(|t| t.has_time_us)
    }

    /// Returns the total number of decoded non-FMT messages in the log.
    pub fn total_messages(&self) -> usize {
        self.total_messages
    }

    /// Returns the number of decoded messages of type `msg`.
    pub fn message_count(&self, msg: &str) -> usize {
        self.by_name
            .get(msg)
            .and_then(|&idx| self.tables.get(idx))
            .map(|t| t.row_count)
            .unwrap_or(0)
    }

    /// Extracts a `(t_s, value)` time series for `(msg, field)`, optionally filtered by `instance`.
    pub fn series(&self, msg: &str, field: &str, instance: Option<u8>) -> Option<DfSeries> {
        let first_us = self.first_time_us?;
        let table = self
            .by_name
            .get(msg)
            .and_then(|&idx| self.tables.get(idx))?;

        if !table.has_time_us || table.row_count == 0 {
            return None;
        }
        let col_idx = table.col_names.iter().position(|c| c == field)?;
        let col = table.columns.get(col_idx)?;
        let row_len = table.time_us.len().min(col.len());

        match instance {
            None => {
                let mut t_s = Vec::with_capacity(row_len);
                let mut v = Vec::with_capacity(row_len);
                for i in 0..row_len {
                    if let (Some(&tu), Some(&val)) = (table.time_us.get(i), col.get(i)) {
                        t_s.push(rel_time_s(tu, first_us));
                        v.push(val);
                    }
                }
                Some(DfSeries { t_s, v })
            }
            Some(target_inst) => {
                if !table.has_instance {
                    return None;
                }
                let inst_len = row_len.min(table.instances.len());
                let mut t_s = Vec::new();
                let mut v = Vec::new();
                for i in 0..inst_len {
                    if table.instances.get(i) == Some(&target_inst)
                        && let (Some(&tu), Some(&val)) = (table.time_us.get(i), col.get(i))
                    {
                        t_s.push(rel_time_s(tu, first_us));
                        v.push(val);
                    }
                }
                Some(DfSeries { t_s, v })
            }
        }
    }

    /// Returns sorted distinct instance IDs if `msg` has an `I`/`Instance`/`IMU`/`C` column.
    pub fn instances(&self, msg: &str) -> Vec<u8> {
        self.by_name
            .get(msg)
            .and_then(|&idx| self.tables.get(idx))
            .filter(|t| t.has_instance)
            .map(MsgTable::sorted_instances)
            .unwrap_or_default()
    }

    /// Returns `(time_s, text)` for `MSG` and `STATUSTEXT` messages.
    pub fn messages_text(&self) -> Vec<(f64, String)> {
        let first_us = self.first_time_us;
        self.text_messages
            .iter()
            .map(|(tu, text)| {
                let t = match (tu, first_us) {
                    (Some(u), Some(f)) => rel_time_s(*u, f),
                    _ => 0.0,
                };
                (t, text.clone())
            })
            .collect()
    }

    /// Returns `(time_s, mode_number, mode_name)` for `MODE` messages.
    pub fn mode_changes(&self) -> Vec<(f64, u8, String)> {
        let first_us = self.first_time_us;
        self.mode_changes
            .iter()
            .map(|(tu, num, name)| {
                let t = match (tu, first_us) {
                    (Some(u), Some(f)) => rel_time_s(*u, f),
                    _ => 0.0,
                };
                (t, *num, name.clone())
            })
            .collect()
    }

    /// Returns log duration in seconds from first `TimeUS` to maximum `TimeUS`.
    pub fn duration_s(&self) -> f64 {
        match (self.first_time_us, self.max_time_us) {
            (Some(first), Some(max)) if max >= first => (max - first) as f64 / 1_000_000.0,
            _ => 0.0,
        }
    }
}

fn rel_time_s(time_us: u64, first: u64) -> f64 {
    if time_us >= first {
        (time_us - first) as f64 / 1_000_000.0
    } else {
        -((first - time_us) as f64 / 1_000_000.0)
    }
}

fn parse_nul_str(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    let slice = bytes.get(..end).unwrap_or_default();
    String::from_utf8_lossy(slice).trim().to_string()
}

fn is_valid_msg_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn parse_fmt_payload(payload: &[u8]) -> Option<(u8, FormatDef)> {
    let def_type = *payload.first()?;
    let def_len = *payload.get(1)? as usize;
    if def_len < 3 {
        return None;
    }

    let name = parse_nul_str(payload.get(2..6)?);
    if !is_valid_msg_name(&name) {
        return None;
    }

    let format_str = parse_nul_str(payload.get(6..22)?);
    let cols_str = parse_nul_str(payload.get(22..86)?);

    let mut cols_iter = cols_str.split(',').map(str::trim);
    let mut col_names = Vec::new();
    let mut fields = Vec::new();
    let mut offset = 0usize;
    let mut has_time_us = false;
    let mut has_instance = false;

    let is_text_msg = name == "MSG" || name == "STATUSTEXT";
    let is_mode_msg = name == "MODE";

    for ch in format_str.chars() {
        let Some(kind) = FieldKind::from_char(ch) else {
            break;
        };
        let col_name = cols_iter.next().unwrap_or("");
        let field_len = kind.byte_len();
        if offset + field_len > def_len - 3 {
            break;
        }

        let is_time_us = col_name == "TimeUS" && kind.is_scalar_numeric();
        if is_time_us {
            has_time_us = true;
        }

        let is_instance = matches!(col_name, "Instance" | "I" | "IMU" | "C") && kind.is_integer();
        if is_instance {
            has_instance = true;
        }

        let is_text =
            is_text_msg && kind.is_string() && matches!(col_name, "Message" | "Text" | "Msg" | "");
        let is_mode_num =
            is_mode_msg && kind.is_integer() && (col_name == "ModeNum" || col_name == "Mode");
        let is_mode_name = is_mode_msg && kind.is_string() && col_name == "Mode";

        let col_idx = if !is_time_us && kind.is_scalar_numeric() && !col_name.is_empty() {
            let idx = col_names.len();
            col_names.push(col_name.to_string());
            Some(idx)
        } else {
            None
        };

        fields.push(FieldPlan {
            offset,
            kind,
            col_idx,
            is_time_us,
            is_instance,
            is_text,
            is_mode_num,
            is_mode_name,
        });
        offset += field_len;
    }

    Some((
        def_type,
        FormatDef {
            length: def_len,
            name,
            col_names,
            fields,
            has_time_us,
            has_instance,
            is_text_msg,
            is_mode_msg,
        },
    ))
}

fn read_u16_le(slice: &[u8]) -> Option<u16> {
    let arr: [u8; 2] = slice.try_into().ok()?;
    Some(u16::from_le_bytes(arr))
}

fn read_i16_le(slice: &[u8]) -> Option<i16> {
    let arr: [u8; 2] = slice.try_into().ok()?;
    Some(i16::from_le_bytes(arr))
}

fn read_u32_le(slice: &[u8]) -> Option<u32> {
    let arr: [u8; 4] = slice.try_into().ok()?;
    Some(u32::from_le_bytes(arr))
}

fn read_i32_le(slice: &[u8]) -> Option<i32> {
    let arr: [u8; 4] = slice.try_into().ok()?;
    Some(i32::from_le_bytes(arr))
}

fn read_u64_le(slice: &[u8]) -> Option<u64> {
    let arr: [u8; 8] = slice.try_into().ok()?;
    Some(u64::from_le_bytes(arr))
}

fn read_i64_le(slice: &[u8]) -> Option<i64> {
    let arr: [u8; 8] = slice.try_into().ok()?;
    Some(i64::from_le_bytes(arr))
}

fn read_f32_le(slice: &[u8]) -> Option<f32> {
    let arr: [u8; 4] = slice.try_into().ok()?;
    Some(f32::from_le_bytes(arr))
}

fn read_f64_le(slice: &[u8]) -> Option<f64> {
    let arr: [u8; 8] = slice.try_into().ok()?;
    Some(f64::from_le_bytes(arr))
}

fn decode_numeric(kind: FieldKind, raw: &[u8]) -> Option<f64> {
    match kind {
        FieldKind::I8 => raw.first().map(|&b| (b as i8) as f64),
        FieldKind::U8 | FieldKind::FlightMode => raw.first().map(|&b| b as f64),
        FieldKind::I16 => read_i16_le(raw).map(|v| v as f64),
        FieldKind::U16 => read_u16_le(raw).map(|v| v as f64),
        FieldKind::I32 => read_i32_le(raw).map(|v| v as f64),
        FieldKind::U32 => read_u32_le(raw).map(|v| v as f64),
        FieldKind::F32 => read_f32_le(raw).map(|v| v as f64),
        FieldKind::F64 => read_f64_le(raw),
        FieldKind::CentiI16 => read_i16_le(raw).map(|v| (v as f64) * 0.01),
        FieldKind::CentiU16 => read_u16_le(raw).map(|v| (v as f64) * 0.01),
        FieldKind::CentiI32 => read_i32_le(raw).map(|v| (v as f64) * 0.01),
        FieldKind::CentiU32 => read_u32_le(raw).map(|v| (v as f64) * 0.01),
        FieldKind::LatLonI32 => read_i32_le(raw).map(|v| (v as f64) * 1e-7),
        FieldKind::I64 => read_i64_le(raw).map(|v| v as f64),
        FieldKind::U64 => read_u64_le(raw).map(|v| v as f64),
        FieldKind::I16Array32 | FieldKind::Char4 | FieldKind::Char16 | FieldKind::Char64 => None,
    }
}

fn decode_time_us(kind: FieldKind, raw: &[u8]) -> Option<u64> {
    match kind {
        FieldKind::U64 => read_u64_le(raw),
        FieldKind::I64 => read_i64_le(raw).and_then(|v| u64::try_from(v).ok()),
        FieldKind::U32 => read_u32_le(raw).map(|v| v as u64),
        FieldKind::I32 => read_i32_le(raw).and_then(|v| u64::try_from(v).ok()),
        _ => decode_numeric(kind, raw).and_then(|v| {
            if v.is_finite() && v >= 0.0 {
                Some(v as u64)
            } else {
                None
            }
        }),
    }
}

fn decode_message(
    fmt: &FormatDef,
    payload: &[u8],
    table: &mut MsgTable,
    first_time_us: &mut Option<u64>,
    max_time_us: &mut Option<u64>,
    text_messages: &mut Vec<(Option<u64>, String)>,
    mode_changes: &mut Vec<(Option<u64>, u8, String)>,
) {
    table.row_count += 1;

    let mut row_time_us: Option<u64> = None;
    let mut row_instance: Option<u8> = None;
    let mut msg_text: Option<String> = None;
    let mut mode_num_mode_col: Option<u8> = None;
    let mut mode_num_modenum_col: Option<u8> = None;
    let mut mode_name_str: Option<String> = None;

    for plan in &fmt.fields {
        let Some(raw) = payload.get(plan.offset..plan.offset + plan.kind.byte_len()) else {
            break;
        };

        if plan.is_time_us {
            if let Some(tu) = decode_time_us(plan.kind, raw) {
                row_time_us = Some(tu);
                if first_time_us.is_none() {
                    *first_time_us = Some(tu);
                }
                if max_time_us.is_none_or(|m| tu > m) {
                    *max_time_us = Some(tu);
                }
            }
            continue;
        }

        if let Some(col_idx) = plan.col_idx {
            let val = decode_numeric(plan.kind, raw).unwrap_or(f64::NAN);
            if let Some(col) = table.columns.get_mut(col_idx) {
                col.push(val);
            }
            if plan.is_instance && val.is_finite() && (0.0..=255.0).contains(&val) {
                row_instance = Some(val as u8);
            }
            if plan.is_mode_num && val.is_finite() && (0.0..=255.0).contains(&val) {
                let n = val as u8;
                // Prefer explicit ModeNum column when present, keep Mode as fallback.
                if mode_num_mode_col.is_none() {
                    mode_num_mode_col = Some(n);
                } else {
                    mode_num_modenum_col = Some(n);
                }
            }
        } else if (plan.is_text || plan.is_mode_name) && plan.kind.is_string() {
            let s = parse_nul_str(raw);
            if plan.is_text && msg_text.is_none() && !s.is_empty() {
                msg_text = Some(s);
            } else if plan.is_mode_name && !s.is_empty() {
                mode_name_str = Some(s);
            }
        }
    }

    if table.has_time_us {
        // Keep column vectors aligned even if a field was truncated mid-message.
        let tu = row_time_us.unwrap_or_else(|| first_time_us.unwrap_or(0));
        table.time_us.push(tu);
    }
    if table.has_instance {
        table.record_instance(row_instance.unwrap_or(0));
    }

    if fmt.is_text_msg
        && let Some(text) = msg_text
    {
        text_messages.push((row_time_us, text));
    }

    if fmt.is_mode_msg {
        let num = mode_num_modenum_col.or(mode_num_mode_col).unwrap_or(0);
        let name = mode_name_str
            .or_else(|| copter_mode_name(num as u32).map(str::to_string))
            .unwrap_or_default();
        mode_changes.push((row_time_us, num, name));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_padded_str(dst: &mut [u8], s: &str) {
        dst.fill(0);
        let bytes = s.as_bytes();
        let n = bytes.len().min(dst.len());
        dst[..n].copy_from_slice(&bytes[..n]);
    }

    fn build_fmt_msg(msg_type: u8, length: u8, name: &str, format: &str, cols: &str) -> Vec<u8> {
        let mut out = vec![0u8; FMT_TOTAL_LEN];
        out[0] = HEADER_B0;
        out[1] = HEADER_B1;
        out[2] = MSG_TYPE_FMT;
        out[3] = msg_type;
        out[4] = length;
        write_padded_str(&mut out[5..9], name);
        write_padded_str(&mut out[9..25], format);
        write_padded_str(&mut out[25..89], cols);
        out
    }

    fn build_tst_msg(msg_type: u8, time_us: u64, val: f32, h: i16, b: u8) -> Vec<u8> {
        let mut out = Vec::with_capacity(18);
        out.push(HEADER_B0);
        out.push(HEADER_B1);
        out.push(msg_type);
        out.extend_from_slice(&time_us.to_le_bytes());
        out.extend_from_slice(&val.to_le_bytes());
        out.extend_from_slice(&h.to_le_bytes());
        out.push(b);
        out
    }

    #[test]
    fn parses_synthetic_log_with_corruption_and_truncation() {
        let mut buf = Vec::new();
        // FMT for FMT (128) and TST (129)
        buf.extend_from_slice(&build_fmt_msg(
            128,
            89,
            "FMT",
            "BBnNZ",
            "Type,Length,Name,Format,Columns",
        ));
        buf.extend_from_slice(&build_fmt_msg(129, 18, "TST", "QfhB", "TimeUS,Val,H,B"));
        buf.extend_from_slice(&build_fmt_msg(
            130,
            14,
            "MODE",
            "QMBB",
            "TimeUS,Mode,ModeNum,Rsn",
        ));
        buf.extend_from_slice(&build_fmt_msg(131, 75, "MSG", "QZ", "TimeUS,Message"));

        // First TST at 1.0 s
        buf.extend_from_slice(&build_tst_msg(129, 1_000_000, 12.5, -42, 7));

        // Corrupted byte run (including false 0xA3 0x95 sync with unknown type 250)
        buf.extend_from_slice(&[0x00, 0xFF, 0xA3, 0x95, 250, 0x11, 0x22, 0xA3, 0x01]);

        // Second TST at 2.5 s (resynced)
        buf.extend_from_slice(&build_tst_msg(129, 2_500_000, -3.25, 1000, 255));

        // MODE change at 3.0 s to GUIDED (4)
        buf.extend_from_slice(&[HEADER_B0, HEADER_B1, 130]);
        buf.extend_from_slice(&3_000_000u64.to_le_bytes());
        buf.extend_from_slice(&[4, 4, 1]);

        // MSG at 3.5 s
        buf.extend_from_slice(&[HEADER_B0, HEADER_B1, 131]);
        buf.extend_from_slice(&3_500_000u64.to_le_bytes());
        let mut text_buf = [0u8; 64];
        write_padded_str(&mut text_buf, "ArduCopter ready");
        buf.extend_from_slice(&text_buf);

        // Truncated last TST message (only 10 bytes instead of 18)
        let truncated = build_tst_msg(129, 4_000_000, 99.0, 1, 2);
        buf.extend_from_slice(&truncated[..10]);

        let log = DfLog::parse(&buf).expect("valid synthetic log");

        assert_eq!(log.message_names(), vec!["MODE", "MSG", "TST"]);
        assert_eq!(log.fields("TST"), vec!["Val", "H", "B"]);
        assert!(log.instances("TST").is_empty());

        let s_val = log.series("TST", "Val", None).expect("TST.Val");
        assert_eq!(s_val.t_s, vec![0.0, 1.5]);
        assert!((s_val.v[0] - 12.5).abs() < 1e-6);
        assert!((s_val.v[1] - (-3.25)).abs() < 1e-6);

        let s_h = log.series("TST", "H", None).expect("TST.H");
        assert_eq!(s_h.v, vec![-42.0, 1000.0]);

        let s_b = log.series("TST", "B", None).expect("TST.B");
        assert_eq!(s_b.v, vec![7.0, 255.0]);

        assert_eq!(log.mode_changes(), vec![(2.0, 4, "GUIDED".to_string())]);
        assert_eq!(
            log.messages_text(),
            vec![(2.5, "ArduCopter ready".to_string())]
        );
        assert!((log.duration_s() - 2.5).abs() < 1e-6);
    }

    #[test]
    fn instances_filter_works_for_vibe_and_bat() {
        let mut buf = Vec::new();
        buf.extend_from_slice(&build_fmt_msg(
            132,
            28,
            "VIBE",
            "QBfffI",
            "TimeUS,IMU,VibeX,VibeY,VibeZ,Clip",
        ));

        for (t, imu, vx) in [
            (1_000_000u64, 0u8, 10.0f32),
            (1_000_000, 1, 20.0),
            (2_000_000, 0, 15.0),
        ] {
            buf.extend_from_slice(&[HEADER_B0, HEADER_B1, 132]);
            buf.extend_from_slice(&t.to_le_bytes());
            buf.push(imu);
            buf.extend_from_slice(&vx.to_le_bytes());
            buf.extend_from_slice(&0.0f32.to_le_bytes());
            buf.extend_from_slice(&0.0f32.to_le_bytes());
            buf.extend_from_slice(&0u32.to_le_bytes());
        }

        let log = DfLog::parse(&buf).expect("vibe log");
        assert_eq!(log.instances("VIBE"), vec![0, 1]);

        let s0 = log.series("VIBE", "VibeX", Some(0)).expect("imu 0");
        assert_eq!(s0.t_s, vec![0.0, 1.0]);
        assert_eq!(s0.v, vec![10.0, 15.0]);

        let s1 = log.series("VIBE", "VibeX", Some(1)).expect("imu 1");
        assert_eq!(s1.t_s, vec![0.0]);
        assert_eq!(s1.v, vec![20.0]);
    }

    #[test]
    fn random_and_empty_bytes_never_panic() {
        assert!(matches!(DfLog::parse(&[]), Err(DfError::Empty)));

        let mut seed = 0x9E37_79B9_7F4A_7C15u64;
        let mut junk = vec![0u8; 4096];
        for b in &mut junk {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            *b = (seed & 0xFF) as u8;
        }
        let _ = DfLog::parse(&junk);
    }
}
