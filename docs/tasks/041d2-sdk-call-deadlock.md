# 041d2 — SDK: `HostHandle::call` must not deadlock or hang

Reviewer found (test `test_call_correlation_with_worker_thread` hung `cargo test` forever):
1. `run_with` reads stdin and runs plugin callbacks on the SAME thread, so a plugin calling `host.call(..)` inside `start`/`on_event`/`on_request` blocks the only thread that could deliver the response → deadlock.
2. `call` waits with `rx.recv()` — no timeout, hangs forever if the host never answers.
3. The test creates its own `HostHandle` instead of using the one `run_with` routes responses to, so the response never arrives.

## Read ONLY
`crates/lunar-plugin-sdk/src/lib.rs`.

## File you MAY edit
`crates/lunar-plugin-sdk/src/lib.rs` only.

## Changes
1. `run_with`: spawn a reader thread (`std::thread`) that reads lines from `reader` (make `R: BufRead + Send + 'static`), parses them, routes every `Response` immediately to `HostHandle::route_response`, and sends every other parsed message (and parse-error info) through a `std::sync::mpsc` channel to the main loop. EOF on the reader → channel closes → main loop calls `shutdown()` and returns SUCCESS. Callbacks run on the main loop thread, so `call()` inside callbacks now works.
   `run()` must still work with real stdin: pass a `BufReader` over `std::io::stdin()` (owned, `'static`) instead of `stdin.lock()`.
2. `call`: use `recv_timeout(Duration::from_secs(10))`; on timeout remove the pending entry and return `Err((TIMEOUT, "Host yanıt vermedi".into()))` (import TIMEOUT from rpc).
3. Fix `test_call_correlation_with_worker_thread`: the plugin's `start` callback calls `host.call("service.do_something", ..)` and stores the result in an `Arc<Mutex<Option<..>>>`; the input is `start` notification, then the response with id 1, then a `shutdown` request. Assert the stored result. Use a reader that delivers lines in order (Cursor is fine because routing now happens on the reader thread).
4. Add a test: `call` with no response at all returns TIMEOUT — make the timeout configurable for tests (e.g. `HostHandle::with_call_timeout` or a private const overridden under `#[cfg(test)]` to 200 ms) so the test runs fast.
5. Every test must finish in < 5 s; no test may read real stdin.

## Verify (only these commands, typed exactly, foreground)
'cargo fmt --all', 'cargo clippy --workspace --all-targets -- -D warnings', 'cargo test --workspace'.
