//! Parameter subsystem for Lunar GCS.
//!
//! Provides parameter snapshot models, rich metadata lookups, inline editing
//! validation, diffing against `.param` files/cache, and failsafe pre-arm evaluation.

use lunar_core::params::metadata::metadata;
use lunar_core::params::protocol::is_protected;
pub use lunar_core::params::{
    FailsafeIssue, FailsafeSeverity, ParamDiff, ParamError, ParamPullStatus, ParamValue,
    diff_params, failsafe_issues, format_param_file, parse_param_file,
};

/// Active filter category for parameters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ParamFilter {
    #[default]
    All,
    Changed,
    Standard,
    Advanced,
    Protected,
}

impl ParamFilter {
    /// Display label for toolbar filter chips.
    pub fn label_tr(&self) -> &'static str {
        match self {
            Self::All => lunar_core::lang::pick("Tümü", "All"),
            Self::Changed => lunar_core::lang::pick("Değişenler", "Changed"),
            Self::Standard => lunar_core::lang::pick("Standart", "Standard"),
            Self::Advanced => lunar_core::lang::pick("Gelişmiş", "Advanced"),
            Self::Protected => lunar_core::lang::pick("Korumalı", "Protected"),
        }
    }
}

/// Rich parameter item displayed in the native UI.
#[derive(Debug, Clone, PartialEq)]
pub struct UiParam {
    pub name: String,
    pub value: f64,
    pub raw_f32: f32,
    pub param_type: u8,
    pub index: u16,
    pub is_protected: bool,
    pub metadata: Option<lunar_core::params::ParamMetadata>,
}

impl UiParam {
    /// Creates a [`UiParam`] from a raw vehicle [`ParamValue`], attaching static metadata if known.
    pub fn from_param_value(pv: &ParamValue) -> Self {
        let is_prot = is_protected(&pv.name);
        let meta = metadata(&pv.name).cloned();
        Self {
            name: pv.name.clone(),
            value: pv.value,
            raw_f32: pv.raw_f32,
            param_type: pv.param_type,
            index: pv.index,
            is_protected: is_prot,
            metadata: meta,
        }
    }

    /// Formats the parameter value nicely: integer if fraction is 0, else floating point.
    pub fn formatted_value(&self) -> String {
        format_param_val(self.value)
    }

    /// Parameter units string, e.g. "m", "deg", "m/s", or empty if unspecified.
    pub fn units_str(&self) -> &str {
        self.metadata
            .as_ref()
            .and_then(|m| m.units.as_deref())
            .unwrap_or("")
    }

    /// Parameter range string, e.g. "0 .. 100", or empty if unspecified.
    pub fn range_str(&self) -> String {
        if let Some(m) = &self.metadata
            && let Some((min, max)) = m.range
        {
            return format!("{} .. {}", format_param_val(min), format_param_val(max));
        }
        String::new()
    }

    /// Short human description or documentation.
    pub fn description_str(&self) -> &str {
        if let Some(m) = &self.metadata {
            if let Some(human) = &m.human_name
                && !human.trim().is_empty()
            {
                return human;
            }
            if let Some(doc) = &m.documentation
                && !doc.trim().is_empty()
            {
                return doc;
            }
        }
        ""
    }

    /// Full documentation text if available.
    pub fn full_doc_str(&self) -> &str {
        if let Some(m) = &self.metadata
            && let Some(doc) = &m.documentation
        {
            return doc;
        }
        ""
    }

    /// Whether this parameter is classified as "Standard" user level in metadata.
    pub fn is_standard(&self) -> bool {
        self.metadata
            .as_ref()
            .and_then(|m| m.user.as_deref())
            .map(|u| u.eq_ignore_ascii_case("standard"))
            .unwrap_or(false)
    }

    /// Whether this parameter is classified as "Advanced" user level in metadata.
    pub fn is_advanced(&self) -> bool {
        self.metadata
            .as_ref()
            .and_then(|m| m.user.as_deref())
            .map(|u| u.eq_ignore_ascii_case("advanced"))
            .unwrap_or(false)
    }

    /// Enum value options (code, label) if defined in metadata.
    pub fn enum_values(&self) -> &[(f64, String)] {
        self.metadata
            .as_ref()
            .map(|m| m.values.as_slice())
            .unwrap_or(&[])
    }
}

