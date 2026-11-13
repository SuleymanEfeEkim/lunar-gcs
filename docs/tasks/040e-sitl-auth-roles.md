# 040e — SITL tests: roles really block commands at the vehicle

Depends on 040a–040d.

## Read ONLY
`crates/lunar-app/src/auth.rs`, `crates/lunar-app/tests/sitl_smoke.rs` lines 1–200 (helpers incl. `arm_on_ground`) and the test `sitl_pause_and_rtl` (search for it).

## File you MAY edit
`crates/lunar-app/tests/sitl_smoke.rs` only — add ONE new test at the end of the file.

## New test `sitl_auth_roles_enforced` (`#[tokio::test(flavor = "multi_thread")]`, `#[ignore = "needs running ArduCopter SITL"]`)
1. Create a `UserStore` at a unique temp path (`std::env::temp_dir().join(format!("lunar-auth-{}.json", std::process::id()))`), create users `yonetici` (Admin), `moderator` (Moderator), `seyirci` (Viewer), password `"sifre12345"` each.
2. Session as in other tests; connect while auth is OFF (implicit admin), wait for connection and 3D fix like the existing tests.
3. `session.set_auth_required(true, &store)` must be Ok. Then `session.connect(..)`/`disconnect()` are not called again.
4. Not logged in: `send_arm(false)`; wait 3 s; vehicle must NOT be armed (`snapshot().telemetry.armed != Some(true)`), and `poll_outcomes()` contains an "Arm" outcome whose Err text contains "yetkiniz yok".
5. Login `seyirci`: same arm check (still not armed, refusal outcome). Also `session.param_client().is_none()`.
6. Login `moderator`: `send_arm(false)` → refused, not armed. `send_rtl()` → an outcome named like the RTL action arrives within 10 s and is NOT a permission refusal (the vehicle may reject RTL while disarmed — accept any outcome whose error text does not contain "yetkiniz yok").
7. Login `yonetici`: `arm_on_ground(&session).await` must be true; then `send_disarm(false)` (or the existing disarm helper) and wait until disarmed.
8. `set_auth_required(false, &store)` Ok (admin logged in), delete the temp users file, `cleanup_and_disarm`.

## Verify (only these commands, typed exactly, foreground)
'cargo fmt --all', 'cargo clippy --workspace --all-targets -- -D warnings', 'cargo test --workspace'. Do not run the ignored SITL tests.
