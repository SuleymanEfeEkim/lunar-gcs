//! ArduPilot parameter metadata parsing from `apm.pdef.xml` (Copter).
//!
//! Lazily parsed once into an in-memory lookup map.

use std::collections::HashMap;
use std::sync::OnceLock;

use quick_xml::events::Event;
use quick_xml::reader::Reader;
use serde::{Deserialize, Serialize};

#[derive(Debug, thiserror::Error)]
pub enum MetadataError {
    #[error("embedded pdef.xml is empty")]
    EmptyFile,
    #[error("XML parsing error: {0}")]
    Xml(String),
}

/// Rich metadata for a single parameter.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ParamMetadata {
    pub name: String,
    pub human_name: Option<String>,
    pub documentation: Option<String>,
    pub user: Option<String>,
    pub units: Option<String>,
    pub range: Option<(f64, f64)>,
    pub values: Vec<(f64, String)>,
    pub bitmask: Vec<(u32, String)>,
    pub reboot_required: bool,
}

/// Returns the embedded copy of ArduPilot's `apm.pdef.xml`.
pub fn embedded_pdef_xml() -> Result<&'static str, MetadataError> {
    const XML: &str = include_str!("../../assets/apm.pdef.xml");
    if XML.trim().is_empty() {
        return Err(MetadataError::EmptyFile);
    }
    Ok(XML)
}

static METADATA_CACHE: OnceLock<HashMap<String, ParamMetadata>> = OnceLock::new();

/// Look up metadata for a parameter by its ArduPilot name (e.g. "FS_THR_ENABLE").
pub fn metadata(name: &str) -> Option<&'static ParamMetadata> {
    let cache = METADATA_CACHE.get_or_init(|| {
        embedded_pdef_xml()
            .ok()
            .and_then(|xml| parse_pdef_xml(xml).ok())
            .unwrap_or_default()
    });
    cache.get(&name.to_ascii_uppercase())
}

/// Parse parameter definitions from an XML string (apm.pdef.xml format).
pub fn parse_pdef_xml(xml: &str) -> Result<HashMap<String, ParamMetadata>, MetadataError> {
    if xml.trim().is_empty() {
        return Err(MetadataError::EmptyFile);
    }

    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(true);

    let mut map = HashMap::new();
    let mut buf = Vec::new();

    let mut current_param: Option<ParamMetadata> = None;
    let mut current_field_name: Option<String> = None;
    let mut current_value_code: Option<f64> = None;
    let mut current_bit_code: Option<u32> = None;

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => match e.name().as_ref() {
                "param" => {
                    let mut meta = ParamMetadata::default();
                    for attr in e.attributes().flatten() {
                        let key = attr.key.as_ref();
                        let val = attr.value.to_string();
                        match key {
                            "name" => {
                                let clean_name = if let Some((_, rest)) = val.split_once(':') {
                                    rest.to_string()
                                } else {
                                    val
                                };
                                meta.name = clean_name.to_ascii_uppercase();
                            }
                            "humanName" => {
                                meta.human_name = Some(val);
                            }
                            "documentation" => {
                                meta.documentation = Some(val);
                            }
                            "user" => {
                                meta.user = Some(val);
                            }
                            _ => {}
                        }
                    }
                    current_param = Some(meta);
                }
                "field" => {
                    for attr in e.attributes().flatten() {
                        if attr.key.as_ref() == "name" {
                            current_field_name = Some(attr.value.to_string());
                        }
                    }
                }
                "value" => {
                    for attr in e.attributes().flatten() {
                        if attr.key.as_ref() == "code"
                            && let Ok(code) = attr.value.trim().parse::<f64>()
                        {
                            current_value_code = Some(code);
                        }
                    }
                }
                "bit" => {
                    for attr in e.attributes().flatten() {
                        if attr.key.as_ref() == "code"
                            && let Ok(code) = attr.value.trim().parse::<u32>()
                        {
                            current_bit_code = Some(code);
                        }
                    }
                }
                _ => {}
            },
            Ok(Event::Empty(e)) => {
                if e.name().as_ref() == "param" {
                    let mut meta = ParamMetadata::default();
                    for attr in e.attributes().flatten() {
                        let key = attr.key.as_ref();
                        let val = attr.value.to_string();
                        match key {
                            "name" => {
                                let clean_name = if let Some((_, rest)) = val.split_once(':') {
                                    rest.to_string()
                                } else {
                                    val
                                };
                                meta.name = clean_name.to_ascii_uppercase();
                            }
                            "humanName" => {
                                meta.human_name = Some(val);
                            }
                            "documentation" => {
                                meta.documentation = Some(val);
                            }
                            "user" => {
                                meta.user = Some(val);
                            }
                            _ => {}
                        }
                    }
                    if !meta.name.is_empty() {
                        map.insert(meta.name.clone(), meta);
                    }
                }
            }
            Ok(Event::Text(e)) => {
                let text = e.as_ref().to_string();
                if let Some(param) = current_param.as_mut() {
                    if let Some(field_name) = current_field_name.as_deref() {
                        match field_name {
                            "Units" => {
                                param.units = Some(text);
                            }
                            "Range" => {
                                let parts: Vec<&str> = text.split_whitespace().collect();
                                if parts.len() >= 2
                                    && let (Ok(low), Ok(high)) =
                                        (parts[0].parse::<f64>(), parts[1].parse::<f64>())
                                {
                                    param.range = Some((low, high));
                                }
                            }
                            "RebootRequired" => {
                                let t = text.trim();
                                if t.eq_ignore_ascii_case("true") || t == "1" {
                                    param.reboot_required = true;
                                }
                            }
                            _ => {}
                        }
                    } else if let Some(code) = current_value_code {
                        param.values.push((code, text));
                    } else if let Some(code) = current_bit_code {
                        param.bitmask.push((code, text));
                    }
                }
            }
            Ok(Event::End(e)) => match e.name().as_ref() {
                "param" => {
                    if let Some(param) = current_param.take()
                        && !param.name.is_empty()
                    {
                        map.insert(param.name.clone(), param);
                    }
                }
                "field" => {
                    current_field_name = None;
                }
                "value" => {
                    current_value_code = None;
                }
                "bit" => {
                    current_bit_code = None;
                }
                _ => {}
            },
            Ok(Event::Eof) => break,
            Err(err) => return Err(MetadataError::Xml(err.to_string())),
            _ => {}
        }
        buf.clear();
    }

    Ok(map)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST_XML: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<paramfile>
  <vehicles>
    <parameters name="ArduCopter">
      <param humanName="Throttle filter cutoff" name="ArduCopter:PILOT_THR_FILT" documentation="Throttle filter cutoff (Hz)" user="Advanced">
        <field name="Units">Hz</field>
        <field name="Range">0 10.5</field>
      </param>
      <param humanName="Frame Type" name="FRAME_TYPE" documentation="Controls motor mixing" user="Standard">
        <values>
          <value code="0">Plus</value>
          <value code="1">X</value>
        </values>
        <field name="RebootRequired">True</field>
      </param>
      <param humanName="GCS PID tuning mask" name="ArduCopter:GCS_PID_MASK" documentation="bitmask of PIDs" user="Advanced">
        <bitmask>
          <bit code="0">Roll</bit>
          <bit code="1">Pitch</bit>
        </bitmask>
      </param>
    </parameters>
  </vehicles>
