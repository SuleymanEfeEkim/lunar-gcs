# 037c — SITL compass test: reboot the autopilot at the end

Tiny single-file task. Read ONLY `crates/lunar-app/tests/sitl_smoke.rs` lines 1–150 and 875–955.

## File you MAY edit
`crates/lunar-app/tests/sitl_smoke.rs` only. Change ONLY the function `sitl_compass_cal_start_cancel` (starts near line 877) and you may add ONE new helper function near `arm_on_ground` (near line 99).

## Why
SITL finishes and autosaves the compass calibration within ~1 s. ArduPilot then refuses to arm ("Arm: Compass calibrated requires reboot") until the autopilot reboots, which breaks the arming tests that run after this one.

## Change
1. Add helper `async fn reboot_and_wait(session: &Session)`:
   - call `session.setup_reboot_autopilot();`
   - poll `session.poll_outcomes()` every 100 ms for up to 10 s until an outcome with `outcome.name == "Otopilot Yeniden Başlat"` arrives; `assert!(outcome.result.is_ok(), ...)` with a Turkish ASCII message like "Otopilot yeniden baslatma reddedildi".
   - `tokio::time::sleep(Duration::from_secs(5)).await;` (SITL drops the link while rebooting)
   - then loop for up to 60 s, every 500 ms: if `session.snapshot().status` is `SessionStatus::Connected` and `gps_fix_3d(...)` is true for the telemetry (use it exactly the way the existing code in this file uses `gps_fix_3d`), break. If the status is `SessionStatus::Disconnected` (or an error state — check the enum variants that the file already uses), call `session.connect_with_options(&sitl_link(), sitl_connection_options(), None);` once and keep waiting.
   - after the loop `assert!` connected + 3D fix with message "Yeniden baslatma sonrasi baglanti/GPS gelmedi".
2. In `sitl_compass_cal_start_cancel`, directly BEFORE the final `cleanup_and_disarm(&session).await;` (line ~951), add:
   ```rust
   // The calibration may already have been saved; ArduPilot then needs a
   // reboot before it will arm again. Always reboot so later tests can arm.
   reboot_and_wait(&session).await;
   ```
3. Nothing else. Do not touch any other test.

## Verify (only these commands, typed exactly, foreground)
'cargo fmt --all', 'cargo clippy --workspace --all-targets -- -D warnings', 'cargo test --workspace'. Do not run the ignored SITL tests.
