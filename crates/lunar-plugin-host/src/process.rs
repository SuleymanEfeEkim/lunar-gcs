//! Child process management and line-based JSON-RPC communication for plugins (SPEC 4.1).

use std::collections::{HashMap, VecDeque};
use std::ffi::OsStr;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, Command};
use tokio::sync::{mpsc, oneshot};

use crate::manifest::DiscoveredPlugin;
use crate::rpc::{self, Message, Response};

const MAX_LINE_LEN: usize = 1024 * 1024; // 1 MiB
const STDERR_RING_BUFFER_CAPACITY: usize = 200;

/// Errors that can occur during plugin process lifecycle and communication.
#[derive(Debug, thiserror::Error)]
pub enum ProcessError {
    #[error("no entrypoint found in plugin manifest")]
    NoEntrypoint,
    #[error("bad path: {0}")]
    BadPath(String),
    #[error("failed to spawn process: {0}")]
    Spawn(String),
    #[error("I/O error: {0}")]
    Io(String),
    #[error("operation timed out")]
    Timeout,
    #[error("process or channel closed")]
    Closed,
    #[error("RPC error ({code}): {message}")]
    Rpc { code: i64, message: String },
}

impl From<std::io::Error> for ProcessError {
    fn from(err: std::io::Error) -> Self {
        Self::Io(err.to_string())
    }
}

fn validate_relative_path(path_str: &str) -> Result<(), ProcessError> {
    if path_str.trim().is_empty() {
        return Err(ProcessError::BadPath("path cannot be empty".to_string()));
    }
    let p = Path::new(path_str);
    if p.is_absolute() {
        return Err(ProcessError::BadPath(format!(
            "path '{path_str}' must not be absolute"
        )));
    }
    // Only plain names (and ".") may appear: this rejects "..", but also
    // Windows drive-relative ("C:foo") and root-relative ("\foo") paths,
    // which are not "absolute" yet still escape the plugin folder.
    for comp in p.components() {
        if !matches!(comp, Component::Normal(_) | Component::CurDir) {
            return Err(ProcessError::BadPath(format!(
                "path '{path_str}' must stay inside the plugin folder"
            )));
        }
    }
    Ok(())
}

/// Resolves the executable program and arguments for a plugin entrypoint.
///
/// - `entrypoint.bin`: `<plugin dir>/<bin>` (on Windows appends `.exe` if the file without it does not exist)
/// - `entrypoint.main_py`: `python3` (non-Windows) or, on Windows, the `py -3` launcher when it is on
///   `PATH` (python.org installs; plain `python` is often only the Microsoft Store stub) and
///   `python` otherwise, with `[<plugin dir>/<main_py>]`
/// - neither: `ProcessError::NoEntrypoint`
/// - entrypoint containing `..` or absolute paths: `ProcessError::BadPath`
pub fn resolve_command(plugin: &DiscoveredPlugin) -> Result<(PathBuf, Vec<String>), ProcessError> {
    let entrypoint = plugin
        .manifest
        .entrypoint
        .as_ref()
        .ok_or(ProcessError::NoEntrypoint)?;

    if let Some(ref bin_rel) = entrypoint.bin {
        validate_relative_path(bin_rel)?;
        #[cfg_attr(not(windows), allow(unused_mut))]
        let mut target_path = plugin.path.join(bin_rel);

        #[cfg(windows)]
        {
            if !target_path.exists() {
                let is_exe = target_path
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|e| e.eq_ignore_ascii_case("exe"))
                    .unwrap_or(false);
                if !is_exe {
                    let mut os = target_path.into_os_string();
                    os.push(".exe");
                    target_path = PathBuf::from(os);
                }
            }
        }

        Ok((target_path, Vec::new()))
    } else if let Some(ref py_rel) = entrypoint.main_py {
        validate_relative_path(py_rel)?;
        let script_path = plugin.path.join(py_rel);

        let script = script_path.to_string_lossy().to_string();
        if cfg!(windows) {
            if let Some(launcher) = find_on_path("py.exe") {
                return Ok((launcher, vec!["-3".to_string(), script]));
            }
            Ok((PathBuf::from("python"), vec![script]))
        } else {
            Ok((PathBuf::from("python3"), vec![script]))
        }
    } else {
        Err(ProcessError::NoEntrypoint)
    }
}

