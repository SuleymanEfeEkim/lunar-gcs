# 041b — Plugin child process: spawn, line I/O, request/response correlation, shutdown

Depends on 041a (`crates/lunar-plugin-host/src/rpc.rs`).

## Read ONLY
`crates/lunar-plugin-host/src/rpc.rs`, `crates/lunar-plugin-host/src/manifest.rs` (only `PluginEntrypoint`, `DiscoveredPlugin`), `crates/lunar-plugin-host/Cargo.toml`, `crates/lunar-plugin-host/src/lib.rs`, root `Cargo.toml` (`[workspace.dependencies]`).

## Files you MAY edit
NEW `crates/lunar-plugin-host/src/process.rs`, NEW `crates/lunar-plugin-host/src/bin/lunar-echo-plugin.rs` (test helper binary), `crates/lunar-plugin-host/src/lib.rs`, `crates/lunar-plugin-host/Cargo.toml` (add `tokio = { version = "1.54.1", features = ["process", "io-util", "rt", "sync", "time", "macros"] }`; add `rt-multi-thread` only under dev-dependencies if tests need it). No other new dependency.

## process.rs
- `pub fn resolve_command(plugin: &DiscoveredPlugin) -> Result<(PathBuf, Vec<String>), ProcessError>`: `entrypoint.bin` → `<plugin dir>/<bin>` (on Windows append `.exe` if the file without it does not exist); `entrypoint.main_py` → (`python` on Windows / `python3` elsewhere, [`<plugin dir>/<main_py>`]); neither → `ProcessError::NoEntrypoint`. The resolved path must stay inside the plugin dir (reject `..` components) → `ProcessError::BadPath`.
- `pub struct PluginProcess` with `pub async fn spawn(program, args, cwd) -> Result<Self, ProcessError>` using `tokio::process::Command` with stdin/stdout/stderr piped, `kill_on_drop(true)`, and on Windows `creation_flags(0x08000000)` (CREATE_NO_WINDOW) under `#[cfg(windows)]`.
  - A reader task reads stdout line by line (max line length 1 MiB; longer → drop line + warn), parses with `rpc::parse_line`: Responses complete the matching pending request (`HashMap<RpcId-as-string, oneshot::Sender<Response>>`); Requests and Notifications from the plugin go to an `mpsc::UnboundedReceiver<Message>` returned by `take_incoming()`.
  - A stderr task keeps the last 200 lines in a ring buffer: `pub fn stderr_tail(&self) -> Vec<String>`.
  - `pub async fn request(&self, method, params, timeout: Duration) -> Result<Value, ProcessError>`: auto-increment numeric id, write one line, await response or `ProcessError::Timeout`; an error response → `ProcessError::Rpc { code, message }`.
  - `pub async fn notify(&self, method, params)`, `pub async fn respond(&self, Response)`.
  - `pub async fn shutdown(&mut self, grace: Duration)`: send request `shutdown` (ignore errors), wait for exit up to `grace`, then kill. `pub fn try_exit_status(&mut self) -> Option<i32>`.
  - Writes go through one `tokio::sync::Mutex<ChildStdin>`; never hold a std mutex across `.await`.
- `thiserror` `ProcessError { NoEntrypoint, BadPath(String), Spawn(String), Io(String), Timeout, Closed, Rpc { code: i64, message: String } }`.

## lunar-echo-plugin.rs (test helper, std only, synchronous)
Reads stdin lines; for a Request: `initialize` → result `{ "provides": [], "topics": [] }`; `ping` → result `"pong"`; `echo` → result = params; `slow` → sleep 3 s then result `"late"`; `shutdown` → result null then exit(0); unknown → error -32601. Writes one line per response and flushes. Writes "echo plugin started" to stderr at start.

## Tests (`#[tokio::test]`, use `env!("CARGO_BIN_EXE_lunar-echo-plugin")`)
initialize + echo round trip; 10 concurrent echo requests get their own answers; `slow` with 500 ms timeout → Timeout; unknown method → Rpc error -32601; stderr_tail contains "echo plugin started"; shutdown exits within the grace period; `resolve_command` rejects `bin = "../evil"`.

## Verify (only these commands, typed exactly, foreground)
'cargo fmt --all', 'cargo clippy --workspace --all-targets -- -D warnings', 'cargo test --workspace'.
