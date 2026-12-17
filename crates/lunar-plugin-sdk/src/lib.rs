//! lunar-plugin-sdk — synchronous, line-based JSON-RPC 2.0 SDK for LunarUAV plugins.
//!
//! # Example
//!
//! ```no_run
//! use lunar_plugin_sdk::{run, HostHandle, InitContext, InitResult, Plugin};
//! use serde_json::Value;
//!
//! struct MyPlugin;
//!
//! impl Plugin for MyPlugin {
//!     fn initialize(&mut self, _ctx: &InitContext) -> Result<InitResult, String> {
//!         Ok(InitResult::default())
//!     }
//!     fn start(&mut self, host: &HostHandle) {
//!         host.notify_ui("info", "My plugin started");
//!     }
//! }
//!
//! fn main() -> std::process::ExitCode {
//!     run(MyPlugin)
//! }
//! ```

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub use lunar_plugin_host::rpc::{
    self, INTERNAL_ERROR, INVALID_PARAMS, INVALID_REQUEST, METHOD_NOT_FOUND, Message,
    NOT_CONNECTED, Notification, PARSE_ERROR, PERMISSION_DENIED, PROTECTED_PARAM, Request,
    Response, RpcError, RpcId, RpcParseError, TIMEOUT, encode, parse_line,
};
pub use serde_json::Value;

fn default_lang() -> String {
    "tr".to_string()
}

/// Initialization context delivered by the host during the `initialize` request.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct InitContext {
    #[serde(default)]
    pub core_api: String,
    #[serde(default)]
    pub plugin_config: Value,
    #[serde(default)]
    pub granted_permissions: Vec<String>,
    #[serde(default)]
    pub dependencies: HashMap<String, String>,
    #[serde(default)]
    pub data_dir: Option<PathBuf>,
    #[serde(default = "default_lang")]
    pub lang: String,
}

impl InitContext {
    /// Returns `true` when the active UI language is English (`"en"`).
    pub fn is_english(&self) -> bool {
        self.lang.eq_ignore_ascii_case("en")
    }
}

impl Default for InitContext {
    fn default() -> Self {
        Self {
            core_api: "1.0".to_string(),
            plugin_config: Value::Null,
            granted_permissions: Vec::new(),
            dependencies: HashMap::new(),
            data_dir: None,
            lang: default_lang(),
        }
    }
}

/// Typed snapshot of vehicle telemetry delivered on the `"telemetry"` bus topic.
#[derive(Debug, Clone, Default, PartialEq, serde::Deserialize)]
#[serde(default)]
pub struct Telemetry {
    pub connected: bool,
    pub sysid: Option<u8>,
    pub armed: Option<bool>,
    pub mode: Option<String>,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    pub alt: Option<f32>,
    pub alt_msl: Option<f32>,
    pub heading: Option<f32>,
    pub groundspeed: Option<f32>,
    pub climb: Option<f32>,
    pub roll: Option<f32>,
    pub pitch: Option<f32>,
    pub gps_fix: Option<String>,
    pub satellites: Option<u8>,
    pub hdop: Option<f32>,
    pub battery_voltage: Option<f32>,
    pub battery_current: Option<f32>,
    pub battery_percent: Option<i8>,
    pub home_lat: Option<f64>,
    pub home_lon: Option<f64>,
    pub dist_home_m: Option<f32>,
    pub ekf_variance_max: Option<f32>,
    pub time_unix_ms: Option<u64>,
}

impl Telemetry {
    /// Parse a telemetry JSON object into [`Telemetry`]. Returns `None` if `v` is not a valid telemetry object.
    pub fn from_value(v: &Value) -> Option<Self> {
        if !v.is_object() {
            return None;
        }
        serde_json::from_value(v.clone()).ok()
    }
}

/// Subscribe to the host `"telemetry"` bus topic at `max_hz` (clamped by the host to 0.1–10 Hz).
pub fn subscribe_telemetry(host: &HostHandle, max_hz: f64) -> Result<(), (i64, String)> {
    host.call(
        "bus.subscribe",
        serde_json::json!({
            "topic": "telemetry",
            "max_hz": max_hz,
        }),
    )
    .map(|_| ())
}

/// Initialization result returned by [`Plugin::initialize`].
#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct InitResult {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub provides: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub topics: Vec<String>,
}

impl InitResult {
    /// Create a new, empty initialization result.
    pub fn new() -> Self {
        Self::default()
    }

