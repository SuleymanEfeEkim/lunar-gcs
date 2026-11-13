# 041a — Plugin JSON-RPC 2.0 message types and line codec

First step of running plugins for real (SPEC 4.1–4.3). Pure data + parsing, no processes yet.

## Read ONLY
`docs/SPEC.md` section 4 (search "## 4. Plugin"), `crates/lunar-plugin-host/src/lib.rs`, `crates/lunar-plugin-host/Cargo.toml`.

## Files you MAY edit
NEW `crates/lunar-plugin-host/src/rpc.rs`, `crates/lunar-plugin-host/src/lib.rs` (add `pub mod rpc;`).

## rpc.rs
- `pub enum RpcId { Num(i64), Str(String) }` (serde untagged).
- `pub struct Request { jsonrpc: String ("2.0"), id: RpcId, method: String, params: serde_json::Value (default Null) }`.
- `pub struct Notification { jsonrpc, method, params }` (no id).
- `pub struct RpcError { code: i64, message: String, data: Option<Value> }` and `pub struct Response { jsonrpc, id: RpcId, result: Option<Value>, error: Option<RpcError> }` (exactly one of result/error is serialized; skip None).
- `pub enum Message { Request(Request), Notification(Notification), Response(Response) }` with `pub fn parse_line(line: &str) -> Result<Message, RpcParseError>`: has `method` + `id` → Request; `method` without id → Notification; `id` + (`result` | `error`) → Response; anything else or `jsonrpc != "2.0"` → error. Empty/whitespace line → `RpcParseError::Empty`.
- `pub fn encode<T: Serialize>(msg: &T) -> Result<String, serde_json::Error>` returning ONE line ending with `\n` (serde_json never emits raw newlines, assert in a test).
- Error code constants: `PARSE_ERROR = -32700`, `INVALID_REQUEST = -32600`, `METHOD_NOT_FOUND = -32601`, `INVALID_PARAMS = -32602`, `INTERNAL_ERROR = -32603`, and LunarUAV codes `PERMISSION_DENIED = -32001`, `PROTECTED_PARAM = -32002`, `NOT_CONNECTED = -32003`, `TIMEOUT = -32004`.
- Constructors: `Request::new(id, method, params)`, `Notification::new(..)`, `Response::ok(id, value)`, `Response::err(id, code, message)`.
- `thiserror` error type `RpcParseError { Empty, Json(String), Invalid(String) }`. No unwrap/expect outside tests.

## Tests
Round-trip each message kind; parse of a request with string id; notification; response with error; invalid jsonrpc version; missing method and result; encode ends with exactly one `\n`; a 64 KB params value round-trips.

## Verify (only these commands, typed exactly, foreground)
'cargo fmt --all', 'cargo clippy --workspace --all-targets -- -D warnings', 'cargo test --workspace'.