</paramfile>
"#;

    #[test]
    fn test_parse_inline_xml() {
        let map = parse_pdef_xml(TEST_XML).expect("should parse valid XML snippet");
        assert_eq!(map.len(), 3);

        let thr = map.get("PILOT_THR_FILT").expect("PILOT_THR_FILT missing");
        assert_eq!(thr.name, "PILOT_THR_FILT");
        assert_eq!(thr.human_name.as_deref(), Some("Throttle filter cutoff"));
        assert_eq!(thr.units.as_deref(), Some("Hz"));
        assert_eq!(thr.range, Some((0.0, 10.5)));
        assert_eq!(thr.user.as_deref(), Some("Advanced"));
        assert!(!thr.reboot_required);

        let frame = map.get("FRAME_TYPE").expect("FRAME_TYPE missing");
        assert_eq!(frame.name, "FRAME_TYPE");
        assert!(frame.reboot_required);
        assert_eq!(frame.values.len(), 2);
        assert_eq!(frame.values[0], (0.0, "Plus".to_string()));
        assert_eq!(frame.values[1], (1.0, "X".to_string()));

        let pid = map.get("GCS_PID_MASK").expect("GCS_PID_MASK missing");
        assert_eq!(pid.bitmask.len(), 2);
        assert_eq!(pid.bitmask[0], (0, "Roll".to_string()));
        assert_eq!(pid.bitmask[1], (1, "Pitch".to_string()));
    }

    #[test]
    fn test_empty_xml_fails() {
        assert!(parse_pdef_xml("   ").is_err());
    }

    #[test]
    fn test_embedded_xml_parses() {
        let xml = embedded_pdef_xml().expect("embedded XML should exist");
        let map = parse_pdef_xml(xml).expect("embedded XML should parse successfully");
        assert!(map.len() > 500, "expected >500 params, got {}", map.len());
        assert!(map.contains_key("FS_THR_ENABLE"));
    }
}
