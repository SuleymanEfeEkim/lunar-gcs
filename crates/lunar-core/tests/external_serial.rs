use std::collections::VecDeque;
use std::io;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use lunar_core::link::external_serial::{
    ExternalPortInfo, ExternalSerialPort, ExternalSerialProvider, external_serial_provider,
    set_external_serial_provider,
};
use lunar_core::link::usb_ids::{PortClassification, find_autopilot_port, list_serial_ports};
use lunar_core::link::{Incoming, Link, LinkConfig, LinkError, MavMessage};
use mavlink::dialects::ardupilotmega::{
    HEARTBEAT_DATA, MavAutopilot, MavModeFlag, MavState, MavType,
};

struct FakeLoopbackPort {
    buf: Mutex<VecDeque<u8>>,
    cv: Condvar,
    close_count: AtomicUsize,
    closed: AtomicBool,
    fail_read: bool,
}

impl FakeLoopbackPort {
    fn new(fail_read: bool) -> Self {
        Self {
            buf: Mutex::new(VecDeque::new()),
            cv: Condvar::new(),
            close_count: AtomicUsize::new(0),
            closed: AtomicBool::new(false),
            fail_read,
        }
    }

    fn closes(&self) -> usize {
        self.close_count.load(Ordering::SeqCst)
    }
}

impl ExternalSerialPort for FakeLoopbackPort {
    fn read(&self, out: &mut [u8], timeout: Duration) -> io::Result<usize> {
        if self.fail_read {
            return Err(io::Error::new(
                io::ErrorKind::BrokenPipe,
                "simulated unplug",
            ));
        }
        let mut guard = self
            .buf
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if guard.is_empty() && !self.closed.load(Ordering::Acquire) {
            let (g, _) = self
                .cv
                .wait_timeout(guard, timeout)
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            guard = g;
        }
        if guard.is_empty() {
            if self.closed.load(Ordering::Acquire) {
                return Err(io::Error::new(io::ErrorKind::BrokenPipe, "closed"));
            }
            return Ok(0);
        }
        let n = guard.len().min(out.len());
        for slot in &mut out[..n] {
            if let Some(b) = guard.pop_front() {
                *slot = b;
            }
        }
        Ok(n)
    }

    fn write_all(&self, data: &[u8]) -> io::Result<()> {
        let mut guard = self
            .buf
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.extend(data);
        self.cv.notify_all();
        Ok(())
    }

    fn close(&self) {
        self.close_count.fetch_add(1, Ordering::SeqCst);
        self.closed.store(true, Ordering::Release);
        self.cv.notify_all();
    }
}

struct FakeProvider {
    last_loopback: Mutex<Option<Arc<FakeLoopbackPort>>>,
    last_error_port: Mutex<Option<Arc<FakeLoopbackPort>>>,
}

impl FakeProvider {
    fn new() -> Self {
        Self {
            last_loopback: Mutex::new(None),
            last_error_port: Mutex::new(None),
        }
    }
}

impl ExternalSerialProvider for FakeProvider {
    fn list_ports(&self) -> Vec<ExternalPortInfo> {
        vec![
            ExternalPortInfo {
                name: "fake0".to_string(),
                vid: Some(0x2DAE),
                pid: Some(0x1016),
                manufacturer: Some("CubePilot".to_string()),
                product: Some("CubeOrange+".to_string()),
            },
            ExternalPortInfo {
                name: "fake1".to_string(),
                vid: Some(0x0403),
                pid: Some(0x6001),
                manufacturer: Some("FTDI".to_string()),
                product: Some("FT232R".to_string()),
            },
        ]
    }

    fn open(&self, port: &str, _baud: u32) -> Result<Arc<dyn ExternalSerialPort>, String> {
        match port {
            "fake0" => {
                let p = Arc::new(FakeLoopbackPort::new(false));
                *self
                    .last_loopback
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(Arc::clone(&p));
                Ok(p)
            }
            "fake_err" => {
                let p = Arc::new(FakeLoopbackPort::new(true));
                *self
                    .last_error_port
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(Arc::clone(&p));
                Ok(p)
            }
            _ => Err(format!("unknown fake port {port}")),
        }
    }
}

/// All `OnceLock`-dependent provider checks run sequentially in one test so they never race.
#[tokio::test(flavor = "multi_thread")]
async fn external_serial_provider_end_to_end() {
    let provider = Arc::new(FakeProvider::new());
    assert!(external_serial_provider().is_none());
    assert!(set_external_serial_provider(provider.clone()));
    assert!(!set_external_serial_provider(provider.clone()));
    assert!(external_serial_provider().is_some());

    // 1. Provider ports appear in list_serial_ports() classified by VID/PID.
    let ports = list_serial_ports();
    let cube = ports
        .iter()
        .find(|p| p.name == "fake0")
        .expect("fake0 should appear in list_serial_ports");
    assert_eq!(cube.kind, PortClassification::Autopilot);
    assert_eq!(cube.autopilot, Some("CubePilot"));
    assert!(find_autopilot_port().is_some());

    let radio = ports
        .iter()
        .find(|p| p.name == "fake1")
        .expect("fake1 should appear in list_serial_ports");
    assert_eq!(radio.kind, PortClassification::Radio);

    // 2. Link::open over serial:fake0:115200 loops back a HEARTBEAT frame.
    let cfg: LinkConfig = "serial:fake0:115200".parse().unwrap();
    let mut link = Link::open(cfg).await.unwrap();
    let hb = MavMessage::HEARTBEAT(HEARTBEAT_DATA {
        custom_mode: 4,
        mavtype: MavType::MAV_TYPE_QUADROTOR,
        autopilot: MavAutopilot::MAV_AUTOPILOT_ARDUPILOTMEGA,
        base_mode: MavModeFlag::empty(),
        system_status: MavState::MAV_STATE_STANDBY,
        mavlink_version: 3,
    });
    link.sender().send(&hb).await.unwrap();

    let incoming = tokio::time::timeout(Duration::from_secs(2), link.recv())
        .await
        .expect("timed out waiting for looped-back HEARTBEAT")
        .expect("link closed unexpectedly");
    match incoming {
        Incoming::Frame(frame) => {
            assert!(matches!(frame.message, MavMessage::HEARTBEAT(_)));
        }
        Incoming::Rejected(r) => panic!("unexpected rejected frame: {r:?}"),
    }

    // 3. Dropping the link calls close() exactly once.
    drop(link);
    tokio::time::sleep(Duration::from_millis(250)).await;
    let opened_loopback = provider.last_loopback.lock().unwrap().take().unwrap();
    assert_eq!(opened_loopback.closes(), 1);

    // 4. A read error closes the link.
    let err_cfg: LinkConfig = "serial:fake_err:115200".parse().unwrap();
    let mut err_link = Link::open(err_cfg).await.unwrap();
    let closed_ev = tokio::time::timeout(Duration::from_secs(2), err_link.recv())
        .await
        .expect("timed out waiting for read error to close link");
    assert!(closed_ev.is_none());
    drop(err_link);
    tokio::time::sleep(Duration::from_millis(250)).await;
    let opened_err = provider.last_error_port.lock().unwrap().take().unwrap();
    assert_eq!(opened_err.closes(), 1);

    // 5. Open failure surfaces as LinkError::Serial.
    let missing_cfg: LinkConfig = "serial:missing:115200".parse().unwrap();
    let err = Link::open(missing_cfg).await.unwrap_err();
    assert!(matches!(err, LinkError::Serial(ref msg) if msg.contains("missing")));
}