    /// Set provided capabilities.
    pub fn provides(mut self, provides: Vec<String>) -> Self {
        self.provides = provides;
        self
    }

    /// Set published topics.
    pub fn topics(mut self, topics: Vec<String>) -> Self {
        self.topics = topics;
        self
    }
}

/// Core trait implemented by every LunarUAV plugin.
pub trait Plugin {
    /// Handle `initialize` request from the host.
    fn initialize(&mut self, ctx: &InitContext) -> Result<InitResult, String>;

    /// Handle `start` notification once all dependencies are ready.
    fn start(&mut self, _host: &HostHandle) {}

    /// Handle `bus.event` telemetry or bus notification from the host.
    fn on_event(&mut self, _topic: &str, _data: &Value, _host: &HostHandle) {}

    /// Handle incoming request from host or other plugins.
    fn on_request(
        &mut self,
        method: &str,
        _params: &Value,
        _host: &HostHandle,
    ) -> Result<Value, (i64, String)> {
        Err((METHOD_NOT_FOUND, format!("method not found: {method}")))
    }

    /// Clean up before exit when `shutdown` request or notification is received.
    fn shutdown(&mut self) {}
}

#[cfg(not(test))]
const DEFAULT_CALL_TIMEOUT: Duration = Duration::from_secs(10);
#[cfg(test)]
const DEFAULT_CALL_TIMEOUT: Duration = Duration::from_millis(200);

#[derive(Default)]
struct PendingState {
    pending: HashMap<RpcId, std::sync::mpsc::Sender<Response>>,
    early: HashMap<RpcId, Response>,
}

struct HostHandleInner {
    writer: Mutex<Box<dyn Write + Send>>,
    next_id: AtomicI64,
    state: Mutex<PendingState>,
    call_timeout: Mutex<Duration>,
}

/// Cloneable handle for communicating with the host over stdout / stderr.
#[derive(Clone)]
pub struct HostHandle {
    inner: Arc<HostHandleInner>,
}

impl HostHandle {
    /// Create a new `HostHandle` wrapping a thread-safe writer.
    pub fn new(writer: Box<dyn Write + Send>) -> Self {
        Self {
            inner: Arc::new(HostHandleInner {
                writer: Mutex::new(writer),
                next_id: AtomicI64::new(1),
                state: Mutex::new(PendingState::default()),
                call_timeout: Mutex::new(DEFAULT_CALL_TIMEOUT),
            }),
        }
    }

    /// Set the timeout for `call` requests (builder pattern).
    pub fn with_call_timeout(self, timeout: Duration) -> Self {
        self.set_call_timeout(timeout);
        self
    }