/// Returns the first `PATH` entry that contains `file`.
fn find_on_path(file: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|dir| dir.join(file))
        .find(|candidate| candidate.is_file())
}

/// An active plugin child process communicating over JSON-RPC 2.0 lines.
pub struct PluginProcess {
    stdin: Arc<tokio::sync::Mutex<ChildStdin>>,
    child: Child,
    pending: Arc<Mutex<HashMap<String, oneshot::Sender<Response>>>>,
    incoming_rx: Mutex<Option<mpsc::UnboundedReceiver<Message>>>,
    stderr_lines: Arc<Mutex<VecDeque<String>>>,
    next_id: AtomicI64,
    exit_status: Option<i32>,
}

fn handle_stdout_line(
    line: &str,
    pending: &Arc<Mutex<HashMap<String, oneshot::Sender<Response>>>>,
    incoming_tx: &mpsc::UnboundedSender<Message>,
) {
    if line.trim().is_empty() {
        return;
    }
    match rpc::parse_line(line) {
        Ok(Message::Response(resp)) => {
            let id_str = resp.id.to_string();
            let sender = match pending.lock() {
                Ok(mut map) => map.remove(&id_str),
                Err(e) => e.into_inner().remove(&id_str),
            };
            if let Some(tx) = sender {
                let _ = tx.send(resp);
            } else {
                tracing::warn!("Received response for unknown request id: {id_str}");
            }
        }
        Ok(msg @ Message::Request(_)) | Ok(msg @ Message::Notification(_)) => {
            let _ = incoming_tx.send(msg);
        }
        Err(e) => {
            tracing::warn!("Failed to parse line from plugin: {e}");
        }
    }
}

