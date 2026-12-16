# 065 — CompassMot (compass–motor interference calibration)

Motor current bends the compass field; ArduCopter's CompassMot measures it and stores
`COMPASS_MOT_X/Y/Z` (+ `COMPASS_MOTCT`). Add it to Setup → Compass as a sub-section.
**Safety-critical: the propellers are ON and the motors spin at up to 50–75 % throttle.**

## How ArduCopter does it (implement exactly this, nothing more)
1. Vehicle disarmed, RC throttle at minimum, battery and current sensor configured.
2. GCS sends `COMMAND_LONG MAV_CMD_PREFLIGHT_CALIBRATION` with param6 = 1 (all other params 0).
   Expect `COMMAND_ACK`; if not ACCEPTED show the result and the vehicle's STATUSTEXT, stop.
3. The vehicle arms the motors itself and streams `COMPASSMOT_STATUS` (msg id 177: throttle %, current A,
   interference %, CompensationX/Y/Z). The **pilot** raises throttle with the RC transmitter to 50–75 % for
   5–10 s, then lowers it to zero. The GCS **never** sends throttle (no RC override, no MANUAL_CONTROL).
4. When throttle returns to zero the vehicle saves the result and disarms; STATUSTEXT reports it.
5. The GCS may cancel by sending the same command with param6 = 0? — **No**: ArduCopter cancels when the
   throttle goes to zero or the user presses the safety switch. The GCS "Stop" button only tells the user to
   lower the throttle; it sends nothing.

## Core (`crates/lunar-core/src/calibration/`)
- `CalibrationClient::start_compassmot()` sends the command above via the existing command path and returns
  the ACK result (follow the pattern of `start_compass_cal`).
- New event `CalibrationEvent::CompassMotStatus { throttle_pct, current_a, interference_pct, comp_x, comp_y, comp_z }`
  fed from `COMPASSMOT_STATUS` in the connection run loop (one new match arm next to `MAG_CAL_PROGRESS`).
  No other change to `connection.rs`.
- Unit test: decoding a `COMPASSMOT_STATUS` message produces the event; `start_compassmot` builds the exact
  COMMAND_LONG (param6 = 1, others 0, correct target ids).

## App + UI
- `crates/lunar-app/src/setup.rs`: `start_compassmot()` wrapper mapping errors to bilingual `UiError`.
  Preconditions checked before sending (refuse with a clear message): connected, disarmed, ArduCopter,
  battery monitor enabled (`BATT_MONITOR` ≠ 0); warn (not block) if no current sensor
  (`BATT_MONITOR` not 4/… current-capable): then COMPASS_MOTCT will use throttle.
- `crates/lunar-gcs/src/pages/setup.rs`, Compass step: a collapsible "Pusula-motor etkileşimi (CompassMot)"
  card under the existing compass calibration:
  - Explanation and checklist the user must tick before the button enables: "Araç sağlam bağlandı / Vehicle is
    secured to the ground", "Pervaneler takılı, etrafta kimse yok / Props on, nobody near", "Kumanda bağlı,
    gaz en altta / RC connected, throttle at minimum".
  - Start button → the existing confirm dialog **with the propeller warning** (same component as motor test /
    ESC calibration) → `start_compassmot()`.
  - While running: live bars for throttle %, current A, interference % (green < 30 %, amber 30–60 %, red > 60 %,
    ArduPilot's guidance), and the compensation vector. Text: "Gazı kumandadan %50–75'e çıkarın, 5–10 sn
    tutun, sonra sıfıra indirin". A big "Durdur / Stop" button that only shows "Gazı sıfıra indirin".
  - Result from the vehicle only: final interference %, and the new `COMPASS_MOT_*` / `COMPASS_MOTCT` read back
    from the vehicle after it finishes (re-read those params). Never claim success without that.
  - When disconnected / armed by someone else / no messages for 3 s: show the state, don't pretend progress.
- Fits 1024x600; dark/light; all strings in `i18n/{mod,tr,en}.rs`.

## Files you may touch
- `crates/lunar-core/src/calibration/{mod,types,tests}.rs`, `crates/lunar-core/src/connection.rs` (one match arm)
- `crates/lunar-app/src/setup.rs`
- `crates/lunar-gcs/src/pages/setup.rs`, `crates/lunar-gcs/src/i18n/{mod,tr,en}.rs`
Nothing else. No new dependencies.

## Rules
- AGENTS.md. No unwrap/expect outside tests. No RC override / throttle from the GCS, ever.
- Do not write any COMPASS_ parameter from the GCS in this task (the vehicle saves them).
- Only run: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace`. Write only inside the repo, relative paths.

## Done when
- Unit tests pass; fmt, clippy (-D warnings), workspace tests pass.
- Reviewer: in SITL, start CompassMot from the UI, drive throttle from a separate test tool, see live values,
  see the vehicle-saved `COMPASS_MOT_*` read back.