    /// Set the timeout for `call` requests.
    pub fn set_call_timeout(&self, timeout: Duration) {
        let mut t = match self.inner.call_timeout.lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        };
        *t = timeout;
    }

    /// Notify the user interface (`ui.notify`).
    pub fn notify_ui(&self, level: impl AsRef<str>, text: impl AsRef<str>) {
        let notif = Notification::new(
            "ui.notify",
            serde_json::json!({
                "level": level.as_ref(),
                "text": text.as_ref(),
            }),
        );
        let _ = self.send_message(&Message::Notification(notif));
    }

    /// Publish data to the plugin's bus topic (`bus.publish`).
    pub fn publish(&self, topic: impl AsRef<str>, data: Value) {
        let notif = Notification::new(
            "bus.publish",
            serde_json::json!({
                "topic": topic.as_ref(),
                "data": data,
            }),
        );
        let _ = self.send_message(&Message::Notification(notif));
    }

    /// Send a request to the host and block until the correlated response arrives.
    pub fn call(&self, method: impl AsRef<str>, params: Value) -> Result<Value, (i64, String)> {
        let id_num = self.inner.next_id.fetch_add(1, Ordering::SeqCst);
        let id = RpcId::Num(id_num);

        let (tx, rx) = std::sync::mpsc::channel();
        {
            let mut state = match self.inner.state.lock() {
                Ok(g) => g,
                Err(p) => p.into_inner(),
            };
            if let Some(resp) = state.early.remove(&id) {
                drop(state);
                let req = Request::new(id, method.as_ref(), params);
                if let Err(e) = self.send_message(&Message::Request(req)) {
                    return Err((INTERNAL_ERROR, e));
                }
                if let Some(err) = resp.error {
                    return Err((err.code, err.message));
                } else {
                    return Ok(resp.result.unwrap_or(Value::Null));
                }
            }
            state.pending.insert(id.clone(), tx);
        }

        let req = Request::new(id.clone(), method.as_ref(), params);
        if let Err(e) = self.send_message(&Message::Request(req)) {
            let mut state = match self.inner.state.lock() {
                Ok(g) => g,
                Err(p) => p.into_inner(),
            };
            state.pending.remove(&id);
            return Err((INTERNAL_ERROR, e));
        }

        let timeout = {
            let t = match self.inner.call_timeout.lock() {
                Ok(g) => g,
                Err(p) => p.into_inner(),
            };
            *t
        };

        let resp = match rx.recv_timeout(timeout) {
            Ok(resp) => resp,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                let mut state = match self.inner.state.lock() {
                    Ok(g) => g,
                    Err(p) => p.into_inner(),
                };
                state.pending.remove(&id);
                return Err((TIMEOUT, "Host yanıt vermedi".into()));
            }
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                let mut state = match self.inner.state.lock() {
                    Ok(g) => g,
                    Err(p) => p.into_inner(),
                };
                state.pending.remove(&id);
                return Err((INTERNAL_ERROR, "channel closed".to_string()));
            }
        };

        if let Some(err) = resp.error {
            Err((err.code, err.message))
        } else {
            Ok(resp.result.unwrap_or(Value::Null))
        }
    }

    /// Log a message directly to `stderr`.
    pub fn log(&self, text: impl AsRef<str>) {
        eprintln!("{}", text.as_ref());
    }

    fn send_message(&self, msg: &Message) -> Result<(), String> {
        let encoded = encode(msg).map_err(|e| e.to_string())?;
        let mut writer = match self.inner.writer.lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        };
        writer
            .write_all(encoded.as_bytes())
            .map_err(|e| e.to_string())?;
        writer.flush().map_err(|e| e.to_string())?;
        Ok(())
    }

    pub(crate) fn send_response(&self, resp: &Response) {
        let _ = self.send_message(&Message::Response(resp.clone()));
    }

    pub(crate) fn route_response(&self, resp: Response) {
        let mut state = match self.inner.state.lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        };
        if let Some(tx) = state.pending.remove(&resp.id) {
            let _ = tx.send(resp);
        } else {
            state.early.insert(resp.id.clone(), resp);
        }
    }
}

enum ReaderEvent {
    Request(Request),
    Notification(Notification),
    ParseError(Option<RpcId>),
    ReadError(String),
}

/// Run a plugin reading from `stdin` and writing to `stdout`.
pub fn run<P: Plugin>(plugin: P) -> ExitCode {
    let stdin = BufReader::new(std::io::stdin());
    let stdout = std::io::stdout();
    run_with(plugin, stdin, stdout)
}