/// Helper to format numeric values cleanly.
pub fn format_param_val(val: f64) -> String {
    if val == -1.0 || (val as i64) == -1 || (val as u32) == u32::MAX {
        "-1".to_string()
    } else if val.fract() == 0.0 && val >= (i64::MIN as f64) && val <= (i64::MAX as f64) {
        format!("{}", val as i64)
    } else {
        format!("{val}")
    }
}

/// Per-parameter write result from the vehicle's real PARAM_VALUE echo.
#[derive(Debug, Clone, PartialEq)]
pub enum ParamWriteStatus {
    Ok,
    Mismatch { requested: f64, actual: f64 },
    Timeout,
    Error(String),
}

impl ParamWriteStatus {
    /// Short label for table row badges.
    pub fn label_tr(&self) -> &'static str {
        match self {
            Self::Ok => lunar_core::lang::pick("Tamam", "OK"),
            Self::Mismatch { .. } => lunar_core::lang::pick("Uyuşmadı", "Mismatch"),
            Self::Timeout => lunar_core::lang::pick("Zaman aşımı", "Timeout"),
            Self::Error(_) => lunar_core::lang::pick("Hata", "Error"),
        }
    }

    /// Whether the write succeeded.
    pub fn is_ok(&self) -> bool {
        matches!(self, Self::Ok)
    }
}

/// Maps parameter protocol errors into user-friendly Turkish descriptions.
pub fn map_param_error(err: &ParamError) -> String {
    match err {
        ParamError::NotFound(name) => {
            if lunar_core::lang::is_english() {
                format!("Parameter '{name}' not found")
            } else {
                format!("'{name}' parametresi bulunamadı")
            }
        }
        ParamError::ProtectedWithoutConfirm(name) => {
            if lunar_core::lang::is_english() {
                format!("'{name}' is a critical parameter; check the confirmation box to write")
            } else {
                format!("'{name}' kritik bir parametredir, yazmak için onay kutusunu işaretleyin")
            }
        }
        ParamError::InvalidValue { name, reason } => {
            if lunar_core::lang::is_english() {
                format!("Invalid value for '{name}': {reason}")
            } else {
                format!("'{name}' için geçersiz değer: {reason}")
            }
        }
        ParamError::Mismatch {
            name,
            requested,
            actual,
        } => {
            if lunar_core::lang::is_english() {
                format!(
                    "Written value for '{name}' could not be verified (requested: {requested}, read: {actual})"
                )
            } else {
                format!(
                    "'{name}' için yazılan değer doğrulanamadı (istenen: {requested}, okunan: {actual})"
                )
            }
        }
        ParamError::Timeout(name) => {
            if lunar_core::lang::is_english() {
                format!("Vehicle did not respond for parameter '{name}' (timeout)")
            } else {
                format!("'{name}' parametresi için araç yanıt vermedi (zaman aşımı)")
            }
        }
        ParamError::NoVehicle => {
            lunar_core::lang::pick("Bağlı araç yok", "No vehicle connected").to_string()
        }
        ParamError::LinkClosed => {
            lunar_core::lang::pick("Bağlantı koptu veya kapandı", "Connection lost or closed")
                .to_string()
        }
        ParamError::PullInProgress => lunar_core::lang::pick(
            "Parametre indirme işlemi zaten devam ediyor",
            "Parameter download already in progress",
        )
        .to_string(),
        ParamError::PullTimeout => lunar_core::lang::pick(
            "Parametre indirme zaman aşımına uğradı (araç yanıt vermedi)",
            "Parameter download timed out (vehicle did not respond)",
        )
        .to_string(),
    }
}

