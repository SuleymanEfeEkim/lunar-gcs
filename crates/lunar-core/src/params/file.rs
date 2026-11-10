//! Mission Planner `.param` file format support and local caching.
//!
//! Format: `NAME,VALUE` lines, lines starting with `#` are comments.

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::params::protocol::{floats_equal, is_protected};

#[derive(Debug, thiserror::Error)]
pub enum ParamFileError {
    #[error("invalid line {line_no}: '{line}'")]
    InvalidLine { line_no: usize, line: String },
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

/// A single parameter difference between current values and a file/cache.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParamDiff {
    pub name: String,
    pub current_value: Option<f64>,
    pub file_value: f64,
    pub is_protected: bool,
}

/// Parse parameter name-value pairs from a `.param` string.
pub fn parse_param_file(content: &str) -> Result<HashMap<String, f64>, ParamFileError> {
    let mut map = HashMap::new();

    for (idx, line) in content.lines().enumerate() {
        let line_no = idx + 1;
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }

        let Some((name, val_str)) = trimmed.split_once(',') else {
            return Err(ParamFileError::InvalidLine {
                line_no,
                line: trimmed.to_string(),
            });
        };

        let name = name.trim().to_uppercase();
        let val = val_str
            .trim()
            .parse::<f64>()
            .map_err(|_| ParamFileError::InvalidLine {
                line_no,
                line: trimmed.to_string(),
            })?;

        map.insert(name, val);
    }

    Ok(map)
}

/// Format parameters into Mission Planner `.param` format sorted by name.
pub fn format_param_file(params: &HashMap<String, f64>) -> String {
    let mut out = String::from("# LunarUAV GCS parameter file\n");
    let mut sorted: Vec<(&String, &f64)> = params.iter().collect();
    sorted.sort_by_key(|&(k, _)| k);

    for (name, &val) in sorted {
        if val.fract() == 0.0 && val.abs() <= (i64::MAX as f64) {
            out.push_str(&format!("{name},{}\n", val as i64));
        } else {
            out.push_str(&format!("{name},{val}\n"));
        }
    }

    out
}

/// Compare parameters from a file/cache against current parameters.
/// Returns diffs where file_value differs from current_value (or is not present).
pub fn diff_params(
    current: &HashMap<String, f64>,
    file_params: &HashMap<String, f64>,
) -> Vec<ParamDiff> {
    let mut diffs = Vec::new();

    let mut sorted_keys: Vec<&String> = file_params.keys().collect();
    sorted_keys.sort();

    for key in sorted_keys {
        let file_val = file_params[key];
        let curr_val = current.get(key).copied();

        let differs = match curr_val {
            Some(curr) => !floats_equal(curr, file_val),
            None => true,
        };

        if differs {
            diffs.push(ParamDiff {
                name: key.clone(),
                current_value: curr_val,
                file_value: file_val,
                is_protected: is_protected(key),
            });
        }
    }

    diffs
}

/// Compute the cache path for a vehicle: `~/.lunaruav/cache/<sysid>.param`.
pub fn cache_path(sysid: u8) -> PathBuf {
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map_or_else(|| PathBuf::from("."), PathBuf::from);
    home.join(".lunaruav")
        .join("cache")
        .join(format!("{sysid}.param"))
}

/// Save parameters to the local cache file for `sysid`.
pub fn save_cache(sysid: u8, params: &HashMap<String, f64>) -> Result<PathBuf, std::io::Error> {
    let path = cache_path(sysid);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let content = format_param_file(params);
    fs::write(&path, content)?;
    Ok(path)
}

/// Load cached parameters for `sysid`.
pub fn load_cache(sysid: u8) -> Result<HashMap<String, f64>, ParamFileError> {
    let path = cache_path(sysid);
    let content = fs::read_to_string(path)?;
    parse_param_file(&content)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_and_format_roundtrip() {
        let input = "# Comment line\n\
                     ARMING_CHECK,1\n\
                     FS_THR_ENABLE,0\n\
                     RTL_ALT,1500.5\n";

        let parsed = parse_param_file(input).expect("parse should succeed");
        assert_eq!(parsed.len(), 3);
        assert_eq!(parsed.get("ARMING_CHECK"), Some(&1.0));
        assert_eq!(parsed.get("FS_THR_ENABLE"), Some(&0.0));
        assert_eq!(parsed.get("RTL_ALT"), Some(&1500.5));

        let formatted = format_param_file(&parsed);
        assert!(formatted.starts_with("# LunarUAV GCS parameter file\n"));
        assert!(formatted.contains("ARMING_CHECK,1\n"));
        assert!(formatted.contains("FS_THR_ENABLE,0\n"));
        assert!(formatted.contains("RTL_ALT,1500.5\n"));
    }

    #[test]
    fn test_diff_params() {
        let mut current = HashMap::new();
        current.insert("ARMING_CHECK".to_string(), 1.0);
        current.insert("RTL_ALT".to_string(), 1500.0);

        let mut file_params = HashMap::new();
        file_params.insert("ARMING_CHECK".to_string(), 0.0); // differs
        file_params.insert("RTL_ALT".to_string(), 1500.0); // identical
        file_params.insert("FS_THR_ENABLE".to_string(), 1.0); // new

        let diffs = diff_params(&current, &file_params);
        assert_eq!(diffs.len(), 2);

        assert_eq!(diffs[0].name, "ARMING_CHECK");
        assert_eq!(diffs[0].current_value, Some(1.0));
        assert_eq!(diffs[0].file_value, 0.0);
        assert!(diffs[0].is_protected);

        assert_eq!(diffs[1].name, "FS_THR_ENABLE");
        assert_eq!(diffs[1].current_value, None);
        assert_eq!(diffs[1].file_value, 1.0);
        assert!(diffs[1].is_protected);
    }
}
