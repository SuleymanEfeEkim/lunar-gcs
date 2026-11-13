# 040c — Session: permission check at the top of every vehicle/config method (safety-critical)

Depends on 040b (`Session::authorize(&self, perm, action) -> bool` exists in session.rs).

## Read ONLY
`crates/lunar-app/src/auth.rs` (the `Permission` enum), `crates/lunar-app/src/session.rs`.

## File you MAY edit
`crates/lunar-app/src/session.rs` only.

## Change
At the very top of each method below add the check, BEFORE any client is taken or anything is sent:
```rust
if !self.authorize(Permission::X, "<action name>") { return; }
```
- For methods returning `Result<_, String>` return `Err("Bu işlem için yetkiniz yok".to_string())`; for `Result<_, UiError>` return `Err(UiError::new("Bu işlem için yetkiniz yok", "permission denied"))`; for `Option<_>` return `None`; for `Vec`/other return the empty/default value. Async methods: same, at the top of the body.
- Action name = the same Turkish name the method already passes to `execute_command` when it has one; otherwise a short Turkish name (e.g. "Görev yükle").

| Methods | Permission |
|---|---|
| every `setup_*` method EXCEPT `setup_set_rc_stream` | `VehicleConfig` |
| `setup_set_rc_stream`, `read_vehicle_mission`, `pull_params`, `logs_list`, `logs_start_download`, `logs_cancel` | `ViewTelemetry` |
| `upload_mission`, `upload_and_start_mission`, `clear_mission` | `MissionEdit` |
| `start_mission_guard`, `send_start_mission` | `StartMission` |
| `send_arm`, `send_disarm`, `send_set_mode`, `send_takeoff`, `send_goto` | `FlightControl` |
| `send_land`, `send_rtl`, `send_pause` | `SafetyCommand` |
| `connect`, `connect_with_options`, `disconnect` | `AppAdmin` |

Do NOT add checks to: `new`, `with_default_options`, client accessors, `mission_lock`, `runtime_handle`, `rt_handle`, `set_mission_draft`, `update_draft`, `set_vehicle_mission`, `copy_vehicle_to_draft`, `sound`, `dismiss_alert`, `clear_alerts`, `poll_outcome(s)`, `snapshot`, `clear_error`, `arm_blockers`, `inspector_stats`, `logs_progress`, the auth methods themselves, `execute_command`.

`execute_command` is a generic helper: change its visibility from `pub` to `pub(crate)` IF nothing outside lunar-app's `src/` uses it (check `docs/tasks/_files.txt` is not enough — just make it `pub(crate)` and if `cargo clippy --workspace` then fails because lunar-gcs or tests use it, put it back to `pub` and write that in your summary).

Also: if `Drop for Session` or any internal shutdown path calls `self.disconnect()`, make it call an internal unchecked version instead so shutdown never needs permission.

Add one unit test: auth required, Viewer logged in → `send_arm(false)` → `poll_outcomes()` has an outcome named "Arm" with an Err containing "yetkiniz yok".

## Verify (only these commands, typed exactly, foreground)
'cargo fmt --all', 'cargo clippy --workspace --all-targets -- -D warnings', 'cargo test --workspace'.