impl PluginProcess {
    /// Spawns a new plugin child process with piped stdin/stdout/stderr.
    pub async fn spawn(
        program: impl AsRef<Path>,
        args: &[impl AsRef<OsStr>],
        cwd: impl AsRef<Path>,
    ) -> Result<Self, ProcessError> {
        let mut cmd = Command::new(program.as_ref());
        cmd.args(args);
        cmd.current_dir(cwd.as_ref());
        cmd.stdin(std::process::Stdio::piped());
        cmd.stdout(std::process::Stdio::piped());
        cmd.stderr(std::process::Stdio::piped());
        cmd.kill_on_drop(true);

        #[cfg(windows)]
        {
            cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }

        let mut child = cmd
            .spawn()
            .map_err(|e| ProcessError::Spawn(e.to_string()))?;

        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| ProcessError::Spawn("failed to capture stdin".to_string()))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| ProcessError::Spawn("failed to capture stdout".to_string()))?;
        let stderr = child
            .stderr
            .take()
            .ok_or_else(|| ProcessError::Spawn("failed to capture stderr".to_string()))?;

        let pending: Arc<Mutex<HashMap<String, oneshot::Sender<Response>>>> =
            Arc::new(Mutex::new(HashMap::new()));
        let (incoming_tx, incoming_rx) = mpsc::unbounded_channel();
        let stderr_lines = Arc::new(Mutex::new(VecDeque::with_capacity(
            STDERR_RING_BUFFER_CAPACITY,
        )));

        // Spawn stdout reader task
        let pending_clone = Arc::clone(&pending);
        tokio::spawn(async move {
            let mut reader = BufReader::new(stdout);
            let mut buf = Vec::new();
            let mut dropping_oversized = false;

            loop {
                let available = match reader.fill_buf().await {
                    Ok(b) => b,
                    Err(e) => {
                        tracing::warn!("Error reading stdout from plugin: {e}");
                        break;
                    }
                };

                if available.is_empty() {
                    // EOF reached
                    if !buf.is_empty() && !dropping_oversized {
                        let line = String::from_utf8_lossy(&buf).to_string();
                        handle_stdout_line(&line, &pending_clone, &incoming_tx);
                    }
                    break;
                }

                if let Some(pos) = available.iter().position(|&b| b == b'\n') {
                    if dropping_oversized {
                        reader.consume(pos + 1);
                        dropping_oversized = false;
                        buf.clear();
                        tracing::warn!("Dropped stdout line exceeding max length of 1 MiB");
                        continue;
                    }

                    if buf.len() + pos > MAX_LINE_LEN {
                        reader.consume(pos + 1);
                        buf.clear();
                        tracing::warn!("Dropped stdout line exceeding max length of 1 MiB");
                        continue;
                    }

                    buf.extend_from_slice(&available[..pos]);
                    reader.consume(pos + 1);

                    if buf.ends_with(b"\r") {
                        buf.pop();
                    }

                    let line = String::from_utf8_lossy(&buf).to_string();
                    buf.clear();
                    handle_stdout_line(&line, &pending_clone, &incoming_tx);
                } else {
                    let len = available.len();
                    if dropping_oversized {
                        reader.consume(len);
                    } else if buf.len() + len > MAX_LINE_LEN {
                        dropping_oversized = true;
                        buf.clear();
                        reader.consume(len);
                    } else {
                        buf.extend_from_slice(available);
                        reader.consume(len);
                    }
                }
            }
        });

        // Spawn stderr reader task
        let stderr_clone = Arc::clone(&stderr_lines);
        tokio::spawn(async move {
            let mut reader = BufReader::new(stderr).lines();
            while let Ok(Some(line)) = reader.next_line().await {
                let mut guard = match stderr_clone.lock() {
                    Ok(g) => g,
                    Err(e) => e.into_inner(),
                };
                if guard.len() >= STDERR_RING_BUFFER_CAPACITY {
                    guard.pop_front();
                }
                guard.push_back(line);
            }
        });

        Ok(Self {
            stdin: Arc::new(tokio::sync::Mutex::new(stdin)),
            child,
            pending,
            incoming_rx: Mutex::new(Some(incoming_rx)),
            stderr_lines,
            next_id: AtomicI64::new(1),
            exit_status: None,
        })
    }

    /// Takes the incoming receiver for Requests and Notifications sent by the plugin.
    /// Returns `Some` on the first call and `None` thereafter.
    pub fn take_incoming(&self) -> Option<mpsc::UnboundedReceiver<Message>> {
        match self.incoming_rx.lock() {
            Ok(mut guard) => guard.take(),
            Err(e) => e.into_inner().take(),
        }
    }

    /// Returns the last up to 200 lines captured from stderr in FIFO order.
    pub fn stderr_tail(&self) -> Vec<String> {
        let guard = match self.stderr_lines.lock() {
            Ok(g) => g,
            Err(e) => e.into_inner(),
        };
        guard.iter().cloned().collect()
    }

    /// Sends a JSON-RPC request with an auto-incrementing numeric ID and awaits the response.
    pub async fn request(
        &self,
        method: impl Into<String>,
        params: Value,
        timeout: Duration,
    ) -> Result<Value, ProcessError> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let id_str = id.to_string();
        let req = rpc::Request::new(id, method, params);
        let encoded =
            rpc::encode(&Message::Request(req)).map_err(|e| ProcessError::Io(e.to_string()))?;

        let (tx, rx) = oneshot::channel();
        {
            let mut map = match self.pending.lock() {
                Ok(m) => m,
                Err(e) => e.into_inner(),
            };
            map.insert(id_str.clone(), tx);
        }

        {
            let mut stdin = self.stdin.lock().await;
            if let Err(e) = stdin.write_all(encoded.as_bytes()).await {
                if let Ok(mut map) = self.pending.lock() {
                    map.remove(&id_str);
                }
                return Err(ProcessError::Io(e.to_string()));
            }
            if let Err(e) = stdin.flush().await {
                if let Ok(mut map) = self.pending.lock() {
                    map.remove(&id_str);
                }
                return Err(ProcessError::Io(e.to_string()));
            }
        }

        let resp = match tokio::time::timeout(timeout, rx).await {
            Ok(Ok(resp)) => resp,
            Ok(Err(_)) => {
                if let Ok(mut map) = self.pending.lock() {
                    map.remove(&id_str);
                }
                return Err(ProcessError::Closed);
            }
            Err(_) => {
                if let Ok(mut map) = self.pending.lock() {
                    map.remove(&id_str);
                }
                return Err(ProcessError::Timeout);
            }
        };

        if let Some(err) = resp.error {
            return Err(ProcessError::Rpc {
                code: err.code,
                message: err.message,
            });
        }

        Ok(resp.result.unwrap_or(Value::Null))
    }

    /// Sends a JSON-RPC notification to the plugin.
    pub async fn notify(
        &self,
        method: impl Into<String>,
        params: Value,
    ) -> Result<(), ProcessError> {
        let notif = rpc::Notification::new(method, params);
        let encoded = rpc::encode(&Message::Notification(notif))
            .map_err(|e| ProcessError::Io(e.to_string()))?;
        let mut stdin = self.stdin.lock().await;
        stdin
            .write_all(encoded.as_bytes())
            .await
            .map_err(|e| ProcessError::Io(e.to_string()))?;
        stdin
            .flush()
            .await
            .map_err(|e| ProcessError::Io(e.to_string()))?;
        Ok(())
    }

    /// Sends a JSON-RPC response to a request received from the plugin.
    pub async fn respond(&self, resp: Response) -> Result<(), ProcessError> {
        let encoded =
            rpc::encode(&Message::Response(resp)).map_err(|e| ProcessError::Io(e.to_string()))?;
        let mut stdin = self.stdin.lock().await;
        stdin
            .write_all(encoded.as_bytes())
            .await
            .map_err(|e| ProcessError::Io(e.to_string()))?;
        stdin
            .flush()
            .await
            .map_err(|e| ProcessError::Io(e.to_string()))?;
        Ok(())
    }

    /// Gracefully requests shutdown from the plugin and waits up to `grace` for it to exit.
    /// If it does not exit within `grace`, kills the process.
    pub async fn shutdown(&mut self, grace: Duration) {
        let _ = self.request("shutdown", Value::Null, grace).await;

        let wait_fut = self.child.wait();
        match tokio::time::timeout(grace, wait_fut).await {
            Ok(Ok(status)) => {
                self.exit_status = status.code().or(Some(-1));
            }
            _ => {
                let _ = self.child.kill().await;
                if let Ok(status) = self.child.wait().await {
                    self.exit_status = status.code().or(Some(-1));
                }
            }
        }
    }

    /// Checks if the child process has exited and returns its exit code, or `None` if running.
    pub fn try_exit_status(&mut self) -> Option<i32> {
        if let Some(code) = self.exit_status {
            return Some(code);
        }
        match self.child.try_wait() {
            Ok(Some(status)) => {
                let code = status.code().or(Some(-1));
                self.exit_status = code;
                code
            }
            _ => None,
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::manifest::{PluginEntrypoint, PluginManifest, PluginMeta};
    use serde_json::json;

    fn make_test_plugin(entrypoint: Option<PluginEntrypoint>, path: PathBuf) -> DiscoveredPlugin {
        DiscoveredPlugin {
            manifest: PluginManifest {
                plugin: PluginMeta {
                    id: "test-plugin".to_string(),
                    name: "Test Plugin".to_string(),
                    version: "1.0.0".to_string(),
                    description: "Description".to_string(),
                    authors: vec!["Author".to_string()],
                    capabilities: vec![],
                    permissions: vec![],
                },
                dependencies: Default::default(),
                requires: Default::default(),
                permissions: vec![],
                entrypoint,
            },
            path,
        }
    }

    #[test]
    fn test_resolve_command_rejects_parent_dir() {
        let plugin = make_test_plugin(
            Some(PluginEntrypoint {
                bin: Some("../evil".to_string()),
                main_py: None,
                ui: None,
            }),
            PathBuf::from("/plugins/evil"),
        );
        let res = resolve_command(&plugin);
        assert!(matches!(res, Err(ProcessError::BadPath(_))));

        let plugin_py = make_test_plugin(
            Some(PluginEntrypoint {
                bin: None,
                main_py: Some("nested/../../evil.py".to_string()),
                ui: None,
            }),
            PathBuf::from("/plugins/evil"),
        );
        let res_py = resolve_command(&plugin_py);
        assert!(matches!(res_py, Err(ProcessError::BadPath(_))));
    }

    #[test]
    fn test_resolve_command_rejects_absolute_path() {
        #[cfg(windows)]
        let abs_path = "C:\\evil\\bin";
        #[cfg(not(windows))]
        let abs_path = "/evil/bin";

        let plugin = make_test_plugin(
            Some(PluginEntrypoint {
                bin: Some(abs_path.to_string()),
                main_py: None,
                ui: None,
            }),
            PathBuf::from("/plugins/test"),
        );
        let res = resolve_command(&plugin);
        assert!(matches!(res, Err(ProcessError::BadPath(_))));
    }

    #[test]
    fn test_resolve_command_no_entrypoint() {
        let plugin_none = make_test_plugin(None, PathBuf::from("/plugins/test"));
        assert!(matches!(
            resolve_command(&plugin_none),
            Err(ProcessError::NoEntrypoint)
        ));

        let plugin_empty = make_test_plugin(
            Some(PluginEntrypoint {
                bin: None,
                main_py: None,
                ui: Some("index.html".to_string()),
            }),
            PathBuf::from("/plugins/test"),
        );
        assert!(matches!(
            resolve_command(&plugin_empty),
            Err(ProcessError::NoEntrypoint)
        ));
    }

    #[test]
    fn test_resolve_command_python() {
        let plugin = make_test_plugin(
            Some(PluginEntrypoint {
                bin: None,
                main_py: Some("main.py".to_string()),
                ui: None,
            }),
            PathBuf::from("my_plugin_dir"),
        );
        let (cmd, args) = resolve_command(&plugin).expect("resolve python entrypoint");
        if cfg!(windows) {
            let is_launcher = cmd
                .file_name()
                .is_some_and(|n| n.eq_ignore_ascii_case("py.exe"));
            if is_launcher {
                assert_eq!(args.len(), 2);
                assert_eq!(args[0], "-3");
            } else {
                assert_eq!(cmd, PathBuf::from("python"));
                assert_eq!(args.len(), 1);
            }
        } else {
            assert_eq!(cmd, PathBuf::from("python3"));
            assert_eq!(args.len(), 1);
        }
        assert!(args.last().is_some_and(|a| a.contains("main.py")));
    }

    fn echo_plugin_bin() -> PathBuf {
        if let Ok(path) = std::env::var("CARGO_BIN_EXE_lunar-echo-plugin") {
            return PathBuf::from(path);
        }
        if let Some(path) = option_env!("CARGO_BIN_EXE_lunar-echo-plugin") {
            return PathBuf::from(path);
        }

        let mut p = std::env::current_exe().expect("current exe");
        p.pop();
        if p.file_name().map(|n| n == "deps").unwrap_or(false) {
            p.pop();
        }
        let bin_name = if cfg!(windows) {
            "lunar-echo-plugin.exe"
        } else {
            "lunar-echo-plugin"
        };
        let target = p.join(bin_name);
        if target.exists() {
            return target;
        }
        // Newer cargo may keep test binaries in a separate build dir, so also
        // look in the workspace's final artifact dir (target/debug).
        let target_dir = std::env::var_os("CARGO_TARGET_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("..")
                    .join("..")
                    .join("target")
            });
        let target = target_dir.join("debug").join(bin_name);
        if target.exists() {
            return target;
        }

        let status = std::process::Command::new("cargo")
            .args([
                "build",
                "-p",
                "lunar-plugin-host",
                "--bin",
                "lunar-echo-plugin",
            ])
            .status();
        if let Ok(st) = status
            && st.success()
            && target.exists()
        {
            return target;
        }
        target
    }

    #[tokio::test]
    async fn test_initialize_and_echo_round_trip() {
        let exe = echo_plugin_bin();
        let mut proc = PluginProcess::spawn(&exe, &[] as &[&str], ".")
            .await
            .expect("spawn echo plugin");

        let init_res = proc
            .request("initialize", Value::Null, Duration::from_secs(5))
            .await
            .expect("initialize request");
        assert_eq!(init_res, json!({ "provides": [], "topics": [] }));

        let echo_payload = json!({ "msg": "hello lunar", "count": 42 });
        let echo_res = proc
            .request("echo", echo_payload.clone(), Duration::from_secs(5))
            .await
            .expect("echo request");
        assert_eq!(echo_res, echo_payload);

        proc.shutdown(Duration::from_secs(2)).await;
    }

    #[tokio::test]
    async fn test_10_concurrent_echo_requests() {
        let exe = echo_plugin_bin();
        let proc = Arc::new(
            PluginProcess::spawn(&exe, &[] as &[&str], ".")
                .await
                .expect("spawn echo plugin"),
        );

        let mut handles = Vec::new();
        for i in 0..10 {
            let proc_clone = Arc::clone(&proc);
            handles.push(tokio::spawn(async move {
                let payload = json!({ "index": i, "data": format!("data-{i}") });
                let res = proc_clone
                    .request("echo", payload.clone(), Duration::from_secs(5))
                    .await
                    .expect("echo request in task");
                assert_eq!(res, payload);
            }));
        }

        for h in handles {
            h.await.expect("join handle");
        }
    }

    #[tokio::test]
    async fn test_slow_timeout() {
        let exe = echo_plugin_bin();
        let mut proc = PluginProcess::spawn(&exe, &[] as &[&str], ".")
            .await
            .expect("spawn echo plugin");

        let res = proc
            .request("slow", Value::Null, Duration::from_millis(500))
            .await;
        assert!(matches!(res, Err(ProcessError::Timeout)));

        proc.shutdown(Duration::from_secs(4)).await;
    }

    #[tokio::test]
    async fn test_unknown_method_error() {
        let exe = echo_plugin_bin();
        let mut proc = PluginProcess::spawn(&exe, &[] as &[&str], ".")
            .await
            .expect("spawn echo plugin");

        let res = proc
            .request("unknown_method_name", Value::Null, Duration::from_secs(5))
            .await;
        match res {
            Err(ProcessError::Rpc { code, message }) => {
                assert_eq!(code, -32601);
                assert_eq!(message, "Method not found");
            }
            other => panic!("expected Rpc error -32601, got: {other:?}"),
        }

        proc.shutdown(Duration::from_secs(2)).await;
    }

    #[tokio::test]
    async fn test_stderr_tail_contains_started_message() {
        let exe = echo_plugin_bin();
        let mut proc = PluginProcess::spawn(&exe, &[] as &[&str], ".")
            .await
            .expect("spawn echo plugin");

        tokio::time::sleep(Duration::from_millis(150)).await;
        let tail = proc.stderr_tail();
        assert!(
            tail.iter().any(|line| line.contains("echo plugin started")),
            "expected stderr to contain 'echo plugin started', but got: {tail:?}"
        );

        proc.shutdown(Duration::from_secs(2)).await;
    }

    #[tokio::test]
    async fn test_shutdown_exits_within_grace() {
        let exe = echo_plugin_bin();
        let mut proc = PluginProcess::spawn(&exe, &[] as &[&str], ".")
            .await
            .expect("spawn echo plugin");

        proc.shutdown(Duration::from_secs(2)).await;
        assert!(
            proc.try_exit_status().is_some(),
            "expected exit status to be present after shutdown"
        );
    }
}