/// Helper to decode 16-byte MAVLink param_id into a string.
pub fn protocol_param_id_str(id: &[u8; 16]) -> String {
    id.iter()
        .take_while(|&&b| b != 0)
        .map(|&b| char::from(b))
        .collect::<String>()
        .trim()
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::time::Duration;
    use tokio::net::UdpSocket;
    use tokio::time::Instant;

    use lunar_core::params::protocol::str_to_param_id;
    use mavlink::MavHeader;
    use mavlink::dialects::ardupilotmega::{
        MavAutopilot, MavMessage, MavParamType, MavState, MavType, PARAM_VALUE_DATA,
    };

    use crate::session::{Session, SessionStatus};

    fn vehicle_heartbeat() -> MavMessage {
        MavMessage::HEARTBEAT(mavlink::dialects::ardupilotmega::HEARTBEAT_DATA {
            custom_mode: 0,
            mavtype: MavType::MAV_TYPE_QUADROTOR,
            autopilot: MavAutopilot::MAV_AUTOPILOT_ARDUPILOTMEGA,
            base_mode: mavlink::dialects::ardupilotmega::MavModeFlag::MAV_MODE_FLAG_SAFETY_ARMED,
            system_status: MavState::MAV_STATE_ACTIVE,
            mavlink_version: 3,
        })
    }

    struct FakeVehicle {
        socket: std::sync::Arc<UdpSocket>,
        gcs_addr: std::net::SocketAddr,
        seq: u8,
    }

    impl FakeVehicle {
        async fn new(gcs_addr: std::net::SocketAddr) -> Self {
            let socket = std::sync::Arc::new(UdpSocket::bind("127.0.0.1:0").await.unwrap());
            Self {
                socket,
                gcs_addr,
                seq: 0,
            }
        }

        async fn send(&mut self, msg: &MavMessage) {
            let header = MavHeader {
                system_id: 1,
                component_id: 1,
                sequence: self.seq,
            };
            self.seq = self.seq.wrapping_add(1);
            let bytes = lunar_core::link::encode_v2(header, msg).unwrap();
            self.socket.send_to(&bytes, self.gcs_addr).await.unwrap();
        }

        fn clone_sender(&self) -> (std::sync::Arc<UdpSocket>, std::net::SocketAddr) {
            (std::sync::Arc::clone(&self.socket), self.gcs_addr)
        }

        async fn recv_msg(&self) -> Option<MavMessage> {
            let mut buf = [0u8; 1024];
            let res =
                tokio::time::timeout(Duration::from_millis(500), self.socket.recv(&mut buf)).await;
            if let Ok(Ok(n)) = res {
                let decoded =
                    lunar_core::link::decode_datagram(&buf[..n], std::time::Instant::now());
                let frame = decoded.into_iter().find_map(|(_, f)| f)?;
                Some(frame.message)
            } else {
                None
            }
        }
    }

    #[test]
    fn test_format_param_val() {
        assert_eq!(format_param_val(1.0), "1");
        assert_eq!(format_param_val(0.0), "0");
        assert_eq!(format_param_val(-1.0), "-1");
        assert_eq!(format_param_val(10.5), "10.5");
        assert_eq!(format_param_val(12.345), "12.345");
    }

    #[test]
    fn test_ui_param_metadata() {
        let pv = ParamValue {
            name: "FS_THR_ENABLE".to_string(),
            value: 1.0,
            raw_f32: 1.0,
            param_type: 1,
            index: 0,
        };
        let ui_p = UiParam::from_param_value(&pv);
        assert_eq!(ui_p.name, "FS_THR_ENABLE");
        assert!(ui_p.is_protected);
        assert_eq!(ui_p.formatted_value(), "1");
        assert!(!ui_p.description_str().is_empty());
    }

    #[test]
    fn test_map_param_error() {
        assert_eq!(
            map_param_error(&ParamError::NotFound("FOO".into())),
            "'FOO' parametresi bulunamadı"
        );
        assert_eq!(
            map_param_error(&ParamError::ProtectedWithoutConfirm("BAR".into())),
            "'BAR' kritik bir parametredir, yazmak için onay kutusunu işaretleyin"
        );
        assert_eq!(
            map_param_error(&ParamError::Timeout("BAZ".into())),
            "'BAZ' parametresi için araç yanıt vermedi (zaman aşımı)"
        );
        assert_eq!(
            map_param_error(&ParamError::Mismatch {
                name: "Q".into(),
                requested: 1.0,
                actual: 2.0
            }),
            "'Q' için yazılan değer doğrulanamadı (istenen: 1, okunan: 2)"
        );
    }

    #[test]
    fn test_param_file_save_and_diff_roundtrip() {
        let mut map = HashMap::new();
        map.insert("SYSID_THISMAV".to_string(), 1.0);
        map.insert("FS_THR_ENABLE".to_string(), 1.0);
        map.insert("BATT_LOW_VOLT".to_string(), 10.5);

        let content = format_param_file(&map);
        assert!(content.contains("SYSID_THISMAV,1"));
        assert!(content.contains("FS_THR_ENABLE,1"));
        assert!(content.contains("BATT_LOW_VOLT,10.5"));

        let parsed = parse_param_file(&content).unwrap();
        assert_eq!(parsed.get("SYSID_THISMAV"), Some(&1.0));
        assert_eq!(parsed.get("FS_THR_ENABLE"), Some(&1.0));
        assert_eq!(parsed.get("BATT_LOW_VOLT"), Some(&10.5));

        let mut file_map = map.clone();
        file_map.insert("BATT_LOW_VOLT".to_string(), 11.0);
        file_map.insert("NEW_PARAM".to_string(), 42.0);

        let diffs = diff_params(&map, &file_map);
        assert_eq!(diffs.len(), 2);
        let batt_diff = diffs.iter().find(|d| d.name == "BATT_LOW_VOLT").unwrap();
        assert_eq!(batt_diff.current_value, Some(10.5));
        assert_eq!(batt_diff.file_value, 11.0);

        let new_diff = diffs.iter().find(|d| d.name == "NEW_PARAM").unwrap();
        assert_eq!(new_diff.current_value, None);
        assert_eq!(new_diff.file_value, 42.0);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_fake_vehicle_pull_3_params() {
        let probe = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        let gcs_port = probe.local_addr().unwrap().port();
        drop(probe);

        let gcs_addr: std::net::SocketAddr = format!("127.0.0.1:{gcs_port}").parse().unwrap();
        let mut vehicle = FakeVehicle::new(gcs_addr).await;

        let session = Session::new(|| ());
        session.connect(&format!("udp:127.0.0.1:{gcs_port}"), None);

        // Wait until connected
        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline {
            vehicle.send(&vehicle_heartbeat()).await;
            if session.snapshot().status == SessionStatus::Connected {
                break;
            }
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
        assert_eq!(session.snapshot().status, SessionStatus::Connected);

        // Vehicle responds to PARAM_REQUEST_LIST with 3 parameters
        let params_to_send = [
            (
                "SYSID_THISMAV",
                1.0_f32,
                MavParamType::MAV_PARAM_TYPE_INT16,
                0,
            ),
            (
                "FS_THR_ENABLE",
                1.0_f32,
                MavParamType::MAV_PARAM_TYPE_INT8,
                1,
            ),
            (
                "BATT_LOW_VOLT",
                10.5_f32,
                MavParamType::MAV_PARAM_TYPE_REAL32,
                2,
            ),
        ];

        // Send heartbeats and param values
        for _ in 0..3 {
            vehicle.send(&vehicle_heartbeat()).await;
            for (name, val, ptype, idx) in params_to_send {
                vehicle
                    .send(&MavMessage::PARAM_VALUE(PARAM_VALUE_DATA {
                        param_id: str_to_param_id(name).into(),
                        param_value: val,
                        param_type: ptype,
                        param_count: 3,
                        param_index: idx,
                    }))
                    .await;
                tokio::time::sleep(Duration::from_millis(15)).await;
            }
        }

        // Wait for snapshot to receive parameters
        let deadline = Instant::now() + Duration::from_secs(3);
        let mut got_three = false;
        while Instant::now() < deadline {
            let snap = session.snapshot();
            if snap.params.len() == 3 {
                assert!(snap.params.iter().any(|p| p.name == "SYSID_THISMAV"));
                assert!(snap.params.iter().any(|p| p.name == "FS_THR_ENABLE"));
                assert!(snap.params.iter().any(|p| p.name == "BATT_LOW_VOLT"));
                assert_eq!(
                    snap.param_pull_status,
                    ParamPullStatus::Complete { total: 3 }
                );
                got_three = true;
                break;
            }
            vehicle.send(&vehicle_heartbeat()).await;
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert!(got_three, "did not receive 3 parameters");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_fake_vehicle_set_ok() {
        let probe = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        let gcs_port = probe.local_addr().unwrap().port();
        drop(probe);

        let gcs_addr: std::net::SocketAddr = format!("127.0.0.1:{gcs_port}").parse().unwrap();
        let mut vehicle = FakeVehicle::new(gcs_addr).await;

        let session = Session::new(|| ());
        session.connect(&format!("udp:127.0.0.1:{gcs_port}"), None);

        // Wait until connected
        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline {
            vehicle.send(&vehicle_heartbeat()).await;
            if session.snapshot().status == SessionStatus::Connected {
                break;
            }
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
        assert_eq!(session.snapshot().status, SessionStatus::Connected);

        // Seed with 1 param sent once
        vehicle
            .send(&MavMessage::PARAM_VALUE(PARAM_VALUE_DATA {
                param_id: str_to_param_id("SYSID_THISMAV").into(),
                param_value: 1.0,
                param_type: MavParamType::MAV_PARAM_TYPE_INT16,
                param_count: 1,
                param_index: 0,
            }))
            .await;

        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline {
            if session.snapshot().params.len() == 1 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
        assert_eq!(session.snapshot().params.len(), 1);

        let pc = session.param_client().unwrap();

        // Spawn a background task to respond with echo
        tokio::spawn(async move {
            let deadline = Instant::now() + Duration::from_secs(2);
            while Instant::now() < deadline {
                if let Some(MavMessage::PARAM_SET(data)) = vehicle.recv_msg().await {
                    let id_str = crate::params::protocol_param_id_str(&data.param_id);
                    if id_str == "SYSID_THISMAV" {
                        vehicle
                            .send(&MavMessage::PARAM_VALUE(PARAM_VALUE_DATA {
                                param_id: data.param_id,
                                param_value: data.param_value,
                                param_type: data.param_type,
                                param_count: 1,
                                param_index: 0,
                            }))
                            .await;
                        break;
                    }
                }
            }
        });

        let res = pc.set("SYSID_THISMAV", 2.0, true).await;
        assert!(res.is_ok(), "set SYSID_THISMAV should succeed: {res:?}");
        assert_eq!(res.unwrap().value, 2.0);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_fake_vehicle_set_timeout() {
        let probe = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        let gcs_port = probe.local_addr().unwrap().port();
        drop(probe);

        let gcs_addr: std::net::SocketAddr = format!("127.0.0.1:{gcs_port}").parse().unwrap();
        let mut vehicle = FakeVehicle::new(gcs_addr).await;

        let session = Session::new(|| ());
        session.connect(&format!("udp:127.0.0.1:{gcs_port}"), None);

        // Wait until connected
        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline {
            vehicle.send(&vehicle_heartbeat()).await;
            if session.snapshot().status == SessionStatus::Connected {
                break;
            }
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
        assert_eq!(session.snapshot().status, SessionStatus::Connected);

        // Seed with 1 param sent once
        vehicle
            .send(&MavMessage::PARAM_VALUE(PARAM_VALUE_DATA {
                param_id: str_to_param_id("SYSID_THISMAV").into(),
                param_value: 1.0,
                param_type: MavParamType::MAV_PARAM_TYPE_INT16,
                param_count: 1,
                param_index: 0,
            }))
            .await;

        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline {
            if session.snapshot().params.len() == 1 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
        assert_eq!(session.snapshot().params.len(), 1);

        let pc = session.param_client().unwrap();

        // Keep sending heartbeats so the vehicle stays connected while ignoring PARAM_SET
        let (hb_sock, hb_addr) = vehicle.clone_sender();
        let hb_task = tokio::spawn(async move {
            let mut seq = 0u8;
            loop {
                let header = MavHeader {
                    system_id: 1,
                    component_id: 1,
                    sequence: seq,
                };
                seq = seq.wrapping_add(1);
                let bytes = lunar_core::link::encode_v2(header, &vehicle_heartbeat()).unwrap();
                let _ = hb_sock.send_to(&bytes, hb_addr).await;
                tokio::time::sleep(Duration::from_millis(200)).await;
            }
        });

        // Vehicle intentionally does not respond to PARAM_SET
        let res = pc.set("SYSID_THISMAV", 3.0, true).await;
        hb_task.abort();
        assert!(res.is_err(), "set should timeout without echo: {res:?}");
        assert!(matches!(res.unwrap_err(), ParamError::Timeout(_)));
    }
}
