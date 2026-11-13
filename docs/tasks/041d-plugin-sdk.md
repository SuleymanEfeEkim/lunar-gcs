# 041d — lunar-plugin-sdk: write a plugin in a few lines; make ornek-a a real plugin

Depends on 041a–041c.

## Read ONLY
`crates/lunar-plugin-host/src/rpc.rs`, `crates/lunar-plugin-sdk/Cargo.toml`, `crates/lunar-plugin-sdk/src/lib.rs`, `plugins/ornek-a/plugin.toml`, `plugins/ornek-b/plugin.toml`, `docs/SPEC.md` section 4.3, `docs/PLUGINS.md` sections 6–8.

## Files you MAY edit
`crates/lunar-plugin-sdk/**`, `plugins/ornek-a/**`, `plugins/ornek-b/**`, root `Cargo.toml` (workspace members only, if a new crate is needed), `docs/PLUGINS.md` (sections 6–8 only).

## SDK (synchronous, std + serde_json only; it may depend on `lunar-plugin-host` for the `rpc` types)
- `pub trait Plugin { fn initialize(&mut self, ctx: &InitContext) -> Result<InitResult, String>; fn start(&mut self, host: &HostHandle) {} fn on_event(&mut self, topic: &str, data: &Value, host: &HostHandle) {} fn on_request(&mut self, method: &str, params: &Value, host: &HostHandle) -> Result<Value, (i64, String)> { Err((METHOD_NOT_FOUND, "...")) } fn shutdown(&mut self) {} }`
- `pub fn run<P: Plugin>(plugin: P) -> std::process::ExitCode`: stdin line loop; answers `initialize`, `ping` ("pong"), `shutdown` (calls `shutdown`, replies, exits 0); `start` notification → `start`; `bus.event` notification → `on_event`; other requests → `on_request`. Malformed lines → reply PARSE_ERROR when an id is known, else ignore. Never panic on bad input.
- `HostHandle` (cloneable, writes to stdout through a mutex): `notify_ui(level, text)`, `publish(topic, data)`, `call(method, params) -> Result<Value, (i64, String)>` (blocking; correlates responses that arrive on stdin — the run loop routes Responses to waiting calls), `log(text)` → stderr.
- Doc comments with a 15-line example plugin in `lib.rs`.

## ornek-a
Turn `plugins/ornek-a` into a tiny Rust plugin built from this workspace: add a bin target `ornek-a` (e.g. `crates/lunar-plugin-sdk/examples/ornek_a.rs` or a small crate under `plugins/ornek-a/` added to workspace members — pick one and document it). On `start` it sends `ui.notify { level: "info", text: "Örnek eklenti A çalışıyor" }`; on request `demo.hello` it returns `{ "mesaj": "merhaba" }`. Update its `plugin.toml` `[entrypoint] bin` to where the built exe is expected and explain in PLUGINS.md section 6 how to build and place it.

## Tests
SDK unit tests with in-memory reader/writer (make `run` generic over `BufRead`/`Write` internally): initialize → ping → custom request → shutdown sequence produces the right JSON lines; malformed line does not crash.

## Docs
Update docs/PLUGINS.md sections 6–8: the status box at the top and "Henüz uygulanmadı" must now say process start, JSON-RPC lifecycle, heartbeat and the SDK exist; host→plugin API calls other than lifecycle (041e) and UI panels are still not implemented.

## Verify (only these commands, typed exactly, foreground)
'cargo fmt --all', 'cargo clippy --workspace --all-targets -- -D warnings', 'cargo test --workspace'.