/// Run a plugin with custom reader and writer (used for in-memory testing).
pub fn run_with<P, R, W>(mut plugin: P, mut reader: R, writer: W) -> ExitCode
where
    P: Plugin,
    R: BufRead + Send + 'static,
    W: Write + Send + 'static,
{
    let host = HostHandle::new(Box::new(writer));
    let host_for_reader = host.clone();
    let (tx, rx) = std::sync::mpsc::channel();

    let _ = std::thread::spawn(move || {
        let mut line = String::new();
        loop {
            line.clear();
            match reader.read_line(&mut line) {
                Ok(0) => break,
                Ok(_) => {
                    let trimmed = line.trim();
                    if trimmed.is_empty() {
                        continue;
                    }
                    match parse_line(trimmed) {
                        Ok(Message::Response(resp)) => {
                            host_for_reader.route_response(resp);
                        }
                        Ok(Message::Request(req)) => {
                            if tx.send(ReaderEvent::Request(req)).is_err() {
                                break;
                            }
                        }
                        Ok(Message::Notification(notif)) => {
                            if tx.send(ReaderEvent::Notification(notif)).is_err() {
                                break;
                            }
                        }
                        Err(_) => {
                            let maybe_id = serde_json::from_str::<Value>(trimmed)
                                .ok()
                                .and_then(|val| val.get("id").cloned())
                                .and_then(|id_val| serde_json::from_value::<RpcId>(id_val).ok());
                            if tx.send(ReaderEvent::ParseError(maybe_id)).is_err() {
                                break;
                            }
                        }
                    }
                }
                Err(e) => {
                    let _ = tx.send(ReaderEvent::ReadError(e.to_string()));
                    break;
                }
            }
        }
    });

    while let Ok(msg) = rx.recv() {
        match msg {
            ReaderEvent::Request(req) => match req.method.as_str() {
                "initialize" => {
                    let ctx: InitContext = match serde_json::from_value(req.params) {
                        Ok(c) => c,
                        Err(e) => {
                            host.send_response(&Response::err(
                                req.id,
                                INVALID_PARAMS,
                                format!("invalid initialize parameters: {e}"),
                            ));
                            continue;
                        }
                    };
                    match plugin.initialize(&ctx) {
                        Ok(res) => {
                            let val = match serde_json::to_value(&res) {
                                Ok(v) => v,
                                Err(e) => {
                                    host.send_response(&Response::err(
                                        req.id,
                                        INTERNAL_ERROR,
                                        format!("failed to serialize InitResult: {e}"),
                                    ));
                                    continue;
                                }
                            };
                            host.send_response(&Response::ok(req.id, val));
                        }
                        Err(err) => {
                            host.send_response(&Response::err(req.id, INTERNAL_ERROR, err));
                        }
                    }
                }
                "ping" => {
                    host.send_response(&Response::ok(req.id, Value::String("pong".to_string())));
                }
                "shutdown" => {
                    plugin.shutdown();
                    host.send_response(&Response::ok(req.id, serde_json::json!({ "clean": true })));
                    return ExitCode::SUCCESS;
                }
                method => match plugin.on_request(method, &req.params, &host) {
                    Ok(val) => {
                        host.send_response(&Response::ok(req.id, val));
                    }
                    Err((code, msg)) => {
                        host.send_response(&Response::err(req.id, code, msg));
                    }
                },
            },
            ReaderEvent::Notification(notif) => match notif.method.as_str() {
                "start" => {
                    plugin.start(&host);
                }
                "bus.event" => {
                    let topic = notif
                        .params
                        .get("topic")
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    let data = notif.params.get("data").unwrap_or(&Value::Null);
                    plugin.on_event(topic, data, &host);
                }
                "shutdown" => {
                    plugin.shutdown();
                    return ExitCode::SUCCESS;
                }
                _ => {}
            },
            ReaderEvent::ParseError(maybe_id) => {
                if let Some(id) = maybe_id {
                    host.send_response(&Response::err(id, PARSE_ERROR, "parse error"));
                }
            }
            ReaderEvent::ReadError(err) => {
                eprintln!("error reading stdin: {err}");
                plugin.shutdown();
                return ExitCode::from(1);
            }
        }
    }

    plugin.shutdown();
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::io::Cursor;

    #[derive(Clone, Default)]
    struct SharedBuffer(Arc<Mutex<Vec<u8>>>);

    impl Write for SharedBuffer {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            let mut guard = self.0.lock().expect("lock buffer");
            guard.write(buf)
        }

        fn flush(&mut self) -> std::io::Result<()> {
            let mut guard = self.0.lock().expect("lock buffer");
            guard.flush()
        }
    }

    struct TestPlugin {
        started: bool,
        events: Vec<(String, Value)>,
        shutdown_called: bool,
    }

    impl TestPlugin {
        fn new() -> Self {
            Self {
                started: false,
                events: Vec::new(),
                shutdown_called: false,
            }
        }
    }

    impl Plugin for TestPlugin {
        fn initialize(&mut self, _ctx: &InitContext) -> Result<InitResult, String> {
            Ok(InitResult {
                provides: vec!["demo-source".to_string()],
                topics: vec!["state".to_string()],
            })
        }

        fn start(&mut self, host: &HostHandle) {
            self.started = true;
            host.notify_ui("info", "Örnek eklenti A çalışıyor");
        }

        fn on_event(&mut self, topic: &str, data: &Value, _host: &HostHandle) {
            self.events.push((topic.to_string(), data.clone()));
        }

        fn on_request(
            &mut self,
            method: &str,
            _params: &Value,
            _host: &HostHandle,
        ) -> Result<Value, (i64, String)> {
            match method {
                "demo.hello" => Ok(json!({ "mesaj": "merhaba" })),
                _ => Err((METHOD_NOT_FOUND, format!("method not found: {method}"))),
            }
        }

        fn shutdown(&mut self) {
            self.shutdown_called = true;
        }
    }

    #[test]
    fn test_lifecycle_sequence() {
        let input = concat!(
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"core_api":"1.0"}}"#,
            "\n",
            r#"{"jsonrpc":"2.0","method":"start","params":{}}"#,
            "\n",
            r#"{"jsonrpc":"2.0","id":2,"method":"ping","params":{}}"#,
            "\n",
            r#"{"jsonrpc":"2.0","method":"bus.event","params":{"topic":"state","data":{"alt":10.5}}}"#,
            "\n",
            r#"{"jsonrpc":"2.0","id":3,"method":"demo.hello","params":{}}"#,
            "\n",
            r#"{"jsonrpc":"2.0","id":4,"method":"shutdown","params":{}}"#,
            "\n"
        );

        let reader = Cursor::new(input.as_bytes().to_vec());
        let writer = SharedBuffer::default();
        let writer_clone = writer.clone();

        let plugin = TestPlugin::new();
        let code = run_with(plugin, reader, writer);
        assert_eq!(code, ExitCode::SUCCESS);

        let output_bytes = writer_clone.0.lock().expect("lock output").clone();
        let output_str = String::from_utf8(output_bytes).expect("utf8 output");
        let lines: Vec<&str> = output_str.lines().collect();

        assert_eq!(lines.len(), 5);

        // 1. initialize response
        let msg1 = parse_line(lines[0]).expect("parse line 0");
        match msg1 {
            Message::Response(resp) => {
                assert_eq!(resp.id, RpcId::Num(1));
                assert_eq!(
                    resp.result,
                    Some(json!({
                        "provides": ["demo-source"],
                        "topics": ["state"]
                    }))
                );
            }
            _ => panic!("expected response"),
        }

        // 2. start notification sent from plugin: ui.notify
        let msg2 = parse_line(lines[1]).expect("parse line 1");
        match msg2 {
            Message::Notification(notif) => {
                assert_eq!(notif.method, "ui.notify");
                assert_eq!(
                    notif.params,
                    json!({
                        "level": "info",
                        "text": "Örnek eklenti A çalışıyor"
                    })
                );
            }
            _ => panic!("expected notification"),
        }

        // 3. ping response
        let msg3 = parse_line(lines[2]).expect("parse line 2");
        match msg3 {
            Message::Response(resp) => {
                assert_eq!(resp.id, RpcId::Num(2));
                assert_eq!(resp.result, Some(json!("pong")));
            }
            _ => panic!("expected response"),
        }

        // 4. demo.hello response
        let msg4 = parse_line(lines[3]).expect("parse line 3");
        match msg4 {
            Message::Response(resp) => {
                assert_eq!(resp.id, RpcId::Num(3));
                assert_eq!(resp.result, Some(json!({ "mesaj": "merhaba" })));
            }
            _ => panic!("expected response"),
        }

        // 5. shutdown response
        let msg5 = parse_line(lines[4]).expect("parse line 4");
        match msg5 {
            Message::Response(resp) => {
                assert_eq!(resp.id, RpcId::Num(4));
                assert_eq!(resp.result, Some(json!({ "clean": true })));
            }
            _ => panic!("expected response"),
        }
    }

    #[test]
    fn test_malformed_lines_and_unknown_method() {
        let input = concat!(
            "not even json\n",
            "   \n",
            r#"{"invalid json"#,
            "\n",
            r#"{"id":99,"bad":"msg"}"#,
            "\n",
            r#"{"jsonrpc":"2.0","id":"req-str","invalid":true}"#,
            "\n",
            r#"{"jsonrpc":"2.0","id":100,"method":"unknown.method","params":{}}"#,
            "\n",
            r#"{"jsonrpc":"2.0","id":101,"method":"shutdown"}"#,
            "\n"
        );

        let reader = Cursor::new(input.as_bytes().to_vec());
        let writer = SharedBuffer::default();
        let writer_clone = writer.clone();

        let plugin = TestPlugin::new();
        let code = run_with(plugin, reader, writer);
        assert_eq!(code, ExitCode::SUCCESS);

        let output_bytes = writer_clone.0.lock().expect("lock output").clone();
        let output_str = String::from_utf8(output_bytes).expect("utf8 output");
        let lines: Vec<&str> = output_str.lines().collect();

        assert_eq!(lines.len(), 4);

        // Line 0: error response for id 99 (PARSE_ERROR)
        let msg0 = parse_line(lines[0]).expect("parse line 0");
        match msg0 {
            Message::Response(resp) => {
                assert_eq!(resp.id, RpcId::Num(99));
                let err = resp.error.expect("error present");
                assert_eq!(err.code, PARSE_ERROR);
            }
            _ => panic!("expected response"),
        }

        // Line 1: error response for id "req-str" (PARSE_ERROR)
        let msg1 = parse_line(lines[1]).expect("parse line 1");
        match msg1 {
            Message::Response(resp) => {
                assert_eq!(resp.id, RpcId::Str("req-str".to_string()));
                let err = resp.error.expect("error present");
                assert_eq!(err.code, PARSE_ERROR);
            }
            _ => panic!("expected response"),
        }

        // Line 2: error response for unknown.method (METHOD_NOT_FOUND)
        let msg2 = parse_line(lines[2]).expect("parse line 2");
        match msg2 {
            Message::Response(resp) => {
                assert_eq!(resp.id, RpcId::Num(100));
                let err = resp.error.expect("error present");
                assert_eq!(err.code, METHOD_NOT_FOUND);
            }
            _ => panic!("expected response"),
        }

        // Line 3: shutdown response
        let msg3 = parse_line(lines[3]).expect("parse line 3");
        match msg3 {
            Message::Response(resp) => {
                assert_eq!(resp.id, RpcId::Num(101));
                assert_eq!(resp.result, Some(json!({ "clean": true })));
            }
            _ => panic!("expected response"),
        }
    }

    #[test]
    fn test_call_correlation_with_worker_thread() {
        let input = concat!(
            r#"{"jsonrpc":"2.0","method":"start","params":{}}"#,
            "\n",
            r#"{"jsonrpc":"2.0","id":1,"result":{"status":"ok","value":42}}"#,
            "\n",
            r#"{"jsonrpc":"2.0","id":2,"method":"shutdown","params":{}}"#,
            "\n"
        );

        let reader = Cursor::new(input.as_bytes().to_vec());
        let writer = SharedBuffer::default();

        struct CallInStartPlugin {
            result: Arc<Mutex<Option<Value>>>,
        }

        impl Plugin for CallInStartPlugin {
            fn initialize(&mut self, _ctx: &InitContext) -> Result<InitResult, String> {
                Ok(InitResult::default())
            }

            fn start(&mut self, host: &HostHandle) {
                let res = host
                    .call("service.do_something", json!({"x": 10}))
                    .expect("call ok");
                let mut guard = self.result.lock().expect("lock result");
                *guard = Some(res);
            }
        }

        let result = Arc::new(Mutex::new(None));
        let plugin = CallInStartPlugin {
            result: Arc::clone(&result),
        };

        let code = run_with(plugin, reader, writer);
        assert_eq!(code, ExitCode::SUCCESS);

        let stored = result.lock().expect("lock result").clone();
        assert_eq!(stored, Some(json!({"status": "ok", "value": 42})));
    }

    #[test]
    fn test_call_timeout_when_no_response() {
        let writer = SharedBuffer::default();
        let host = HostHandle::new(Box::new(writer)).with_call_timeout(Duration::from_millis(50));
        let err = host
            .call("unresponsive.service", json!({}))
            .expect_err("call should timeout");
        assert_eq!(err.0, TIMEOUT);
        assert_eq!(err.1, "Host yanıt vermedi");
    }

    #[test]
    fn test_publish_and_log() {
        let writer = SharedBuffer::default();
        let host = HostHandle::new(Box::new(writer.clone()));

        host.publish("custom/telemetry", json!({"speed": 15.2}));
        host.log("test log output");

        let output_bytes = writer.0.lock().expect("lock output").clone();
        let output_str = String::from_utf8(output_bytes).expect("utf8 output");
        let msg = parse_line(output_str.trim()).expect("parse publish line");
        match msg {
            Message::Notification(notif) => {
                assert_eq!(notif.method, "bus.publish");
                assert_eq!(
                    notif.params,
                    json!({
                        "topic": "custom/telemetry",
                        "data": {"speed": 15.2}
                    })
                );
            }
            _ => panic!("expected notification"),
        }
    }

    #[test]
    fn test_init_context_defaults_and_is_english() {
        let def = InitContext::default();
        assert_eq!(def.data_dir, None);
        assert_eq!(def.lang, "tr");
        assert!(!def.is_english());

        let parsed: InitContext = serde_json::from_value(json!({
            "core_api": "1",
            "data_dir": "/tmp/plugins/test/files",
            "lang": "en"
        }))
        .expect("parse init context");
        assert_eq!(
            parsed.data_dir,
            Some(PathBuf::from("/tmp/plugins/test/files"))
        );
        assert_eq!(parsed.lang, "en");
        assert!(parsed.is_english());
    }

    #[test]
    fn test_telemetry_from_value_old_new_and_nulls() {
        // Old 8-key payload parses cleanly
        let old_payload = json!({
            "armed": true,
            "mode": "LOITER",
            "lat": 41.01,
            "lon": 28.98,
            "alt": 15.5,
            "battery_voltage": 22.1,
            "battery_percent": 75,
            "gps_fix": "3D_FIX"
        });
        let old_tel = Telemetry::from_value(&old_payload).expect("old 8-key payload");
        assert!(!old_tel.connected);
        assert_eq!(old_tel.armed, Some(true));
        assert_eq!(old_tel.mode.as_deref(), Some("LOITER"));
        assert_eq!(old_tel.lat, Some(41.01));
        assert_eq!(old_tel.lon, Some(28.98));
        assert_eq!(old_tel.alt, Some(15.5));
        assert_eq!(old_tel.battery_voltage, Some(22.1));
        assert_eq!(old_tel.battery_percent, Some(75));
        assert_eq!(old_tel.gps_fix.as_deref(), Some("3D_FIX"));
        assert_eq!(old_tel.sysid, None);
        assert_eq!(old_tel.dist_home_m, None);

        // Full 24-key payload + unknown field ignored
        let full_payload = json!({
            "connected": true,
            "sysid": 2,
            "armed": false,
            "mode": "GUIDED",
            "lat": 39.9,
            "lon": 32.8,
            "alt": 30.0,
            "alt_msl": 930.0,
            "heading": 180.5,
            "groundspeed": 8.4,
            "climb": -0.5,
            "roll": 1.2,
            "pitch": -2.4,
            "gps_fix": "RTK_FIXED",
            "satellites": 18,
            "hdop": 0.7,
            "battery_voltage": 24.1,
            "battery_current": 14.5,
            "battery_percent": 88,
            "home_lat": 39.9001,
            "home_lon": 32.8001,
            "dist_home_m": 14.0,
            "ekf_variance_max": 0.08,
            "time_unix_ms": 1_700_000_000_123_u64,
            "extra_future_field": "ignored"
        });
        let full_tel = Telemetry::from_value(&full_payload).expect("full payload");
        assert!(full_tel.connected);
        assert_eq!(full_tel.sysid, Some(2));
        assert_eq!(full_tel.armed, Some(false));
        assert_eq!(full_tel.mode.as_deref(), Some("GUIDED"));
        assert_eq!(full_tel.alt_msl, Some(930.0));
        assert_eq!(full_tel.heading, Some(180.5));
        assert_eq!(full_tel.groundspeed, Some(8.4));
        assert_eq!(full_tel.climb, Some(-0.5));
        assert_eq!(full_tel.roll, Some(1.2));
        assert_eq!(full_tel.pitch, Some(-2.4));
        assert_eq!(full_tel.satellites, Some(18));
        assert_eq!(full_tel.hdop, Some(0.7));
        assert_eq!(full_tel.battery_current, Some(14.5));
        assert_eq!(full_tel.home_lat, Some(39.9001));
        assert_eq!(full_tel.home_lon, Some(32.8001));
        assert_eq!(full_tel.dist_home_m, Some(14.0));
        assert_eq!(full_tel.ekf_variance_max, Some(0.08));
        assert_eq!(full_tel.time_unix_ms, Some(1_700_000_000_123));

        // Explicit nulls -> None
        let null_payload = json!({
            "connected": false,
            "armed": null,
            "mode": null,
            "lat": null,
            "lon": null,
            "alt": null,
            "alt_msl": null,
            "satellites": null,
            "dist_home_m": null
        });
        let null_tel = Telemetry::from_value(&null_payload).expect("null payload");
        assert_eq!(null_tel, Telemetry::default());

        // Non-object -> None
        assert_eq!(Telemetry::from_value(&Value::Null), None);
        assert_eq!(Telemetry::from_value(&json!([1, 2, 3])), None);
    }
}
